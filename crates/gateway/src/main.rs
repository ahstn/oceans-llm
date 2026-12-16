use std::{env, sync::Arc, time::Duration};

use admin_ui::AdminUiConfig;
use anyhow::Context;
use clap::Parser;
use gateway::{
    cli::{Cli, Command, ConfigCommand, MigrateAction, ServeArgs},
    config::{
        BootstrapAdminConfig, BudgetAlertEmailConfig, ConfigSources, GatewayConfig, render_config,
    },
    email::build_budget_alert_sender,
    http::{
        build_router,
        client_ip::TrustedProxies,
        mcp_client_oauth::{OAUTH_STREAM_RECHECK_INTERVAL, OauthStreamWatcher},
        response_cache::ResponseCache,
        state::{AppSkillService, AppState},
        traffic::{TrafficCounters, management_router},
    },
    observability, provider_routing_identity, rollout_guard,
    shutdown::Shutdown,
};
use gateway_core::{
    McpRegistryRepository, ProviderClient, ProviderRegistry, SeedHumanBudgetDefaults,
    SkillObjectStore,
};
use gateway_providers::{
    AnthropicCompatProvider, BedrockProvider, CopilotAuthConfig, CopilotProvider,
    OpenAiCompatProvider, TypeSafeProvider, VertexProvider,
};
use gateway_service::{
    AnalysisPolicy, DEFAULT_PRICING_CATALOG_REFRESH_INTERVAL, GatewayService, McpCredentialService,
    PasswordAuthProtection, ProviderCredentialService, RateLimiter, SkillService,
    WeightedRoutePlanner, hash_gateway_key_secret,
};
use gateway_store::{
    AnyStore, GatewayStore, MigrationStatus, S3SkillObjectStore, check_migrations_with_options,
    run_migrations_with_options, status_migrations_with_options,
};
use tokio::net::TcpListener;

mod agent_analysis_recompute;
mod local_demo_seed;
mod request_log_purge;

use local_demo_seed::{LOCAL_DEMO_USER_PASSWORD, seed_local_demo_data};

const DEFAULT_ADMIN_VIEW_CACHE_TTL_SECS: u64 = 60;
const DEFAULT_ADMIN_VIEW_CACHE_STALE_TTL_SECS: u64 = 300;
const OBSERVABILITY_ROLLUP_REFRESH_INTERVAL: Duration = Duration::from_secs(60);

fn observability_rollup_refresh_enabled() -> bool {
    match env::var("OBSERVABILITY_ROLLUP_REFRESH_ENABLED") {
        Ok(value) => !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "0" | "false" | "no" | "off"
        ),
        Err(_) => true,
    }
}

fn admin_view_cache_ttls() -> (Duration, Duration) {
    (
        Duration::from_secs(env_u64(
            "ADMIN_VIEW_CACHE_TTL_SECS",
            DEFAULT_ADMIN_VIEW_CACHE_TTL_SECS,
        )),
        Duration::from_secs(env_u64(
            "ADMIN_VIEW_CACHE_STALE_TTL_SECS",
            DEFAULT_ADMIN_VIEW_CACHE_STALE_TTL_SECS,
        )),
    )
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let sources = cli.config_sources();
    let command = cli
        .command
        .unwrap_or_else(|| Command::Serve(ServeArgs::from_env()));

    match &command {
        Command::Config(ConfigCommand::Validate) => {
            validate_config_file(&sources)?;
            println!("gateway configuration {} is valid", sources.describe());
            return Ok(());
        }
        Command::Config(ConfigCommand::Render { show_sources }) => {
            print!("{}", render_config(&sources, *show_sources)?);
            return Ok(());
        }
        _ => {}
    }
    if let Command::RolloutGuard(args) = &command {
        return rollout_guard::run(args).await;
    }

    let config = load_config(&sources)?;
    let observability = observability::init_observability(&config.server)?;

    let result = match command {
        Command::Config(_) | Command::RolloutGuard(_) => {
            unreachable!("handled before runtime startup")
        }
        Command::Serve(args) => run_serve(&config, observability.metrics.clone(), args).await,
        Command::Migrate(args) => run_migrate(&config, args.action()?).await,
        Command::PurgeRequestLogs(args) => request_log_purge::run_command(&config, args).await,
        Command::RecomputeAgentAnalysis(args) => {
            agent_analysis_recompute::run_command(&config, args).await
        }
        Command::RebuildObservabilityRollups => {
            run_rebuild_observability_rollups_command(&config).await
        }
        Command::BootstrapAdmin => run_bootstrap_admin_command(&config).await,
        Command::SeedConfig => run_seed_config_command(&config).await,
        Command::SeedLocalDemo => run_seed_local_demo_command(&config).await,
    };
    observability.shutdown()?;
    result
}

fn load_config(sources: &ConfigSources) -> anyhow::Result<GatewayConfig> {
    GatewayConfig::load(sources)
        .map(|loaded| loaded.config)
        .with_context(|| {
            format!(
                "failed to load gateway configuration from {}",
                sources.describe()
            )
        })
}

/// `config validate` loads the config exactly as `serve` does; a missing main file fails.
fn validate_config_file(sources: &ConfigSources) -> anyhow::Result<()> {
    let _ = load_config(sources)?;
    Ok(())
}

fn database_options(
    config: &GatewayConfig,
) -> anyhow::Result<gateway_store::StoreConnectionOptions> {
    config
        .database_options()
        .context("failed resolving database configuration")
}

fn ensure_seed_local_demo_targets_local_database(
    database_options: &gateway_store::StoreConnectionOptions,
) -> anyhow::Result<()> {
    match database_options {
        gateway_store::StoreConnectionOptions::Libsql { .. } => Ok(()),
        gateway_store::StoreConnectionOptions::Postgres { url, .. } => {
            let parsed = url::Url::parse(url)
                .context("failed parsing postgres url for `seed-local-demo`")?;
            let host = parsed.host().ok_or_else(|| {
                anyhow::anyhow!(
                    "`seed-local-demo` requires a postgres url with an explicit local host"
                )
            })?;
            let is_local = match host {
                url::Host::Domain(domain) => {
                    domain.eq_ignore_ascii_case("localhost")
                        || domain
                            .parse::<std::net::IpAddr>()
                            .map(|address| address.is_loopback())
                            .unwrap_or(false)
                }
                url::Host::Ipv4(address) => address.is_loopback(),
                url::Host::Ipv6(address) => address.is_loopback(),
            };

            if is_local {
                Ok(())
            } else {
                anyhow::bail!(
                    "`seed-local-demo` only supports local databases; postgres host `{host}` is not local"
                )
            }
        }
    }
}

async fn maybe_run_migrations(
    database_options: &gateway_store::StoreConnectionOptions,
    enabled: bool,
) -> anyhow::Result<()> {
    if enabled {
        run_migrations_with_options(database_options)
            .await
            .context("failed to run database migrations")?;
    } else {
        let status = status_migrations_with_options(database_options).await?;
        let pending = status.pending_count();
        if pending > 0 {
            tracing::warn!(pending, "database migrations are pending");
        }
    }
    Ok(())
}

async fn seed_config<S>(store: &S, config: &GatewayConfig) -> anyhow::Result<()>
where
    S: GatewayStore + ?Sized,
{
    let providers_seed = config.seed_providers()?;
    let models_seed = config.seed_models()?;
    let service_accounts_seed = config.seed_service_accounts()?;
    let oidc_providers_seed = config.seed_oidc_providers()?;
    let oauth_providers_seed = config.seed_oauth_providers()?;
    let teams_seed = config.seed_teams()?;
    let users_seed = config.seed_users()?;
    let human_budget_defaults = config.seed_human_budget_defaults()?;

    store
        .seed_from_inputs_with_user_budget_default(
            &providers_seed,
            &models_seed,
            &[],
            &service_accounts_seed,
            &oidc_providers_seed,
            &oauth_providers_seed,
            &teams_seed,
            &users_seed,
            human_budget_defaults.default_user_budget.as_ref(),
        )
        .await
        .context("failed to seed foundational config data")?;
    store
        .reconcile_human_budget_defaults(&human_budget_defaults, time::OffsetDateTime::now_utc())
        .await
        .context("failed to reconcile human budget defaults")
}

async fn run_serve(
    config: &GatewayConfig,
    metrics: Arc<observability::GatewayMetrics>,
    args: ServeArgs,
) -> anyhow::Result<()> {
    let database_options = database_options(config)?;
    maybe_run_migrations(&database_options, args.run_migrations).await?;
    let store = Arc::new(
        AnyStore::connect(&database_options)
            .await
            .context("failed to initialize gateway store")?,
    );
    run_serve_with_store(config, store, metrics, args).await
}

async fn run_serve_with_store(
    config: &GatewayConfig,
    store: Arc<AnyStore>,
    metrics: Arc<observability::GatewayMetrics>,
    args: ServeArgs,
) -> anyhow::Result<()> {
    let human_budget_defaults = Arc::new(config.seed_human_budget_defaults()?);
    let admin_permissions = Arc::new(config.resolved_admin_permissions()?);

    if args.seed_config {
        seed_config(store.as_ref(), config).await?;
    }

    if args.bootstrap_admin {
        ensure_bootstrap_admin(
            &store,
            &config.auth.bootstrap_admin,
            human_budget_defaults.as_ref(),
        )
        .await
        .context("failed to ensure bootstrap admin access")?;
    }

    let agent_analysis = config.agent_analysis.resolve()?;
    let service = build_gateway_service(
        config,
        store,
        agent_analysis.capabilities.passive_analysis_enabled,
        agent_analysis.report_retention,
        agent_analysis.queue_retention,
        agent_analysis.policy.clone(),
    )?;
    service
        .validate_route_tier_passthrough()
        .await
        .context("invalid stored route service tier")?;
    service
        .initialize_pricing_catalog()
        .await
        .context("failed to initialize pricing catalog")?;
    let overridden_routes = service
        .validate_route_overrides()
        .await
        .context("invalid route context-window override")?;
    service
        .rate_limiter()
        .validate_policy_set()
        .await
        .context("invalid rate limit policy set")?;
    let known_mcp_servers = service
        .store()
        .list_external_mcp_servers(true)
        .await
        .context("failed loading MCP servers for guardrail validation")?
        .into_iter()
        .map(|server| server.server_key)
        .collect();
    config
        .validate_guardrail_mcp_server_keys(&known_mcp_servers)
        .context("invalid guardrail MCP-server override")?;
    for server_key in config.rate_limits.mcp_server_keys() {
        if !known_mcp_servers.contains(server_key) {
            tracing::warn!(
                mcp_server = server_key,
                "rate limit policy names an MCP server that is not registered; it applies once a server with this key exists"
            );
        }
    }
    let guardrail_engine = Arc::new(
        config
            .guardrail_engine()
            .context("failed to initialize guardrail evaluators")?,
    );
    let guardrail_config = Arc::new(config.guardrails.clone());
    spawn_redundant_route_override_check(service.clone(), overridden_routes);
    spawn_pricing_catalog_refresh_loop(service.clone());
    spawn_budget_alert_delivery_loop(service.clone(), &config.budget_alerts.email);
    if agent_analysis.capabilities.passive_analysis_enabled {
        spawn_agent_analysis_loop(service.clone());
    }
    spawn_agent_analysis_retention_loop(service.clone());
    request_log_purge::spawn_loop(service.clone(), &config.request_logging.purge);
    let providers = build_provider_registry(config, service.store().clone())?;
    let copilot_user_provider_keys = Arc::new(
        config
            .copilot_provider_configs()?
            .into_iter()
            .filter(|provider| matches!(provider.auth, CopilotAuthConfig::GitHubUser))
            .map(|provider| provider.provider_key)
            .collect(),
    );
    McpCredentialService::<AnyStore>::validate_runtime_configuration(
        !config.mcp.oauth.providers.is_empty(),
    )
    .context("invalid MCP credential runtime configuration")?;

    let mut bind_address = config.server.bind_address()?;
    if let Some(port) = args.port {
        bind_address.set_port(port);
    }

    let shutdown = Shutdown::new();
    let traffic = Arc::new(TrafficCounters::new());
    let (admin_cache_ttl, admin_cache_stale_ttl) = admin_view_cache_ttls();
    let state = AppState {
        service: service.clone(),
        skills: build_skill_service(config, service.store().clone()).await?,
        store: service.store().clone(),
        providers,
        copilot_user_provider_keys,
        guardrail_engine,
        guardrail_config,
        metrics,
        mcp_http_clients: config.mcp.upstream_clients()?,
        mcp_oauth_runtime: Arc::new(
            config
                .mcp
                .oauth
                .runtime()
                .context("failed resolving MCP OAuth configuration")?,
        ),
        mcp_client_oauth: config
            .mcp_client_oauth_settings()
            .context("failed resolving MCP client OAuth configuration")?
            .map(Arc::new),
        oauth_streams: OauthStreamWatcher::new(
            service.store().clone(),
            OAUTH_STREAM_RECHECK_INTERVAL,
        ),
        mcp_stream_reach: gateway::http::mcp_gateway::stream_reach::McpStreamReachWatcher::new(
            service.store().clone(),
            gateway::http::mcp_gateway::stream_reach::STREAM_REACH_RECHECK_INTERVAL,
        ),
        password_auth: Arc::new(PasswordAuthProtection::default()),
        identity_token_secret: Arc::new(load_identity_token_secret()),
        oidc_public_base_url: Arc::new(
            config
                .auth
                .oidc
                .resolved_public_base_url()
                .context("failed resolving OIDC public base URL")?,
        ),
        oauth_public_base_url: Arc::new(
            config
                .auth
                .oauth
                .resolved_public_base_url()
                .context("failed resolving OAuth public base URL")?,
        ),
        client_config_gateway_base_url: Arc::new(
            load_client_config_gateway_base_url()
                .context("failed resolving client config gateway base URL")?,
        ),
        benchmark_model_ids: Arc::new(config.benchmark_model_ids()),
        budget_defaults: human_budget_defaults,
        attribution_email_aliases: Arc::new(config.attribution_email_aliases()?),
        agent_analysis: agent_analysis.capabilities,
        attribution_pages: config.attribution.pages,
        admin_permissions,
        mcp_organisation_publishing: config.mcp.registry.organisation_publishing,
        leaderboard_cache: Arc::new(ResponseCache::new_with_stale(
            admin_cache_ttl,
            admin_cache_stale_ttl,
        )),
        harness_usage_cache: Arc::new(ResponseCache::new_with_stale(
            admin_cache_ttl,
            admin_cache_stale_ttl,
        )),
        spend_report_cache: Arc::new(ResponseCache::new_with_stale(
            admin_cache_ttl,
            admin_cache_stale_ttl,
        )),
        attribution_report_cache: Arc::new(ResponseCache::new_with_stale(
            admin_cache_ttl,
            admin_cache_stale_ttl,
        )),
        profile_usage_cache: Arc::new(ResponseCache::new_with_stale(
            admin_cache_ttl,
            admin_cache_stale_ttl,
        )),
        mcp_telemetry_cache: Arc::new(ResponseCache::new(
            gateway::http::handlers::MCP_TELEMETRY_CACHE_TTL,
        )),
        count_tokens_limiter: Arc::default(),
        trusted_proxies: TrustedProxies::new(config.server.trusted_proxy_networks()?),
        shutdown: shutdown.clone(),
        traffic: traffic.clone(),
    };
    gateway::batch_worker::spawn(state.clone());
    spawn_mcp_client_oauth_cleanup_loop(state.store.clone(), state.mcp_client_oauth.clone());
    if observability_rollup_refresh_enabled() {
        spawn_observability_rollup_loop(state.store.clone());
    } else {
        tracing::info!(
            "observability rollup background refresh disabled by OBSERVABILITY_ROLLUP_REFRESH_ENABLED"
        );
    }
    let app = build_router(state, load_admin_ui_config(args.admin_ui_upstream));

    let listener = TcpListener::bind(bind_address)
        .await
        .with_context(|| format!("failed binding gateway listener at `{bind_address}`"))?;
    spawn_management_listener(config, traffic, shutdown.clone()).await?;

    tracing::info!(address = %bind_address, "gateway started");
    serve_until_shutdown(listener, app, shutdown, config.server.shutdown_drain()).await
}

/// Serves until a shutdown signal, then drains as `gateway::shutdown`
/// describes, and waits for stream usage and request-log writes.
async fn serve_until_shutdown(
    listener: TcpListener,
    app: axum::Router,
    shutdown: Shutdown,
    drain: Duration,
) -> anyhow::Result<()> {
    shutdown.listen_for_signals(drain)?;
    let result = shutdown
        .serve(listener, app)
        .await
        .context("gateway server stopped unexpectedly");
    if !shutdown.finish_tasks().await {
        tracing::warn!("stream usage or request-log writes were still running at exit");
    }
    tracing::info!("gateway stopped");
    result
}

/// Binds `server.management_bind`, when set, for `gateway rollout-guard`.
async fn spawn_management_listener(
    config: &GatewayConfig,
    traffic: Arc<TrafficCounters>,
    shutdown: Shutdown,
) -> anyhow::Result<()> {
    let Some(address) = config.server.management_address()? else {
        return Ok(());
    };
    let listener = TcpListener::bind(address)
        .await
        .with_context(|| format!("failed binding management listener at `{address}`"))?;
    tracing::info!(%address, "management listener started");
    tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, management_router(traffic, shutdown)).await {
            tracing::error!(%error, "management listener stopped");
        }
    });
    Ok(())
}

async fn build_skill_service(
    config: &GatewayConfig,
    store: Arc<AnyStore>,
) -> anyhow::Result<Option<Arc<AppSkillService>>> {
    if !config.skills.enabled {
        return Ok(None);
    }
    let options = config.skills.storage_options()?;
    let objects: Arc<dyn SkillObjectStore> = Arc::new(
        S3SkillObjectStore::new(options)
            .await
            .context("failed to initialize skill object storage")?,
    );
    Ok(Some(Arc::new(SkillService::new(
        store,
        objects,
        config.skills.limits,
    ))))
}

async fn run_migrate(config: &GatewayConfig, action: MigrateAction) -> anyhow::Result<()> {
    let database_options = database_options(config)?;

    match action {
        MigrateAction::Apply => {
            run_migrations_with_options(&database_options)
                .await
                .context("failed to apply database migrations")?;
            let status = status_migrations_with_options(&database_options).await?;
            print_migration_status(&status);
            Ok(())
        }
        MigrateAction::Check => {
            let status = check_migrations_with_options(&database_options)
                .await
                .context("database migration check failed")?;
            print_migration_status(&status);
            Ok(())
        }
        MigrateAction::Status => {
            let status = status_migrations_with_options(&database_options).await?;
            print_migration_status(&status);
            Ok(())
        }
    }
}

async fn run_bootstrap_admin_command(config: &GatewayConfig) -> anyhow::Result<()> {
    let database_options = database_options(config)?;
    maybe_run_migrations(&database_options, true).await?;
    let store = Arc::new(
        AnyStore::connect(&database_options)
            .await
            .context("failed to initialize gateway store")?,
    );
    let human_budget_defaults = config.seed_human_budget_defaults()?;
    ensure_bootstrap_admin(&store, &config.auth.bootstrap_admin, &human_budget_defaults).await
}

async fn run_seed_config_command(config: &GatewayConfig) -> anyhow::Result<()> {
    let database_options = database_options(config)?;
    maybe_run_migrations(&database_options, true).await?;
    let store = Arc::new(
        AnyStore::connect(&database_options)
            .await
            .context("failed to initialize gateway store")?,
    );
    seed_config(store.as_ref(), config).await
}

async fn run_seed_local_demo_command(config: &GatewayConfig) -> anyhow::Result<()> {
    let database_options = database_options(config)?;
    ensure_seed_local_demo_targets_local_database(&database_options)?;
    maybe_run_migrations(&database_options, true).await?;
    let store = Arc::new(
        AnyStore::connect(&database_options)
            .await
            .context("failed to initialize gateway store")?,
    );
    let human_budget_defaults = config.seed_human_budget_defaults()?;
    seed_config(store.as_ref(), config).await?;
    ensure_bootstrap_admin(&store, &config.auth.bootstrap_admin, &human_budget_defaults).await?;
    let raw_keys = seed_local_demo_data(store.as_ref()).await?;

    println!("seeded local demo dataset");
    println!("sample user password: {}", LOCAL_DEMO_USER_PASSWORD);
    for (name, raw_key) in raw_keys {
        println!("{name}: {raw_key}");
    }

    Ok(())
}

fn print_migration_status(status: &MigrationStatus) {
    println!("backend: {}", status.backend);
    for entry in &status.entries {
        let state = if entry.applied { "applied" } else { "pending" };
        println!("v{} {} [{}]", entry.version, entry.name, state);
    }
    for newer in &status.newer_applied {
        println!(
            "v{} {} [applied by a newer gateway; readable by this one]",
            newer.version, newer.name
        );
    }
}

async fn ensure_bootstrap_admin(
    store: &Arc<AnyStore>,
    config: &BootstrapAdminConfig,
    human_budget_defaults: &SeedHumanBudgetDefaults,
) -> anyhow::Result<()> {
    if !config.enabled {
        return Ok(());
    }

    if store
        .has_platform_admin()
        .await
        .context("failed checking for existing platform admins")?
    {
        return Ok(());
    }

    let user = store
        .upsert_bootstrap_admin_user("Admin", &config.email, config.require_password_change)
        .await
        .context("failed upserting bootstrap admin user")?;
    let password = config
        .resolved_password()
        .context("failed resolving bootstrap admin password")?;
    let password_hash =
        hash_gateway_key_secret(&password).context("failed hashing bootstrap admin password")?;
    let now = time::OffsetDateTime::now_utc();
    store
        .store_user_password(user.user_id, &password_hash, now)
        .await
        .context("failed storing bootstrap admin password")?;
    store
        .apply_human_budget_defaults_for_user(human_budget_defaults, user.user_id, now)
        .await
        .context("failed applying bootstrap admin budget defaults")?;

    Ok(())
}

fn build_provider_registry(
    config: &GatewayConfig,
    store: Arc<AnyStore>,
) -> anyhow::Result<ProviderRegistry> {
    let mut providers = ProviderRegistry::new();

    for provider_config in config.openai_compatible_provider_configs()? {
        let provider_type = provider_config.provider_type.clone();
        let routing_identity = provider_routing_identity::with_account_scope(
            &provider_routing_identity::openai_compat(&provider_config)?,
            config.provider_routing_account_scope(&provider_config.provider_key),
        );
        let provider = OpenAiCompatProvider::new(provider_config).map_err(|error| {
            anyhow::anyhow!("failed building {provider_type} provider: {error}")
        })?;
        register_runtime_provider(&mut providers, config, Arc::new(provider), routing_identity);
    }
    for provider_config in config.anthropic_compatible_provider_configs()? {
        let routing_identity = provider_routing_identity::anthropic_compat(&provider_config);
        let provider = AnthropicCompatProvider::new(provider_config).map_err(|error| {
            anyhow::anyhow!("failed building anthropic_compat provider: {error}")
        })?;
        register_runtime_provider(&mut providers, config, Arc::new(provider), routing_identity);
    }

    for provider_config in config.typesafe_provider_configs()? {
        let routing_identity = provider_routing_identity::typesafe(&provider_config);
        let provider = TypeSafeProvider::new(provider_config)
            .map_err(|error| anyhow::anyhow!("failed building typesafe provider: {error}"))?;
        register_runtime_provider(&mut providers, config, Arc::new(provider), routing_identity);
    }

    for provider_config in config.vertex_provider_configs()? {
        let routing_identity = provider_routing_identity::with_account_scope(
            &provider_routing_identity::vertex(&provider_config),
            config.provider_routing_account_scope(&provider_config.provider_key),
        );
        let provider = VertexProvider::new(provider_config)
            .map_err(|error| anyhow::anyhow!("failed building gcp_vertex provider: {error}"))?;
        register_runtime_provider(&mut providers, config, Arc::new(provider), routing_identity);
    }

    for provider_config in config.bedrock_provider_configs()? {
        let routing_identity = provider_routing_identity::with_account_scope(
            &provider_routing_identity::bedrock(&provider_config),
            config.provider_routing_account_scope(&provider_config.provider_key),
        );
        let provider = BedrockProvider::new(provider_config)
            .map_err(|error| anyhow::anyhow!("failed building aws_bedrock provider: {error}"))?;
        register_runtime_provider(&mut providers, config, Arc::new(provider), routing_identity);
    }

    for provider_config in config.copilot_provider_configs()? {
        let routing_identity = provider_routing_identity::copilot(&provider_config);
        let provider = if matches!(provider_config.auth, CopilotAuthConfig::GitHubUser) {
            ProviderCredentialService::<AnyStore>::validate_runtime_configuration()
                .context("invalid provider credential runtime configuration")?;
            CopilotProvider::new_with_user_token_resolver(
                provider_config,
                Arc::new(ProviderCredentialService::new(store.clone())),
            )
        } else {
            CopilotProvider::new(provider_config)
        }
        .map_err(|error| anyhow::anyhow!("failed building github_copilot provider: {error}"))?;
        register_runtime_provider(&mut providers, config, Arc::new(provider), routing_identity);
    }

    Ok(providers)
}

fn register_runtime_provider(
    providers: &mut ProviderRegistry,
    config: &GatewayConfig,
    provider: Arc<dyn ProviderClient>,
    routing_identity: String,
) {
    if config.provider_routing_identity_enabled(provider.provider_key()) {
        providers.register_with_routing_identity(provider, routing_identity);
    } else {
        providers.register(provider);
    }
}

fn load_admin_ui_config(upstream: String) -> AdminUiConfig {
    AdminUiConfig {
        base_path: env::var("ADMIN_UI_BASE_PATH").unwrap_or_else(|_| "/admin".to_string()),
        upstream,
        connect_timeout_ms: env_u64("ADMIN_UI_CONNECT_TIMEOUT_MS", 750),
        request_timeout_ms: env_u64("ADMIN_UI_REQUEST_TIMEOUT_MS", 10_000),
        ..AdminUiConfig::default()
    }
}

fn load_client_config_gateway_base_url() -> anyhow::Result<Option<String>> {
    let raw_url = match env::var("GATEWAY_CLIENT_CONFIG_BASE_URL") {
        Ok(raw_url) => raw_url,
        Err(env::VarError::NotPresent) => return Ok(None),
        Err(env::VarError::NotUnicode(_)) => {
            anyhow::bail!("GATEWAY_CLIENT_CONFIG_BASE_URL must be valid Unicode")
        }
    };
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        anyhow::bail!("GATEWAY_CLIENT_CONFIG_BASE_URL cannot be empty");
    }
    if trimmed.len() != raw_url.len() {
        anyhow::bail!(
            "GATEWAY_CLIENT_CONFIG_BASE_URL cannot include leading or trailing whitespace"
        );
    }

    let parsed = url::Url::parse(trimmed)
        .context("GATEWAY_CLIENT_CONFIG_BASE_URL must be an absolute URL")?;
    match parsed.scheme() {
        "http" | "https" => {}
        scheme => {
            anyhow::bail!("GATEWAY_CLIENT_CONFIG_BASE_URL scheme `{scheme}` is not supported")
        }
    }
    if parsed.host().is_none() {
        anyhow::bail!("GATEWAY_CLIENT_CONFIG_BASE_URL must include a host");
    }

    Ok(Some(trimmed.trim_end_matches('/').to_string()))
}

/// Warns about route overrides that repeat the catalog. It runs once after startup, over the
/// routes startup validation already collected, so it neither delays readiness nor reads the
/// route table again.
fn spawn_redundant_route_override_check(
    service: Arc<GatewayService<AnyStore, WeightedRoutePlanner>>,
    routes: gateway_service::OverriddenRoutes,
) {
    tokio::spawn(async move {
        service.warn_on_redundant_route_overrides(routes).await;
    });
}

fn spawn_pricing_catalog_refresh_loop(
    service: Arc<GatewayService<AnyStore, WeightedRoutePlanner>>,
) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(pricing_catalog_refresh_interval());
        interval.tick().await;

        loop {
            interval.tick().await;
            if let Err(error) = service.refresh_pricing_catalog_if_stale().await {
                tracing::warn!(error = %error, "background pricing catalog refresh failed");
            }
        }
    });
}

async fn run_rebuild_observability_rollups_command(config: &GatewayConfig) -> anyhow::Result<()> {
    let database_options = database_options(config)?;
    let store = AnyStore::connect(&database_options)
        .await
        .context("failed to initialize gateway store")?;
    store
        .reset_observability_rollups()
        .await
        .context("failed to reset observability rollups")?;
    store
        .refresh_observability_rollups(time::OffsetDateTime::now_utc())
        .await
        .context("failed to rebuild observability rollups")?;
    println!("rebuilt observability rollups");
    Ok(())
}

fn spawn_observability_rollup_loop(store: Arc<AnyStore>) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(OBSERVABILITY_ROLLUP_REFRESH_INTERVAL);
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            if let Err(error) = store
                .refresh_observability_rollups(time::OffsetDateTime::now_utc())
                .await
            {
                tracing::warn!(error = %error, "observability rollup refresh failed");
            }
        }
    });
}

fn spawn_agent_analysis_loop(service: Arc<GatewayService<AnyStore, WeightedRoutePlanner>>) {
    let lease_owner = format!("gateway-{}-{}", std::process::id(), uuid::Uuid::new_v4());
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(5));
        loop {
            interval.tick().await;
            let now = time::OffsetDateTime::now_utc();
            if let Err(error) = service.finalize_idle_agent_sessions(now).await {
                tracing::warn!(error = %error, "finalizing idle agent sessions failed");
            }
            loop {
                match service
                    .process_next_agent_analysis(&lease_owner, time::OffsetDateTime::now_utc())
                    .await
                {
                    Ok(true) => {}
                    Ok(false) => break,
                    Err(error) => {
                        tracing::warn!(error = %error, "background agent analysis failed");
                        break;
                    }
                }
            }
        }
    });
}
fn spawn_agent_analysis_retention_loop(
    service: Arc<GatewayService<AnyStore, WeightedRoutePlanner>>,
) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(60 * 60));
        loop {
            interval.tick().await;
            if let Err(error) = service
                .purge_expired_agent_analysis(time::OffsetDateTime::now_utc())
                .await
            {
                tracing::warn!(error = %error, "agent analysis retention purge failed");
            }
        }
    });
}
/// Hourly: removes registered MCP OAuth clients that never received a grant,
/// and long-expired authorization codes and tokens.
fn spawn_mcp_client_oauth_cleanup_loop(
    store: Arc<AnyStore>,
    settings: Option<Arc<gateway_service::McpClientOauthSettings>>,
) {
    let Some(settings) = settings else {
        return;
    };
    let service = gateway_service::McpClientOauthService::new(store, settings);
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(60 * 60));
        loop {
            interval.tick().await;
            match service
                .purge_stale_records(time::OffsetDateTime::now_utc())
                .await
            {
                Ok(counts) if counts != Default::default() => tracing::info!(
                    retired_grants = counts.retired_grants,
                    clients = counts.clients,
                    authorization_requests = counts.authorization_requests,
                    tokens = counts.tokens,
                    "purged stale MCP client OAuth records"
                ),
                Ok(_) => {}
                Err(error) => tracing::warn!(error = %error, "MCP client OAuth cleanup failed"),
            }
        }
    });
}

fn spawn_budget_alert_delivery_loop(
    service: Arc<GatewayService<AnyStore, WeightedRoutePlanner>>,
    config: &BudgetAlertEmailConfig,
) {
    let poll_interval = Duration::from_secs(config.poll_interval_secs);
    let batch_size = config.batch_size;

    tokio::spawn(async move {
        let mut interval = tokio::time::interval(poll_interval);
        interval.tick().await;

        loop {
            interval.tick().await;
            if let Err(error) = service
                .dispatch_pending_budget_alert_deliveries(batch_size)
                .await
            {
                tracing::warn!(error = %error, "background budget alert delivery failed");
            }
        }
    });
}

fn build_gateway_service(
    config: &GatewayConfig,
    store: Arc<AnyStore>,
    agent_analysis_enabled: bool,
    analysis_report_retention: time::Duration,
    analysis_queue_retention: time::Duration,
    analysis_policy: AnalysisPolicy,
) -> anyhow::Result<Arc<GatewayService<AnyStore, WeightedRoutePlanner>>> {
    let planner = Arc::new(WeightedRoutePlanner::default());
    let budget_alert_sender = build_budget_alert_sender(&config.budget_alerts.email)
        .context("failed to build budget alert email sender")?;
    let payload_policy = config
        .request_log_payload_policy()
        .context("failed to build request log payload policy")?;
    let rate_limiter = Arc::new(
        RateLimiter::new(store.clone(), config.rate_limits.settings())
            .with_team_lookup(store.clone()),
    );
    Ok(Arc::new(
        GatewayService::new_with_budget_alert_sender_and_payload_policy(
            store,
            planner,
            budget_alert_sender,
            payload_policy,
        )
        .with_budget_exceeded_status(config.budgets.exceeded_status_code)
        .with_rate_limiter(rate_limiter)
        .with_agent_analysis_enabled(agent_analysis_enabled)
        .with_agent_analysis_retention(analysis_report_retention, analysis_queue_retention)
        .with_agent_analysis_policy(analysis_policy),
    ))
}

fn pricing_catalog_refresh_interval() -> Duration {
    DEFAULT_PRICING_CATALOG_REFRESH_INTERVAL
}

fn env_u64(key: &str, default: u64) -> u64 {
    env::var(key)
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(default)
}

fn load_identity_token_secret() -> String {
    env::var("GATEWAY_IDENTITY_TOKEN_SECRET")
        .unwrap_or_else(|_| gateway::http::audit::DEV_IDENTITY_TOKEN_SECRET.to_string())
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::validate_config_file;

    mod migration_test_support {
        include!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../gateway-store/src/migrate/test_support.rs"
        ));
    }

    async fn newer_database(
        path: &std::path::Path,
        compatible: bool,
    ) -> gateway_store::StoreConnectionOptions {
        let options = gateway_store::StoreConnectionOptions::Libsql {
            path: path.to_owned(),
        };
        gateway_store::run_migrations_with_options(&options)
            .await
            .unwrap();
        let status = gateway_store::status_migrations_with_options(&options)
            .await
            .unwrap();
        let version = status.entries.last().unwrap().version + 1;
        let minimum = if compatible { 0 } else { version };
        let database = libsql::Builder::new_local(path).build().await.unwrap();
        database
            .connect()
            .unwrap()
            .execute_batch(&migration_test_support::newer_migration_sql(
                version,
                Some(minimum),
            ))
            .await
            .unwrap();
        options
    }

    #[tokio::test]
    async fn disabled_migrations_reject_incompatible_newer_schema() {
        let dir = tempdir().unwrap();
        let options = newer_database(&dir.path().join("gateway.db"), false).await;
        let error = super::maybe_run_migrations(&options, false)
            .await
            .unwrap_err();
        assert!(format!("{error:#}").contains("database schema is newer than this gateway"));
    }

    #[tokio::test]
    async fn disabled_migrations_accept_compatible_newer_schema() {
        let dir = tempdir().unwrap();
        let options = newer_database(&dir.path().join("gateway.db"), true).await;
        super::maybe_run_migrations(&options, false).await.unwrap();
    }

    #[tokio::test]
    async fn disabled_migrations_leave_current_database_unchanged() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("gateway.db");
        let options = gateway_store::StoreConnectionOptions::Libsql { path: path.clone() };
        gateway_store::run_migrations_with_options(&options)
            .await
            .unwrap();
        let before = std::fs::read(&path).unwrap();
        super::maybe_run_migrations(&options, false).await.unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[tokio::test]
    async fn disabled_migrations_read_wal_database_after_clean_close() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("gateway.db");
        let options = gateway_store::StoreConnectionOptions::Libsql { path: path.clone() };
        gateway_store::run_migrations_with_options(&options)
            .await
            .unwrap();
        {
            let database = libsql::Builder::new_local(&path).build().await.unwrap();
            let connection = database.connect().unwrap();
            let mut rows = connection
                .query("PRAGMA journal_mode=WAL", ())
                .await
                .unwrap();
            let row = rows.next().await.unwrap().unwrap();
            assert_eq!(row.get::<String>(0).unwrap(), "wal");
        }
        assert!(!path.with_extension("db-wal").exists());
        assert!(!path.with_extension("db-shm").exists());
        super::maybe_run_migrations(&options, false).await.unwrap();
    }

    #[tokio::test]
    async fn disabled_migrations_allow_fresh_database_without_creating_it() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("gateway.db");
        let options = gateway_store::StoreConnectionOptions::Libsql { path: path.clone() };
        super::maybe_run_migrations(&options, false).await.unwrap();
        assert!(!path.exists());
    }

    #[tokio::test]
    async fn disabled_migrations_allow_empty_database_without_creating_tables() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("gateway.db");
        let database = libsql::Builder::new_local(&path).build().await.unwrap();
        database
            .connect()
            .unwrap()
            .execute_batch("CREATE TABLE scratch_table (id INTEGER); DROP TABLE scratch_table;")
            .await
            .unwrap();
        drop(database);
        let before = std::fs::read(&path).unwrap();
        let options = gateway_store::StoreConnectionOptions::Libsql { path: path.clone() };
        super::maybe_run_migrations(&options, false).await.unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), before);
    }

    #[tokio::test]
    async fn disabled_migrations_allow_pending_history() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("gateway.db");
        let options = gateway_store::StoreConnectionOptions::Libsql { path: path.clone() };
        gateway_store::run_migrations_with_options(&options)
            .await
            .unwrap();
        let database = libsql::Builder::new_local(&path).build().await.unwrap();
        database
            .connect()
            .unwrap()
            .execute_batch(
                "DELETE FROM gateway_migration_compatibility WHERE version = (SELECT MAX(version) FROM refinery_schema_history);
                 DELETE FROM refinery_schema_history WHERE version = (SELECT MAX(version) FROM refinery_schema_history);",
            )
            .await
            .unwrap();
        assert_eq!(
            gateway_store::status_migrations_with_options(&options)
                .await
                .unwrap()
                .pending_count(),
            1
        );
        super::maybe_run_migrations(&options, false).await.unwrap();
    }

    #[test]
    fn unscoped_ambient_provider_remains_available_only_to_legacy_routing() {
        let config: super::GatewayConfig = serde_yaml::from_str(
            r#"
providers:
  - id: cloud-run
    type: gcp_cloud_run_openai_compat
    base_url: https://example.com/v1
    pricing_provider_id: google-vertex
    auth:
      mode: adc
"#,
        )
        .unwrap();
        let provider_config = config
            .openai_compatible_provider_configs()
            .unwrap()
            .remove(0);
        let identity = super::provider_routing_identity::openai_compat(&provider_config).unwrap();
        let provider = super::OpenAiCompatProvider::new(provider_config).unwrap();
        let mut registry = super::ProviderRegistry::new();
        super::register_runtime_provider(
            &mut registry,
            &config,
            std::sync::Arc::new(provider),
            identity,
        );
        assert!(registry.get("cloud-run").is_some());
        assert!(registry.routing_identity("cloud-run").is_none());
    }

    #[test]
    fn config_validation_requires_an_existing_file() {
        let tmp = tempdir().expect("tempdir");
        let missing_path = tmp.path().join("missing.yaml");

        let error = validate_config_file(&gateway::config::ConfigSources::file(missing_path))
            .expect_err("missing config should fail");

        assert!(format!("{error:#}").contains("does not exist"));
    }

    #[test]
    fn config_validation_requires_the_main_file_even_with_fragments() {
        let tmp = tempdir().expect("tempdir");
        let dir = tmp.path().join("conf.d");
        std::fs::create_dir_all(&dir).expect("conf.d");
        std::fs::write(
            dir.join("openai.yaml"),
            "providers:\n  openai:\n    type: openai_compat\n    base_url: https://api.openai.com/v1\n",
        )
        .expect("write fragment");
        let main_path = tmp.path().join("gateway.yaml");
        let sources = gateway::config::ConfigSources {
            path: main_path.clone(),
            dir: Some(dir),
        };

        let error = validate_config_file(&sources).expect_err("the main file must exist");
        assert!(format!("{error:#}").contains("does not exist"));

        std::fs::write(&main_path, "# providers and models live in conf.d\n")
            .expect("write placeholder");
        validate_config_file(&sources).expect("a placeholder main file with fragments is valid");
    }
}
