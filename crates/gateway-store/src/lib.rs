//! Store crate boundary.
//!
//! Split plan: keep this root as a narrow export surface and move the large
//! backend integration test module into domain-focused files under
//! `tests/` or private test submodules as store domains continue to grow.
mod agent_session_input;
mod agent_session_jobs;
mod any_store_agent_analysis;
mod any_store_attribution;
mod any_store_audit_logs;
mod any_store_batches;
mod any_store_gateway_oauth;
mod any_store_guardrail_decisions;
mod any_store_mcp_access;
mod any_store_mcp_aggregate_sessions;
mod any_store_mcp_credentials;
mod any_store_mcp_registry;
mod any_store_mcp_token_overhead;
mod any_store_provider_user_credentials;
mod any_store_rate_limits;
mod any_store_review_agent;
mod any_store_routing;
mod any_store_skills;
mod attribution;
mod audit_logs;
mod budget_batch;
mod budget_increases;
mod libsql_store;
mod mcp_tool_policy;
mod mcp_tool_review;
mod migrate;
mod migration_registry;
mod postgres_store;
mod pricing_sync;
mod rate_limits;
mod routing;
mod seed;
mod shared;
mod skill_objects;
mod store;

pub use libsql_store::LibsqlStore;
pub use migrate::{
    MigrationStatus, MigrationStatusEntry, NewerAppliedMigration, check_migrations_with_options,
    run_migrations, run_migrations_with_options, status_migrations_with_options,
};
pub use postgres_store::PostgresStore;
pub use seed::seed_local_demo_batches;
pub use skill_objects::{S3SkillObjectStore, S3SkillStorageConfig};
pub use store::{AnyStore, GatewayStore, StoreConnectionOptions};

#[cfg(test)]
pub(crate) use migrate::{MigrationTestHook, run_migrations_with_options_for_test};

#[cfg(test)]
mod agent_analysis_tests;

#[cfg(test)]
mod attribution_tests;

#[cfg(test)]
mod budget_increase_tests;

#[cfg(test)]
mod change_report_tests;

#[cfg(test)]
mod api_key_scope_tests;
#[cfg(test)]
mod gateway_oauth_tests;

#[cfg(test)]
mod budget_reconciliation_tests;

#[cfg(test)]
mod rate_limit_tests;

#[cfg(test)]
mod skills_tests;

#[cfg(test)]
pub(crate) mod tests {
    mod api_key_last_used;
    mod mcp_access;
    mod mcp_discovery_commits;
    mod mcp_tag_rules;
    mod mcp_token_overhead;
    mod mcp_tool_versions;
    mod model_routing;
    mod observability_rollups;
    mod request_log_list;
    mod request_log_purge;
    mod route_identity;
    mod routing;

    use std::collections::BTreeMap;
    use std::env;

    use gateway_core::domain::{ModelAllowlistPolicy, ReasoningEffort};
    use gateway_core::{
        AgentSessionRecord, AgentSessionRequestLinkRecord, AgentSessionTraceRepository,
        ApiKeyOwnerKind, ApiKeyRepository, ApiKeySecretStorageKind, ApiKeyStatus, AuthMode,
        BatchAccessScope, BatchEndpoint, BatchJobRecord, BatchPricingStatus, BatchRepository,
        BatchStatus, BudgetAlertChannel, BudgetAlertDeliveryRecord, BudgetAlertDeliveryStatus,
        BudgetAlertHistoryQuery, BudgetAlertRecord, BudgetAlertRepository, BudgetCadence,
        BudgetModelSelector, BudgetRepository, BudgetScope, BudgetSettings, BudgetSource,
        BudgetSourceKind, Confidence, ExternalMcpAuthMode, ExternalMcpDiscoveryRunRecord,
        ExternalMcpDiscoveryStatus, ExternalMcpServerStatus, ExternalMcpTransport, GlobalRole,
        IdentityRepository, ManagedApiKeySource, McpOauthStateRecord, McpRegistryRepository,
        McpToolInvocationPayloadRecord, McpToolInvocationQuery, McpToolInvocationRecord,
        McpToolInvocationRepository, McpToolInvocationStatus, McpToolPolicyResult,
        McpUpstreamCredentialMaterialKind, McpUpstreamCredentialOwnerScopeKind,
        McpUpstreamCredentialRepository, McpUpstreamSecretStorageKind, MembershipRole,
        ModelPricingRecord, ModelRepository, Money4, Money9, NewBatchItem, NewBatchJob,
        NewExternalMcpServerRecord, NewReviewAgentRepositoryRecord, NewReviewAgentRunRecord,
        OauthJitPolicy, OidcLoginStateRecord, OpenAiCompatDeveloperRole, OpenAiCompatEmptyTools,
        OpenAiCompatMaxTokensField, OpenAiCompatReasoningEffort, OpenAiCompatRouteCompatibility,
        PartialCapabilities, PricingCatalogCacheRecord, PricingCatalogRepository, PricingLimits,
        PricingModalities, PricingProvenance, ProviderRequestContext,
        ProviderUserCredentialRepository, RefreshMcpOauthCredentialBindingRecord,
        RequestAttemptRecord, RequestAttemptStatus, RequestLogPayloadRecord, RequestLogQuery,
        RequestLogRecord, RequestLogRepository, RequestTag, RequestTags, RequestToolCardinality,
        ReviewAgentProvider, ReviewAgentPullRequestState, ReviewAgentRepository,
        ReviewAgentRepositoryStatus, ReviewAgentRunStatus, ReviewAgentSettings, RouteCompatibility,
        RoutePricingOverride, SeedApiKey, SeedApiKeySecretMaterial, SeedBudget,
        SeedManagedServiceAccountApiKey, SeedModel, SeedModelRoute, SeedOauthProvider,
        SeedProvider, SeedServiceAccount, SeedTeam, SeedUser, SeedUserMembership,
        ServiceAccountStatus, SessionLifecycleState, StoreError, StoreHealth, TokenUsageBuckets,
        UpdateExternalMcpServerRecord, UpdateReviewAgentRunRecord, UpsertExternalMcpToolRecord,
        UpsertMcpUpstreamCredentialBindingRecord, UpsertProviderUserCredentialRecord,
        UpsertReviewAgentPullRequestRecord, UsageLedgerRecord, UsagePricingStatus, UserStatus,
    };
    use serde_json::{Map, json};
    use serial_test::serial;
    use sqlx::Row;
    use tempfile::tempdir;
    use time::{Duration, OffsetDateTime};
    use url::Url;
    use uuid::Uuid;

    use crate::{
        GatewayStore, LibsqlStore, MigrationTestHook, PostgresStore, StoreConnectionOptions,
        check_migrations_with_options,
        migration_registry::{MIGRATION_REGISTRY, MigrationBackend},
        run_migrations, run_migrations_with_options, run_migrations_with_options_for_test,
        status_migrations_with_options,
    };

    fn focus_export_owner_tags() -> (Vec<RequestTag>, Vec<RequestTag>) {
        (
            vec![RequestTag {
                key: "cost_center".to_string(),
                value: "eng".to_string(),
            }],
            vec![RequestTag {
                key: "team".to_string(),
                value: "platform".to_string(),
            }],
        )
    }

    fn seed_api_key_teams() -> Vec<SeedTeam> {
        vec![SeedTeam {
            team_key: "seed-workloads".to_string(),
            team_name: "Seed Workloads".to_string(),
            tags: None,
        }]
    }

    fn seed_api_key_service_accounts() -> Vec<SeedServiceAccount> {
        vec![SeedServiceAccount {
            service_account_key: "seed-workloads".to_string(),
            service_account_name: "Seed Workloads".to_string(),
            tags: None,
            team_key: "seed-workloads".to_string(),
            budget: SeedBudget {
                cadence: BudgetCadence::Daily,
                amount_usd: Money4::from_scaled(100_000),
                hard_limit: true,
                timezone: "UTC".to_string(),
            },
            managed_api_keys: Vec::new(),
        }]
    }

    fn managed_key_service_accounts(public_id: &str, secret_hash: &str) -> Vec<SeedServiceAccount> {
        vec![SeedServiceAccount {
            service_account_key: "ci-indexer".to_string(),
            service_account_name: "CI Indexer".to_string(),
            tags: Some(vec![RequestTag {
                key: "workload".to_string(),
                value: "ci-indexer".to_string(),
            }]),
            team_key: "seed-workloads".to_string(),
            budget: SeedBudget {
                cadence: BudgetCadence::Daily,
                amount_usd: Money4::from_scaled(250_000),
                hard_limit: true,
                timezone: "UTC".to_string(),
            },
            managed_api_keys: vec![SeedManagedServiceAccountApiKey {
                config_key: "default".to_string(),
                name: "CI Indexer".to_string(),
                auto_create: true,
                source: ManagedApiKeySource::Generated,
                public_id: Some(public_id.to_string()),
                secret_hash: Some(secret_hash.to_string()),
                secret_material: Some(SeedApiKeySecretMaterial {
                    storage_kind: ApiKeySecretStorageKind::EncryptedBlob,
                    secret_ciphertext: format!("ciphertext-{public_id}"),
                    secret_nonce: format!("nonce-{public_id}"),
                    secret_key_id: "test-key".to_string(),
                }),
                allowed_models: vec!["fast".to_string()],
            }],
        }]
    }

    fn generated_key_without_material_service_accounts() -> Vec<SeedServiceAccount> {
        vec![SeedServiceAccount {
            service_account_key: "generated-worker".to_string(),
            service_account_name: "Generated Worker".to_string(),
            tags: None,
            team_key: "seed-workloads".to_string(),
            budget: SeedBudget {
                cadence: BudgetCadence::Daily,
                amount_usd: Money4::from_scaled(250_000),
                hard_limit: true,
                timezone: "UTC".to_string(),
            },
            managed_api_keys: vec![SeedManagedServiceAccountApiKey {
                config_key: "default".to_string(),
                name: "Generated Worker".to_string(),
                auto_create: true,
                source: ManagedApiKeySource::Generated,
                public_id: None,
                secret_hash: None,
                secret_material: None,
                allowed_models: vec!["fast".to_string()],
            }],
        }]
    }

    fn configured_key_service_accounts(
        public_id: &str,
        secret_hash: &str,
    ) -> Vec<SeedServiceAccount> {
        vec![SeedServiceAccount {
            service_account_key: "ci-rotator".to_string(),
            service_account_name: "CI Rotator".to_string(),
            tags: None,
            team_key: "seed-workloads".to_string(),
            budget: SeedBudget {
                cadence: BudgetCadence::Daily,
                amount_usd: Money4::from_scaled(250_000),
                hard_limit: true,
                timezone: "UTC".to_string(),
            },
            managed_api_keys: vec![SeedManagedServiceAccountApiKey {
                config_key: "default".to_string(),
                name: "CI Rotator".to_string(),
                auto_create: true,
                source: ManagedApiKeySource::ConfiguredValue,
                public_id: Some(public_id.to_string()),
                secret_hash: Some(secret_hash.to_string()),
                secret_material: Some(SeedApiKeySecretMaterial {
                    storage_kind: ApiKeySecretStorageKind::EncryptedBlob,
                    secret_ciphertext: format!("ciphertext-{public_id}"),
                    secret_nonce: format!("nonce-{public_id}"),
                    secret_key_id: "test-key".to_string(),
                }),
                allowed_models: vec!["fast".to_string()],
            }],
        }]
    }

    fn seed_github_oauth_provider_with_domains(domains: Vec<&str>) -> SeedOauthProvider {
        SeedOauthProvider {
            provider_key: "github".to_string(),
            provider_type: "github".to_string(),
            label: "GitHub".to_string(),
            client_id: "client-id".to_string(),
            client_secret_ref: "literal.secret".to_string(),
            scopes: vec!["read:user".to_string(), "user:email".to_string()],
            allowed_email_domains: domains.into_iter().map(str::to_string).collect(),
            sso_email_verification_enabled: true,
            enabled: true,
            jit: OauthJitPolicy::default(),
        }
    }

    /// A batch keeps its route row through reseeding. Renaming that route keeps its
    /// (model, provider, upstream, priority), so the reseed must reuse the surviving row
    /// instead of inserting a second row that the unique key rejects.
    /// Inserts one queued batch that references `route`, so reseeding keeps that route row.
    async fn insert_batch_for_route<S>(
        store: &S,
        api_key: &gateway_core::ApiKeyRecord,
        model: &gateway_core::GatewayModel,
        route: &gateway_core::ModelRoute,
        label: &str,
    ) -> Uuid
    where
        S: GatewayStore + Sync,
    {
        let batch_id = Uuid::new_v4();
        let now = OffsetDateTime::now_utc();
        store
            .insert_batch(&NewBatchJob {
                job: BatchJobRecord {
                    batch_id,
                    idempotency_key: format!("{label}-idempotency"),
                    request_hash: format!("{label}-request-hash"),
                    api_key_id: api_key.id,
                    user_id: api_key.owner_user_id,
                    team_id: api_key.owner_team_id,
                    service_account_id: api_key.owner_service_account_id,
                    model_id: model.id,
                    model_key: model.model_key.clone(),
                    resolved_model_key: model.model_key.clone(),
                    route_id: route.id,
                    provider_key: route.provider_key.clone(),
                    upstream_model: route.upstream_model.clone(),
                    endpoint: BatchEndpoint::Responses,
                    status: BatchStatus::Queued,
                    provider_batch_id: None,
                    request_count: 1,
                    completed_count: 0,
                    failed_count: 0,
                    cost_usd: None,
                    pricing_status: BatchPricingStatus::Pending,
                    provider_usage: None,
                    error: None,
                    created_at: now,
                    submitted_at: None,
                    completed_at: None,
                    updated_at: now,
                    next_poll_at: None,
                    lease_owner: None,
                    lease_expires_at: None,
                    provider_context: ProviderRequestContext {
                        service_tier: None,
                        request_id: batch_id.to_string(),
                        model_key: model.model_key.clone(),
                        provider_key: route.provider_key.clone(),
                        upstream_model: route.upstream_model.clone(),
                        owner_user_id: None,
                        expected_provider_credential_id: None,
                        chat_protocol: Default::default(),
                        extra_headers: route.extra_headers.clone(),
                        extra_body: route.extra_body.clone(),
                        request_headers: BTreeMap::new(),
                        compatibility: route.compatibility.clone(),
                    },
                    pricing_snapshot: None,
                },
                items: vec![NewBatchItem {
                    batch_item_id: Uuid::new_v4(),
                    custom_id: format!("{label}-item"),
                    request_body: json!({"input": "keep route history"}),
                }],
            })
            .await
            .expect("insert batch");
        batch_id
    }

    async fn exercise_inferred_route_key_keeps_legacy_id<S>(store: &S)
    where
        S: GatewayStore + Sync,
    {
        let providers = vec![SeedProvider {
            provider_key: "openai-prod".to_string(),
            provider_type: "openai_compat".to_string(),
            config: json!({"base_url": "https://api.openai.com/v1"}),
            secrets: None,
        }];
        let mut models = vec![SeedModel {
            service_tiers: None,
            model_key: "fast".to_string(),
            alias_target_model_key: None,
            max_reasoning_effort: None,
            routing: None,
            description: None,
            tags: Vec::new(),
            rank: 10,
            routes: vec![SeedModelRoute {
                service_tier: None,
                route_key: None,
                provider_key: "openai-prod".to_string(),
                upstream_model: "gpt-4o-mini".to_string(),
                priority: 10,
                weight: 1.0,
                enabled: true,
                context_window_tokens: None,
                pricing_override: None,
                extra_headers: Map::new(),
                extra_body: Map::new(),
                capabilities: PartialCapabilities::default(),
                compatibility: RouteCompatibility::default(),
            }],
            allowlist: None,
        }];
        let providers = &providers;
        let route_id = |models: Vec<SeedModel>| async move {
            store
                .seed_from_inputs(providers, &models, &[], &[], &[], &[], &[], &[])
                .await
                .expect("seed");
            let routes = store
                .list_routes_for_model(crate::seed::model_uuid("fast"))
                .await
                .expect("routes");
            assert_eq!(routes.len(), 1);
            routes[0].id
        };

        let legacy = route_id(models.clone()).await;
        assert_eq!(
            legacy,
            crate::seed::route_uuid("fast", None, "openai-prod", "gpt-4o-mini", None, 10, 0)
        );

        // After upgrading, the route id defaults to the provider key; the route keeps its id.
        models[0].routes[0].route_key = Some("openai-prod".to_string());
        assert_eq!(route_id(models.clone()).await, legacy);
        assert_eq!(
            route_id(models.clone()).await,
            legacy,
            "stable across reseeds"
        );

        // A priority change would have moved the legacy id, so the route takes its keyed id.
        models[0].routes[0].priority = 20;
        let keyed = crate::seed::route_uuid(
            "fast",
            Some("openai-prod"),
            "openai-prod",
            "gpt-4o-mini",
            None,
            20,
            0,
        );
        assert_eq!(route_id(models.clone()).await, keyed);
        models[0].routes[0].priority = 10;
        assert_eq!(
            route_id(models).await,
            keyed,
            "keyed ids no longer depend on priority"
        );
    }

    async fn exercise_batch_referenced_route_rename<S>(store: &S)
    where
        S: GatewayStore + Sync,
    {
        let providers = vec![SeedProvider {
            provider_key: "openai-prod".to_string(),
            provider_type: "openai_compat".to_string(),
            config: json!({"base_url": "https://api.openai.com/v1"}),
            secrets: None,
        }];
        let mut models = vec![SeedModel {
            service_tiers: None,
            model_key: "fast".to_string(),
            alias_target_model_key: None,
            max_reasoning_effort: None,
            routing: None,
            description: None,
            tags: Vec::new(),
            rank: 10,
            routes: vec![SeedModelRoute {
                service_tier: None,
                route_key: None,
                provider_key: "openai-prod".to_string(),
                upstream_model: "gpt-4o-mini".to_string(),
                priority: 10,
                weight: 1.0,
                enabled: true,
                context_window_tokens: None,
                pricing_override: None,
                extra_headers: Map::new(),
                extra_body: Map::new(),
                capabilities: PartialCapabilities::default(),
                compatibility: RouteCompatibility::default(),
            }],
            allowlist: None,
        }];
        let api_keys = vec![SeedApiKey {
            name: "dev".to_string(),
            public_id: "dev123".to_string(),
            secret_hash: "$argon2id$v=19$m=19456,t=2,p=1$8WJ6UydAx2RbDXy+zuYbAw$EF+rEtkc71VhwwvS+TS6EiZZvW6rtrjzXX4XvIsDhbU".to_string(),
            service_account_key: "seed-workloads".to_string(),
            allowed_models: vec!["fast".to_string()],
        }];
        let seed = |models: Vec<SeedModel>| {
            let providers = providers.clone();
            let api_keys = api_keys.clone();
            async move {
                store
                    .seed_from_inputs(
                        &providers,
                        &models,
                        &api_keys,
                        &seed_api_key_service_accounts(),
                        &[],
                        &[],
                        &seed_api_key_teams(),
                        &[],
                    )
                    .await
            }
        };
        seed(models.clone()).await.expect("seed unnamed route");

        let api_key = store
            .get_api_key_by_public_id("dev123")
            .await
            .expect("query key")
            .expect("seeded key");
        let model = store
            .list_models_for_api_key(api_key.id)
            .await
            .expect("query models")
            .into_iter()
            .next()
            .expect("seeded model");
        let route = store
            .list_routes_for_model(model.id)
            .await
            .expect("query routes")
            .into_iter()
            .next()
            .expect("seeded route");
        let batch_id = insert_batch_for_route(store, &api_key, &model, &route, "rename").await;

        // Config now names the route, which changes its derived identity.
        models[0].routes[0].route_key = Some("openai-prod".to_string());
        seed(models.clone()).await.expect("reseed renamed route");

        let routes = store
            .list_routes_for_model(model.id)
            .await
            .expect("routes after rename");
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].id, route.id);
        assert!(routes[0].enabled);
        let batch = store
            .get_batch(batch_id, BatchAccessScope::All)
            .await
            .expect("batch after rename");
        assert_eq!(batch.route_id, route.id);

        // Forcing a service tier makes it another route, so it takes a fresh row. The
        // batch-referenced row keeps its tier, because batches without a pricing snapshot are
        // priced from it. Reverting the tier returns the route to that row.
        models[0].routes[0].service_tier = Some(gateway_core::ServiceTier::Flex);
        seed(models.clone())
            .await
            .expect("reseed with a forced tier");
        let routes = store
            .list_routes_for_model(model.id)
            .await
            .expect("routes after tier change");
        let enabled = routes
            .iter()
            .filter(|row| row.enabled)
            .map(|row| (row.id, row.priority, row.service_tier))
            .collect::<Vec<_>>();
        let flex = crate::seed::route_uuid(
            "fast",
            Some("openai-prod"),
            "openai-prod",
            "gpt-4o-mini",
            Some(gateway_core::ServiceTier::Flex),
            10,
            0,
        );
        assert_eq!(enabled, [(flex, 10, Some(gateway_core::ServiceTier::Flex))]);
        assert!(
            routes
                .iter()
                .any(|row| row.id == route.id && !row.enabled && row.service_tier.is_none()),
            "the batch-referenced row keeps its tier, disabled"
        );
        // The parked row is history: another route later configured at its priority takes a
        // fresh row instead of overwriting the one the batch is priced from.
        let parked = routes
            .iter()
            .find(|row| row.id == route.id)
            .expect("parked row")
            .priority;
        let mut added = models[0].routes[0].clone();
        added.route_key = Some("added".to_string());
        added.service_tier = None;
        added.priority = parked;
        models[0].routes.push(added);
        seed(models.clone())
            .await
            .expect("reseed with a route at the parked priority");
        let routes = store
            .list_routes_for_model(model.id)
            .await
            .expect("routes after adding a route");
        let history = routes
            .iter()
            .find(|row| row.id == route.id)
            .expect("batch-referenced row");
        assert!(!history.enabled && history.service_tier.is_none());
        assert_eq!(routes.iter().filter(|row| row.enabled).count(), 2);
        models[0].routes.pop();
        models[0].routes[0].service_tier = None;
        seed(models.clone())
            .await
            .expect("reseed with the tier removed");
        let enabled = store
            .list_routes_for_model(model.id)
            .await
            .expect("routes after tier revert")
            .into_iter()
            .filter(|row| row.enabled)
            .map(|row| (row.id, row.priority))
            .collect::<Vec<_>>();
        assert_eq!(enabled, [(route.id, 10)]);

        // A priority change moves the route to its keyed id; the legacy row keeps its batch.
        let keyed = crate::seed::route_uuid(
            "fast",
            Some("openai-prod"),
            "openai-prod",
            "gpt-4o-mini",
            None,
            20,
            0,
        );
        for priority in [20, 10] {
            models[0].routes[0].priority = priority;
            seed(models.clone())
                .await
                .expect("reseed reprioritized route");
            let routes = store
                .list_routes_for_model(model.id)
                .await
                .expect("routes after priority change");
            let enabled = routes
                .iter()
                .filter(|route| route.enabled)
                .map(|route| (route.id, route.priority))
                .collect::<Vec<_>>();
            // Reverting the priority keeps the keyed id instead of reviving the legacy row.
            assert_eq!(enabled, [(keyed, priority)], "priority {priority}");
            assert!(
                routes.iter().any(|row| row.id == route.id && !row.enabled),
                "the batch-referenced legacy row stays, disabled"
            );
        }

        // Only rows that survived the delete are reused. Two configured routes that share
        // (provider, upstream, priority) must still fail instead of overwriting each other.
        let mut duplicate = models[0].routes[0].clone();
        duplicate.route_key = Some("second".to_string());
        models[0].routes.push(duplicate);
        seed(models)
            .await
            .expect_err("routes sharing provider, upstream, and priority must not merge");
    }

    /// Two named routes share a provider and upstream model, and both have batch history. A
    /// priority swap must keep each route on its own row, and a removed route's surviving row
    /// must not block another route that moves onto its priority.
    async fn exercise_batch_referenced_route_reprioritize<S>(store: &S)
    where
        S: GatewayStore + Sync,
    {
        let providers = vec![SeedProvider {
            provider_key: "openai-prod".to_string(),
            provider_type: "openai_compat".to_string(),
            config: json!({"base_url": "https://api.openai.com/v1"}),
            secrets: None,
        }];
        let route = |route_key: &str, priority: i32| SeedModelRoute {
            service_tier: None,
            route_key: Some(route_key.to_string()),
            provider_key: "openai-prod".to_string(),
            upstream_model: "gpt-4o-mini".to_string(),
            priority,
            weight: 1.0,
            enabled: true,
            context_window_tokens: None,
            pricing_override: None,
            extra_headers: Map::new(),
            extra_body: Map::new(),
            capabilities: PartialCapabilities::default(),
            compatibility: RouteCompatibility::default(),
        };
        let model_with = |routes: Vec<SeedModelRoute>| SeedModel {
            service_tiers: None,
            model_key: "fast".to_string(),
            alias_target_model_key: None,
            max_reasoning_effort: None,
            routing: None,
            description: None,
            tags: Vec::new(),
            rank: 10,
            routes,
            allowlist: None,
        };
        let api_keys = vec![SeedApiKey {
            name: "dev".to_string(),
            public_id: "dev123".to_string(),
            secret_hash: "$argon2id$v=19$m=19456,t=2,p=1$8WJ6UydAx2RbDXy+zuYbAw$EF+rEtkc71VhwwvS+TS6EiZZvW6rtrjzXX4XvIsDhbU".to_string(),
            service_account_key: "seed-workloads".to_string(),
            allowed_models: vec!["fast".to_string()],
        }];
        let seed = |models: Vec<SeedModel>| {
            let providers = providers.clone();
            let api_keys = api_keys.clone();
            async move {
                store
                    .seed_from_inputs(
                        &providers,
                        &models,
                        &api_keys,
                        &seed_api_key_service_accounts(),
                        &[],
                        &[],
                        &seed_api_key_teams(),
                        &[],
                    )
                    .await
            }
        };
        seed(vec![model_with(vec![route("a", 10), route("b", 20)])])
            .await
            .expect("seed two named routes");

        let api_key = store
            .get_api_key_by_public_id("dev123")
            .await
            .expect("query key")
            .expect("seeded key");
        let model = store
            .list_models_for_api_key(api_key.id)
            .await
            .expect("query models")
            .into_iter()
            .next()
            .expect("seeded model");
        let routes = store
            .list_routes_for_model(model.id)
            .await
            .expect("query routes");
        let id_at = |priority: i32| {
            routes
                .iter()
                .find(|route| route.priority == priority)
                .expect("route at priority")
                .id
        };
        let (route_a, route_b) = (id_at(10), id_at(20));
        for (route_id, label) in [(route_a, "a"), (route_b, "b")] {
            let route = routes
                .iter()
                .find(|route| route.id == route_id)
                .expect("route");
            insert_batch_for_route(store, &api_key, &model, route, label).await;
        }

        // A true swap: each route moves onto the other's old priority.
        seed(vec![model_with(vec![route("a", 20), route("b", 10)])])
            .await
            .expect("reseed swapped priorities");
        let route_state = |routes: &[gateway_core::ModelRoute], route_id: Uuid| {
            routes
                .iter()
                .find(|route| route.id == route_id)
                .map(|route| (route.priority, route.enabled))
        };
        let routes = store
            .list_routes_for_model(model.id)
            .await
            .expect("routes after swap");
        assert_eq!(routes.len(), 2);
        assert_eq!(
            route_state(&routes, route_a),
            Some((20, true)),
            "route a keeps its row"
        );
        assert_eq!(
            route_state(&routes, route_b),
            Some((10, true)),
            "route b keeps its row"
        );

        // `a` leaves the config while its batch row survives on priority 20, the priority `b`
        // now wants. `a`'s row moves aside instead of blocking `b`.
        seed(vec![model_with(vec![route("b", 20)])])
            .await
            .expect("reseed onto a removed route's priority");
        let routes = store
            .list_routes_for_model(model.id)
            .await
            .expect("routes after removal");
        assert_eq!(route_state(&routes, route_b), Some((20, true)));
        let (parked_priority, parked_enabled) =
            route_state(&routes, route_a).expect("batch history keeps route a's row");
        assert!(!parked_enabled, "the removed route stays disabled");
        assert!(parked_priority < 20, "the removed route's row moved aside");

        // A new route listed first takes `b`'s current priority while `b` moves on. `b` must
        // keep its own row instead of losing it to the new route's tuple match.
        seed(vec![model_with(vec![route("n", 20), route("b", 40)])])
            .await
            .expect("reseed with a new route ahead of a moving one");
        let routes = store
            .list_routes_for_model(model.id)
            .await
            .expect("routes after the new route");
        assert_eq!(
            route_state(&routes, route_b),
            Some((40, true)),
            "route b keeps its row"
        );
        let enabled = routes
            .iter()
            .filter(|route| route.enabled)
            .map(|route| (route.id, route.priority))
            .collect::<Vec<_>>();
        assert_eq!(
            enabled.len(),
            2,
            "both configured routes have their own row"
        );
        assert!(
            enabled
                .iter()
                .any(|(id, priority)| *id != route_b && *priority == 20),
            "the new route gets its own row at priority 20"
        );
    }

    async fn exercise_managed_service_account_seed<S>(store: &S)
    where
        S: GatewayStore + Sync,
    {
        unsafe {
            env::set_var(
                "OCEANS_API_KEY_SECRET_ENCRYPTION_KEY",
                "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
            );
        }

        let providers = vec![SeedProvider {
            provider_key: "openai-prod".to_string(),
            provider_type: "openai_compat".to_string(),
            config: json!({}),
            secrets: None,
        }];
        let models = vec![SeedModel {
            model_key: "fast".to_string(),
            alias_target_model_key: None,
            max_reasoning_effort: None,
            routing: None,
            description: None,
            tags: Vec::new(),
            rank: 10,
            routes: Vec::new(),
            allowlist: None,
            service_tiers: None,
        }];

        store
            .seed_from_inputs(
                &providers,
                &models,
                &[],
                &managed_key_service_accounts("managed123", "hash-v1"),
                &[],
                &[],
                &seed_api_key_teams(),
                &[],
            )
            .await
            .expect("seed managed key");

        store
            .seed_from_inputs(
                &providers,
                &models,
                &[],
                &generated_key_without_material_service_accounts(),
                &[],
                &[],
                &seed_api_key_teams(),
                &[],
            )
            .await
            .expect("seed generated managed key without provided material");
        let generated_service_account = store
            .list_service_accounts()
            .await
            .expect("list service accounts")
            .into_iter()
            .find(|account| account.service_account_key == "generated-worker")
            .expect("generated service account exists");
        let generated_keys = store
            .list_api_keys()
            .await
            .expect("list api keys")
            .into_iter()
            .filter(|key| {
                key.owner_service_account_id == Some(generated_service_account.service_account_id)
            })
            .collect::<Vec<_>>();
        assert_eq!(generated_keys.len(), 1);
        assert_eq!(generated_keys[0].status, ApiKeyStatus::Active);
        assert!(
            store
                .get_api_key_secret_material(generated_keys[0].id)
                .await
                .expect("load generated secret material")
                .is_some()
        );

        unsafe {
            env::remove_var("OCEANS_API_KEY_SECRET_ENCRYPTION_KEY");
        }
        store
            .seed_from_inputs(
                &providers,
                &models,
                &[],
                &generated_key_without_material_service_accounts(),
                &[],
                &[],
                &seed_api_key_teams(),
                &[],
            )
            .await
            .expect("reseed generated managed key without encryption key");

        let api_key = store
            .get_api_key_by_public_id("managed123")
            .await
            .expect("load managed key")
            .expect("managed api key exists");
        assert_eq!(api_key.name, "CI Indexer");
        assert_eq!(api_key.secret_hash, "hash-v1");
        assert_eq!(api_key.owner_kind, ApiKeyOwnerKind::ServiceAccount);
        assert!(api_key.owner_service_account_id.is_some());
        let seeded_service_account = IdentityRepository::get_service_account_by_id(
            store,
            api_key
                .owner_service_account_id
                .expect("managed key has service account owner"),
        )
        .await
        .expect("load seeded service account")
        .expect("seeded service account exists");
        assert_eq!(
            seeded_service_account.tags,
            vec![RequestTag {
                key: "workload".to_string(),
                value: "ci-indexer".to_string(),
            }]
        );

        let material = store
            .get_api_key_secret_material(api_key.id)
            .await
            .expect("load secret material")
            .expect("secret material exists");
        assert_eq!(
            material.storage_kind,
            ApiKeySecretStorageKind::EncryptedBlob
        );
        assert_eq!(material.secret_ciphertext, "ciphertext-managed123");
        assert_eq!(material.secret_nonce, "nonce-managed123");
        assert_eq!(material.secret_key_id, "test-key");
        assert_eq!(material.last_retrieved_at, None);

        let retrieved_at = material.created_at + Duration::seconds(10);
        store
            .touch_api_key_secret_material_retrieved(api_key.id, retrieved_at)
            .await
            .expect("touch retrieved timestamp");
        let touched = store
            .get_api_key_secret_material(api_key.id)
            .await
            .expect("reload secret material")
            .expect("secret material still exists");
        assert_eq!(touched.last_retrieved_at, Some(retrieved_at));

        let disabled_at = retrieved_at + Duration::seconds(1);
        let service_account_id = api_key
            .owner_service_account_id
            .expect("managed key has service account owner");
        store
            .disable_service_account(service_account_id, disabled_at)
            .await
            .expect("disable service account");
        store
            .revoke_api_key(api_key.id, disabled_at)
            .await
            .expect("revoke managed key");
        // The access replacement rechecks the status under its lock, so a revoke
        // that lands first leaves the key's grants alone.
        assert!(matches!(
            store
                .replace_api_key_model_access(
                    api_key.id,
                    gateway_core::ApiKeyModelGrantMode::Explicit,
                    &[],
                )
                .await,
            Err(StoreError::Conflict(_))
        ));

        store
            .seed_from_inputs(
                &providers,
                &models,
                &[],
                &managed_key_service_accounts("managed456", "hash-v2"),
                &[],
                &[],
                &seed_api_key_teams(),
                &[],
            )
            .await
            .expect("seed managed key idempotent");

        let stable_key = store
            .get_api_key_by_public_id("managed123")
            .await
            .expect("load stable managed key")
            .expect("managed api key remains under original public id");
        assert_eq!(stable_key.id, api_key.id);
        assert_eq!(stable_key.secret_hash, "hash-v1");
        assert_eq!(stable_key.status, ApiKeyStatus::Revoked);
        assert_eq!(stable_key.revoked_at, Some(disabled_at));
        assert!(
            store
                .get_api_key_by_public_id("managed456")
                .await
                .expect("query replacement public id")
                .is_none()
        );
        let stable_material = store
            .get_api_key_secret_material(api_key.id)
            .await
            .expect("reload stable material")
            .expect("secret material remains");
        assert_eq!(stable_material.secret_ciphertext, "ciphertext-managed123");
        assert_eq!(stable_material.last_retrieved_at, Some(retrieved_at));
        let disabled_service_account =
            IdentityRepository::get_service_account_by_id(store, service_account_id)
                .await
                .expect("load disabled service account")
                .expect("disabled service account exists");
        assert_eq!(
            disabled_service_account.status,
            ServiceAccountStatus::Disabled
        );
        assert_eq!(disabled_service_account.disabled_at, Some(disabled_at));

        store
            .seed_from_inputs(
                &providers,
                &models,
                &[],
                &configured_key_service_accounts("configured123", "hash-configured-v1"),
                &[],
                &[],
                &seed_api_key_teams(),
                &[],
            )
            .await
            .expect("seed configured managed key");
        let original_configured_key = store
            .get_api_key_by_public_id("configured123")
            .await
            .expect("load configured key")
            .expect("configured api key exists");

        store
            .seed_from_inputs(
                &providers,
                &models,
                &[],
                &configured_key_service_accounts("configured456", "hash-configured-v2"),
                &[],
                &[],
                &seed_api_key_teams(),
                &[],
            )
            .await
            .expect("rotate configured managed key");

        let revoked_configured_key = store
            .get_api_key_by_public_id("configured123")
            .await
            .expect("load original configured key")
            .expect("original configured key remains");
        assert_eq!(revoked_configured_key.id, original_configured_key.id);
        assert_eq!(revoked_configured_key.status, ApiKeyStatus::Revoked);
        assert!(revoked_configured_key.revoked_at.is_some());

        let rotated_configured_key = store
            .get_api_key_by_public_id("configured456")
            .await
            .expect("load rotated configured key")
            .expect("rotated configured key exists");
        assert_ne!(rotated_configured_key.id, original_configured_key.id);
        assert_eq!(rotated_configured_key.status, ApiKeyStatus::Active);
        assert_eq!(rotated_configured_key.secret_hash, "hash-configured-v2");
        let rotated_material = store
            .get_api_key_secret_material(rotated_configured_key.id)
            .await
            .expect("load rotated material")
            .expect("rotated secret material exists");
        assert_eq!(
            rotated_material.secret_ciphertext,
            "ciphertext-configured456"
        );
    }

    async fn exercise_identity_seed_tag_reconciliation<S>(store: &S)
    where
        S: GatewayStore + Sync,
    {
        let team_tags = vec![RequestTag {
            key: "cost-center".to_string(),
            value: "platform".to_string(),
        }];
        let user_tags = vec![RequestTag {
            key: "owner".to_string(),
            value: "identity".to_string(),
        }];
        let service_account_tags = vec![RequestTag {
            key: "workload".to_string(),
            value: "automation".to_string(),
        }];

        let tagged_team = SeedTeam {
            team_key: "platform".to_string(),
            team_name: "Platform".to_string(),
            tags: Some(team_tags.clone()),
        };
        let tagged_user = SeedUser {
            name: "Member".to_string(),
            email: "member@example.com".to_string(),
            email_normalized: "member@example.com".to_string(),
            global_role: GlobalRole::User,
            auth_mode: AuthMode::Password,
            request_logging_enabled: true,
            tags: Some(user_tags.clone()),
            oidc_provider_key: None,
            oauth_provider_key: None,
            membership: None,
            budget: None,
        };
        let tagged_service_account = SeedServiceAccount {
            service_account_key: "automation".to_string(),
            service_account_name: "Automation".to_string(),
            team_key: "platform".to_string(),
            tags: Some(service_account_tags.clone()),
            budget: SeedBudget {
                cadence: BudgetCadence::Daily,
                amount_usd: Money4::from_scaled(100_000),
                hard_limit: true,
                timezone: "UTC".to_string(),
            },
            managed_api_keys: Vec::new(),
        };

        store
            .seed_from_inputs(
                &[],
                &[],
                &[],
                std::slice::from_ref(&tagged_service_account),
                &[],
                &[],
                std::slice::from_ref(&tagged_team),
                std::slice::from_ref(&tagged_user),
            )
            .await
            .expect("seed tagged identities");

        let team = store
            .get_team_by_key("platform")
            .await
            .expect("load team")
            .expect("team exists");
        let user = store
            .get_user_by_email_normalized("member@example.com")
            .await
            .expect("load user")
            .expect("user exists");
        let service_account = store
            .list_service_accounts()
            .await
            .expect("list service accounts")
            .into_iter()
            .find(|account| account.service_account_key == "automation")
            .expect("service account exists");
        assert_eq!(team.tags, team_tags);
        assert_eq!(user.tags, user_tags);
        assert_eq!(service_account.tags, service_account_tags);

        store
            .seed_from_inputs(
                &[],
                &[],
                &[],
                &[SeedServiceAccount {
                    tags: None,
                    ..tagged_service_account.clone()
                }],
                &[],
                &[],
                &[SeedTeam {
                    tags: None,
                    ..tagged_team.clone()
                }],
                &[SeedUser {
                    tags: None,
                    ..tagged_user.clone()
                }],
            )
            .await
            .expect("seed omitted identity tags");

        let team = store
            .get_team_by_key("platform")
            .await
            .expect("reload team")
            .expect("team exists");
        let user = store
            .get_user_by_email_normalized("member@example.com")
            .await
            .expect("reload user")
            .expect("user exists");
        let service_account = store
            .list_service_accounts()
            .await
            .expect("list service accounts")
            .into_iter()
            .find(|account| account.service_account_key == "automation")
            .expect("service account exists");
        assert_eq!(team.tags, team_tags);
        assert_eq!(user.tags, user_tags);
        assert_eq!(service_account.tags, service_account_tags);

        store
            .seed_from_inputs(
                &[],
                &[],
                &[],
                &[SeedServiceAccount {
                    tags: Some(Vec::new()),
                    ..tagged_service_account
                }],
                &[],
                &[],
                &[SeedTeam {
                    tags: Some(Vec::new()),
                    ..tagged_team
                }],
                &[SeedUser {
                    tags: Some(Vec::new()),
                    ..tagged_user
                }],
            )
            .await
            .expect("seed cleared identity tags");

        let team = store
            .get_team_by_key("platform")
            .await
            .expect("reload cleared team")
            .expect("team exists");
        let user = store
            .get_user_by_email_normalized("member@example.com")
            .await
            .expect("reload cleared user")
            .expect("user exists");
        let service_account = store
            .list_service_accounts()
            .await
            .expect("list service accounts")
            .into_iter()
            .find(|account| account.service_account_key == "automation")
            .expect("service account exists");
        assert!(team.tags.is_empty());
        assert!(user.tags.is_empty());
        assert!(service_account.tags.is_empty());
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn build_usage_ledger_record(
        request_id: &str,
        ownership_scope_key: String,
        api_key_id: Uuid,
        user_id: Option<Uuid>,
        team_id: Option<Uuid>,
        service_account_id: Option<Uuid>,
        model_id: Option<Uuid>,
        upstream_model: &str,
        pricing_status: UsagePricingStatus,
        cost_10000: i64,
        occurred_at: OffsetDateTime,
    ) -> UsageLedgerRecord {
        let unpriced_reason = match pricing_status {
            UsagePricingStatus::Unpriced => Some("missing_pricing".to_string()),
            _ => None,
        };

        UsageLedgerRecord {
            usage_event_id: Uuid::new_v4(),
            request_id: request_id.to_string(),
            ownership_scope_key,
            api_key_id,
            user_id,
            team_id,
            service_account_id,
            actor_user_id: None,
            model_id,
            model_route_id: Some(Uuid::new_v5(
                &Uuid::NAMESPACE_OID,
                format!("route:{request_id}").as_bytes(),
            )),
            provider_key: "openai-prod".to_string(),
            upstream_model: upstream_model.to_string(),
            prompt_tokens: Some(100),
            uncached_input_tokens: Some(10),
            cache_read_tokens: Some(80),
            cache_write_tokens: Some(10),
            cache_write_1h_tokens: Some(4),
            completion_tokens: Some(50),
            image_output_tokens: Some(40),
            total_tokens: Some(150),
            provider_usage: json!({
                "prompt_tokens": 100,
                "completion_tokens": 50,
                "total_tokens": 150
            }),
            pricing_status,
            unpriced_reason,
            pricing_row_id: None,
            pricing_provider_id: Some("openai".to_string()),
            pricing_model_id: Some(upstream_model.to_string()),
            pricing_source: Some("test".to_string()),
            pricing_source_etag: Some("etag-1".to_string()),
            pricing_source_fetched_at: Some(occurred_at),
            pricing_last_updated: Some("2026-03-15".to_string()),
            input_cost_per_million_tokens: Some(Money4::from_scaled(1_250)),
            output_cost_per_million_tokens: Some(Money4::from_scaled(10_000)),
            cache_read_cost_per_million_tokens: Some(Money4::from_scaled(125)),
            cache_write_cost_per_million_tokens: Some(Money4::from_scaled(250)),
            cache_write_1h_cost_per_million_tokens: Some(Money4::from_scaled(2_500)),
            image_output_cost_per_million_tokens: Some(Money4::from_scaled(300_000)),
            pricing_tier_above_input_tokens: None,
            computed_cost_usd: Money9::from_money4(Money4::from_scaled(cost_10000))
                .expect("fixture cost fits nanos"),
            occurred_at,
            requested_service_tier: None,
            served_service_tier: None,
        }
    }

    fn tiered_model_pricing_record(
        pricing_model_id: &str,
        fetched_at: OffsetDateTime,
    ) -> ModelPricingRecord {
        ModelPricingRecord {
            model_pricing_id: Uuid::new_v4(),
            pricing_provider_id: "openai".to_string(),
            pricing_model_id: pricing_model_id.to_string(),
            display_name: "Tiered".to_string(),
            input_cost_per_million_tokens: Some(Money4::from_scaled(100_000)),
            output_cost_per_million_tokens: Some(Money4::from_scaled(500_000)),
            cache_read_cost_per_million_tokens: Some(Money4::from_scaled(10_000)),
            cache_write_cost_per_million_tokens: None,
            cache_write_1h_cost_per_million_tokens: Some(Money4::from_scaled(200_000)),
            input_audio_cost_per_million_tokens: None,
            output_audio_cost_per_million_tokens: None,
            output_image_usd_per_million: Some(Money4::from_scaled(400_000)),
            context_tiers: vec![
                gateway_core::ContextPricingTier {
                    above_input_tokens: 200_000,
                    input: Some(Money4::from_scaled(150_000)),
                    output: Some(Money4::from_scaled(600_000)),
                    cache_read: None,
                    cache_write: None,
                    cache_write_1h: None,
                },
                gateway_core::ContextPricingTier {
                    above_input_tokens: 272_000,
                    input: Some(Money4::from_scaled(200_000)),
                    output: Some(Money4::from_scaled(750_000)),
                    cache_read: Some(Money4::from_scaled(20_000)),
                    cache_write: Some(Money4::from_scaled(250_000)),
                    cache_write_1h: Some(Money4::from_scaled(400_000)),
                },
            ],
            release_date: "2026-01-01".to_string(),
            last_updated: "2026-01-01".to_string(),
            effective_start_at: fetched_at,
            effective_end_at: None,
            limits: PricingLimits {
                context: Some(1_000_000),
                input: None,
                output: None,
            },
            modalities: PricingModalities {
                input: vec!["text".to_string()],
                output: vec!["text".to_string(), "image".to_string()],
            },
            provenance: PricingProvenance {
                source: "test".to_string(),
                etag: Some("etag-tiers".to_string()),
                fetched_at,
            },
            created_at: fetched_at,
            updated_at: fetched_at,
            service_tiers: vec![
                gateway_core::ServiceTierPricing {
                    service_tier: gateway_core::ServiceTier::Flex,
                    input: Some(Money4::from_scaled(50_000)),
                    output: Some(Money4::from_scaled(250_000)),
                    cache_read: Some(Money4::from_scaled(5_000)),
                    cache_write: None,
                    cache_write_1h: None,
                    context_tiers: Vec::new(),
                },
                gateway_core::ServiceTierPricing {
                    service_tier: gateway_core::ServiceTier::Priority,
                    input: Some(Money4::from_scaled(200_000)),
                    output: Some(Money4::from_scaled(1_000_000)),
                    cache_read: Some(Money4::from_scaled(20_000)),
                    cache_write: None,
                    cache_write_1h: Some(Money4::from_scaled(400_000)),
                    context_tiers: vec![gateway_core::ContextPricingTier {
                        above_input_tokens: 200_000,
                        input: Some(Money4::from_scaled(300_000)),
                        output: Some(Money4::from_scaled(1_200_000)),
                        cache_read: None,
                        cache_write: None,
                        cache_write_1h: None,
                    }],
                },
            ],
        }
    }

    /// Context tiers, service tier schedules, the 1-hour cache write rate and the catalog
    /// image rate survive both insert paths.
    async fn exercise_model_pricing_context_tiers_round_trip<S>(store: &S)
    where
        S: PricingCatalogRepository,
    {
        let model_id = format!("gpt-tiered-{}", Uuid::new_v4().simple());
        // A pricing sync must follow every active row's last sync, and the Postgres database
        // is shared with other tests, so start after the newest active row.
        let base_at = OffsetDateTime::from_unix_timestamp(1_700_000_000).expect("timestamp");
        let first_at = store
            .list_active_model_pricing()
            .await
            .expect("list active pricing")
            .into_iter()
            .map(|record| record.updated_at)
            .fold(base_at, OffsetDateTime::max)
            + Duration::hours(1);
        let first = tiered_model_pricing_record(&model_id, first_at);
        store
            .insert_model_pricing(&first)
            .await
            .expect("insert tiered pricing");
        assert_eq!(
            store
                .resolve_model_pricing_at("openai", &model_id, first_at)
                .await
                .expect("resolve tiered pricing"),
            Some(first.clone())
        );

        let second_at = first_at + Duration::hours(1);
        let mut second = tiered_model_pricing_record(&model_id, second_at);
        second.context_tiers.truncate(1);
        second.service_tiers.truncate(1);
        second.output_image_usd_per_million = None;
        store
            .apply_model_pricing_sync(
                &gateway_core::ModelPricingSyncChanges {
                    close_model_pricing_ids: vec![first.model_pricing_id],
                    insert_model_pricing: vec![second.clone()],
                    ..Default::default()
                },
                second_at,
            )
            .await
            .expect("apply tiered pricing sync");
        let active = store
            .list_active_model_pricing()
            .await
            .expect("list active pricing")
            .into_iter()
            .find(|record| record.pricing_model_id == model_id)
            .expect("active tiered pricing");
        assert_eq!(active, second);
    }

    async fn exercise_review_agent_repository<S>(store: &S)
    where
        S: GatewayStore + ReviewAgentRepository,
    {
        let unique = Uuid::new_v4().to_string();
        let suffix = &unique[..8];
        let now = OffsetDateTime::now_utc();
        let team = store
            .create_team(
                &format!("review-agent-{suffix}"),
                &format!("Review Agent {suffix}"),
            )
            .await
            .expect("create review agent team");
        let service_account = store
            .create_service_account(
                team.team_id,
                &format!("review-agent-{suffix}"),
                &format!("Review Agent {suffix}"),
                now,
            )
            .await
            .expect("create review agent service account");

        let repository = store
            .create_review_agent_repository(&NewReviewAgentRepositoryRecord {
                provider: ReviewAgentProvider::Github,
                external_repository_id: Some(format!("repo-{suffix}")),
                owner: "ahstn".to_string(),
                name: format!("review-agent-{suffix}"),
                full_name: format!("ahstn/review-agent-{suffix}"),
                service_account_id: service_account.service_account_id,
                settings: ReviewAgentSettings {
                    default_model_key: Some("fast".to_string()),
                    max_inline_comments: Some(25),
                    ..ReviewAgentSettings::default()
                },
                settings_json: json!({"review_profile": "default"}),
                created_at: now,
            })
            .await
            .expect("create review agent repository");

        assert_eq!(repository.status, ReviewAgentRepositoryStatus::Active);
        assert_eq!(
            repository.service_account_id,
            service_account.service_account_id
        );
        assert!(repository.settings.inline_review_enabled);
        assert!(repository.settings.pr_summary_enabled);
        assert!(!repository.settings.diagrams_enabled);
        assert!(repository.settings.linked_issue_detection_enabled);
        assert!(!repository.settings.linked_issue_assessment_enabled);
        assert!(!repository.settings.request_changes_on_high_severity);
        assert_eq!(
            repository.settings.default_model_key.as_deref(),
            Some("fast")
        );

        let by_identity = store
            .get_review_agent_repository_by_identity(
                ReviewAgentProvider::Github,
                repository.external_repository_id.as_deref(),
                &repository.owner,
                &repository.name,
            )
            .await
            .expect("load repository by identity")
            .expect("repository by identity");
        assert_eq!(by_identity.repository_id, repository.repository_id);

        let duplicate_active = store
            .create_review_agent_repository(&NewReviewAgentRepositoryRecord {
                provider: ReviewAgentProvider::Github,
                external_repository_id: None,
                owner: repository.owner.clone(),
                name: repository.name.clone(),
                full_name: repository.full_name.clone(),
                service_account_id: service_account.service_account_id,
                settings: ReviewAgentSettings::default(),
                settings_json: json!({}),
                created_at: now,
            })
            .await;
        assert!(duplicate_active.is_err());

        let pull_request = store
            .upsert_review_agent_pull_request(&UpsertReviewAgentPullRequestRecord {
                repository_id: repository.repository_id,
                provider_pr_id: Some(format!("pr-{suffix}-42")),
                pr_number: 42,
                title: Some("Add Review Agent persistence".to_string()),
                author_login: Some("octocat".to_string()),
                state: ReviewAgentPullRequestState::Open,
                head_sha: Some("abc123".to_string()),
                base_sha: Some("def456".to_string()),
                head_repository_full_name: Some(repository.full_name.clone()),
                base_repository_full_name: Some(repository.full_name.clone()),
                is_draft: false,
                updated_at: now,
            })
            .await
            .expect("upsert pull request");
        assert_eq!(pull_request.pr_number, 42);
        assert_eq!(pull_request.state, ReviewAgentPullRequestState::Open);

        let updated_pull_request = store
            .upsert_review_agent_pull_request(&UpsertReviewAgentPullRequestRecord {
                title: Some("Updated title".to_string()),
                state: ReviewAgentPullRequestState::Merged,
                updated_at: now + Duration::seconds(5),
                ..UpsertReviewAgentPullRequestRecord {
                    repository_id: repository.repository_id,
                    provider_pr_id: Some(format!("pr-{suffix}-42")),
                    pr_number: 42,
                    title: Some("Add Review Agent persistence".to_string()),
                    author_login: Some("octocat".to_string()),
                    state: ReviewAgentPullRequestState::Open,
                    head_sha: Some("abc123".to_string()),
                    base_sha: Some("def456".to_string()),
                    head_repository_full_name: Some(repository.full_name.clone()),
                    base_repository_full_name: Some(repository.full_name.clone()),
                    is_draft: false,
                    updated_at: now,
                }
            })
            .await
            .expect("update pull request");
        assert_eq!(
            updated_pull_request.pull_request_id,
            pull_request.pull_request_id
        );
        assert_eq!(updated_pull_request.title.as_deref(), Some("Updated title"));
        assert_eq!(
            updated_pull_request.state,
            ReviewAgentPullRequestState::Merged
        );

        let run = store
            .start_review_agent_run(&NewReviewAgentRunRecord {
                repository_id: repository.repository_id,
                pull_request_id: Some(pull_request.pull_request_id),
                head_sha: Some("abc123".to_string()),
                github_run_id: Some(format!("run-{suffix}")),
                github_run_attempt: Some(1),
                status: ReviewAgentRunStatus::InProgress,
                started_at: Some(now),
                model_execution_mode: Some("oceans".to_string()),
                provider_key: Some("openai-prod".to_string()),
                model_key: Some("fast".to_string()),
                effective_config_json: json!({
                    "inline_review_enabled": true,
                    "pr_summary_enabled": true,
                    "diagrams_enabled": false,
                    "linked_issue_detection_enabled": true,
                    "linked_issue_assessment_enabled": false
                }),
                created_at: now,
            })
            .await
            .expect("start review run");
        assert_eq!(run.status, ReviewAgentRunStatus::InProgress);

        let duplicate_run = store
            .start_review_agent_run(&NewReviewAgentRunRecord {
                status: ReviewAgentRunStatus::Queued,
                created_at: now + Duration::seconds(10),
                ..NewReviewAgentRunRecord {
                    repository_id: repository.repository_id,
                    pull_request_id: Some(pull_request.pull_request_id),
                    head_sha: Some("abc123".to_string()),
                    github_run_id: Some(format!("run-{suffix}")),
                    github_run_attempt: Some(1),
                    status: ReviewAgentRunStatus::InProgress,
                    started_at: Some(now),
                    model_execution_mode: Some("oceans".to_string()),
                    provider_key: Some("openai-prod".to_string()),
                    model_key: Some("fast".to_string()),
                    effective_config_json: json!({}),
                    created_at: now,
                }
            })
            .await
            .expect("duplicate github attempt is idempotent");
        assert_eq!(duplicate_run.run_id, run.run_id);

        let finished_at = now + Duration::seconds(30);
        let completed = store
            .update_review_agent_run(&UpdateReviewAgentRunRecord {
                run_id: run.run_id,
                status: ReviewAgentRunStatus::Succeeded,
                heartbeat_at: Some(finished_at),
                finished_at: Some(finished_at),
                duration_ms: Some(30_000),
                files_changed: Some(3),
                additions: Some(120),
                deletions: Some(15),
                changed_loc: Some(135),
                inline_comments_created: Some(2),
                inline_comments_updated: Some(1),
                inline_comments_skipped: Some(4),
                inline_comments_failed: Some(0),
                stale_comments_deleted: Some(1),
                managed_comment_id: Some("issue-comment-1".to_string()),
                managed_comment_action: Some("updated".to_string()),
                managed_comment_status: Some("published".to_string()),
                review_event_status: Some("comment".to_string()),
                summary_status: Some("published".to_string()),
                diagram_status: Some("disabled".to_string()),
                linked_issue_count: Some(2),
                linked_issue_status: Some("detected".to_string()),
                degraded_features_json: Some(json!(["diagrams"])),
                error_summary: None,
                updated_at: finished_at,
            })
            .await
            .expect("complete review run");

        assert_eq!(completed.status, ReviewAgentRunStatus::Succeeded);
        assert_eq!(completed.files_changed, Some(3));
        assert_eq!(completed.inline_comments_created, Some(2));
        assert_eq!(
            completed.managed_comment_id.as_deref(),
            Some("issue-comment-1")
        );
        assert_eq!(completed.linked_issue_count, Some(2));
        assert_eq!(completed.degraded_features_json, Some(json!(["diagrams"])));

        let runs = store
            .list_review_agent_runs_for_repository(repository.repository_id, Some(42), 10, 0)
            .await
            .expect("list repository runs");
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].run_id, run.run_id);

        let (disabled, replaced) = store
            .set_review_agent_repository_status(
                repository.repository_id,
                ReviewAgentRepositoryStatus::Disabled,
                finished_at,
            )
            .await
            .expect("disable repository");
        assert_eq!(replaced, Some(ReviewAgentRepositoryStatus::Active));
        let (_, replaced_again) = store
            .set_review_agent_repository_status(
                repository.repository_id,
                ReviewAgentRepositoryStatus::Disabled,
                finished_at,
            )
            .await
            .expect("disable repository again");
        assert_eq!(replaced_again, None, "the same status is not a transition");
        assert_eq!(disabled.status, ReviewAgentRepositoryStatus::Disabled);

        let replacement = store
            .create_review_agent_repository(&NewReviewAgentRepositoryRecord {
                provider: ReviewAgentProvider::Github,
                external_repository_id: None,
                owner: repository.owner,
                name: repository.name,
                full_name: repository.full_name,
                service_account_id: service_account.service_account_id,
                settings: ReviewAgentSettings::default(),
                settings_json: json!({}),
                created_at: finished_at,
            })
            .await
            .expect("same owner/name can be configured after disabling prior repo");
        assert_eq!(replacement.status, ReviewAgentRepositoryStatus::Active);
    }

    async fn assert_token_series_aggregates<S>(
        store: &S,
        window_start: OffsetDateTime,
        window_end: OffsetDateTime,
        user_id: Uuid,
        service_account_id: Uuid,
    ) where
        S: BudgetRepository,
    {
        // Every fixture event reports 100 prompt (10 uncached / 80 read / 10 write) and 50
        // completion tokens. The usage-missing events add requests but no tokens, except the
        // service-account one that keeps prompt tokens without a cache split.
        let user_day = TokenUsageBuckets {
            request_count: 3,
            input_tokens: 200,
            output_tokens: 100,
            uncached_input_tokens: 20,
            cache_read_tokens: 160,
            cache_write_tokens: 20,
        };
        let service_account_day = TokenUsageBuckets {
            request_count: 3,
            input_tokens: 300,
            output_tokens: 150,
            ..user_day
        };

        let owners = store
            .list_usage_owner_token_daily_aggregates(window_start, window_end, None, None)
            .await
            .expect("owner token series");
        assert_eq!(owners.len(), 2);
        assert!(owners[0].day_start < owners[1].day_start);
        assert_eq!(owners[0].owner_kind, ApiKeyOwnerKind::User);
        assert_eq!(owners[0].owner_id, user_id);
        assert_eq!(owners[0].owner_name, "Member");
        assert_eq!(owners[0].tokens, user_day);
        assert_eq!(owners[1].owner_kind, ApiKeyOwnerKind::ServiceAccount);
        assert_eq!(owners[1].owner_id, service_account_id);
        assert_eq!(owners[1].tokens, service_account_day);

        let user_owners = store
            .list_usage_owner_token_daily_aggregates(
                window_start,
                window_end,
                Some(ApiKeyOwnerKind::User),
                Some(user_id),
            )
            .await
            .expect("user owner token series");
        assert_eq!(user_owners.len(), 1);
        assert_eq!(user_owners[0].owner_id, user_id);

        let models = store
            .list_usage_model_token_daily_aggregates(window_start, window_end, None, None)
            .await
            .expect("model token series");
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].model_key, "fast");
        assert_eq!(models[0].tokens, user_day);
        assert_eq!(models[1].model_key, "claude-3-5-sonnet");
        assert_eq!(models[1].tokens, service_account_day);

        let service_account_models = store
            .list_usage_model_token_daily_aggregates(
                window_start,
                window_end,
                Some(ApiKeyOwnerKind::ServiceAccount),
                None,
            )
            .await
            .expect("service account model token series");
        assert_eq!(service_account_models.len(), 1);
        assert_eq!(service_account_models[0].model_key, "claude-3-5-sonnet");
    }

    async fn assert_focus_export_aggregates<S>(
        store: &S,
        window_start: OffsetDateTime,
        window_end: OffsetDateTime,
        user_id: Uuid,
        service_account_id: Uuid,
    ) where
        S: BudgetRepository,
    {
        let rows = store
            .list_focus_export_aggregates(window_start, window_end, None, None)
            .await
            .expect("focus export aggregates");
        assert_eq!(rows.len(), 2);
        assert!(
            rows.iter()
                .all(|row| row.pricing_status.counts_toward_spend())
        );

        let user_row = rows
            .iter()
            .find(|row| row.owner_kind == ApiKeyOwnerKind::User)
            .expect("user focus row");
        assert_eq!(user_row.owner_id, user_id);
        assert_eq!(user_row.model_key, "fast");
        assert_eq!(user_row.computed_cost_usd, Money4::from_scaled(11_000));
        assert_eq!(user_row.request_count, 1);
        assert_eq!(user_row.prompt_tokens, 100);
        assert_eq!(user_row.uncached_input_tokens, Some(10));
        assert_eq!(user_row.cache_read_tokens, Some(80));
        assert_eq!(user_row.cache_write_tokens, Some(10));
        assert_eq!(user_row.completion_tokens, 50);
        assert_eq!(user_row.total_tokens, 150);
        assert_eq!(
            user_row.owner_tags,
            vec![RequestTag {
                key: "cost_center".to_string(),
                value: "eng".to_string(),
            }]
        );

        let service_account_row = rows
            .iter()
            .find(|row| row.owner_kind == ApiKeyOwnerKind::ServiceAccount)
            .expect("service account focus row");
        assert_eq!(service_account_row.owner_id, service_account_id);
        assert_eq!(service_account_row.model_key, "claude-3-5-sonnet");
        assert_eq!(
            service_account_row.computed_cost_usd,
            Money4::from_scaled(22_000)
        );
        assert_eq!(
            service_account_row.pricing_status,
            UsagePricingStatus::LegacyEstimated
        );
        assert_eq!(service_account_row.uncached_input_tokens, Some(10));
        assert_eq!(service_account_row.cache_read_tokens, Some(80));
        assert_eq!(service_account_row.cache_write_tokens, Some(10));
        assert_eq!(
            service_account_row.owner_tags,
            vec![RequestTag {
                key: "team".to_string(),
                value: "platform".to_string(),
            }]
        );

        let diagnostics = store
            .get_focus_export_diagnostics(window_start, window_end, None, None)
            .await
            .expect("focus diagnostics");
        assert_eq!(diagnostics.unpriced_request_count, 2);
        assert_eq!(diagnostics.usage_missing_request_count, 2);

        let user_rows = store
            .list_focus_export_aggregates(
                window_start,
                window_end,
                Some(ApiKeyOwnerKind::User),
                Some(user_id),
            )
            .await
            .expect("self focus rows");
        assert_eq!(user_rows.len(), 1);
        assert_eq!(user_rows[0].owner_id, user_id);

        let daily_rows = store
            .list_focus_export_aggregates(
                user_row.day_start,
                user_row.day_start + Duration::days(1),
                None,
                None,
            )
            .await
            .expect("daily focus rows");
        assert_eq!(daily_rows.len(), 1);
        assert_eq!(daily_rows[0].owner_id, user_id);
    }

    fn build_mcp_tool_invocation(
        request_id: &str,
        api_key_id: Option<Uuid>,
        user_id: Option<Uuid>,
        team_id: Option<Uuid>,
        occurred_at: OffsetDateTime,
    ) -> McpToolInvocationRecord {
        McpToolInvocationRecord {
            mcp_tool_invocation_id: Uuid::new_v4(),
            request_log_id: None,
            request_id: request_id.to_string(),
            api_key_id,
            user_id,
            team_id,
            owner_kind: if team_id.is_some() {
                ApiKeyOwnerKind::ServiceAccount
            } else {
                ApiKeyOwnerKind::User
            },
            server_id: None,
            server_display_key: "github-prod".to_string(),
            server_display_name: "GitHub Production".to_string(),
            tool_id: None,
            tool_display_key: "issues.create".to_string(),
            tool_display_name: "Create Issue".to_string(),
            status: McpToolInvocationStatus::Success,
            policy_result: McpToolPolicyResult::Allowed,
            latency_ms: Some(42),
            error_code: None,
            has_payload: true,
            arguments_payload_truncated: false,
            result_payload_truncated: true,
            arguments_payload_redacted: true,
            result_payload_redacted: false,
            metadata: Map::new(),
            mcp_method: "tools/call".to_string(),
            occurred_at,
            tool_schema_version: None,
        }
    }

    async fn exercise_mcp_tool_invocation_repository<S>(store: &S)
    where
        S: GatewayStore + McpToolInvocationRepository + Sync,
    {
        let providers = vec![SeedProvider {
            provider_key: "openai-prod".to_string(),
            provider_type: "openai_compat".to_string(),
            config: json!({"base_url": "https://api.openai.com/v1"}),
            secrets: None,
        }];
        let models = vec![SeedModel {
            model_key: "fast".to_string(),
            alias_target_model_key: None,
            max_reasoning_effort: None,
            routing: None,
            description: None,
            tags: vec![],
            rank: 10,
            routes: vec![SeedModelRoute {
                route_key: None,
                provider_key: "openai-prod".to_string(),
                upstream_model: "gpt-4o-mini".to_string(),
                priority: 10,
                weight: 1.0,
                enabled: true,
                context_window_tokens: None,
                pricing_override: None,
                extra_headers: Map::new(),
                extra_body: Map::new(),
                capabilities: PartialCapabilities::default(),
                compatibility: Default::default(),
                service_tier: None,
            }],
            allowlist: None,
            service_tiers: None,
        }];
        let api_keys = vec![SeedApiKey {
            name: "dev".to_string(),
            public_id: "dev123".to_string(),
            secret_hash: "hash".to_string(),
            service_account_key: "seed-workloads".to_string(),
            allowed_models: vec!["fast".to_string()],
        }];

        store
            .seed_from_inputs(
                &providers,
                &models,
                &api_keys,
                &seed_api_key_service_accounts(),
                &[],
                &[],
                &seed_api_key_teams(),
                &[],
            )
            .await
            .expect("seed");
        let api_key = store
            .get_api_key_by_public_id("dev123")
            .await
            .expect("load api key")
            .expect("api key");
        let occurred_at = OffsetDateTime::now_utc();
        let invocation = build_mcp_tool_invocation(
            "req-mcp-1",
            Some(api_key.id),
            None,
            api_key.owner_team_id,
            occurred_at,
        );
        let payload = McpToolInvocationPayloadRecord {
            mcp_tool_invocation_id: invocation.mcp_tool_invocation_id,
            arguments_json: json!({"owner": "ahstn", "token": "[REDACTED]"}),
            result_json: json!({"issue": 115, "truncated": true}),
        };
        let denied = McpToolInvocationRecord {
            mcp_tool_invocation_id: Uuid::new_v4(),
            request_id: "req-mcp-2".to_string(),
            tool_display_key: "repos.delete".to_string(),
            tool_display_name: "Delete Repository".to_string(),
            status: McpToolInvocationStatus::Unauthorized,
            policy_result: McpToolPolicyResult::Denied,
            has_payload: false,
            mcp_method: "resources/read".to_string(),
            occurred_at: occurred_at - Duration::seconds(60),
            ..invocation.clone()
        };

        store
            .insert_mcp_tool_invocation(&invocation, Some(&payload))
            .await
            .expect("insert invocation");
        store
            .insert_mcp_tool_invocation(&denied, None)
            .await
            .expect("insert denied invocation");

        let page = store
            .list_mcp_tool_invocations(&McpToolInvocationQuery {
                page: 1,
                page_size: 10,
                request_id: Some("req-mcp-1".to_string()),
                server_display_key: Some("github-prod".to_string()),
                server_display_name: Some("GitHub Production".to_string()),
                tool_display_key: Some("issues.create".to_string()),
                tool_display_name: Some("Create Issue".to_string()),
                api_key_id: Some(api_key.id),
                user_id: None,
                team_id: api_key.owner_team_id,
                status: Some(McpToolInvocationStatus::Success),
                policy_result: Some(McpToolPolicyResult::Allowed),
                occurred_at_start: Some(occurred_at - Duration::seconds(5)),
                occurred_at_end: Some(occurred_at + Duration::seconds(5)),
                mcp_method: Some("tools/call".to_string()),
            })
            .await
            .expect("list invocations");
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].tool_display_key, "issues.create");
        assert!(page.items[0].arguments_payload_redacted);
        assert!(page.items[0].result_payload_truncated);

        let denied_page = store
            .list_mcp_tool_invocations(&McpToolInvocationQuery {
                page: 1,
                page_size: 10,
                status: Some(McpToolInvocationStatus::Unauthorized),
                policy_result: Some(McpToolPolicyResult::Denied),
                ..Default::default()
            })
            .await
            .expect("list denied invocations");
        assert_eq!(denied_page.total, 1);
        assert_eq!(denied_page.items[0].request_id, "req-mcp-2");
        assert_eq!(denied_page.items[0].mcp_method, "resources/read");

        let resource_page = store
            .list_mcp_tool_invocations(&McpToolInvocationQuery {
                page: 1,
                page_size: 10,
                mcp_method: Some("resources/read".to_string()),
                ..Default::default()
            })
            .await
            .expect("list resource invocations");
        assert_eq!(resource_page.total, 1);
        assert_eq!(resource_page.items[0].request_id, "req-mcp-2");

        let detail = store
            .get_mcp_tool_invocation_detail(invocation.mcp_tool_invocation_id)
            .await
            .expect("invocation detail");
        assert_eq!(detail.invocation.request_id, "req-mcp-1");
        assert_eq!(
            detail.payload.expect("payload").arguments_json["token"],
            "[REDACTED]"
        );

        exercise_mcp_tool_invocation_batch_query(store).await;
    }

    async fn exercise_mcp_tool_invocation_batch_query<S>(store: &S)
    where
        S: GatewayStore + McpToolInvocationRepository + Sync,
    {
        use gateway_core::McpToolInvocationBatchQuery;

        let user = store
            .create_identity_user(
                "MCP owner",
                "mcp-owner@example.com",
                "mcp-owner@example.com",
                GlobalRole::User,
                AuthMode::Password,
                UserStatus::Active,
            )
            .await
            .expect("create MCP batch owner");
        let team = store
            .create_team("mcp-batch-owner", "MCP batch owner")
            .await
            .expect("create MCP batch team");
        let start = OffsetDateTime::UNIX_EPOCH + Duration::days(1);
        let end = start + Duration::seconds(10);
        let owners = [
            (None, None),
            (Some(user.user_id), None),
            (None, Some(team.team_id)),
            (Some(user.user_id), Some(team.team_id)),
        ];
        for (owner_index, (user_id, team_id)) in owners.into_iter().enumerate() {
            let id_base = u128::try_from(owner_index).expect("small owner index") * 100;
            let id = |offset| Uuid::from_u128(id_base + offset);
            let fixtures = [
                ("batch-a", start, id(1)),
                ("batch-a", end, id(2)),
                ("batch-a", end, id(3)),
                ("batch-b", end, id(4)),
                ("batch-unrequested", end, id(5)),
                ("batch-a", start - Duration::seconds(1), id(6)),
                ("batch-a", end + Duration::seconds(1), id(7)),
            ];
            for (request_id, occurred_at, invocation_id) in fixtures.into_iter().rev() {
                let mut invocation =
                    build_mcp_tool_invocation(request_id, None, user_id, team_id, occurred_at);
                invocation.mcp_tool_invocation_id = invocation_id;
                invocation.has_payload = false;
                store
                    .insert_mcp_tool_invocation(&invocation, None)
                    .await
                    .expect("insert MCP batch fixture");
            }
        }
        for (owner_index, (user_id, team_id)) in owners.into_iter().enumerate() {
            let id_base = u128::try_from(owner_index).expect("small owner index") * 100;
            let id = |offset| Uuid::from_u128(id_base + offset);
            let query = McpToolInvocationBatchQuery {
                request_ids: &["batch-b", "batch-a", "batch-a"],
                user_id,
                team_id,
                // Both stores compare whole seconds, including both boundary seconds.
                occurred_at_start: start + Duration::milliseconds(900),
                occurred_at_end: end + Duration::milliseconds(100),
                limit: 10,
            };
            let rows = store
                .list_mcp_tool_invocations_by_request_ids(&query)
                .await
                .expect("load ordered exact-owner batch");
            assert_eq!(
                rows.iter()
                    .map(|row| row.mcp_tool_invocation_id)
                    .collect::<Vec<_>>(),
                vec![id(3), id(2), id(1), id(4)],
                "batch order, request filter, owner and time bounds for owner {owner_index}",
            );
            assert!(
                rows.iter()
                    .all(|row| row.user_id == user_id && row.team_id == team_id),
                "NULL owner fields must not act as wildcards",
            );

            let limited = store
                .list_mcp_tool_invocations_by_request_ids(&McpToolInvocationBatchQuery {
                    limit: 2,
                    ..query
                })
                .await
                .expect("load capped batch");
            assert_eq!(
                limited
                    .iter()
                    .map(|row| row.mcp_tool_invocation_id)
                    .collect::<Vec<_>>(),
                vec![id(3), id(2)],
                "limit must apply after ordering and owner filtering",
            );
            let empty = store
                .list_mcp_tool_invocations_by_request_ids(&McpToolInvocationBatchQuery {
                    request_ids: &[],
                    ..query
                })
                .await
                .expect("load empty request set");
            assert!(empty.is_empty());
            let zero_limit = store
                .list_mcp_tool_invocations_by_request_ids(&McpToolInvocationBatchQuery {
                    limit: 0,
                    ..query
                })
                .await
                .expect("load zero-limit batch");
            assert!(zero_limit.is_empty());
        }
    }

    /// Ownership survives create, settings saves and transfers, and a write that
    /// changes nothing reports no previous record.
    async fn exercise_mcp_server_ownership_repository<S>(store: &S)
    where
        S: GatewayStore
            + McpRegistryRepository
            + gateway_core::McpAccessRepository
            + gateway_core::McpUpstreamCredentialRepository
            + Sync,
    {
        use gateway_core::{
            McpServerOwnership, McpServerVisibility, TransferExternalMcpServerOwnershipRecord,
        };

        let now = OffsetDateTime::now_utc();
        let team = store
            .create_team("mcp-owners", "MCP Owners")
            .await
            .expect("create team");
        let owned = McpServerOwnership::team(team.team_id, Some("#mcp-owners".to_string()));
        let server = store
            .create_external_mcp_server(&NewExternalMcpServerRecord {
                approve_tool_changes: false,
                server_key: "team-docs".to_string(),
                display_name: "Team Docs".to_string(),
                description: None,
                transport: ExternalMcpTransport::StreamableHttp,
                server_url: "https://docs.example.com/mcp".to_string(),
                auth_mode: ExternalMcpAuthMode::None,
                auth_config: Map::new(),
                timeout_ms: 30_000,
                ownership: owned.clone(),
                created_at: now,
            })
            .await
            .expect("create team-owned MCP server");
        // The owner filter runs in the query: the team's servers, or the
        // platform's for `None`.
        let owned_by =
            |owner_team_id| store.list_external_mcp_servers_owned_by(owner_team_id, true);
        assert_eq!(
            owned_by(Some(team.team_id))
                .await
                .expect("team's servers")
                .iter()
                .map(|server| server.mcp_server_id)
                .collect::<Vec<_>>(),
            vec![server.mcp_server_id]
        );
        assert!(
            owned_by(None)
                .await
                .expect("platform's servers")
                .iter()
                .all(|listed| listed.mcp_server_id != server.mcp_server_id)
        );
        assert_eq!(
            store
                .list_external_mcp_servers_by_ids(&[server.mcp_server_id, Uuid::new_v4()])
                .await
                .expect("servers by ID")
                .iter()
                .map(|listed| listed.mcp_server_id)
                .collect::<Vec<_>>(),
            vec![server.mcp_server_id]
        );
        // A team admin's registry, filtered in the query: the team's own server,
        // which is team-only, is visible to that team and no other.
        let visible_to = |team_id| store.list_external_mcp_servers_visible_to_team(team_id, true);
        assert!(
            visible_to(team.team_id)
                .await
                .expect("own team")
                .iter()
                .any(|listed| listed.mcp_server_id == server.mcp_server_id)
        );
        assert!(
            !visible_to(Uuid::new_v4())
                .await
                .expect("another team")
                .iter()
                .any(|listed| listed.mcp_server_id == server.mcp_server_id)
        );
        assert!(
            store
                .list_external_mcp_servers_by_ids(&[])
                .await
                .expect("no IDs")
                .is_empty()
        );
        assert!(
            owned_by(Some(Uuid::new_v4()))
                .await
                .expect("unknown team")
                .is_empty()
        );
        assert_eq!(server.ownership, owned);
        // Both backends refuse a platform-owned server that is team-only.
        assert!(
            store
                .create_external_mcp_server(&NewExternalMcpServerRecord {
                    approve_tool_changes: false,
                    server_key: "orphan".to_string(),
                    display_name: "Orphan".to_string(),
                    description: None,
                    transport: ExternalMcpTransport::StreamableHttp,
                    server_url: "https://orphan.example.com/mcp".to_string(),
                    auth_mode: ExternalMcpAuthMode::None,
                    auth_config: Map::new(),
                    timeout_ms: 30_000,
                    ownership: McpServerOwnership {
                        owner_team_id: None,
                        owner_contact: None,
                        visibility: McpServerVisibility::Team,
                    },
                    created_at: now,
                })
                .await
                .is_err()
        );
        let listed = store
            .list_external_mcp_servers(true)
            .await
            .expect("list MCP servers");
        assert_eq!(listed[0].ownership, owned);

        let settings = |owner_contact: Option<&str>, visibility, expected_visibility| {
            UpdateExternalMcpServerRecord {
                approve_tool_changes: false,
                vouch_for_destinations: false,
                mcp_server_id: server.mcp_server_id,
                display_name: server.display_name.clone(),
                description: None,
                server_url: server.server_url.clone(),
                auth_mode: ExternalMcpAuthMode::None,
                auth_config: Map::new(),
                timeout_ms: 30_000,
                owner_contact: Some(owner_contact.map(str::to_string)),
                visibility,
                expected_owner_team_id: Some(team.team_id),
                expected_visibility,
                retarget_owner_credentials_only: false,
                expected_server: None,
                updated_at: now + Duration::seconds(1),
            }
        };
        let published = store
            .update_external_mcp_server(&settings(
                Some("docs@example.com"),
                McpServerVisibility::Organisation,
                McpServerVisibility::Team,
            ))
            .await
            .expect("publish server");
        assert_eq!(
            published
                .previous
                .expect("publishing is a change")
                .ownership,
            owned
        );
        assert_eq!(
            published.current.ownership.visibility,
            McpServerVisibility::Organisation
        );
        assert_eq!(
            published.current.ownership.owner_contact.as_deref(),
            Some("docs@example.com")
        );
        // The owning team is not part of a settings save.
        assert_eq!(
            published.current.ownership.owner_team_id,
            Some(team.team_id)
        );
        let resaved = store
            .update_external_mcp_server(&settings(
                Some("docs@example.com"),
                McpServerVisibility::Organisation,
                McpServerVisibility::Organisation,
            ))
            .await
            .expect("resave server");
        assert!(resaved.previous.is_none());
        // A save authorized against another owner is rejected under the write lock.
        // Changing the auth settings drops a dynamically registered OAuth
        // client, so it is never reused against new endpoints.
        store
            .insert_mcp_oauth_client_if_absent(
                &gateway_core::McpOauthClientRecord {
                    mcp_server_id: server.mcp_server_id,
                    issuer: "https://auth.example.com".to_string(),
                    redirect_uri: "https://gateway.example.com/callback".to_string(),
                    client_id: "dynamic-client".to_string(),
                    token_endpoint_auth_method: "none".to_string(),
                    secret_ciphertext: None,
                    secret_nonce: None,
                    secret_key_id: None,
                    client_secret_expires_at: None,
                    created_at: now,
                    updated_at: now,
                },
                None,
            )
            .await
            .expect("store OAuth client");
        // Users' OAuth tokens are revoked with it; other credentials stand.
        let oauth_user = store
            .create_identity_user(
                "OAuth user",
                "mcp-oauth-user@example.com",
                "mcp-oauth-user@example.com",
                GlobalRole::User,
                AuthMode::Password,
                UserStatus::Active,
            )
            .await
            .expect("OAuth user");
        let binding = |owner_scope_kind,
                       owner_user_id: Option<Uuid>,
                       owner_team_id: Option<Uuid>,
                       material_kind| {
            UpsertMcpUpstreamCredentialBindingRecord {
                credential_binding_id: None,
                mcp_server_id: server.mcp_server_id,
                owner_scope_kind,
                owner_scope_key: format!(
                    "mcp_credential:v1:{}:{}",
                    if owner_user_id.is_some() {
                        "user"
                    } else {
                        "team"
                    },
                    owner_user_id.or(owner_team_id).unwrap_or_default()
                ),
                owner_user_id,
                owner_team_id,
                owner_service_account_id: None,
                material_kind,
                header_name: None,
                storage_kind: McpUpstreamSecretStorageKind::EncryptedBlob,
                secret_ciphertext: Some("ciphertext".to_string()),
                secret_nonce: Some("nonce".to_string()),
                secret_key_id: Some("key".to_string()),
                secret_ref: None,
                expires_at: None,
                metadata: Map::new(),
                updated_at: now,
                expected_server: None,
                expected_replaced: None,
            }
        };
        store
            .upsert_mcp_upstream_credential_binding(&binding(
                McpUpstreamCredentialOwnerScopeKind::User,
                Some(oauth_user.user_id),
                None,
                McpUpstreamCredentialMaterialKind::OauthTokens,
            ))
            .await
            .expect("user OAuth tokens");
        let (team_binding, _) = store
            .upsert_mcp_upstream_credential_binding(&binding(
                McpUpstreamCredentialOwnerScopeKind::Team,
                None,
                Some(team.team_id),
                McpUpstreamCredentialMaterialKind::BearerToken,
            ))
            .await
            .expect("team bearer token");
        let mut retargeted = settings(
            Some("docs@example.com"),
            McpServerVisibility::Organisation,
            McpServerVisibility::Organisation,
        );
        retargeted.auth_config = Map::from_iter([(
            "token_endpoint".to_string(),
            json!("https://new.example.com/token"),
        )]);
        let retarget = store
            .update_external_mcp_server(&retargeted)
            .await
            .expect("change auth settings");
        // The revoked OAuth bindings are returned, so each revoke is audited.
        assert_eq!(
            retarget
                .revoked_oauth_bindings
                .iter()
                .map(|binding| (binding.material_kind, binding.revoked_at.is_some()))
                .collect::<Vec<_>>(),
            vec![(McpUpstreamCredentialMaterialKind::OauthTokens, true)]
        );
        assert!(
            store
                .get_mcp_oauth_client(server.mcp_server_id)
                .await
                .expect("load OAuth client")
                .is_none()
        );
        let active = store
            .list_mcp_upstream_credential_bindings(Some(server.mcp_server_id), None, None, false)
            .await
            .expect("active bindings");
        assert_eq!(
            active
                .iter()
                .map(|binding| binding.material_kind)
                .collect::<Vec<_>>(),
            vec![McpUpstreamCredentialMaterialKind::BearerToken],
            "only the OAuth tokens are revoked"
        );
        store
            .revoke_mcp_upstream_credential_binding(team_binding.credential_binding_id, now)
            .await
            .expect("revoke team bearer token");
        // Restore the settings the rest of this test expects.
        store
            .update_external_mcp_server(&settings(
                Some("docs@example.com"),
                McpServerVisibility::Organisation,
                McpServerVisibility::Organisation,
            ))
            .await
            .expect("restore settings");
        // A save authorized against an older visibility is rejected too, so it
        // cannot republish a server another request narrowed.
        let narrowed_view = settings(
            Some("docs@example.com"),
            McpServerVisibility::Organisation,
            McpServerVisibility::Team,
        );
        assert!(matches!(
            store.update_external_mcp_server(&narrowed_view).await,
            Err(StoreError::Conflict(_))
        ));
        let mut stale = settings(
            Some("docs@example.com"),
            McpServerVisibility::Organisation,
            McpServerVisibility::Organisation,
        );
        stale.expected_owner_team_id = None;
        stale.display_name = "Renamed".to_string();
        assert!(matches!(
            store.update_external_mcp_server(&stale).await,
            Err(StoreError::Conflict(_))
        ));

        let transfer = TransferExternalMcpServerOwnershipRecord {
            mcp_server_id: server.mcp_server_id,
            ownership: McpServerOwnership::default(),
            expected_ownership: None,
            updated_at: now + Duration::seconds(2),
            require_no_stranded_access: false,
        };
        let taken_over = store
            .transfer_external_mcp_server_ownership(&transfer)
            .await
            .expect("take over server");
        assert_eq!(
            taken_over
                .previous
                .as_ref()
                .expect("a transfer is a change")
                .ownership
                .owner_team_id,
            Some(team.team_id)
        );
        assert_eq!(taken_over.current.ownership, McpServerOwnership::default());
        // The team may have set its destinations, so the takeover keeps them
        // unvouched until a platform admin saves the settings.
        assert!(taken_over.current.team_destinations);
        assert!(taken_over.current.guards_destinations());
        let mut unvouched = settings(
            Some("docs@example.com"),
            McpServerVisibility::Organisation,
            McpServerVisibility::Organisation,
        );
        unvouched.expected_owner_team_id = None;
        unvouched.owner_contact = None;
        unvouched.display_name = taken_over.current.display_name.clone();
        unvouched.description = taken_over.current.description.clone();
        unvouched.server_url = taken_over.current.server_url.clone();
        unvouched.auth_mode = taken_over.current.auth_mode;
        unvouched.auth_config = taken_over.current.auth_config.clone();
        unvouched.timeout_ms = taken_over.current.timeout_ms;
        assert!(
            store
                .update_external_mcp_server(&unvouched)
                .await
                .expect("unchanged save")
                .previous
                .is_none(),
            "a save that does not vouch changes nothing"
        );
        let vouched = store
            .update_external_mcp_server(&UpdateExternalMcpServerRecord {
                vouch_for_destinations: true,
                ..unvouched.clone()
            })
            .await
            .expect("vouching save");
        assert!(
            vouched
                .previous
                .expect("vouching is a change")
                .team_destinations
        );
        assert!(!vouched.current.team_destinations);
        assert!(!vouched.current.guards_destinations());
        assert!(
            store
                .transfer_external_mcp_server_ownership(&transfer)
                .await
                .expect("repeat transfer")
                .previous
                .is_none()
        );
        assert_eq!(
            store
                .get_external_mcp_server(server.mcp_server_id)
                .await
                .expect("load server")
                .expect("server exists")
                .ownership,
            McpServerOwnership::default()
        );
        // A conditional transfer against a stale ownership is a conflict.
        assert!(matches!(
            store
                .transfer_external_mcp_server_ownership(&TransferExternalMcpServerOwnershipRecord {
                    mcp_server_id: server.mcp_server_id,
                    ownership: owned.clone(),
                    expected_ownership: Some(owned.clone()),
                    updated_at: now + Duration::seconds(2),
                    require_no_stranded_access: false,
                })
                .await,
            Err(StoreError::Conflict(_))
        ));

        let run = ExternalMcpDiscoveryRunRecord {
            expected_status_revision: None,
            discovery_run_id: Uuid::new_v4(),
            mcp_server_id: server.mcp_server_id,
            status: ExternalMcpDiscoveryStatus::Success,
            started_at: now,
            finished_at: now,
            discovered_tool_count: 1,
            active_tool_count: 1,
            schema_set_hash: None,
            error_summary: None,
            details: Map::new(),
            expected_server: None,
        };
        let tools = store
            .record_external_mcp_discovery_success(
                &run,
                &[UpsertExternalMcpToolRecord {
                    mcp_server_id: server.mcp_server_id,
                    upstream_name: "search".to_string(),
                    display_name: "search".to_string(),
                    description: None,
                    input_schema: json!({"type": "object"}),
                    metadata: gateway_core::McpToolMetadata::default(),
                    schema_hash: "hash".to_string(),
                }],
            )
            .await
            .expect("discover tool");
        let tool = store
            .get_external_mcp_tool(tools[0].mcp_tool_id)
            .await
            .expect("load tool")
            .expect("tool exists");
        assert_eq!(tool.mcp_server_id, server.mcp_server_id);
        assert!(
            store
                .get_external_mcp_tool(Uuid::new_v4())
                .await
                .expect("load missing tool")
                .is_none()
        );

        // Server- and team-scoped lookups used by the ownership checks.
        let toolset = store
            .create_mcp_toolset(&gateway_core::NewMcpToolsetRecord {
                toolset_key: "team-docs-set".to_string(),
                display_name: "Team docs".to_string(),
                description: None,
                created_at: now,
            })
            .await
            .expect("create tool set");
        store
            .replace_mcp_toolset_tools(toolset.toolset_id, &[tool.mcp_tool_id], now)
            .await
            .expect("add tool to set");
        // A disabled tool set exposes nothing, so only active sets count.
        let disabled = store
            .create_mcp_toolset(&gateway_core::NewMcpToolsetRecord {
                toolset_key: "aaa-disabled-set".to_string(),
                display_name: "Disabled".to_string(),
                description: None,
                created_at: now,
            })
            .await
            .expect("create disabled tool set");
        store
            .replace_mcp_toolset_tools(disabled.toolset_id, &[tool.mcp_tool_id], now)
            .await
            .expect("add tool to disabled set");
        store
            .disable_mcp_toolset(disabled.toolset_id, now)
            .await
            .expect("disable tool set");
        assert_eq!(
            store
                .first_active_mcp_toolset_key_for_server(server.mcp_server_id)
                .await
                .expect("tool sets for server")
                .as_deref(),
            Some("team-docs-set")
        );
        let grant = |subject_id| gateway_core::UpsertMcpToolGrantRecord {
            subject_kind: gateway_core::McpToolGrantSubjectKind::Team,
            subject_id,
            target_kind: gateway_core::McpToolGrantTargetKind::Tool,
            target_id: tool.mcp_tool_id,
            updated_at: now,
            expected_server: None,
            expected_subject_team: None,
        };
        let revoked_subject = Uuid::new_v4();
        store
            .upsert_mcp_tool_grant(&grant(team.team_id))
            .await
            .expect("grant team");
        store
            .upsert_mcp_tool_grant(&grant(revoked_subject))
            .await
            .expect("grant other subject");
        store
            .revoke_mcp_tool_grant(
                gateway_core::McpToolGrantSubjectKind::Team,
                revoked_subject,
                gateway_core::McpToolGrantTargetKind::Tool,
                tool.mcp_tool_id,
                now,
            )
            .await
            .expect("revoke grant");
        // Only the team's own grant is active; the revoked one is not counted.
        let outside =
            |team_id| store.count_mcp_tool_grants_outside_team(server.mcp_server_id, team_id);
        assert_eq!(outside(team.team_id).await.expect("count inside"), 0);
        assert_eq!(
            outside(Uuid::new_v4())
                .await
                .expect("count for another team"),
            1
        );
        exercise_mcp_grant_subject_teams(store, &tool, team.team_id).await;
        // The server is platform-owned after the takeover above, so the team owns
        // nothing until it is moved back.
        assert!(
            store
                .list_mcp_tool_grants_for_owner_team(team.team_id, None, None)
                .await
                .expect("team grants")
                .is_empty()
        );
        store
            .transfer_external_mcp_server_ownership(&TransferExternalMcpServerOwnershipRecord {
                mcp_server_id: server.mcp_server_id,
                ownership: owned.clone(),
                expected_ownership: None,
                updated_at: now + Duration::seconds(3),
                require_no_stranded_access: true,
            })
            .await
            .map(|_| ())
            .expect_err("a tool set and outside grants would be stranded");
        assert_eq!(
            store
                .get_external_mcp_server(server.mcp_server_id)
                .await
                .expect("reload")
                .expect("server")
                .ownership
                .owner_team_id,
            None,
            "a refused narrowing writes nothing"
        );
        store
            .transfer_external_mcp_server_ownership(&TransferExternalMcpServerOwnershipRecord {
                mcp_server_id: server.mcp_server_id,
                ownership: owned.clone(),
                expected_ownership: None,
                updated_at: now + Duration::seconds(3),
                require_no_stranded_access: false,
            })
            .await
            .expect("move back to the team");
        // A narrowing saved with the settings is checked in the same write: a
        // refused one saves neither the visibility nor the other settings.
        let published = McpServerOwnership {
            visibility: McpServerVisibility::Organisation,
            ..owned.clone()
        };
        store
            .transfer_external_mcp_server_ownership(&TransferExternalMcpServerOwnershipRecord {
                mcp_server_id: server.mcp_server_id,
                ownership: published.clone(),
                expected_ownership: None,
                updated_at: now + Duration::seconds(3),
                require_no_stranded_access: false,
            })
            .await
            .expect("publish to the organisation");
        let mut narrowing = settings(
            Some("#mcp-owners"),
            McpServerVisibility::Team,
            McpServerVisibility::Organisation,
        );
        narrowing.display_name = "Narrowed Docs".to_string();
        assert!(matches!(
            store.update_external_mcp_server(&narrowing).await,
            Err(StoreError::Conflict(_))
        ));
        let unchanged = store
            .get_external_mcp_server(server.mcp_server_id)
            .await
            .expect("reload")
            .expect("server");
        assert_eq!(
            unchanged.ownership, published,
            "a refused save writes nothing"
        );
        assert_eq!(unchanged.display_name, server.display_name);
        store
            .transfer_external_mcp_server_ownership(&TransferExternalMcpServerOwnershipRecord {
                mcp_server_id: server.mcp_server_id,
                ownership: owned.clone(),
                expected_ownership: None,
                updated_at: now + Duration::seconds(3),
                require_no_stranded_access: false,
            })
            .await
            .expect("limit to the team again");
        // A disable checked against a former owner is a conflict, and changes nothing.
        assert!(matches!(
            store
                .disable_external_mcp_server_for_owner(server.mcp_server_id, None, now)
                .await,
            Err(StoreError::Conflict(_))
        ));
        let (current, disabled) = store
            .disable_external_mcp_server_for_owner(server.mcp_server_id, Some(team.team_id), now)
            .await
            .expect("disable as the owner");
        assert!(disabled);
        assert_eq!(current.status, ExternalMcpServerStatus::Disabled);
        // A disabled server's tool set and grants reach no one, so narrowing it
        // strands nothing.
        assert_eq!(
            store
                .first_active_mcp_toolset_key_for_server(server.mcp_server_id)
                .await
                .expect("tool set lookup"),
            None
        );
        for (ownership, require_no_stranded_access) in
            [(published.clone(), false), (owned.clone(), true)]
        {
            store
                .transfer_external_mcp_server_ownership(&TransferExternalMcpServerOwnershipRecord {
                    mcp_server_id: server.mcp_server_id,
                    ownership,
                    expected_ownership: None,
                    updated_at: now + Duration::seconds(3),
                    require_no_stranded_access,
                })
                .await
                .expect("move the disabled server");
        }
        // Revoked grants are listed too, as the unscoped grant list does: the
        // Subject filters run in the query: only the team's own grant.
        let team_grants = store
            .list_mcp_tool_grants_for_owner_team(
                team.team_id,
                Some(gateway_core::McpToolGrantSubjectKind::Team),
                Some(team.team_id),
            )
            .await
            .expect("filtered team grants");
        assert_eq!(team_grants.len(), 1);
        assert_eq!(team_grants[0].subject_id, team.team_id);
        // two above and the twelve the subject-team check revoked.
        assert_eq!(
            store
                .list_mcp_tool_grants_for_owner_team(team.team_id, None, None)
                .await
                .expect("team grants")
                .len(),
            14
        );

        exercise_mcp_ownership_guards(
            store,
            &server,
            tool.mcp_tool_id,
            team.team_id,
            toolset.toolset_id,
        )
        .await;
        exercise_mcp_settings_under_lock(store, server.mcp_server_id).await;
        exercise_mcp_visibility_rule(store, team.team_id).await;
        exercise_mcp_owner_checked_enable(store, server.mcp_server_id).await;
    }

    /// An enable names the owner it was authorized against, as a disable does,
    /// and moves the status revision only when it reactivates the server.
    async fn exercise_mcp_owner_checked_enable<S>(store: &S, mcp_server_id: Uuid)
    where
        S: McpRegistryRepository + Sync,
    {
        let now = OffsetDateTime::now_utc();
        let owner = store
            .get_external_mcp_server(mcp_server_id)
            .await
            .expect("load")
            .expect("server")
            .ownership
            .owner_team_id;
        store
            .disable_external_mcp_server_for_owner(mcp_server_id, owner, now)
            .await
            .expect("disable as the owner");
        let revision = store
            .external_mcp_server_status_revision(mcp_server_id)
            .await
            .expect("revision");

        // A team that does not own the server is refused, and nothing changes.
        assert!(matches!(
            store
                .enable_external_mcp_server_for_owner(mcp_server_id, Some(Uuid::new_v4()), now)
                .await,
            Err(StoreError::Conflict(_))
        ));
        let refused = store
            .get_external_mcp_server(mcp_server_id)
            .await
            .expect("reload")
            .expect("server");
        assert_eq!(refused.status, ExternalMcpServerStatus::Disabled);
        assert_eq!(
            store
                .external_mcp_server_status_revision(mcp_server_id)
                .await
                .expect("revision"),
            revision,
            "a refused enable writes nothing"
        );

        let (enabled, changed) = store
            .enable_external_mcp_server_for_owner(mcp_server_id, owner, now)
            .await
            .expect("enable as the owner");
        assert!(changed);
        assert_eq!(enabled.status, ExternalMcpServerStatus::Active);
        assert_eq!(enabled.last_discovery_status, None);
        assert_eq!(
            store
                .external_mcp_server_status_revision(mcp_server_id)
                .await
                .expect("revision"),
            revision + 1
        );
        // Enabling an active server is not a transition.
        let (_, changed) = store
            .enable_external_mcp_server_for_owner(mcp_server_id, owner, now)
            .await
            .expect("enable again");
        assert!(!changed);
    }

    /// The store's hidden-server queries are the SQL form of
    /// `McpServerOwnership::is_reachable_from`, and must agree with it for
    /// every visibility, owner and caller team.
    async fn exercise_mcp_visibility_rule<S>(store: &S, team_id: Uuid)
    where
        S: McpRegistryRepository + gateway_core::McpAccessRepository + Sync,
    {
        use gateway_core::{McpServerOwnership, McpServerVisibility};

        let now = OffsetDateTime::now_utc();
        let other_team = Uuid::new_v4();
        let ownerships = [
            McpServerOwnership::default(),
            McpServerOwnership {
                visibility: McpServerVisibility::Organisation,
                ..McpServerOwnership::team(team_id, None)
            },
            McpServerOwnership::team(team_id, None),
        ];
        let mut servers = Vec::new();
        for (index, ownership) in ownerships.into_iter().enumerate() {
            let server = store
                .create_external_mcp_server(&NewExternalMcpServerRecord {
                    approve_tool_changes: false,
                    server_key: format!("visibility-rule-{index}"),
                    display_name: format!("Visibility rule {index}"),
                    description: None,
                    transport: ExternalMcpTransport::StreamableHttp,
                    server_url: format!("https://rule-{index}.example.com/mcp"),
                    auth_mode: ExternalMcpAuthMode::None,
                    auth_config: Map::new(),
                    timeout_ms: 30_000,
                    ownership,
                    created_at: now,
                })
                .await
                .expect("server");
            servers.push(server);
        }
        // The ownership-only read matches the full records.
        let ids: Vec<Uuid> = servers.iter().map(|server| server.mcp_server_id).collect();
        let mut ownerships = store
            .list_mcp_server_ownerships(&ids)
            .await
            .expect("ownerships");
        ownerships.sort_by_key(|(mcp_server_id, _)| *mcp_server_id);
        let mut expected: Vec<_> = servers
            .iter()
            .map(|server| (server.mcp_server_id, server.ownership.clone()))
            .collect();
        expected.sort_by_key(|(mcp_server_id, _)| *mcp_server_id);
        assert_eq!(ownerships, expected);
        assert!(
            store
                .list_mcp_server_ownerships(&[])
                .await
                .expect("no IDs")
                .is_empty()
        );
        // A team admin's registry lists each server it reaches exactly once,
        // in key order: the team's own published server is in both branches
        // of the query.
        for caller_team in [team_id, other_team] {
            let listed: Vec<_> = store
                .list_external_mcp_servers_visible_to_team(caller_team, true)
                .await
                .expect("visible to team")
                .into_iter()
                .filter(|listed| {
                    servers
                        .iter()
                        .any(|server| server.mcp_server_id == listed.mcp_server_id)
                })
                .map(|listed| listed.server_key)
                .collect();
            let expected: Vec<_> = servers
                .iter()
                .filter(|server| server.ownership.is_reachable_from(Some(caller_team)))
                .map(|server| server.server_key.clone())
                .collect();
            assert_eq!(listed, expected, "for {caller_team}");
        }
        for caller_team in [None, Some(team_id), Some(other_team)] {
            let outside = store
                .list_team_only_mcp_server_ids_outside(caller_team)
                .await
                .expect("hidden servers");
            let hidden_among = store
                .list_mcp_server_ids_hidden_from(&ids, caller_team)
                .await
                .expect("hidden among servers");
            for server in &servers {
                let reachable = server.ownership.is_reachable_from(caller_team);
                let hidden = store
                    .is_mcp_server_hidden_from(server.mcp_server_id, caller_team)
                    .await
                    .expect("hidden lookup");
                assert_eq!(
                    hidden, !reachable,
                    "{:?} for {caller_team:?}",
                    server.ownership
                );
                assert_eq!(
                    outside.contains(&server.mcp_server_id),
                    !reachable,
                    "{:?} for {caller_team:?}",
                    server.ownership
                );
                assert_eq!(
                    hidden_among.contains(&server.mcp_server_id),
                    !reachable,
                    "{:?} for {caller_team:?}",
                    server.ownership
                );
            }
        }
    }

    /// Settings saves resolve what they depend on under the write lock: an
    /// omitted contact, and the credentials a team admin's retarget would carry.
    async fn exercise_mcp_settings_under_lock<S>(store: &S, mcp_server_id: Uuid)
    where
        S: GatewayStore
            + McpRegistryRepository
            + gateway_core::McpUpstreamCredentialRepository
            + Sync,
    {
        let now = OffsetDateTime::now_utc();
        let server = store
            .get_external_mcp_server(mcp_server_id)
            .await
            .expect("load server")
            .expect("server exists");
        let save = |server_url: &str, owner_contact, retarget| UpdateExternalMcpServerRecord {
            approve_tool_changes: false,
            vouch_for_destinations: false,
            mcp_server_id,
            display_name: server.display_name.clone(),
            description: server.description.clone(),
            server_url: server_url.to_string(),
            auth_mode: server.auth_mode,
            auth_config: server.auth_config.clone(),
            timeout_ms: server.timeout_ms,
            owner_contact,
            visibility: server.ownership.visibility,
            retarget_owner_credentials_only: retarget,
            expected_server: None,
            expected_owner_team_id: server.ownership.owner_team_id,
            expected_visibility: server.ownership.visibility,
            updated_at: now,
        };

        // A discovery result authorized against another owner is not stored.
        let stale_owner = gateway_core::McpServerOwnershipGuard {
            owner_team_id: Some(Uuid::new_v4()),
            ..gateway_core::McpServerOwnershipGuard::of(&server)
        };
        assert!(matches!(
            store
                .record_external_mcp_discovery_failure(&ExternalMcpDiscoveryRunRecord {
                    expected_status_revision: None,
                    discovery_run_id: Uuid::new_v4(),
                    mcp_server_id,
                    status: ExternalMcpDiscoveryStatus::Failed,
                    started_at: now,
                    finished_at: now,
                    discovered_tool_count: 0,
                    active_tool_count: 0,
                    schema_set_hash: None,
                    error_summary: Some("stale".to_string()),
                    details: Map::new(),
                    expected_server: Some(stale_owner),
                })
                .await,
            Err(StoreError::Conflict(_))
        ));
        assert_ne!(
            store
                .get_external_mcp_server(mcp_server_id)
                .await
                .expect("reload")
                .expect("server")
                .last_error_summary
                .as_deref(),
            Some("stale"),
            "a refused run writes nothing"
        );

        // Guarded discoveries of one server can run together: each locks the
        // server before checking its guard, so neither waits on the other's
        // share lock and none deadlocks. This server is disabled, so the
        // successful runs are refused as stale and only the failures land;
        // `tests::mcp_discovery_commits` lands concurrent successes on an
        // active server.
        let run = |status, error: Option<&str>| ExternalMcpDiscoveryRunRecord {
            expected_status_revision: None,
            discovery_run_id: Uuid::new_v4(),
            mcp_server_id,
            status,
            started_at: now,
            finished_at: now,
            discovered_tool_count: 0,
            active_tool_count: 0,
            schema_set_hash: None,
            error_summary: error.map(str::to_string),
            details: Map::new(),
            expected_server: Some(gateway_core::McpServerOwnershipGuard::of(&server)),
        };
        for _ in 0..4 {
            let (first, second, failed) = (
                run(ExternalMcpDiscoveryStatus::Success, None),
                run(ExternalMcpDiscoveryStatus::Success, None),
                run(ExternalMcpDiscoveryStatus::Failed, Some("overlapping")),
            );
            let (first, second, failure) = tokio::join!(
                store.record_external_mcp_discovery_success(&first, &[]),
                store.record_external_mcp_discovery_success(&second, &[]),
                store.record_external_mcp_discovery_failure(&failed),
            );
            assert!(matches!(first, Err(StoreError::Conflict(_))), "{first:?}");
            assert!(matches!(second, Err(StoreError::Conflict(_))), "{second:?}");
            failure.expect("concurrent failed discovery");
        }

        // Another request changed the contact; a save that omits it keeps that.
        store
            .update_external_mcp_server(&save(
                &server.server_url,
                Some(Some("#docs-oncall".to_string())),
                false,
            ))
            .await
            .expect("change contact");
        let renamed = store
            .update_external_mcp_server(&UpdateExternalMcpServerRecord {
                display_name: "Renamed docs".to_string(),
                ..save(&server.server_url, None, false)
            })
            .await
            .expect("save without a contact");
        assert_eq!(
            renamed.current.ownership.owner_contact.as_deref(),
            Some("#docs-oncall")
        );

        // A user's credential would follow the server to its new URL, so a team
        // admin's retarget is refused under the lock while it is active.
        let user = store
            .create_identity_user(
                "Retarget user",
                "mcp-retarget-user@example.com",
                "mcp-retarget-user@example.com",
                GlobalRole::User,
                AuthMode::Password,
                UserStatus::Active,
            )
            .await
            .expect("user");
        let (user_binding, _) = store
            .upsert_mcp_upstream_credential_binding(&UpsertMcpUpstreamCredentialBindingRecord {
                credential_binding_id: None,
                mcp_server_id,
                owner_scope_kind: McpUpstreamCredentialOwnerScopeKind::User,
                owner_scope_key: format!("mcp_credential:v1:user:{}", user.user_id),
                owner_user_id: Some(user.user_id),
                owner_team_id: None,
                owner_service_account_id: None,
                material_kind: McpUpstreamCredentialMaterialKind::BearerToken,
                header_name: None,
                storage_kind: McpUpstreamSecretStorageKind::EncryptedBlob,
                secret_ciphertext: Some("ciphertext".to_string()),
                secret_nonce: Some("nonce".to_string()),
                secret_key_id: Some("key".to_string()),
                secret_ref: None,
                expires_at: None,
                metadata: Map::new(),
                updated_at: now,
                expected_server: None,
                expected_replaced: None,
            })
            .await
            .expect("user binding");
        let moved = "https://moved.example.com/mcp";
        assert!(matches!(
            store
                .update_external_mcp_server(&save(moved, None, true))
                .await,
            Err(StoreError::Conflict(_))
        ));
        store
            .revoke_mcp_upstream_credential_binding(user_binding.credential_binding_id, now)
            .await
            .expect("revoke user binding");
        // Credentials the gateway could no longer send do not block it: an
        // expired one, and OAuth tokens, which the retarget itself revokes.
        let user_credential =
            |user_id: Uuid, material_kind, expires_at| UpsertMcpUpstreamCredentialBindingRecord {
                credential_binding_id: None,
                mcp_server_id,
                owner_scope_kind: McpUpstreamCredentialOwnerScopeKind::User,
                owner_scope_key: format!("mcp_credential:v1:user:{user_id}"),
                owner_user_id: Some(user_id),
                owner_team_id: None,
                owner_service_account_id: None,
                material_kind,
                header_name: None,
                storage_kind: McpUpstreamSecretStorageKind::EncryptedBlob,
                secret_ciphertext: Some("ciphertext".to_string()),
                secret_nonce: Some("nonce".to_string()),
                secret_key_id: Some("key".to_string()),
                secret_ref: None,
                expires_at,
                metadata: Map::new(),
                updated_at: now,
                expected_server: None,
                expected_replaced: None,
            };
        store
            .upsert_mcp_upstream_credential_binding(&user_credential(
                user.user_id,
                McpUpstreamCredentialMaterialKind::BearerToken,
                Some(now - Duration::minutes(1)),
            ))
            .await
            .expect("expired user binding");
        let connected = store
            .create_identity_user(
                "Retarget OAuth user",
                "mcp-retarget-oauth@example.com",
                "mcp-retarget-oauth@example.com",
                GlobalRole::User,
                AuthMode::Password,
                UserStatus::Active,
            )
            .await
            .expect("OAuth user");
        store
            .upsert_mcp_upstream_credential_binding(&user_credential(
                connected.user_id,
                McpUpstreamCredentialMaterialKind::OauthTokens,
                None,
            ))
            .await
            .expect("user OAuth tokens");
        let retargeted = store
            .update_external_mcp_server(&save(moved, None, true))
            .await
            .expect("retarget past unusable credentials");
        assert_eq!(retargeted.revoked_oauth_bindings.len(), 1);
        store
            .update_external_mcp_server(&save(&server.server_url, None, true))
            .await
            .expect("retarget back");
        // A save authorized against other auth settings is refused, so a stale
        // form cannot overwrite a newer change.
        let current = store
            .get_external_mcp_server(mcp_server_id)
            .await
            .expect("reload")
            .expect("server");
        let mut stale_settings = current.clone();
        stale_settings.auth_config = Map::from_iter([(
            "client_secret_ref".to_string(),
            json!("env/OCEANS_MCP_REMOVED_SECRET"),
        )]);
        assert!(matches!(
            store
                .update_external_mcp_server(&UpdateExternalMcpServerRecord {
                    expected_server: Some(
                        gateway_core::McpServerOwnershipGuard::of(&current)
                            .with_auth_settings(&stale_settings),
                    ),
                    display_name: "Stale form".to_string(),
                    ..save(&current.server_url, None, false)
                })
                .await,
            Err(StoreError::Conflict(_))
        ));
        // An OAuth flow started now cannot finish once the settings change. A
        // state for settings that have already changed is not stored at all.
        let state_hash = "retarget-state-hash";
        let flow_state = |hash: &str| gateway_core::McpOauthStateRecord {
            state_hash: hash.to_string(),
            user_id: user.user_id,
            mcp_server_id,
            provider_key: "mcp_server".to_string(),
            pkce_verifier: "verifier".to_string(),
            redirect_to: "/admin/account/connections".to_string(),
            resource: current.server_url.clone(),
            scopes: Vec::new(),
            expected_issuer: None,
            issuer_required: false,
            expires_at: now + Duration::minutes(10),
            consumed_at: None,
            created_at: now,
        };
        // A guard read for another server does not cover this one.
        assert!(matches!(
            store
                .create_mcp_oauth_state_guarded(
                    &flow_state("other-server-state-hash"),
                    &gateway_core::McpServerOwnershipGuard {
                        mcp_server_id: Uuid::new_v4(),
                        ..gateway_core::McpServerOwnershipGuard::of(&current)
                    },
                )
                .await,
            Err(StoreError::Conflict(_))
        ));
        assert!(matches!(
            store
                .create_mcp_oauth_state_guarded(
                    &flow_state("stale-state-hash"),
                    &gateway_core::McpServerOwnershipGuard::of(&current)
                        .with_auth_settings(&stale_settings),
                )
                .await,
            Err(StoreError::Conflict(_))
        ));
        assert!(
            !store
                .mcp_oauth_state_exists("stale-state-hash")
                .await
                .expect("state")
        );
        store
            .create_mcp_oauth_state_guarded(
                &flow_state("current-state-hash"),
                &gateway_core::McpServerOwnershipGuard::of(&current).with_auth_settings(&current),
            )
            .await
            .expect("guarded state");
        store
            .create_mcp_oauth_state(&gateway_core::McpOauthStateRecord {
                state_hash: state_hash.to_string(),
                user_id: user.user_id,
                mcp_server_id,
                provider_key: "mcp_server".to_string(),
                pkce_verifier: "verifier".to_string(),
                redirect_to: "/admin/account/connections".to_string(),
                resource: current.server_url.clone(),
                scopes: Vec::new(),
                expected_issuer: None,
                issuer_required: false,
                expires_at: now + Duration::minutes(10),
                consumed_at: None,
                created_at: now,
            })
            .await
            .expect("OAuth state");
        assert!(
            store
                .mcp_oauth_state_exists(state_hash)
                .await
                .expect("state")
        );
        // The team's own encrypted credential may follow it.
        let moved_server = store
            .update_external_mcp_server(&save(moved, None, true))
            .await
            .expect("retarget");
        assert_eq!(moved_server.current.server_url, moved);
        assert!(
            !store
                .mcp_oauth_state_exists(state_hash)
                .await
                .expect("state"),
            "a settings change drops the server's OAuth states"
        );
    }

    /// Resolves each kind of grant subject to its team in one query, as the
    /// narrowing check counts them, then revokes the grants it made.
    async fn exercise_mcp_grant_subject_teams<S>(
        store: &S,
        tool: &gateway_core::ExternalMcpToolRecord,
        team_id: Uuid,
    ) where
        S: GatewayStore + McpRegistryRepository + gateway_core::McpAccessRepository + Sync,
    {
        use gateway_core::{McpToolGrantSubjectKind as Kind, NewApiKeyRecord};

        let now = OffsetDateTime::now_utc();
        let user = |email: &'static str| {
            store.create_identity_user(
                email,
                email,
                email,
                GlobalRole::User,
                AuthMode::Password,
                UserStatus::Active,
            )
        };
        let member = user("mcp-member@example.com").await.expect("member");
        store
            .assign_team_membership(member.user_id, team_id, MembershipRole::Member)
            .await
            .expect("join team");
        let outsider = user("mcp-outsider@example.com").await.expect("outsider");
        let service_account = store
            .create_service_account(team_id, "mcp-bot", "MCP bot", now)
            .await
            .expect("service account");
        let key =
            |public_id: &str, owner_kind, owner_user_id, owner_service_account_id: Option<Uuid>| {
                NewApiKeyRecord {
                    name: public_id.to_string(),
                    public_id: public_id.to_string(),
                    secret_hash: format!("hash-{public_id}"),
                    // Service-account keys must name their models.
                    model_grant_mode: if owner_service_account_id.is_some() {
                        gateway_core::ApiKeyModelGrantMode::Explicit
                    } else {
                        gateway_core::ApiKeyModelGrantMode::All
                    },
                    owner_kind,
                    owner_user_id,
                    owner_team_id: owner_service_account_id.map(|_| team_id),
                    owner_service_account_id,
                    access: Default::default(),
                    created_at: now,
                }
            };
        let member_key = store
            .create_api_key(&key(
                "mcpmember",
                ApiKeyOwnerKind::User,
                Some(member.user_id),
                None,
            ))
            .await
            .expect("member key");
        let service_account_key = store
            .create_api_key(&key(
                "mcpbot",
                ApiKeyOwnerKind::ServiceAccount,
                None,
                Some(service_account.service_account_id),
            ))
            .await
            .expect("service account key");
        let outsider_key = store
            .create_api_key(&key(
                "mcpoutsider",
                ApiKeyOwnerKind::User,
                Some(outsider.user_id),
                None,
            ))
            .await
            .expect("outsider key");
        // A revoked key cannot authenticate, so its grant strands nothing.
        let revoked_key = store
            .create_api_key(&key(
                "mcprevoked",
                ApiKeyOwnerKind::User,
                Some(outsider.user_id),
                None,
            ))
            .await
            .expect("revoked key");
        store
            .revoke_api_key(revoked_key.id, now)
            .await
            .expect("revoke key");
        // A key that cannot call MCP, or this server, holds no access either;
        // one whose list names this server does.
        let server_key = store
            .get_external_mcp_server(tool.mcp_server_id)
            .await
            .expect("load server")
            .expect("server")
            .server_key;
        let scoped_key = |public_id: &'static str, access: gateway_core::ApiKeyAccess| {
            let mut record = key(
                public_id,
                ApiKeyOwnerKind::User,
                Some(outsider.user_id),
                None,
            );
            record.access = access;
            record
        };
        let inference_key = store
            .create_api_key(&scoped_key(
                "mcpinference",
                gateway_core::ApiKeyAccess::new(Some(vec!["inference".to_string()]), None).unwrap(),
            ))
            .await
            .expect("inference key");
        let other_server_key = store
            .create_api_key(&scoped_key(
                "mcpother",
                gateway_core::ApiKeyAccess::new(None, Some(vec!["other-server".to_string()]))
                    .unwrap(),
            ))
            .await
            .expect("other-server key");
        let listed_key = store
            .create_api_key(&scoped_key(
                "mcplisted",
                gateway_core::ApiKeyAccess::new(
                    Some(vec!["mcp:proxy".to_string()]),
                    Some(vec!["other-server".to_string(), server_key.clone()]),
                )
                .unwrap(),
            ))
            .await
            .expect("listed key");
        let subjects = [
            (Kind::ApiKey, inference_key.id),
            (Kind::ApiKey, other_server_key.id),
            (Kind::ApiKey, listed_key.id),
            (Kind::ApiKey, revoked_key.id),
            (Kind::User, member.user_id),
            (Kind::ServiceAccount, service_account.service_account_id),
            (Kind::ApiKey, member_key.id),
            (Kind::ApiKey, service_account_key.id),
            // Outside: a user with no team, and that user's key.
            (Kind::User, outsider.user_id),
            (Kind::ApiKey, outsider_key.id),
            // Gone: a subject that no longer exists holds no access.
            (Kind::User, Uuid::new_v4()),
            (Kind::ApiKey, Uuid::new_v4()),
        ];
        for (subject_kind, subject_id) in subjects {
            store
                .upsert_mcp_tool_grant(&gateway_core::UpsertMcpToolGrantRecord {
                    subject_kind,
                    subject_id,
                    target_kind: gateway_core::McpToolGrantTargetKind::Tool,
                    target_id: tool.mcp_tool_id,
                    updated_at: now,
                    expected_server: None,
                    expected_subject_team: None,
                })
                .await
                .expect("grant subject");
        }
        let outside = store
            .count_mcp_tool_grants_outside_team(tool.mcp_server_id, team_id)
            .await
            .expect("count outside");
        assert_eq!(
            outside, 3,
            "the outsider, their key, and their key listing this server"
        );
        for (subject_kind, subject_id) in subjects {
            store
                .revoke_mcp_tool_grant(
                    subject_kind,
                    subject_id,
                    gateway_core::McpToolGrantTargetKind::Tool,
                    tool.mcp_tool_id,
                    now,
                )
                .await
                .expect("revoke subject grant");
        }

        // A server list matches keys exactly: `_` is not a wildcard, so a key
        // listing `fooxbar` cannot call `foo_bar`.
        let underscored = store
            .create_external_mcp_server(&NewExternalMcpServerRecord {
                approve_tool_changes: false,
                ownership: Default::default(),
                server_key: "foo_bar".to_string(),
                display_name: "Foo bar".to_string(),
                description: None,
                transport: ExternalMcpTransport::StreamableHttp,
                server_url: "https://foo-bar.example.com/mcp".to_string(),
                auth_mode: ExternalMcpAuthMode::None,
                auth_config: Map::new(),
                timeout_ms: 5_000,
                created_at: now,
            })
            .await
            .expect("underscored server");
        let underscored_tool = store
            .record_external_mcp_discovery_success(
                &ExternalMcpDiscoveryRunRecord {
                    expected_status_revision: None,
                    discovery_run_id: Uuid::new_v4(),
                    mcp_server_id: underscored.mcp_server_id,
                    status: ExternalMcpDiscoveryStatus::Success,
                    started_at: now,
                    finished_at: now,
                    discovered_tool_count: 1,
                    active_tool_count: 1,
                    schema_set_hash: None,
                    error_summary: None,
                    details: Map::new(),
                    expected_server: None,
                },
                &[UpsertExternalMcpToolRecord {
                    mcp_server_id: underscored.mcp_server_id,
                    upstream_name: "search".to_string(),
                    display_name: "search".to_string(),
                    description: None,
                    input_schema: json!({"type": "object"}),
                    metadata: gateway_core::McpToolMetadata::default(),
                    schema_hash: "hash".to_string(),
                }],
            )
            .await
            .expect("underscored tool")
            .remove(0);
        let mut listed_key_ids = Vec::new();
        for (public_id, listed, counted) in [
            ("mcpwildcard", "fooxbar", 0_u64),
            ("mcpexact", "foo_bar", 1_u64),
        ] {
            let key = store
                .create_api_key(&scoped_key(
                    public_id,
                    gateway_core::ApiKeyAccess::new(None, Some(vec![listed.to_string()])).unwrap(),
                ))
                .await
                .expect("listed key");
            listed_key_ids.push(key.id);
            store
                .upsert_mcp_tool_grant(&gateway_core::UpsertMcpToolGrantRecord {
                    subject_kind: Kind::ApiKey,
                    subject_id: key.id,
                    target_kind: gateway_core::McpToolGrantTargetKind::Tool,
                    target_id: underscored_tool.mcp_tool_id,
                    updated_at: now,
                    expected_server: None,
                    expected_subject_team: None,
                })
                .await
                .expect("grant");
            assert_eq!(
                store
                    .count_mcp_tool_grants_outside_team(underscored.mcp_server_id, team_id)
                    .await
                    .expect("count"),
                counted,
                "{listed}"
            );
        }
        // Keys read back by ID in one query; unknown IDs are skipped.
        let mut by_ids: Vec<Uuid> = gateway_core::AdminApiKeyRepository::list_api_keys_by_ids(
            store,
            &[listed_key_ids[0], Uuid::new_v4(), listed_key_ids[1]],
        )
        .await
        .expect("keys by ID")
        .into_iter()
        .map(|key| key.id)
        .collect();
        by_ids.sort();
        listed_key_ids.sort();
        assert_eq!(by_ids, listed_key_ids);
        // A disabled service account cannot authenticate, so its grant strands
        // nothing either.
        let other_team = store
            .create_team("mcp-other-team", "MCP Other Team")
            .await
            .expect("other team");
        let disabled = store
            .create_service_account(other_team.team_id, "mcp-disabled-bot", "Disabled bot", now)
            .await
            .expect("service account");
        store
            .disable_service_account(disabled.service_account_id, now)
            .await
            .expect("disable");
        store
            .upsert_mcp_tool_grant(&gateway_core::UpsertMcpToolGrantRecord {
                subject_kind: Kind::ServiceAccount,
                subject_id: disabled.service_account_id,
                target_kind: gateway_core::McpToolGrantTargetKind::Tool,
                target_id: underscored_tool.mcp_tool_id,
                updated_at: now,
                expected_server: None,
                expected_subject_team: None,
            })
            .await
            .expect("grant");
        assert_eq!(
            store
                .count_mcp_tool_grants_outside_team(underscored.mcp_server_id, team_id)
                .await
                .expect("count"),
            1,
            "only the exact key still counts"
        );
        // Nor does an active service account without a budget, whose keys
        // authentication refuses, until it gets one.
        let unfunded = store
            .create_service_account(other_team.team_id, "mcp-unfunded-bot", "Unfunded bot", now)
            .await
            .expect("service account");
        store
            .upsert_mcp_tool_grant(&gateway_core::UpsertMcpToolGrantRecord {
                subject_kind: Kind::ServiceAccount,
                subject_id: unfunded.service_account_id,
                target_kind: gateway_core::McpToolGrantTargetKind::Tool,
                target_id: underscored_tool.mcp_tool_id,
                updated_at: now,
                expected_server: None,
                expected_subject_team: None,
            })
            .await
            .expect("grant");
        let outside =
            || store.count_mcp_tool_grants_outside_team(underscored.mcp_server_id, team_id);
        assert_eq!(
            outside().await.expect("count"),
            1,
            "an unfunded account does not count"
        );
        gateway_core::BudgetRepository::upsert_active_budget(
            store,
            &gateway_core::BudgetScope::ServiceAccount {
                service_account_id: unfunded.service_account_id,
            },
            &gateway_core::BudgetSettings {
                cadence: gateway_core::BudgetCadence::Monthly,
                amount_usd: gateway_core::Money4::from_scaled(10_000),
                hard_limit: true,
                timezone: "UTC".into(),
            },
            now,
        )
        .await
        .expect("budget");
        assert_eq!(
            outside().await.expect("count"),
            2,
            "a funded account counts"
        );
        // A tool waiting for review is not callable, so grants on it strand
        // nothing: turn on approval and discover a changed input schema.
        store
            .update_external_mcp_server(&UpdateExternalMcpServerRecord {
                mcp_server_id: underscored.mcp_server_id,
                display_name: underscored.display_name.clone(),
                description: underscored.description.clone(),
                server_url: underscored.server_url.clone(),
                auth_mode: underscored.auth_mode,
                auth_config: underscored.auth_config.clone(),
                timeout_ms: underscored.timeout_ms,
                owner_contact: None,
                visibility: underscored.ownership.visibility,
                retarget_owner_credentials_only: false,
                expected_server: None,
                expected_owner_team_id: underscored.ownership.owner_team_id,
                expected_visibility: underscored.ownership.visibility,
                vouch_for_destinations: false,
                updated_at: now,
                approve_tool_changes: true,
            })
            .await
            .expect("require approval");
        let changed = store
            .record_external_mcp_discovery_success(
                &ExternalMcpDiscoveryRunRecord {
                    expected_status_revision: None,
                    discovery_run_id: Uuid::new_v4(),
                    mcp_server_id: underscored.mcp_server_id,
                    status: ExternalMcpDiscoveryStatus::Success,
                    started_at: now,
                    finished_at: now,
                    discovered_tool_count: 1,
                    active_tool_count: 1,
                    schema_set_hash: None,
                    error_summary: None,
                    details: Map::new(),
                    expected_server: None,
                },
                &[UpsertExternalMcpToolRecord {
                    mcp_server_id: underscored.mcp_server_id,
                    upstream_name: "search".to_string(),
                    display_name: "search".to_string(),
                    description: None,
                    input_schema: json!({"type": "object", "required": ["query"]}),
                    metadata: gateway_core::McpToolMetadata::default(),
                    schema_hash: "changed-hash".to_string(),
                }],
            )
            .await
            .expect("changed tool");
        assert_ne!(
            changed[0].review.approval_status,
            gateway_core::McpToolApprovalStatus::Approved,
            "the changed tool waits for review"
        );
        assert_eq!(
            outside().await.expect("count"),
            0,
            "tool waiting for review"
        );
        // A tool discovery no longer finds is inactive and not callable, so
        // grants on it strand nothing either.
        store
            .record_external_mcp_discovery_success(
                &ExternalMcpDiscoveryRunRecord {
                    expected_status_revision: None,
                    discovery_run_id: Uuid::new_v4(),
                    mcp_server_id: underscored.mcp_server_id,
                    status: ExternalMcpDiscoveryStatus::Success,
                    started_at: now,
                    finished_at: now,
                    discovered_tool_count: 0,
                    active_tool_count: 0,
                    schema_set_hash: None,
                    error_summary: None,
                    details: Map::new(),
                    expected_server: None,
                },
                &[],
            )
            .await
            .expect("tool no longer discovered");
        assert_eq!(outside().await.expect("count"), 0, "inactive tool");
        // An include tag rule grants every matching tool on the server, now or
        // after discovery, so one held outside the team counts like a grant;
        // an exclude rule only removes access and never does.
        let rule = |effect| gateway_core::McpToolTagRuleKey {
            subject_kind: Kind::Team,
            subject_id: other_team.team_id,
            mcp_server_id: Some(underscored.mcp_server_id),
            tag: "read_only".to_string(),
            effect,
        };
        store
            .upsert_mcp_tool_tag_rule(&rule(gateway_core::McpTagRuleEffect::Exclude), now)
            .await
            .expect("exclude rule");
        assert_eq!(outside().await.expect("count"), 0, "exclude rule");
        // A guarded write is refused when the server's owner, or the subject's
        // team, changed since it was checked, and lands when neither did.
        let server_now = store
            .get_external_mcp_server(underscored.mcp_server_id)
            .await
            .expect("reload")
            .expect("server");
        let stale = gateway_core::McpServerOwnershipGuard {
            owner_team_id: Some(Uuid::new_v4()),
            ..gateway_core::McpServerOwnershipGuard::of(&server_now)
        };
        let include_rule = rule(gateway_core::McpTagRuleEffect::Include);
        assert!(matches!(
            store
                .upsert_mcp_tool_tag_rule_guarded(&include_rule, now, &stale, None)
                .await,
            Err(StoreError::Conflict(_))
        ));
        let current = gateway_core::McpServerOwnershipGuard::of(&server_now);
        assert!(matches!(
            store
                .upsert_mcp_tool_tag_rule_guarded(
                    &include_rule,
                    now,
                    &current,
                    Some(Some(Uuid::new_v4()))
                )
                .await,
            Err(StoreError::Conflict(_))
        ));
        assert_eq!(
            outside().await.expect("count"),
            0,
            "a refused rule is not written"
        );
        let (include, _) = store
            .upsert_mcp_tool_tag_rule_guarded(
                &include_rule,
                now,
                &current,
                Some(Some(other_team.team_id)),
            )
            .await
            .expect("include rule");
        assert_eq!(outside().await.expect("count"), 1, "include rule");
        store
            .revoke_mcp_tool_tag_rule(include.rule_id, now)
            .await
            .expect("revoke include rule");
        assert_eq!(outside().await.expect("count"), 0, "revoked include rule");
        // Only subjects with an active rule are listed: the exclude rule keeps
        // the team listed, and once it is revoked too, nothing does.
        let with_rules = |ids: Vec<Uuid>| async move {
            store
                .list_mcp_tag_rule_subject_ids(Kind::Team, &ids)
                .await
                .expect("rule subjects")
        };
        assert_eq!(
            with_rules(vec![other_team.team_id, Uuid::new_v4()]).await,
            vec![other_team.team_id]
        );
        let exclude = store
            .list_mcp_tool_tag_rules(Some(Kind::Team), Some(other_team.team_id))
            .await
            .expect("rules")
            .into_iter()
            .find(|rule| rule.is_active)
            .expect("active exclude rule");
        store
            .revoke_mcp_tool_tag_rule(exclude.rule_id, now)
            .await
            .expect("revoke exclude rule");
        assert!(with_rules(vec![other_team.team_id]).await.is_empty());
        // A disabled server exposes nothing and cannot be enabled again, so its
        // grants strand nothing.
        store
            .disable_external_mcp_server(underscored.mcp_server_id, now)
            .await
            .expect("disable server");
        assert_eq!(
            store
                .count_mcp_tool_grants_outside_team(underscored.mcp_server_id, team_id)
                .await
                .expect("count"),
            0
        );
    }

    /// Grant, credential and tool set writes checked against the server's
    /// owner and visibility under the same write. `server` is owned by `team`
    /// and visible to it only; `toolset_id` already holds `tool_id`.
    async fn exercise_mcp_ownership_guards<S>(
        store: &S,
        server: &gateway_core::ExternalMcpServerRecord,
        tool_id: Uuid,
        team_id: Uuid,
        toolset_id: Uuid,
    ) where
        S: gateway_core::McpAccessRepository + gateway_core::McpUpstreamCredentialRepository + Sync,
    {
        use gateway_core::{McpServerOwnershipGuard, McpServerVisibility};

        let now = OffsetDateTime::now_utc();
        let current = McpServerOwnershipGuard {
            mcp_server_id: server.mcp_server_id,
            owner_team_id: Some(team_id),
            visibility: McpServerVisibility::Team,
            server_url: None,
            auth_settings: None,
        };
        // As a check made before a transfer to the team would have seen it.
        let stale = McpServerOwnershipGuard {
            owner_team_id: None,
            visibility: McpServerVisibility::Organisation,
            ..current.clone()
        };
        let subject_id = Uuid::new_v4();
        let grant = |expected_server| gateway_core::UpsertMcpToolGrantRecord {
            subject_kind: gateway_core::McpToolGrantSubjectKind::User,
            subject_id,
            target_kind: gateway_core::McpToolGrantTargetKind::Tool,
            target_id: tool_id,
            updated_at: now,
            expected_server: Some(expected_server),
            expected_subject_team: None,
        };
        let grants_for_subject = || async {
            store
                .list_mcp_tool_grants(
                    Some(gateway_core::McpToolGrantSubjectKind::User),
                    Some(subject_id),
                )
                .await
                .expect("subject grants")
                .len()
        };

        assert!(matches!(
            store.upsert_mcp_tool_grant(&grant(stale.clone())).await,
            Err(StoreError::Conflict(_))
        ));
        // A guard must name the tool's own server, or a check against one server
        // could authorize a grant on another's tool.
        assert!(matches!(
            store
                .upsert_mcp_tool_grant(&grant(McpServerOwnershipGuard {
                    mcp_server_id: Uuid::new_v4(),
                    ..current.clone()
                }))
                .await,
            Err(StoreError::Conflict(_))
        ));
        assert_eq!(
            grants_for_subject().await,
            0,
            "a refused grant writes nothing"
        );
        // A subject checked in one team and found in another is refused: the
        // subject here belongs to no team.
        let mut moved_subject = grant(current.clone());
        moved_subject.expected_subject_team = Some(Some(team_id));
        assert!(matches!(
            store.upsert_mcp_tool_grant(&moved_subject).await,
            Err(StoreError::Conflict(_))
        ));
        assert_eq!(grants_for_subject().await, 0);
        let mut pinned = grant(current.clone());
        pinned.expected_subject_team = Some(None);
        let (_, created) = store
            .upsert_mcp_tool_grant(&pinned)
            .await
            .expect("grant under the current owner");
        assert!(created);
        assert_eq!(grants_for_subject().await, 1);
        // A revoke authorized against a former owner is refused and keeps the grant.
        assert!(matches!(
            store
                .revoke_mcp_tool_grant_guarded(
                    gateway_core::McpToolGrantSubjectKind::User,
                    subject_id,
                    tool_id,
                    &stale,
                    now,
                )
                .await,
            Err(StoreError::Conflict(_))
        ));
        assert_eq!(grants_for_subject().await, 1);
        // Team-only servers the caller's team does not own.
        let outside = |team| store.list_team_only_mcp_server_ids_outside(team);
        assert!(
            !outside(Some(team_id))
                .await
                .expect("outside own team")
                .contains(&server.mcp_server_id)
        );
        assert!(
            outside(None)
                .await
                .expect("outside any team")
                .contains(&server.mcp_server_id)
        );
        assert!(
            outside(Some(Uuid::new_v4()))
                .await
                .expect("outside another team")
                .contains(&server.mcp_server_id)
        );
        // The same, as a point lookup for one server.
        let hidden = |team| store.is_mcp_server_hidden_from(server.mcp_server_id, team);
        assert!(!hidden(Some(team_id)).await.expect("own team"));
        assert!(hidden(None).await.expect("no team"));
        assert!(hidden(Some(Uuid::new_v4())).await.expect("another team"));

        let binding = |expected_server| UpsertMcpUpstreamCredentialBindingRecord {
            credential_binding_id: None,
            mcp_server_id: server.mcp_server_id,
            owner_scope_kind: McpUpstreamCredentialOwnerScopeKind::Team,
            owner_scope_key: format!("mcp_credential:v1:team:{team_id}"),
            owner_user_id: None,
            owner_team_id: Some(team_id),
            owner_service_account_id: None,
            material_kind: McpUpstreamCredentialMaterialKind::BearerToken,
            header_name: None,
            storage_kind: McpUpstreamSecretStorageKind::EncryptedBlob,
            secret_ciphertext: Some("ciphertext".to_string()),
            secret_nonce: Some("nonce".to_string()),
            secret_key_id: Some("key".to_string()),
            secret_ref: None,
            expires_at: None,
            metadata: Map::new(),
            updated_at: now,
            expected_server: Some(expected_server),
            expected_replaced: None,
        };
        let bindings_for_server = || async {
            store
                .list_mcp_upstream_credential_bindings(
                    Some(server.mcp_server_id),
                    None,
                    None,
                    false,
                )
                .await
                .expect("server bindings")
                .len()
        };
        let before = bindings_for_server().await;
        assert!(matches!(
            store
                .upsert_mcp_upstream_credential_binding(&binding(stale.clone()))
                .await,
            Err(StoreError::Conflict(_))
        ));
        assert_eq!(
            bindings_for_server().await,
            before,
            "a refused binding writes nothing"
        );
        store
            .upsert_mcp_upstream_credential_binding(&binding(
                current
                    .clone()
                    .with_server_url("https://elsewhere.example.com/mcp"),
            ))
            .await
            .map(|_| ())
            .expect_err("a binding pinned to another URL is refused");
        assert_eq!(bindings_for_server().await, before);
        // OAuth writes pin the auth settings too: once they are replaced, a token
        // bundle or registered client from the old ones is refused.
        let replaced_settings = McpServerOwnershipGuard {
            auth_settings: Some((
                server.auth_mode,
                Map::from_iter([(
                    "token_endpoint".to_string(),
                    json!("https://replaced.example.com/token"),
                )]),
            )),
            ..current.clone()
        };
        assert!(matches!(
            store
                .upsert_mcp_upstream_credential_binding(&binding(replaced_settings.clone()))
                .await,
            Err(StoreError::Conflict(_))
        ));
        assert_eq!(bindings_for_server().await, before);
        let client = gateway_core::McpOauthClientRecord {
            mcp_server_id: server.mcp_server_id,
            issuer: "https://auth.example.com".to_string(),
            redirect_uri: "https://gateway.example.com/callback".to_string(),
            client_id: "stale-client".to_string(),
            token_endpoint_auth_method: "none".to_string(),
            secret_ciphertext: None,
            secret_nonce: None,
            secret_key_id: None,
            client_secret_expires_at: None,
            created_at: now,
            updated_at: now,
        };
        assert!(matches!(
            store
                .insert_mcp_oauth_client_if_absent(&client, Some(&replaced_settings))
                .await,
            Err(StoreError::Conflict(_))
        ));
        assert!(
            store
                .get_mcp_oauth_client(server.mcp_server_id)
                .await
                .expect("load OAuth client")
                .is_none(),
            "a refused registration stores nothing"
        );
        let (kept, _) = store
            .upsert_mcp_upstream_credential_binding(&binding(
                current.clone().with_server_url(&server.server_url),
            ))
            .await
            .expect("binding under the current owner");
        assert_eq!(bindings_for_server().await, before + 1);
        assert_eq!(
            store
                .get_mcp_upstream_credential_binding(kept.credential_binding_id)
                .await
                .expect("binding by ID")
                .map(|binding| binding.credential_binding_id),
            Some(kept.credential_binding_id)
        );
        assert!(
            store
                .get_mcp_upstream_credential_binding(Uuid::new_v4())
                .await
                .expect("missing binding")
                .is_none()
        );
        // A revoke authorized against a former owner is refused and keeps it.
        assert!(matches!(
            store
                .revoke_mcp_upstream_credential_binding_guarded(
                    kept.credential_binding_id,
                    &stale,
                    now,
                )
                .await,
            Err(StoreError::Conflict(_))
        ));
        assert_eq!(bindings_for_server().await, before + 1);
        // A replacement is pinned to the binding it was authorized against: if
        // that binding changed in between, it is refused and nothing is written.
        let mut replace = binding(current.clone().with_server_url(&server.server_url));
        replace.credential_binding_id = Some(kept.credential_binding_id);
        replace.expected_replaced = Some(Some(gateway_core::McpCredentialBindingPin {
            mcp_server_id: server.mcp_server_id,
            owner_scope_key: "mcp_credential:v1:user:someone-else".to_string(),
            uses_secret_ref: true,
        }));
        assert!(matches!(
            store.upsert_mcp_upstream_credential_binding(&replace).await,
            Err(StoreError::Conflict(_))
        ));
        // An ID checked as free is refused once a binding has it, so a binding
        // created with it meanwhile is not overwritten.
        replace.expected_replaced = Some(None);
        assert!(matches!(
            store.upsert_mcp_upstream_credential_binding(&replace).await,
            Err(StoreError::Conflict(_))
        ));
        replace.expected_replaced = Some(Some(gateway_core::McpCredentialBindingPin {
            mcp_server_id: kept.mcp_server_id,
            owner_scope_key: kept.owner_scope_key.clone(),
            uses_secret_ref: kept.secret_ref.is_some(),
        }));
        let (_, replaced) = store
            .upsert_mcp_upstream_credential_binding(&replace)
            .await
            .expect("replacement on the pinned binding");
        assert!(replaced.is_some());
        // A binding stays on its server: replacing it by ID onto another one
        // is refused, whatever guard the write carries.
        let mut moved = binding(current.clone());
        moved.credential_binding_id = Some(kept.credential_binding_id);
        moved.mcp_server_id = Uuid::new_v4();
        moved.expected_server = None;
        assert!(matches!(
            store.upsert_mcp_upstream_credential_binding(&moved).await,
            Err(StoreError::Conflict(_))
        ));

        // The tool set picked the tool up while the server was published. Now
        // that it is team-only, even resaving the same set is refused.
        assert!(matches!(
            store
                .replace_mcp_toolset_tools(toolset_id, &[tool_id], now)
                .await,
            Err(StoreError::Conflict(_))
        ));
        store
            .replace_mcp_toolset_tools(toolset_id, &[], now)
            .await
            .expect("empty the tool set");
        assert!(matches!(
            store
                .replace_mcp_toolset_tools(toolset_id, &[tool_id], now)
                .await,
            Err(StoreError::Conflict(_))
        ));
        assert!(
            store
                .list_mcp_toolset_tools(toolset_id)
                .await
                .expect("tool set tools")
                .is_empty()
        );
    }

    async fn exercise_mcp_registry_repository<S>(store: &S)
    where
        S: GatewayStore + McpRegistryRepository + Sync,
    {
        let now = OffsetDateTime::now_utc();
        let server = store
            .create_external_mcp_server(&NewExternalMcpServerRecord {
                ownership: Default::default(),
                server_key: "github-prod".to_string(),
                display_name: "GitHub Production".to_string(),
                description: Some("Production GitHub MCP".to_string()),
                transport: ExternalMcpTransport::StreamableHttp,
                server_url: "https://mcp.example.com/mcp".to_string(),
                auth_mode: ExternalMcpAuthMode::None,
                auth_config: Map::new(),
                timeout_ms: 30_000,
                created_at: now,
                approve_tool_changes: false,
            })
            .await
            .expect("create MCP server");

        let listed = store
            .list_external_mcp_servers(false)
            .await
            .expect("list MCP servers");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].server_key, "github-prod");

        let updated = store
            .update_external_mcp_server(&UpdateExternalMcpServerRecord {
                vouch_for_destinations: false,
                mcp_server_id: server.mcp_server_id,
                display_name: "GitHub".to_string(),
                description: None,
                server_url: "https://mcp.example.com/updated".to_string(),
                auth_mode: ExternalMcpAuthMode::GatewayBearerToken,
                auth_config: Map::from_iter([(
                    "secret_ref".to_string(),
                    json!("env/OCEANS_MCP_DISCOVERY_GITHUB_TOKEN"),
                )]),
                timeout_ms: 45_000,
                owner_contact: None,
                visibility: Default::default(),
                expected_owner_team_id: None,
                expected_visibility: Default::default(),
                retarget_owner_credentials_only: false,
                expected_server: None,
                updated_at: now + Duration::seconds(1),
                approve_tool_changes: false,
            })
            .await
            .expect("update MCP server")
            .current;
        assert_eq!(updated.display_name, "GitHub");
        assert_eq!(updated.auth_mode, ExternalMcpAuthMode::GatewayBearerToken);

        let first_run = ExternalMcpDiscoveryRunRecord {
            expected_status_revision: None,
            discovery_run_id: Uuid::new_v4(),
            mcp_server_id: server.mcp_server_id,
            status: ExternalMcpDiscoveryStatus::Success,
            started_at: now + Duration::seconds(2),
            finished_at: now + Duration::seconds(3),
            discovered_tool_count: 2,
            active_tool_count: 2,
            schema_set_hash: Some("sha256:first".to_string()),
            error_summary: None,
            details: Map::new(),
            expected_server: None,
        };
        let first_tools = store
            .record_external_mcp_discovery_success(
                &first_run,
                &[
                    UpsertExternalMcpToolRecord {
                        mcp_server_id: server.mcp_server_id,
                        upstream_name: "issues.create".to_string(),
                        display_name: "issues.create".to_string(),
                        description: Some("Create issue".to_string()),
                        input_schema: json!({
                            "type": "object",
                            "properties": {"title": {"type": "string"}}
                        }),
                        metadata: gateway_core::McpToolMetadata::default(),
                        schema_hash: "sha256:title".to_string(),
                    },
                    UpsertExternalMcpToolRecord {
                        mcp_server_id: server.mcp_server_id,
                        upstream_name: "repos.get".to_string(),
                        display_name: "repos.get".to_string(),
                        description: None,
                        input_schema: json!({
                            "type": "object",
                            "properties": {"repo": {"type": "string"}}
                        }),
                        metadata: gateway_core::McpToolMetadata::default(),
                        schema_hash: "sha256:repo".to_string(),
                    },
                ],
            )
            .await
            .expect("record discovery success");
        assert_eq!(first_tools.len(), 2);
        let issue_tool = first_tools
            .iter()
            .find(|tool| tool.upstream_name == "issues.create")
            .expect("issue tool");
        assert_eq!(issue_tool.schema_version, 1);
        let issue_tool_id = issue_tool.mcp_tool_id;

        let second_run = ExternalMcpDiscoveryRunRecord {
            expected_status_revision: None,
            discovery_run_id: Uuid::new_v4(),
            mcp_server_id: server.mcp_server_id,
            status: ExternalMcpDiscoveryStatus::Success,
            started_at: now + Duration::seconds(4),
            finished_at: now + Duration::seconds(5),
            discovered_tool_count: 1,
            active_tool_count: 1,
            schema_set_hash: Some("sha256:second".to_string()),
            error_summary: None,
            details: Map::new(),
            expected_server: None,
        };
        let second_tools = store
            .record_external_mcp_discovery_success(
                &second_run,
                &[UpsertExternalMcpToolRecord {
                    mcp_server_id: server.mcp_server_id,
                    upstream_name: "issues.create".to_string(),
                    display_name: "issues.create".to_string(),
                    description: Some("Create issue".to_string()),
                    input_schema: json!({
                        "type": "object",
                        "properties": {
                            "title": {"type": "string"},
                            "body": {"type": "string"}
                        }
                    }),
                    metadata: gateway_core::McpToolMetadata::default(),
                    schema_hash: "sha256:title-body".to_string(),
                }],
            )
            .await
            .expect("record second discovery success");
        assert_eq!(second_tools.len(), 1);
        assert_eq!(second_tools[0].mcp_tool_id, issue_tool_id);
        assert_eq!(second_tools[0].schema_version, 2);

        let all_tools = store
            .list_external_mcp_tools(server.mcp_server_id, true)
            .await
            .expect("list inactive tools");
        assert_eq!(all_tools.len(), 2);
        assert!(
            all_tools
                .iter()
                .any(|tool| tool.upstream_name == "repos.get" && !tool.is_active)
        );

        let invalidated = store
            .update_external_mcp_server(&UpdateExternalMcpServerRecord {
                vouch_for_destinations: false,
                mcp_server_id: server.mcp_server_id,
                display_name: "GitHub".to_string(),
                description: None,
                server_url: "https://mcp.example.com/rotated".to_string(),
                auth_mode: ExternalMcpAuthMode::GatewayBearerToken,
                auth_config: Map::from_iter([(
                    "secret_ref".to_string(),
                    json!("env/OCEANS_MCP_DISCOVERY_GITHUB_TOKEN"),
                )]),
                timeout_ms: 45_000,
                owner_contact: None,
                visibility: Default::default(),
                expected_owner_team_id: None,
                expected_visibility: Default::default(),
                retarget_owner_credentials_only: false,
                expected_server: None,
                updated_at: now + Duration::seconds(6),
                approve_tool_changes: false,
            })
            .await
            .expect("invalidate discovery on config update")
            .current;
        assert_eq!(invalidated.last_discovery_status, None);
        assert_eq!(invalidated.last_tool_count, Some(0));
        assert_eq!(invalidated.last_error_summary, None);

        let active_after_config_change = store
            .list_external_mcp_tools(server.mcp_server_id, false)
            .await
            .expect("list active tools after config change");
        assert!(active_after_config_change.is_empty());

        store
            .record_external_mcp_discovery_failure(&ExternalMcpDiscoveryRunRecord {
                expected_status_revision: None,
                discovery_run_id: Uuid::new_v4(),
                mcp_server_id: server.mcp_server_id,
                status: ExternalMcpDiscoveryStatus::Failed,
                started_at: now + Duration::seconds(7),
                finished_at: now + Duration::seconds(8),
                discovered_tool_count: 0,
                active_tool_count: 0,
                schema_set_hash: None,
                error_summary: Some("timeout".to_string()),
                details: Map::new(),
                expected_server: None,
            })
            .await
            .expect("record discovery failure");
        let failed_server = store
            .get_external_mcp_server(server.mcp_server_id)
            .await
            .expect("load failed server")
            .expect("server");
        assert_eq!(
            failed_server.last_discovery_status,
            Some(ExternalMcpDiscoveryStatus::Failed)
        );
        assert_eq!(failed_server.last_error_summary.as_deref(), Some("timeout"));

        let revision_before_disable = store
            .external_mcp_server_status_revision(server.mcp_server_id)
            .await
            .expect("status revision");
        let (disabled, changed) = store
            .disable_external_mcp_server(server.mcp_server_id, now + Duration::seconds(9))
            .await
            .expect("disable server");
        assert!(changed);
        let (again, changed_again) = store
            .disable_external_mcp_server(server.mcp_server_id, now + Duration::seconds(10))
            .await
            .expect("disable server again");
        assert!(
            !changed_again,
            "an already-disabled server is not disabled again"
        );
        assert_eq!(again.disabled_at, disabled.disabled_at);
        assert_eq!(disabled.status, ExternalMcpServerStatus::Disabled);
        assert!(disabled.disabled_at.is_some());
        assert!(
            store
                .list_external_mcp_servers(false)
                .await
                .expect("list active")
                .is_empty()
        );

        // A discovery that started before the disable (on any replica) can't overwrite it:
        // neither result is recorded. A repeated disable is no transition and doesn't count.
        assert_eq!(
            store
                .external_mcp_server_status_revision(server.mcp_server_id)
                .await
                .expect("status revision after disable"),
            revision_before_disable + 1
        );
        let stale_run = ExternalMcpDiscoveryRunRecord {
            expected_server: None,
            expected_status_revision: Some(revision_before_disable),
            discovery_run_id: Uuid::new_v4(),
            mcp_server_id: server.mcp_server_id,
            status: ExternalMcpDiscoveryStatus::Failed,
            started_at: now + Duration::seconds(8),
            finished_at: now + Duration::seconds(9),
            discovered_tool_count: 0,
            active_tool_count: 0,
            schema_set_hash: None,
            error_summary: Some("stale".to_string()),
            details: Map::new(),
        };
        assert!(matches!(
            store
                .record_external_mcp_discovery_failure(&stale_run)
                .await,
            Err(StoreError::Conflict(_))
        ));
        assert!(matches!(
            store
                .record_external_mcp_discovery_success(
                    &ExternalMcpDiscoveryRunRecord {
                        discovery_run_id: Uuid::new_v4(),
                        status: ExternalMcpDiscoveryStatus::Success,
                        error_summary: None,
                        ..stale_run.clone()
                    },
                    &[],
                )
                .await,
            Err(StoreError::Conflict(_))
        ));
        let still_disabled = store
            .get_external_mcp_server(server.mcp_server_id)
            .await
            .expect("load disabled server")
            .expect("server");
        assert_eq!(
            still_disabled.last_discovery_status,
            Some(ExternalMcpDiscoveryStatus::Disabled)
        );

        let (enabled, transitioned) = store
            .enable_external_mcp_server(server.mcp_server_id, now + Duration::seconds(10))
            .await
            .expect("enable server");
        assert!(transitioned);
        assert_eq!(enabled.status, ExternalMcpServerStatus::Active);
        assert_eq!(enabled.disabled_at, None);
        assert_eq!(enabled.last_discovery_status, None);
        assert_eq!(enabled.last_discovery_at, None);
        assert_eq!(enabled.last_error_summary, None);
        assert_eq!(
            store
                .list_external_mcp_servers(false)
                .await
                .expect("list active after enable")
                .len(),
            1
        );

        // Enabling an active server, as a stale admin page might, keeps its discovery result.
        store
            .record_external_mcp_discovery_failure(&ExternalMcpDiscoveryRunRecord {
                expected_server: None,
                expected_status_revision: None,
                discovery_run_id: Uuid::new_v4(),
                mcp_server_id: server.mcp_server_id,
                status: ExternalMcpDiscoveryStatus::Failed,
                started_at: now + Duration::seconds(11),
                finished_at: now + Duration::seconds(12),
                discovered_tool_count: 0,
                active_tool_count: 0,
                schema_set_hash: None,
                error_summary: Some("unreachable".to_string()),
                details: Map::new(),
            })
            .await
            .expect("record discovery after enable");
        let (unchanged, transitioned) = store
            .enable_external_mcp_server(server.mcp_server_id, now + Duration::seconds(13))
            .await
            .expect("enable active server");
        assert!(!transitioned);
        assert_eq!(
            unchanged.last_discovery_status,
            Some(ExternalMcpDiscoveryStatus::Failed)
        );
        assert_eq!(unchanged.last_error_summary.as_deref(), Some("unreachable"));
        // A disable then enable puts the status back to active, but a discovery that read the
        // revision before them still can't record over the enable's reset.
        let revision_before_cycle = store
            .external_mcp_server_status_revision(server.mcp_server_id)
            .await
            .expect("status revision before cycle");
        store
            .disable_external_mcp_server(server.mcp_server_id, now + Duration::seconds(14))
            .await
            .expect("disable in cycle");
        store
            .enable_external_mcp_server(server.mcp_server_id, now + Duration::seconds(15))
            .await
            .expect("enable in cycle");
        let cycled_run = ExternalMcpDiscoveryRunRecord {
            expected_status_revision: Some(revision_before_cycle),
            discovery_run_id: Uuid::new_v4(),
            started_at: now + Duration::seconds(14),
            finished_at: now + Duration::seconds(16),
            ..stale_run.clone()
        };
        assert!(matches!(
            store
                .record_external_mcp_discovery_failure(&cycled_run)
                .await,
            Err(StoreError::Conflict(_))
        ));
        let current_revision = store
            .external_mcp_server_status_revision(server.mcp_server_id)
            .await
            .expect("current status revision");
        store
            .record_external_mcp_discovery_failure(&ExternalMcpDiscoveryRunRecord {
                expected_status_revision: Some(current_revision),
                discovery_run_id: Uuid::new_v4(),
                ..cycled_run
            })
            .await
            .expect("a discovery that read the current revision records");
        assert!(matches!(
            store.enable_external_mcp_server(Uuid::new_v4(), now).await,
            Err(StoreError::NotFound(_))
        ));
    }

    /// Discovers one tool with the given hash and annotations and returns the
    /// stored row.
    async fn discover_metadata_tool<S>(
        store: &S,
        mcp_server_id: Uuid,
        at: OffsetDateTime,
        input_schema: serde_json::Value,
        destructive: bool,
        schema_hash: &str,
    ) -> gateway_core::ExternalMcpToolRecord
    where
        S: McpRegistryRepository + Sync,
    {
        let metadata = gateway_core::McpToolMetadata {
            title: Some("Delete page".to_string()),
            annotations: Some(Map::from_iter([
                ("destructiveHint".to_string(), json!(destructive)),
                ("readOnlyHint".to_string(), json!(false)),
                ("x-vendor".to_string(), json!({"kept": true})),
            ])),
            output_schema: Some(json!({
                "type": "object",
                "properties": {"deleted": {"type": "boolean"}}
            })),
        };
        discover_tool_with(
            store,
            mcp_server_id,
            at,
            input_schema,
            metadata,
            schema_hash,
        )
        .await
    }

    async fn discover_tool_with<S>(
        store: &S,
        mcp_server_id: Uuid,
        at: OffsetDateTime,
        input_schema: serde_json::Value,
        metadata: gateway_core::McpToolMetadata,
        schema_hash: &str,
    ) -> gateway_core::ExternalMcpToolRecord
    where
        S: McpRegistryRepository + Sync,
    {
        let run = ExternalMcpDiscoveryRunRecord {
            expected_status_revision: None,
            expected_server: None,
            discovery_run_id: Uuid::new_v4(),
            mcp_server_id,
            status: ExternalMcpDiscoveryStatus::Success,
            started_at: at,
            finished_at: at,
            discovered_tool_count: 1,
            active_tool_count: 1,
            schema_set_hash: Some(format!("set-{schema_hash}")),
            error_summary: None,
            details: Map::new(),
        };
        store
            .record_external_mcp_discovery_success(
                &run,
                &[UpsertExternalMcpToolRecord {
                    mcp_server_id,
                    upstream_name: "pages.delete".to_string(),
                    display_name: "pages.delete".to_string(),
                    description: None,
                    input_schema,
                    metadata,
                    schema_hash: schema_hash.to_string(),
                }],
            )
            .await
            .expect("record discovery")
            .remove(0)
    }

    /// `mark_legacy` must make the tool row look as if it was discovered before
    /// tool metadata was stored.
    async fn exercise_mcp_tool_metadata_repository<S>(store: &S, mark_legacy: impl AsyncFn(Uuid))
    where
        S: McpRegistryRepository + Sync,
    {
        let now = OffsetDateTime::now_utc();
        let server = store
            .create_external_mcp_server(&NewExternalMcpServerRecord {
                ownership: Default::default(),
                server_key: "notes".to_string(),
                display_name: "Notes".to_string(),
                description: None,
                transport: ExternalMcpTransport::StreamableHttp,
                server_url: "https://mcp.example.com/notes".to_string(),
                auth_mode: ExternalMcpAuthMode::None,
                auth_config: Map::new(),
                timeout_ms: 30_000,
                created_at: now,
                approve_tool_changes: false,
            })
            .await
            .expect("create MCP server");
        let id = server.mcp_server_id;
        let schema = json!({"type": "object", "properties": {"page": {"type": "string"}}});
        let at = |seconds| now + Duration::seconds(seconds);

        let first = discover_metadata_tool(store, id, at(1), schema.clone(), true, "h1").await;
        assert_eq!(first.schema_version, 1);
        let listed = store
            .list_external_mcp_tools(id, false)
            .await
            .expect("list tools")
            .remove(0);
        assert_eq!(listed.metadata, first.metadata);
        assert_eq!(listed.metadata.title.as_deref(), Some("Delete page"));
        assert_eq!(listed.metadata.hint("destructiveHint"), Some(true));
        assert_eq!(
            listed.metadata.annotations.as_ref().expect("annotations")["x-vendor"],
            json!({"kept": true})
        );
        assert!(listed.metadata.output_schema.is_some());

        // An annotation change arrives with a new hash and counts as drift.
        let changed = discover_metadata_tool(store, id, at(2), schema.clone(), false, "h2").await;
        assert_eq!(changed.schema_version, 2);
        assert_eq!(changed.metadata.hint("destructiveHint"), Some(false));
        let unchanged = discover_metadata_tool(store, id, at(3), schema.clone(), false, "h2").await;
        assert_eq!(unchanged.schema_version, 2);

        // The first capture for a row stored before metadata existed only
        // moves the hash, so it is not drift.
        mark_legacy(first.mcp_tool_id).await;
        let recaptured =
            discover_metadata_tool(store, id, at(4), schema.clone(), false, "h3").await;
        assert_eq!(recaptured.schema_version, 2);
        assert_eq!(recaptured.schema_hash, "h3");
        assert_eq!(recaptured.metadata.hint("destructiveHint"), Some(false));
        let after_capture =
            discover_metadata_tool(store, id, at(5), schema.clone(), true, "h4").await;
        assert_eq!(after_capture.schema_version, 3);

        // A legacy row whose input schema also changed is still drift.
        mark_legacy(first.mcp_tool_id).await;
        let new_schema = json!({"type": "object", "properties": {"page_id": {"type": "string"}}});
        let drifted = discover_metadata_tool(store, id, at(6), new_schema, true, "h5").await;
        assert_eq!(drifted.schema_version, 4);

        // A legacy row seen unchanged is marked captured, so metadata the
        // upstream adds later is a change rather than a capture.
        let plain_schema = json!({"type": "object", "properties": {"q": {"type": "string"}}});
        let plain = discover_tool_with(
            store,
            id,
            at(7),
            plain_schema.clone(),
            gateway_core::McpToolMetadata::default(),
            "p1",
        )
        .await;
        assert_eq!(plain.schema_version, 5);
        mark_legacy(first.mcp_tool_id).await;
        let unchanged = discover_tool_with(
            store,
            id,
            at(8),
            plain_schema.clone(),
            gateway_core::McpToolMetadata::default(),
            "p1",
        )
        .await;
        assert_eq!(unchanged.schema_version, 5);
        let annotated = discover_metadata_tool(store, id, at(9), plain_schema, true, "p2").await;
        assert_eq!(annotated.schema_version, 6);
    }

    async fn exercise_mcp_upstream_credential_repository<S>(store: &S)
    where
        S: GatewayStore
            + IdentityRepository
            + McpRegistryRepository
            + McpUpstreamCredentialRepository
            + Sync,
    {
        let now = OffsetDateTime::now_utc();
        let server = store
            .create_external_mcp_server(&NewExternalMcpServerRecord {
                ownership: Default::default(),
                server_key: "github-creds".to_string(),
                display_name: "GitHub Credentials".to_string(),
                description: None,
                transport: ExternalMcpTransport::StreamableHttp,
                server_url: "https://mcp.example.com/mcp".to_string(),
                auth_mode: ExternalMcpAuthMode::UserPassthrough,
                auth_config: Map::new(),
                timeout_ms: 30_000,
                created_at: now,
                approve_tool_changes: false,
            })
            .await
            .expect("create MCP server for credentials");
        let user = store
            .create_identity_user(
                "MCP Credential User",
                "mcp-credential-user@example.com",
                "mcp-credential-user@example.com",
                GlobalRole::User,
                AuthMode::Password,
                UserStatus::Active,
            )
            .await
            .expect("create credential owner user");
        let user_id = user.user_id;
        let oauth_state = McpOauthStateRecord {
            state_hash: "mcp-oauth-state-hash".to_string(),
            user_id,
            mcp_server_id: server.mcp_server_id,
            provider_key: "google".to_string(),
            pkce_verifier: "pkce-verifier".to_string(),
            redirect_to: "/admin/account/connections".to_string(),
            resource: "https://drivemcp.googleapis.com/mcp/v1".to_string(),
            scopes: vec!["https://www.googleapis.com/auth/drive.readonly".to_string()],
            expected_issuer: Some("https://accounts.example.test".to_string()),
            issuer_required: true,
            expires_at: now + Duration::minutes(10),
            consumed_at: None,
            created_at: now,
        };
        store
            .create_mcp_oauth_state(&oauth_state)
            .await
            .expect("create MCP OAuth state");
        for (callback_user_id, provider_key) in
            [(Uuid::new_v4(), "google"), (user_id, "other-provider")]
        {
            assert!(
                store
                    .consume_mcp_oauth_state(
                        &oauth_state.state_hash,
                        callback_user_id,
                        provider_key,
                        now,
                    )
                    .await
                    .expect("reject mismatched MCP OAuth callback")
                    .is_none(),
                "a wrong user or provider must not consume the state",
            );
        }
        let consumed_state = store
            .consume_mcp_oauth_state(
                &oauth_state.state_hash,
                user_id,
                "google",
                now + Duration::seconds(1),
            )
            .await
            .expect("consume MCP OAuth state")
            .expect("MCP OAuth state exists");
        assert_eq!(consumed_state.user_id, user_id);
        assert_eq!(consumed_state.pkce_verifier, oauth_state.pkce_verifier);
        assert_eq!(consumed_state.resource, oauth_state.resource);
        assert_eq!(consumed_state.scopes, oauth_state.scopes);
        assert_eq!(consumed_state.expected_issuer, oauth_state.expected_issuer);
        assert!(consumed_state.issuer_required);
        assert!(
            store
                .consume_mcp_oauth_state(
                    &oauth_state.state_hash,
                    user_id,
                    "google",
                    now + Duration::seconds(2)
                )
                .await
                .expect("reject reused MCP OAuth state")
                .is_none()
        );
        let expired_state = McpOauthStateRecord {
            state_hash: "mcp-oauth-state-hash-expired".to_string(),
            user_id,
            mcp_server_id: server.mcp_server_id,
            provider_key: "google".to_string(),
            pkce_verifier: "expired-pkce-verifier".to_string(),
            redirect_to: "/admin/account/connections".to_string(),
            resource: "https://drivemcp.googleapis.com/mcp/v1".to_string(),
            scopes: vec!["https://www.googleapis.com/auth/drive.readonly".to_string()],
            expected_issuer: None,
            issuer_required: false,
            expires_at: now - Duration::minutes(1),
            consumed_at: None,
            created_at: now,
        };
        store
            .create_mcp_oauth_state(&expired_state)
            .await
            .expect("create expired MCP OAuth state");
        assert!(
            store
                .consume_mcp_oauth_state(&expired_state.state_hash, user_id, "google", now)
                .await
                .expect("reject expired MCP OAuth state")
                .is_none()
        );
        let scope_key = format!("mcp_credential:v1:user:{user_id}");
        let binding = store
            .upsert_mcp_upstream_credential_binding(&UpsertMcpUpstreamCredentialBindingRecord {
                credential_binding_id: None,
                mcp_server_id: server.mcp_server_id,
                owner_scope_kind: McpUpstreamCredentialOwnerScopeKind::User,
                owner_scope_key: scope_key.clone(),
                owner_user_id: Some(user_id),
                owner_team_id: None,
                owner_service_account_id: None,
                material_kind: McpUpstreamCredentialMaterialKind::BearerToken,
                header_name: None,
                storage_kind: McpUpstreamSecretStorageKind::SecretRef,
                secret_ciphertext: None,
                secret_nonce: None,
                secret_key_id: None,
                secret_ref: Some("env/OCEANS_MCP_CREDENTIAL_GITHUB".to_string()),
                expires_at: Some(now + Duration::hours(1)),
                metadata: Map::from_iter([("source".to_string(), json!("test"))]),
                updated_at: now,
                expected_server: None,
                expected_replaced: None,
            })
            .await
            .expect("create credential binding");
        let (binding, replaced) = binding;
        assert!(replaced.is_none(), "a new binding is a create");
        assert_eq!(binding.owner_scope_key, scope_key);
        assert_eq!(
            binding.secret_ref.as_deref(),
            Some("env/OCEANS_MCP_CREDENTIAL_GITHUB")
        );
        assert!(binding.secret_ciphertext.is_none());

        let duplicate = store
            .upsert_mcp_upstream_credential_binding(&UpsertMcpUpstreamCredentialBindingRecord {
                credential_binding_id: None,
                mcp_server_id: server.mcp_server_id,
                owner_scope_kind: McpUpstreamCredentialOwnerScopeKind::User,
                owner_scope_key: scope_key.clone(),
                owner_user_id: Some(user_id),
                owner_team_id: None,
                owner_service_account_id: None,
                material_kind: McpUpstreamCredentialMaterialKind::BearerToken,
                header_name: None,
                storage_kind: McpUpstreamSecretStorageKind::SecretRef,
                secret_ciphertext: None,
                secret_nonce: None,
                secret_key_id: None,
                secret_ref: Some("env/OCEANS_MCP_CREDENTIAL_DUPLICATE".to_string()),
                expires_at: None,
                metadata: Map::new(),
                updated_at: now + Duration::seconds(1),
                expected_server: None,
                expected_replaced: None,
            })
            .await;
        assert!(
            duplicate.is_err(),
            "active credential bindings should be unique per server/scope"
        );

        let active = store
            .get_active_mcp_upstream_credential_binding(server.mcp_server_id, &scope_key)
            .await
            .expect("get active credential")
            .expect("active credential");
        assert_eq!(active.credential_binding_id, binding.credential_binding_id);

        let user_filtered = store
            .list_mcp_upstream_credential_bindings(
                Some(server.mcp_server_id),
                Some(McpUpstreamCredentialOwnerScopeKind::User),
                Some(user_id),
                false,
            )
            .await
            .expect("list user credentials");
        assert_eq!(user_filtered.len(), 1);

        let last_used_at = now + Duration::minutes(5);
        assert!(
            store
                .touch_mcp_upstream_credential_binding_last_used(
                    binding.credential_binding_id,
                    last_used_at,
                )
                .await
                .expect("touch last used")
        );
        let touched = store
            .get_active_mcp_upstream_credential_binding(server.mcp_server_id, &scope_key)
            .await
            .expect("get touched credential")
            .expect("touched credential");
        assert_eq!(
            touched.last_used_at.map(|value| value.unix_timestamp()),
            Some(last_used_at.unix_timestamp())
        );

        let first_lease = Uuid::new_v4();
        let second_lease = Uuid::new_v4();
        assert!(
            store
                .try_acquire_mcp_oauth_refresh_lease(
                    binding.credential_binding_id,
                    first_lease,
                    now,
                    now + Duration::minutes(1),
                )
                .await
                .expect("acquire first refresh lease")
        );
        assert!(
            !store
                .try_acquire_mcp_oauth_refresh_lease(
                    binding.credential_binding_id,
                    second_lease,
                    now + Duration::seconds(1),
                    now + Duration::minutes(2),
                )
                .await
                .expect("reject concurrent refresh lease")
        );
        assert!(
            store
                .try_acquire_mcp_oauth_refresh_lease(
                    binding.credential_binding_id,
                    second_lease,
                    now + Duration::minutes(1),
                    now + Duration::minutes(2),
                )
                .await
                .expect("replace expired refresh lease")
        );
        assert!(
            !store
                .release_mcp_oauth_refresh_lease(binding.credential_binding_id, first_lease)
                .await
                .expect("reject stale refresh lease release")
        );
        assert!(
            store
                .release_mcp_oauth_refresh_lease(binding.credential_binding_id, second_lease)
                .await
                .expect("release refresh lease")
        );

        let revoked = store
            .revoke_mcp_upstream_credential_binding(
                binding.credential_binding_id,
                now + Duration::minutes(10),
            )
            .await
            .expect("revoke credential")
            .expect("active binding revoked");
        assert_eq!(revoked.credential_binding_id, binding.credential_binding_id);
        assert!(revoked.revoked_at.is_some());
        assert!(
            store
                .get_active_mcp_upstream_credential_binding(server.mcp_server_id, &scope_key)
                .await
                .expect("get revoked credential")
                .is_none()
        );
        assert!(
            !store
                .touch_mcp_upstream_credential_binding_last_used(
                    binding.credential_binding_id,
                    now + Duration::minutes(15),
                )
                .await
                .expect("touch revoked credential")
        );
        assert_eq!(
            store
                .list_mcp_upstream_credential_bindings(
                    Some(server.mcp_server_id),
                    None,
                    None,
                    false
                )
                .await
                .expect("list active after revoke")
                .len(),
            0
        );
        assert_eq!(
            store
                .list_mcp_upstream_credential_bindings(Some(server.mcp_server_id), None, None, true)
                .await
                .expect("list revoked")
                .len(),
            1
        );

        let replacement = store
            .upsert_mcp_upstream_credential_binding(&UpsertMcpUpstreamCredentialBindingRecord {
                credential_binding_id: None,
                mcp_server_id: server.mcp_server_id,
                owner_scope_kind: McpUpstreamCredentialOwnerScopeKind::User,
                owner_scope_key: scope_key,
                owner_user_id: Some(user_id),
                owner_team_id: None,
                owner_service_account_id: None,
                material_kind: McpUpstreamCredentialMaterialKind::StaticHeader,
                header_name: Some("X-Api-Key".to_string()),
                storage_kind: McpUpstreamSecretStorageKind::EncryptedBlob,
                secret_ciphertext: Some("ciphertext".to_string()),
                secret_nonce: Some("nonce".to_string()),
                secret_key_id: Some("env/OCEANS_MCP_CREDENTIAL_ENCRYPTION_KEY".to_string()),
                secret_ref: None,
                expires_at: None,
                metadata: Map::new(),
                updated_at: now + Duration::minutes(11),
                expected_server: None,
                expected_replaced: None,
            })
            .await
            .expect("create replacement credential")
            .0;
        assert_eq!(
            replacement.material_kind,
            McpUpstreamCredentialMaterialKind::StaticHeader
        );

        let oauth_user = store
            .create_identity_user(
                "MCP OAuth Refresh User",
                "mcp-oauth-refresh-user@example.com",
                "mcp-oauth-refresh-user@example.com",
                GlobalRole::User,
                AuthMode::Password,
                UserStatus::Active,
            )
            .await
            .expect("create OAuth refresh user");
        let oauth_scope_key = format!("mcp_credential:v1:user:{}", oauth_user.user_id);
        let oauth_binding = store
            .upsert_mcp_upstream_credential_binding(&UpsertMcpUpstreamCredentialBindingRecord {
                credential_binding_id: None,
                mcp_server_id: server.mcp_server_id,
                owner_scope_kind: McpUpstreamCredentialOwnerScopeKind::User,
                owner_scope_key: oauth_scope_key.clone(),
                owner_user_id: Some(oauth_user.user_id),
                owner_team_id: None,
                owner_service_account_id: None,
                material_kind: McpUpstreamCredentialMaterialKind::OauthTokens,
                header_name: None,
                storage_kind: McpUpstreamSecretStorageKind::EncryptedBlob,
                secret_ciphertext: Some("oauth-cipher-v1".to_string()),
                secret_nonce: Some("oauth-nonce-v1".to_string()),
                secret_key_id: Some("oauth-key".to_string()),
                secret_ref: None,
                expires_at: Some(now + Duration::hours(1)),
                metadata: Map::from_iter([("grant".to_string(), json!("v1"))]),
                updated_at: now + Duration::minutes(20),
                expected_server: None,
                expected_replaced: None,
            })
            .await
            .expect("create OAuth credential")
            .0;
        let refreshed = store
            .compare_and_swap_mcp_oauth_credential_refresh(
                &RefreshMcpOauthCredentialBindingRecord {
                    credential_binding_id: oauth_binding.credential_binding_id,
                    expected_secret_ciphertext: "oauth-cipher-v1".to_string(),
                    secret_ciphertext: "oauth-cipher-v2".to_string(),
                    secret_nonce: "oauth-nonce-v2".to_string(),
                    secret_key_id: "oauth-key".to_string(),
                    expires_at: now + Duration::hours(2),
                    metadata: Map::from_iter([("grant".to_string(), json!("v2"))]),
                    updated_at: now + Duration::minutes(21),
                },
            )
            .await
            .expect("refresh OAuth credential")
            .expect("unchanged OAuth binding");
        assert_eq!(
            refreshed.secret_ciphertext.as_deref(),
            Some("oauth-cipher-v2")
        );
        assert_eq!(refreshed.secret_nonce.as_deref(), Some("oauth-nonce-v2"));
        assert_eq!(refreshed.secret_key_id.as_deref(), Some("oauth-key"));
        assert_eq!(
            refreshed.expires_at.map(OffsetDateTime::unix_timestamp),
            Some((now + Duration::hours(2)).unix_timestamp())
        );
        assert_eq!(
            refreshed.updated_at.unix_timestamp(),
            (now + Duration::minutes(21)).unix_timestamp()
        );
        assert_eq!(refreshed.metadata.get("grant"), Some(&json!("v2")));

        let reconnected = store
            .upsert_mcp_upstream_credential_binding(&UpsertMcpUpstreamCredentialBindingRecord {
                credential_binding_id: Some(oauth_binding.credential_binding_id),
                mcp_server_id: server.mcp_server_id,
                owner_scope_kind: McpUpstreamCredentialOwnerScopeKind::User,
                owner_scope_key: oauth_scope_key.clone(),
                owner_user_id: Some(oauth_user.user_id),
                owner_team_id: None,
                owner_service_account_id: None,
                material_kind: McpUpstreamCredentialMaterialKind::OauthTokens,
                header_name: None,
                storage_kind: McpUpstreamSecretStorageKind::EncryptedBlob,
                secret_ciphertext: Some("oauth-cipher-v3".to_string()),
                secret_nonce: Some("oauth-nonce-v3".to_string()),
                secret_key_id: Some("oauth-key".to_string()),
                secret_ref: None,
                expires_at: Some(now + Duration::hours(3)),
                metadata: Map::from_iter([("grant".to_string(), json!("v3"))]),
                updated_at: now + Duration::minutes(22),
                expected_server: None,
                expected_replaced: None,
            })
            .await
            .expect("reconnect OAuth credential");
        let (reconnected, replaced) = reconnected;
        let replaced = replaced.expect("reusing an existing id replaces the binding");
        assert_eq!(
            replaced.credential_binding_id,
            oauth_binding.credential_binding_id
        );
        assert!(
            !store
                .revoke_mcp_oauth_credential_if_unchanged(
                    reconnected.credential_binding_id,
                    "oauth-cipher-v2",
                    now + Duration::minutes(23),
                )
                .await
                .expect("reject stale OAuth revocation")
        );
        assert!(
            store
                .compare_and_swap_mcp_oauth_credential_refresh(
                    &RefreshMcpOauthCredentialBindingRecord {
                        credential_binding_id: reconnected.credential_binding_id,
                        expected_secret_ciphertext: "oauth-cipher-v2".to_string(),
                        secret_ciphertext: "stale-refresh".to_string(),
                        secret_nonce: "stale-nonce".to_string(),
                        secret_key_id: "oauth-key".to_string(),
                        expires_at: now + Duration::hours(4),
                        metadata: Map::new(),
                        updated_at: now + Duration::minutes(24),
                    },
                )
                .await
                .expect("reject stale OAuth refresh")
                .is_none()
        );
        let current = store
            .get_active_mcp_upstream_credential_binding(server.mcp_server_id, &oauth_scope_key)
            .await
            .expect("load reconnected OAuth credential")
            .expect("active OAuth credential");
        assert_eq!(
            current.secret_ciphertext.as_deref(),
            Some("oauth-cipher-v3")
        );
        assert_eq!(current.secret_nonce.as_deref(), Some("oauth-nonce-v3"));
        assert_eq!(current.secret_key_id.as_deref(), Some("oauth-key"));
        assert_eq!(
            current.expires_at.map(OffsetDateTime::unix_timestamp),
            Some((now + Duration::hours(3)).unix_timestamp())
        );
        assert_eq!(
            current.updated_at.unix_timestamp(),
            (now + Duration::minutes(22)).unix_timestamp()
        );
        assert_eq!(current.metadata.get("grant"), Some(&json!("v3")));
        assert!(
            store
                .revoke_mcp_oauth_credential_if_unchanged(
                    current.credential_binding_id,
                    "oauth-cipher-v3",
                    now + Duration::minutes(25),
                )
                .await
                .expect("disconnect unchanged OAuth credential")
        );
        assert!(
            store
                .get_active_mcp_upstream_credential_binding(server.mcp_server_id, &oauth_scope_key,)
                .await
                .expect("load disconnected OAuth credential")
                .is_none()
        );
        assert!(
            store
                .compare_and_swap_mcp_oauth_credential_refresh(
                    &RefreshMcpOauthCredentialBindingRecord {
                        credential_binding_id: current.credential_binding_id,
                        expected_secret_ciphertext: "oauth-cipher-v3".to_string(),
                        secret_ciphertext: "reactivated".to_string(),
                        secret_nonce: "reactivated-nonce".to_string(),
                        secret_key_id: "oauth-key".to_string(),
                        expires_at: now + Duration::hours(4),
                        metadata: Map::new(),
                        updated_at: now + Duration::minutes(26),
                    },
                )
                .await
                .expect("reject refresh after disconnect")
                .is_none()
        );

        // Registered OAuth clients: one per server, and concurrent writers converge.
        assert!(
            store
                .get_mcp_oauth_client(server.mcp_server_id)
                .await
                .expect("get missing OAuth client")
                .is_none()
        );
        let client = gateway_core::McpOauthClientRecord {
            mcp_server_id: server.mcp_server_id,
            issuer: "https://auth.example.com".to_string(),
            redirect_uri: "https://gateway.example.com/api/v1/mcp/oauth/callback".to_string(),
            client_id: "first-client".to_string(),
            token_endpoint_auth_method: "client_secret_basic".to_string(),
            secret_ciphertext: Some("ciphertext".to_string()),
            secret_nonce: Some("nonce".to_string()),
            secret_key_id: Some("env/OCEANS_MCP_CREDENTIAL_ENCRYPTION_KEY".to_string()),
            client_secret_expires_at: Some(now + Duration::days(30)),
            created_at: now,
            updated_at: now,
        };
        let stored = store
            .insert_mcp_oauth_client_if_absent(&client, None)
            .await
            .expect("insert OAuth client");
        assert_eq!(stored.client_id, "first-client");
        assert_eq!(
            stored
                .client_secret_expires_at
                .map(OffsetDateTime::unix_timestamp),
            Some((now + Duration::days(30)).unix_timestamp())
        );
        let losing_writer = gateway_core::McpOauthClientRecord {
            client_id: "second-client".to_string(),
            secret_ciphertext: None,
            secret_nonce: None,
            secret_key_id: None,
            token_endpoint_auth_method: "none".to_string(),
            ..client.clone()
        };
        assert_eq!(
            store
                .insert_mcp_oauth_client_if_absent(&losing_writer, None)
                .await
                .expect("insert racing OAuth client")
                .client_id,
            "first-client"
        );
        assert!(
            !store
                .delete_mcp_oauth_client(server.mcp_server_id, "second-client")
                .await
                .expect("delete other client")
        );
        assert!(
            store
                .delete_mcp_oauth_client(server.mcp_server_id, "first-client")
                .await
                .expect("delete stale client")
        );
        assert_eq!(
            store
                .insert_mcp_oauth_client_if_absent(&losing_writer, None)
                .await
                .expect("insert replacement client")
                .secret_ciphertext,
            None
        );
    }

    async fn exercise_provider_user_credential_repository<S>(store: &S)
    where
        S: GatewayStore + ProviderUserCredentialRepository + Sync,
    {
        let now = OffsetDateTime::now_utc();
        store
            .seed_from_inputs(
                &[SeedProvider {
                    provider_key: "copilot-user-test".to_string(),
                    provider_type: "github_copilot".to_string(),
                    config: json!({"auth_mode": "github_user"}),
                    secrets: None,
                }],
                &[],
                &[],
                &[],
                &[],
                &[],
                &[],
                &[],
            )
            .await
            .expect("seed provider for user credential");
        let user = store
            .create_identity_user(
                "Provider Credential User",
                "provider-credential-user@example.com",
                "provider-credential-user@example.com",
                GlobalRole::User,
                AuthMode::Password,
                UserStatus::Active,
            )
            .await
            .expect("create provider credential user");
        let stored_status = store
            .upsert_provider_user_credential(&UpsertProviderUserCredentialRecord {
                provider_key: "copilot-user-test".to_string(),
                user_id: user.user_id,
                secret_ciphertext: "ciphertext-a".to_string(),
                secret_nonce: "nonce-a".to_string(),
                secret_key_id: "key-a".to_string(),
                updated_at: now,
            })
            .await
            .expect("store provider credential");
        assert_eq!(stored_status.user_id, user.user_id);
        let stored = store
            .get_provider_user_credential("copilot-user-test", user.user_id)
            .await
            .expect("load stored provider credential")
            .expect("stored provider credential");
        assert_eq!(stored.secret_ciphertext, "ciphertext-a");

        let replaced_status = store
            .upsert_provider_user_credential(&UpsertProviderUserCredentialRecord {
                provider_key: "copilot-user-test".to_string(),
                user_id: user.user_id,
                secret_ciphertext: "ciphertext-b".to_string(),
                secret_nonce: "nonce-b".to_string(),
                secret_key_id: "key-b".to_string(),
                updated_at: now + Duration::seconds(1),
            })
            .await
            .expect("replace provider credential");
        assert_eq!(replaced_status.user_id, user.user_id);
        let replaced = store
            .get_provider_user_credential("copilot-user-test", user.user_id)
            .await
            .expect("load replaced provider credential")
            .expect("replaced provider credential");
        assert_ne!(replaced.credential_id, stored.credential_id);
        assert_eq!(replaced.secret_ciphertext, "ciphertext-b");

        let statuses = store
            .list_provider_user_credential_statuses("copilot-user-test")
            .await
            .expect("list provider credential statuses");
        assert_eq!(statuses.len(), 1);
        assert_eq!(statuses[0].user_id, user.user_id);

        assert!(
            !store
                .touch_provider_user_credential(stored.credential_id, now + Duration::seconds(2),)
                .await
                .expect("reject stale provider credential touch")
        );
        assert!(
            store
                .touch_provider_user_credential(replaced.credential_id, now + Duration::seconds(2),)
                .await
                .expect("touch provider credential")
        );
        let touched = store
            .get_provider_user_credential("copilot-user-test", user.user_id)
            .await
            .expect("load provider credential")
            .expect("provider credential");
        assert_eq!(
            touched.last_used_at.map(OffsetDateTime::unix_timestamp),
            Some((now + Duration::seconds(2)).unix_timestamp())
        );
        assert!(
            store
                .touch_provider_user_credential(replaced.credential_id, now + Duration::seconds(1),)
                .await
                .expect("accept out-of-order provider credential touch")
        );
        let touched_out_of_order = store
            .get_provider_user_credential("copilot-user-test", user.user_id)
            .await
            .expect("load provider credential after out-of-order touch")
            .expect("provider credential after out-of-order touch");
        assert_eq!(
            touched_out_of_order
                .last_used_at
                .map(OffsetDateTime::unix_timestamp),
            Some((now + Duration::seconds(2)).unix_timestamp())
        );

        assert!(
            store
                .delete_provider_user_credential("copilot-user-test", user.user_id)
                .await
                .expect("delete provider credential")
        );
        assert!(
            store
                .get_provider_user_credential("copilot-user-test", user.user_id)
                .await
                .expect("load deleted provider credential")
                .is_none()
        );
    }

    async fn exercise_usage_leaderboard_reporting<S>(store: &S)
    where
        S: ApiKeyRepository
            + BudgetRepository
            + GatewayStore
            + IdentityRepository
            + ModelRepository
            + RequestLogRepository
            + Sync,
    {
        let providers = vec![SeedProvider {
            provider_key: "openai-prod".to_string(),
            provider_type: "openai_compat".to_string(),
            config: json!({
                "base_url": "https://api.openai.com/v1",
                "timeout_ms": 120_000
            }),
            secrets: Some(json!({"token": "env.OPENAI_API_KEY"})),
        }];
        let models = vec![
            SeedModel {
                model_key: "fast".to_string(),
                alias_target_model_key: None,
                max_reasoning_effort: None,
                routing: None,
                description: Some("fast tier".to_string()),
                tags: vec!["fast".to_string()],
                rank: 10,
                routes: vec![SeedModelRoute {
                    route_key: None,
                    provider_key: "openai-prod".to_string(),
                    upstream_model: "gpt-4o-mini".to_string(),
                    priority: 10,
                    weight: 1.0,
                    enabled: true,
                    context_window_tokens: None,
                    pricing_override: None,
                    extra_headers: Map::new(),
                    extra_body: Map::new(),
                    capabilities: PartialCapabilities::default(),
                    compatibility: Default::default(),
                    service_tier: None,
                }],
                allowlist: None,
                service_tiers: None,
            },
            SeedModel {
                model_key: "reasoning".to_string(),
                alias_target_model_key: None,
                max_reasoning_effort: None,
                routing: None,
                description: Some("reasoning tier".to_string()),
                tags: vec!["reasoning".to_string()],
                rank: 20,
                routes: vec![SeedModelRoute {
                    route_key: None,
                    provider_key: "openai-prod".to_string(),
                    upstream_model: "gpt-5".to_string(),
                    priority: 10,
                    weight: 1.0,
                    enabled: true,
                    context_window_tokens: None,
                    pricing_override: None,
                    extra_headers: Map::new(),
                    extra_body: Map::new(),
                    capabilities: PartialCapabilities::default(),
                    compatibility: Default::default(),
                    service_tier: None,
                }],
                allowlist: None,
                service_tiers: None,
            },
        ];
        let api_keys = vec![SeedApiKey {
            name: "dev".to_string(),
            public_id: "dev123".to_string(),
            secret_hash: "hash".to_string(),
            service_account_key: "seed-workloads".to_string(),
            allowed_models: vec!["fast".to_string(), "reasoning".to_string()],
        }];
        store
            .seed_from_inputs(
                &providers,
                &models,
                &api_keys,
                &seed_api_key_service_accounts(),
                &[],
                &[],
                &seed_api_key_teams(),
                &[],
            )
            .await
            .expect("seed");

        let api_key = store
            .get_api_key_by_public_id("dev123")
            .await
            .expect("load api key")
            .expect("api key");
        let fast_model = store
            .get_model_by_key("fast")
            .await
            .expect("load fast model")
            .expect("fast model");
        let reasoning_model = store
            .get_model_by_key("reasoning")
            .await
            .expect("load reasoning model")
            .expect("reasoning model");

        let ada = store
            .create_identity_user(
                "Ada",
                "ada@example.com",
                "ada@example.com",
                GlobalRole::User,
                AuthMode::Password,
                UserStatus::Active,
            )
            .await
            .expect("create ada");
        let ben = store
            .create_identity_user(
                "Ben",
                "ben@example.com",
                "ben@example.com",
                GlobalRole::User,
                AuthMode::Password,
                UserStatus::Active,
            )
            .await
            .expect("create ben");
        let cleo = store
            .create_identity_user(
                "Cleo",
                "cleo@example.com",
                "cleo@example.com",
                GlobalRole::User,
                AuthMode::Password,
                UserStatus::Active,
            )
            .await
            .expect("create cleo");

        let ada_bucket_one = OffsetDateTime::parse(
            "2026-03-02T03:00:00Z",
            &time::format_description::well_known::Rfc3339,
        )
        .expect("ada bucket one");
        let ada_bucket_two = OffsetDateTime::parse(
            "2026-03-02T16:00:00Z",
            &time::format_description::well_known::Rfc3339,
        )
        .expect("ada bucket two");
        let ben_bucket = OffsetDateTime::parse(
            "2026-03-04T05:00:00Z",
            &time::format_description::well_known::Rfc3339,
        )
        .expect("ben bucket");
        let ben_bucket_same = OffsetDateTime::parse(
            "2026-03-04T06:00:00Z",
            &time::format_description::well_known::Rfc3339,
        )
        .expect("ben bucket same");
        let cleo_bucket = OffsetDateTime::parse(
            "2026-03-05T02:00:00Z",
            &time::format_description::well_known::Rfc3339,
        )
        .expect("cleo bucket");
        let window_start = OffsetDateTime::parse(
            "2026-03-01T00:00:00Z",
            &time::format_description::well_known::Rfc3339,
        )
        .expect("window start");
        let window_end = OffsetDateTime::parse(
            "2026-03-08T00:00:00Z",
            &time::format_description::well_known::Rfc3339,
        )
        .expect("window end");

        for event in [
            build_usage_ledger_record(
                "leaderboard-ada-fast",
                format!("user:{}", ada.user_id),
                api_key.id,
                Some(ada.user_id),
                None,
                None,
                Some(fast_model.id),
                "gpt-4o-mini",
                UsagePricingStatus::Priced,
                20_000,
                ada_bucket_one,
            ),
            build_usage_ledger_record(
                "leaderboard-ada-reasoning",
                format!("user:{}", ada.user_id),
                api_key.id,
                Some(ada.user_id),
                None,
                None,
                Some(reasoning_model.id),
                "gpt-5",
                UsagePricingStatus::Priced,
                10_000,
                ada_bucket_two,
            ),
            build_usage_ledger_record(
                "leaderboard-ada-unpriced",
                format!("user:{}", ada.user_id),
                api_key.id,
                Some(ada.user_id),
                None,
                None,
                Some(fast_model.id),
                "gpt-4o-mini",
                UsagePricingStatus::Unpriced,
                0,
                ada_bucket_two + Duration::hours(1),
            ),
            build_usage_ledger_record(
                "leaderboard-ada-balanced",
                format!("user:{}", ada.user_id),
                api_key.id,
                Some(ada.user_id),
                None,
                None,
                None,
                "balanced",
                UsagePricingStatus::Unpriced,
                0,
                ada_bucket_two + Duration::hours(2),
            ),
            build_usage_ledger_record(
                "leaderboard-ada-vision",
                format!("user:{}", ada.user_id),
                api_key.id,
                Some(ada.user_id),
                None,
                None,
                None,
                "vision",
                UsagePricingStatus::Unpriced,
                0,
                ada_bucket_two + Duration::hours(3),
            ),
            build_usage_ledger_record(
                "leaderboard-ben-fast",
                format!("user:{}", ben.user_id),
                api_key.id,
                Some(ben.user_id),
                None,
                None,
                Some(fast_model.id),
                "gpt-4o-mini",
                UsagePricingStatus::Priced,
                29_000,
                ben_bucket,
            ),
            build_usage_ledger_record(
                "leaderboard-ben-reasoning",
                format!("user:{}", ben.user_id),
                api_key.id,
                Some(ben.user_id),
                None,
                None,
                Some(reasoning_model.id),
                "gpt-5",
                UsagePricingStatus::Priced,
                1_000,
                ben_bucket_same,
            ),
            build_usage_ledger_record(
                "leaderboard-cleo-fast",
                format!("user:{}", cleo.user_id),
                api_key.id,
                Some(cleo.user_id),
                None,
                None,
                Some(fast_model.id),
                "gpt-4o-mini",
                UsagePricingStatus::Priced,
                15_000,
                cleo_bucket,
            ),
        ] {
            assert!(
                store
                    .insert_usage_ledger_if_absent(&event)
                    .await
                    .expect("insert leaderboard event")
            );
        }

        for log in [
            RequestLogRecord {
                request_log_id: Uuid::new_v4(),
                request_id: "tool-ada-zero".to_string(),
                api_key_id: api_key.id,
                user_id: Some(ada.user_id),
                team_id: None,
                service_account_id: None,
                model_key: "fast".to_string(),
                resolved_model_key: "fast".to_string(),
                provider_key: "openai-prod".to_string(),
                status_code: Some(200),
                latency_ms: Some(20),
                prompt_tokens: Some(1),
                completion_tokens: Some(1),
                total_tokens: Some(2),
                error_code: None,
                has_payload: false,
                request_payload_truncated: false,
                response_payload_truncated: false,
                request_tags: RequestTags::default(),
                tool_cardinality: RequestToolCardinality {
                    referenced_mcp_server_count: None,
                    exposed_tool_count: Some(0),
                    invoked_tool_count: Some(0),
                    filtered_tool_count: None,
                    request_tool_count: None,
                    invoked_distinct_tool_count: None,
                    invoked_mcp_tool_count: None,
                },
                user_agent_raw: Some("opencode/1.2.3".to_string()),
                agent_harness_key: "opencode".to_string(),
                agent_harness_label: "Opencode".to_string(),
                metadata: Map::new(),
                occurred_at: ada_bucket_one,
            },
            RequestLogRecord {
                request_log_id: Uuid::new_v4(),
                request_id: "tool-ada-three".to_string(),
                api_key_id: api_key.id,
                user_id: Some(ada.user_id),
                team_id: None,
                service_account_id: None,
                model_key: "fast".to_string(),
                resolved_model_key: "fast".to_string(),
                provider_key: "openai-prod".to_string(),
                status_code: Some(200),
                latency_ms: Some(20),
                prompt_tokens: None,
                completion_tokens: Some(1),
                total_tokens: Some(2),
                error_code: None,
                has_payload: false,
                request_payload_truncated: false,
                response_payload_truncated: false,
                request_tags: RequestTags::default(),
                tool_cardinality: RequestToolCardinality {
                    referenced_mcp_server_count: None,
                    exposed_tool_count: Some(3),
                    invoked_tool_count: Some(1),
                    filtered_tool_count: None,
                    request_tool_count: None,
                    invoked_distinct_tool_count: None,
                    invoked_mcp_tool_count: None,
                },
                user_agent_raw: Some("opencode/1.2.4".to_string()),
                agent_harness_key: "opencode".to_string(),
                agent_harness_label: "Opencode".to_string(),
                metadata: Map::new(),
                occurred_at: ada_bucket_two,
            },
            RequestLogRecord {
                request_log_id: Uuid::new_v4(),
                request_id: "tool-ada-historical-null".to_string(),
                api_key_id: api_key.id,
                user_id: Some(ada.user_id),
                team_id: None,
                service_account_id: None,
                model_key: "fast".to_string(),
                resolved_model_key: "fast".to_string(),
                provider_key: "openai-prod".to_string(),
                status_code: Some(200),
                latency_ms: Some(20),
                prompt_tokens: None,
                completion_tokens: None,
                total_tokens: None,
                error_code: None,
                has_payload: false,
                request_payload_truncated: false,
                response_payload_truncated: false,
                request_tags: RequestTags::default(),
                tool_cardinality: RequestToolCardinality::default(),
                user_agent_raw: Some("claude-code/2.0.0".to_string()),
                agent_harness_key: "claude_code".to_string(),
                agent_harness_label: "Claude Code".to_string(),
                metadata: Map::new(),
                occurred_at: ada_bucket_two,
            },
        ] {
            store
                .insert_request_log(&log, None)
                .await
                .expect("insert request log for leaderboard tool averages");
        }

        let leaders = store
            .list_usage_user_leaderboard(window_start, window_end, 30)
            .await
            .expect("list usage leaderboard");
        assert_eq!(leaders.len(), 3);
        assert_eq!(leaders[0].user_name, "Ada");
        assert_eq!(leaders[0].priced_cost_usd.as_scaled_i64(), 30_000);
        assert_eq!(leaders[0].total_request_count, 5);
        assert_eq!(leaders[0].top_model_key.as_deref(), Some("fast"));
        assert_eq!(
            leaders[0]
                .most_used_harness
                .as_ref()
                .map(|harness| (harness.key.as_str(), harness.label.as_str())),
            Some(("opencode", "Opencode"))
        );
        assert_eq!(
            leaders[0].tool_cardinality_averages.exposed_tool_count,
            Some(1.5)
        );
        assert_eq!(
            leaders[0].tool_cardinality_averages.invoked_tool_count,
            Some(0.5)
        );
        assert_eq!(
            leaders[0]
                .tool_cardinality_averages
                .referenced_mcp_server_count,
            None
        );
        assert_eq!(leaders[1].user_name, "Ben");
        assert_eq!(leaders[1].priced_cost_usd.as_scaled_i64(), 30_000);
        assert_eq!(leaders[1].total_request_count, 2);
        assert_eq!(leaders[1].top_model_key.as_deref(), Some("fast"));
        assert!(leaders[1].most_used_harness.is_none());
        assert_eq!(leaders[2].user_name, "Cleo");
        assert_eq!(leaders[2].top_model_key.as_deref(), Some("fast"));
        assert!(leaders[2].most_used_harness.is_none());

        let harness_leaders = store
            .list_harness_usage_leaders(window_start, window_end, 30)
            .await
            .expect("list harness usage leaders");
        assert_eq!(harness_leaders.len(), 2);
        assert_eq!(harness_leaders[0].agent_harness_key, "opencode");
        assert_eq!(harness_leaders[0].request_count, 2);
        assert_eq!(harness_leaders[0].prompt_tokens, None);
        assert_eq!(harness_leaders[0].completion_tokens, Some(2));
        assert_eq!(harness_leaders[0].total_tokens, Some(4));
        assert_eq!(harness_leaders[1].agent_harness_key, "claude_code");
        assert_eq!(harness_leaders[1].request_count, 1);
        assert_eq!(harness_leaders[1].prompt_tokens, None);
        assert_eq!(harness_leaders[1].completion_tokens, None);
        assert_eq!(harness_leaders[1].total_tokens, None);

        let bucket_rows = store
            .list_usage_user_bucket_aggregates(
                window_start,
                window_end,
                12,
                &[ada.user_id, ben.user_id],
            )
            .await
            .expect("list usage bucket aggregates");
        assert_eq!(bucket_rows.len(), 3);
        assert_eq!(bucket_rows[0].user_id, ada.user_id);
        assert_eq!(
            bucket_rows[0].bucket_start,
            ada_bucket_one
                .replace_hour(0)
                .expect("bucket hour")
                .replace_minute(0)
                .expect("bucket minute")
                .replace_second(0)
                .expect("bucket second")
        );
        assert_eq!(bucket_rows[0].priced_cost_usd.as_scaled_i64(), 20_000);
        assert_eq!(bucket_rows[1].user_id, ada.user_id);
        assert_eq!(
            bucket_rows[1].bucket_start,
            ada_bucket_two
                .replace_hour(12)
                .expect("bucket hour")
                .replace_minute(0)
                .expect("bucket minute")
                .replace_second(0)
                .expect("bucket second")
        );
        assert_eq!(bucket_rows[1].priced_cost_usd.as_scaled_i64(), 10_000);
        assert_eq!(bucket_rows[2].user_id, ben.user_id);
        assert_eq!(
            bucket_rows[2].bucket_start,
            ben_bucket
                .replace_hour(0)
                .expect("bucket hour")
                .replace_minute(0)
                .expect("bucket minute")
                .replace_second(0)
                .expect("bucket second")
        );
        assert_eq!(bucket_rows[2].priced_cost_usd.as_scaled_i64(), 30_000);
    }

    async fn insert_libsql_oidc_provider(store: &LibsqlStore, provider_key: &str) -> String {
        let provider_id = format!("oidc-{provider_key}");
        let now = OffsetDateTime::now_utc().unix_timestamp();
        store
            .connection()
            .execute(
                r#"
                INSERT INTO oidc_providers (
                    oidc_provider_id, provider_key, provider_type, issuer_url, client_id,
                    client_secret_ref, scopes_json, enabled, created_at, updated_at
                ) VALUES (?1, ?2, 'generic_oidc', 'https://id.example.com', 'client-id',
                          'env.OIDC_CLIENT_SECRET', '["openid","email","profile"]', 1, ?3, ?3)
                "#,
                libsql::params![provider_id.as_str(), provider_key, now],
            )
            .await
            .expect("insert oidc provider");
        provider_id
    }

    async fn insert_postgres_oidc_provider(store: &PostgresStore, provider_key: &str) -> String {
        let provider_id = format!("oidc-{provider_key}");
        let now = OffsetDateTime::now_utc().unix_timestamp();
        sqlx::query(
            r#"
            INSERT INTO oidc_providers (
                oidc_provider_id, provider_key, provider_type, issuer_url, client_id,
                client_secret_ref, scopes_json, enabled, created_at, updated_at
            ) VALUES ($1, $2, 'generic_oidc', 'https://id.example.com', 'client-id',
                      'env.OIDC_CLIENT_SECRET', '["openid","email","profile"]', 1, $3, $3)
            "#,
        )
        .bind(provider_id.as_str())
        .bind(provider_key)
        .bind(now)
        .execute(store.pool())
        .await
        .expect("insert oidc provider");
        provider_id
    }

    #[tokio::test]
    #[serial]
    async fn libsql_password_invitation_revoke_reports_whether_it_changed() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");
        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");
        let user = store
            .create_identity_user(
                "Invitee",
                "invitee@example.com",
                "invitee@example.com",
                GlobalRole::User,
                AuthMode::Password,
                UserStatus::Invited,
            )
            .await
            .expect("create user");
        let now = OffsetDateTime::now_utc();
        // SSO activation moves an invited user to active once.
        assert!(
            store
                .transition_user_status(user.user_id, UserStatus::Invited, UserStatus::Active, now)
                .await
                .expect("activate")
        );
        assert!(
            !store
                .transition_user_status(user.user_id, UserStatus::Invited, UserStatus::Active, now)
                .await
                .expect("activate again")
        );
        store
            .create_password_invitation(
                Uuid::new_v4(),
                user.user_id,
                "token-hash",
                now + Duration::days(7),
                now,
            )
            .await
            .expect("invitation");
        // Audit progress is marked from this flag, so a retry must report false.
        assert!(
            store
                .revoke_password_invitations_for_user(user.user_id, now)
                .await
                .expect("revoke")
        );
        assert!(
            !store
                .revoke_password_invitations_for_user(user.user_id, now)
                .await
                .expect("revoke again")
        );

        // Redeeming claims an invitation once; a racing second redemption gets
        // `false` and changes nothing.
        let invitation = store
            .create_password_invitation(
                Uuid::new_v4(),
                user.user_id,
                "token-hash-2",
                now + Duration::days(7),
                now,
            )
            .await
            .expect("second invitation");
        assert!(
            store
                .redeem_password_invitation(
                    invitation.invitation_id,
                    user.user_id,
                    "first-hash",
                    now
                )
                .await
                .expect("redeem")
        );
        assert!(
            !store
                .redeem_password_invitation(
                    invitation.invitation_id,
                    user.user_id,
                    "second-hash",
                    now
                )
                .await
                .expect("redeem again")
        );
        let redeemed = store
            .get_user_by_id(user.user_id)
            .await
            .expect("load user")
            .expect("user exists");
        assert_eq!(redeemed.status, UserStatus::Active);
        assert_eq!(
            store
                .get_user_password_auth(user.user_id)
                .await
                .expect("load password")
                .expect("password stored")
                .password_hash,
            "first-hash",
            "the losing redemption must not replace the password"
        );
    }

    #[tokio::test]
    #[serial]
    async fn libsql_oidc_login_state_consumes_once() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");
        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");
        let provider_id = insert_libsql_oidc_provider(&store, "authentik").await;
        let now = OffsetDateTime::now_utc();
        let state = OidcLoginStateRecord {
            state_hash: "state-hash".to_string(),
            oidc_provider_id: provider_id.clone(),
            nonce: "nonce".to_string(),
            pkce_verifier: "verifier".to_string(),
            redirect_to: "/admin".to_string(),
            login_hint: Some("sso-user@example.com".to_string()),
            expires_at: now + Duration::minutes(10),
            consumed_at: None,
            created_at: now,
        };

        store
            .create_oidc_login_state(&state)
            .await
            .expect("create login state");

        let consumed = store
            .consume_oidc_login_state("state-hash", now + Duration::seconds(1))
            .await
            .expect("consume state")
            .expect("state exists");
        assert_eq!(consumed.oidc_provider_id, provider_id);
        assert_eq!(consumed.redirect_to, "/admin");
        assert!(consumed.consumed_at.is_some());

        let reused = store
            .consume_oidc_login_state("state-hash", now + Duration::seconds(2))
            .await
            .expect("consume reused state");
        assert!(reused.is_none());
    }

    #[tokio::test]
    #[serial]
    async fn postgres_oidc_login_state_consumes_once() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres oidc login state test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");
        let provider_id = insert_postgres_oidc_provider(&store, "authentik").await;
        let now = OffsetDateTime::now_utc();
        let state = OidcLoginStateRecord {
            state_hash: "state-hash".to_string(),
            oidc_provider_id: provider_id.clone(),
            nonce: "nonce".to_string(),
            pkce_verifier: "verifier".to_string(),
            redirect_to: "/admin".to_string(),
            login_hint: Some("sso-user@example.com".to_string()),
            expires_at: now + Duration::minutes(10),
            consumed_at: None,
            created_at: now,
        };

        store
            .create_oidc_login_state(&state)
            .await
            .expect("create login state");

        let consumed = store
            .consume_oidc_login_state("state-hash", now + Duration::seconds(1))
            .await
            .expect("consume state")
            .expect("state exists");
        assert_eq!(consumed.oidc_provider_id, provider_id);
        assert_eq!(consumed.redirect_to, "/admin");
        assert!(consumed.consumed_at.is_some());

        let reused = store
            .consume_oidc_login_state("state-hash", now + Duration::seconds(2))
            .await
            .expect("consume reused state");
        assert!(reused.is_none());

        store.pool().close().await;
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn libsql_review_agent_repository_persists_prs_runs_and_metrics() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");
        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        exercise_review_agent_repository(&store).await;

        let mut tables = store
            .connection()
            .query(
                "SELECT name FROM sqlite_master WHERE type = 'table' AND name LIKE 'review_agent_%'",
                (),
            )
            .await
            .expect("list review agent tables");
        let mut table_names = Vec::new();
        while let Some(row) = tables.next().await.expect("next table") {
            table_names.push(row.get::<String>(0).expect("table name"));
        }
        assert!(!table_names.contains(&"review_agent_tokens".to_string()));

        let mut columns = store
            .connection()
            .query("PRAGMA table_info(review_agent_runs)", ())
            .await
            .expect("review agent run columns");
        let mut column_names = Vec::new();
        while let Some(row) = columns.next().await.expect("next column") {
            column_names.push(row.get::<String>(1).expect("column name"));
        }
        for prohibited in [
            "raw_diff",
            "code_snapshot",
            "prompt",
            "transcript",
            "model_output",
        ] {
            assert!(
                column_names
                    .iter()
                    .all(|column| !column.contains(prohibited)),
                "review_agent_runs should not persist {prohibited}"
            );
        }
    }

    #[tokio::test]
    #[serial]
    async fn postgres_review_agent_repository_persists_prs_runs_and_metrics() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!("skipping postgres review agent test because TEST_POSTGRES_URL is not set");
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        exercise_review_agent_repository(&store).await;

        let token_table_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM information_schema.tables WHERE table_name = 'review_agent_tokens'",
        )
        .fetch_one(store.pool())
        .await
        .expect("check token table");
        assert_eq!(token_table_count, 0);

        let column_names: Vec<String> = sqlx::query_scalar(
            "SELECT column_name FROM information_schema.columns WHERE table_name = 'review_agent_runs'",
        )
        .fetch_all(store.pool())
        .await
        .expect("review agent run columns");
        for prohibited in [
            "raw_diff",
            "code_snapshot",
            "prompt",
            "transcript",
            "model_output",
        ] {
            assert!(
                column_names
                    .iter()
                    .all(|column| !column.contains(prohibited)),
                "review_agent_runs should not persist {prohibited}"
            );
        }

        store.pool().close().await;
        drop_postgres_test_database(&test_db).await;
    }

    async fn exercise_budget_alert_repository<R>(repo: &R)
    where
        R: BudgetAlertRepository + Sync,
    {
        let now = OffsetDateTime::now_utc()
            .replace_nanosecond(0)
            .expect("zero nanos");
        let alert_one = BudgetAlertRecord {
            budget_alert_id: Uuid::new_v4(),
            ownership_scope_key: format!("user:{}", Uuid::new_v4()),
            owner_kind: ApiKeyOwnerKind::User,
            owner_id: Uuid::new_v4(),
            owner_name: "Member One".to_string(),
            budget_id: Uuid::new_v4(),
            cadence: BudgetCadence::Monthly,
            threshold_bps: 2_000,
            window_start: now - Duration::days(10),
            window_end: now + Duration::days(20),
            spend_before_usd: Money4::from_scaled(7_500_000),
            spend_after_usd: Money4::from_scaled(8_200_000),
            remaining_budget_usd: Money4::from_scaled(1_800_000),
            created_at: now - Duration::minutes(5),
            updated_at: now - Duration::minutes(5),
        };
        let pending_delivery = BudgetAlertDeliveryRecord {
            budget_alert_delivery_id: Uuid::new_v4(),
            budget_alert_id: alert_one.budget_alert_id,
            channel: BudgetAlertChannel::Email,
            delivery_status: BudgetAlertDeliveryStatus::Pending,
            recipient: Some("member.one@example.com".to_string()),
            provider_message_id: None,
            failure_reason: None,
            queued_at: alert_one.created_at,
            last_attempted_at: None,
            sent_at: None,
            updated_at: alert_one.created_at,
        };

        assert!(
            repo.create_budget_alert_with_deliveries(
                &alert_one,
                std::slice::from_ref(&pending_delivery),
            )
            .await
            .expect("insert first alert")
        );
        assert!(
            !repo
                .create_budget_alert_with_deliveries(
                    &alert_one,
                    std::slice::from_ref(&pending_delivery),
                )
                .await
                .expect("suppress duplicate alert")
        );

        let reconfigured_alert = BudgetAlertRecord {
            budget_alert_id: Uuid::new_v4(),
            ownership_scope_key: alert_one.ownership_scope_key.clone(),
            owner_kind: alert_one.owner_kind,
            owner_id: alert_one.owner_id,
            owner_name: alert_one.owner_name.clone(),
            budget_id: Uuid::new_v4(),
            cadence: BudgetCadence::Weekly,
            threshold_bps: alert_one.threshold_bps,
            window_start: alert_one.window_start,
            window_end: alert_one.window_end,
            spend_before_usd: alert_one.spend_before_usd,
            spend_after_usd: alert_one.spend_after_usd,
            remaining_budget_usd: alert_one.remaining_budget_usd,
            created_at: now - Duration::minutes(3),
            updated_at: now - Duration::minutes(3),
        };
        let reconfigured_delivery = BudgetAlertDeliveryRecord {
            budget_alert_delivery_id: Uuid::new_v4(),
            budget_alert_id: reconfigured_alert.budget_alert_id,
            channel: BudgetAlertChannel::Email,
            delivery_status: BudgetAlertDeliveryStatus::Failed,
            recipient: Some("member.one@example.com".to_string()),
            provider_message_id: None,
            failure_reason: Some("smtp timeout".to_string()),
            queued_at: reconfigured_alert.created_at,
            last_attempted_at: Some(reconfigured_alert.created_at + Duration::seconds(5)),
            sent_at: None,
            updated_at: reconfigured_alert.created_at + Duration::seconds(5),
        };
        assert!(
            repo.create_budget_alert_with_deliveries(
                &reconfigured_alert,
                std::slice::from_ref(&reconfigured_delivery),
            )
            .await
            .expect("allow alert for reconfigured budget in same window")
        );

        let alert_two = BudgetAlertRecord {
            budget_alert_id: Uuid::new_v4(),
            ownership_scope_key: format!("service_account:{}", Uuid::new_v4()),
            owner_kind: ApiKeyOwnerKind::ServiceAccount,
            owner_id: Uuid::new_v4(),
            owner_name: "Ops Automation".to_string(),
            budget_id: Uuid::new_v4(),
            cadence: BudgetCadence::Weekly,
            threshold_bps: 2_000,
            window_start: now - Duration::days(7),
            window_end: now,
            spend_before_usd: Money4::from_scaled(90_000),
            spend_after_usd: Money4::from_scaled(95_000),
            remaining_budget_usd: Money4::from_scaled(5_000),
            created_at: now - Duration::minutes(1),
            updated_at: now - Duration::minutes(1),
        };
        let failed_delivery = BudgetAlertDeliveryRecord {
            budget_alert_delivery_id: Uuid::new_v4(),
            budget_alert_id: alert_two.budget_alert_id,
            channel: BudgetAlertChannel::Email,
            delivery_status: BudgetAlertDeliveryStatus::Failed,
            recipient: Some("ops@example.com".to_string()),
            provider_message_id: None,
            failure_reason: Some("smtp timeout".to_string()),
            queued_at: alert_two.created_at,
            last_attempted_at: Some(alert_two.created_at + Duration::seconds(10)),
            sent_at: None,
            updated_at: alert_two.created_at + Duration::seconds(10),
        };
        assert!(
            repo.create_budget_alert_with_deliveries(
                &alert_two,
                std::slice::from_ref(&failed_delivery),
            )
            .await
            .expect("insert failed alert")
        );

        let page = repo
            .list_budget_alert_history(&BudgetAlertHistoryQuery {
                page: 1,
                page_size: 10,
                owner_kind: None,
                channel: None,
                delivery_status: None,
            })
            .await
            .expect("list all alert history");
        assert_eq!(page.total, 3);
        assert_eq!(page.items.len(), 3);
        assert_eq!(page.items[0].budget_alert_id, alert_two.budget_alert_id);
        assert_eq!(
            page.items[0].delivery_status,
            BudgetAlertDeliveryStatus::Failed
        );
        assert_eq!(page.items[0].recipient_summary, "ops@example.com");
        assert_eq!(
            page.items[0].failure_reason.as_deref(),
            Some("smtp timeout")
        );
        assert_eq!(
            page.items[1].budget_alert_id,
            reconfigured_alert.budget_alert_id
        );
        assert_eq!(page.items[1].cadence, BudgetCadence::Weekly);
        assert_eq!(page.items[2].budget_alert_id, alert_one.budget_alert_id);
        assert_eq!(page.items[2].cadence, BudgetCadence::Monthly);

        let service_account_only = repo
            .list_budget_alert_history(&BudgetAlertHistoryQuery {
                page: 1,
                page_size: 10,
                owner_kind: Some(ApiKeyOwnerKind::ServiceAccount),
                channel: Some(BudgetAlertChannel::Email),
                delivery_status: Some(BudgetAlertDeliveryStatus::Failed),
            })
            .await
            .expect("filter alert history");
        assert_eq!(service_account_only.total, 1);
        assert_eq!(
            service_account_only.items[0].budget_alert_id,
            alert_two.budget_alert_id
        );

        let claimed_at = now + Duration::minutes(1);
        let claimed = repo
            .claim_pending_budget_alert_delivery_tasks(10, claimed_at)
            .await
            .expect("claim pending deliveries");
        assert_eq!(claimed.len(), 1);
        assert_eq!(
            claimed[0].delivery.budget_alert_delivery_id,
            pending_delivery.budget_alert_delivery_id
        );
        assert_eq!(claimed[0].alert.budget_alert_id, alert_one.budget_alert_id);

        let claimed_again = repo
            .claim_pending_budget_alert_delivery_tasks(10, claimed_at + Duration::seconds(5))
            .await
            .expect("avoid reclaiming in-flight delivery");
        assert!(claimed_again.is_empty());

        let sent_at = claimed_at + Duration::seconds(30);
        repo.mark_budget_alert_delivery_sent(
            pending_delivery.budget_alert_delivery_id,
            Some("smtp-123"),
            sent_at,
        )
        .await
        .expect("mark delivery sent");

        let sent_page = repo
            .list_budget_alert_history(&BudgetAlertHistoryQuery {
                page: 1,
                page_size: 10,
                owner_kind: Some(ApiKeyOwnerKind::User),
                channel: Some(BudgetAlertChannel::Email),
                delivery_status: Some(BudgetAlertDeliveryStatus::Sent),
            })
            .await
            .expect("list sent alerts");
        assert_eq!(sent_page.total, 1);
        assert_eq!(
            sent_page.items[0].budget_alert_id,
            alert_one.budget_alert_id
        );
        assert_eq!(
            sent_page.items[0].delivery_status,
            BudgetAlertDeliveryStatus::Sent
        );
        assert_eq!(sent_page.items[0].last_attempted_at, Some(claimed_at));
        assert_eq!(sent_page.items[0].sent_at, Some(sent_at));
        assert_eq!(
            sent_page.items[0].recipient_summary,
            "member.one@example.com"
        );
    }

    #[tokio::test]
    #[serial]
    async fn migrations_apply_and_are_idempotent() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");

        run_migrations(&db_path)
            .await
            .expect("initial migration run");
        run_migrations(&db_path)
            .await
            .expect("idempotent migration run");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        store.ping().await.expect("ping");
    }

    #[tokio::test]
    #[serial]
    async fn migration_status_reports_pending_versions_before_first_apply() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");

        let status = status_migrations_with_options(&StoreConnectionOptions::Libsql {
            path: db_path.clone(),
        })
        .await
        .expect("status");

        assert_eq!(status.backend, "libsql");
        assert_eq!(status.pending_count(), MIGRATION_REGISTRY.len());
        assert!(status.entries.iter().all(|entry| !entry.applied));
    }

    #[tokio::test]
    #[serial]
    async fn migration_check_fails_when_pending_versions_exist() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");

        let error =
            check_migrations_with_options(&StoreConnectionOptions::Libsql { path: db_path })
                .await
                .expect_err("check should fail");
        assert!(error.to_string().contains("pending migrations"));
    }

    #[tokio::test]
    #[serial]
    async fn libsql_budget_source_migration_marks_legacy_inactive_budgets_as_deactivated() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        let db = libsql::Builder::new_local(db_path.to_str().expect("db path"))
            .build()
            .await
            .expect("db");
        let conn = db.connect().expect("connection");

        conn.execute(
            r#"
            CREATE TABLE IF NOT EXISTS refinery_schema_history (
                version INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                applied_on INTEGER NOT NULL,
                checksum TEXT NOT NULL
            )
            "#,
            (),
        )
        .await
        .expect("schema history");

        for migration in MIGRATION_REGISTRY
            .iter()
            .filter(|migration| migration.version < 38)
        {
            conn.execute_batch(migration.sql_for(MigrationBackend::Libsql))
                .await
                .unwrap_or_else(|error| panic!("apply migration {}: {error}", migration.version));
            conn.execute(
                r#"
                INSERT INTO refinery_schema_history (version, name, applied_on, checksum)
                VALUES (?1, ?2, unixepoch(), ?3)
                "#,
                libsql::params![migration.version as i64, migration.name, migration.checksum],
            )
            .await
            .unwrap_or_else(|error| panic!("record migration {}: {error}", migration.version));
        }

        let now = OffsetDateTime::now_utc().unix_timestamp();
        let user_id = Uuid::new_v4();
        conn.execute(
            r#"
            INSERT INTO users (
              user_id, name, email, email_normalized, global_role, auth_mode, status,
              request_logging_enabled, model_access_mode, created_at, updated_at
            ) VALUES (?1, 'User One', 'user@example.com', 'user@example.com', 'user', 'password', 'active', 1, 'all', ?2, ?2)
            "#,
            libsql::params![user_id.to_string(), now],
        )
        .await
        .expect("user");
        conn.execute(
            r#"
            INSERT INTO budgets (
                budget_id, scope_kind, scope_key, user_id, cadence, amount_10000,
                hard_limit, timezone, is_active, created_at, updated_at
            ) VALUES (?1, 'user', ?2, ?3, 'daily', 100000, 1, 'UTC', 0, ?4, ?4)
            "#,
            libsql::params![
                Uuid::new_v4().to_string(),
                format!("budget:v1:user:{user_id}"),
                user_id.to_string(),
                now
            ],
        )
        .await
        .expect("legacy inactive budget");

        run_migrations(&db_path).await.expect("apply v38");

        let mut rows = conn
            .query(
                "SELECT source_kind, source_key FROM budgets WHERE user_id = ?1",
                [user_id.to_string()],
            )
            .await
            .expect("source query");
        let row = rows
            .next()
            .await
            .expect("source row fetch")
            .expect("source row");
        let source_kind: String = row.get(0).expect("source kind");
        let source_key: String = row.get(1).expect("source key");
        assert_eq!(source_kind, "manual");
        assert_eq!(source_key, "deactivated");
    }

    #[tokio::test]
    #[serial]
    async fn libsql_service_account_source_migration_rebuild_preserves_existing_budgets() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        let db = libsql::Builder::new_local(db_path.to_str().expect("db path"))
            .build()
            .await
            .expect("db");
        let conn = db.connect().expect("connection");
        conn.execute("PRAGMA foreign_keys = ON", ())
            .await
            .expect("enable foreign keys");

        conn.execute(
            r#"
            CREATE TABLE IF NOT EXISTS refinery_schema_history (
                version INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                applied_on INTEGER NOT NULL,
                checksum TEXT NOT NULL
            )
            "#,
            (),
        )
        .await
        .expect("schema history");

        for migration in MIGRATION_REGISTRY
            .iter()
            .filter(|migration| migration.version < 51)
        {
            conn.execute_batch(migration.sql_for(MigrationBackend::Libsql))
                .await
                .unwrap_or_else(|error| panic!("apply migration {}: {error}", migration.version));
            conn.execute(
                r#"
                INSERT INTO refinery_schema_history (version, name, applied_on, checksum)
                VALUES (?1, ?2, unixepoch(), ?3)
                "#,
                libsql::params![migration.version as i64, migration.name, migration.checksum],
            )
            .await
            .unwrap_or_else(|error| panic!("record migration {}: {error}", migration.version));
        }

        let now = OffsetDateTime::now_utc().unix_timestamp();
        let user_id = Uuid::new_v4();
        let service_account_id = Uuid::new_v4();
        conn.execute(
            r#"
            INSERT INTO users (
              user_id, name, email, email_normalized, global_role, auth_mode, status,
              request_logging_enabled, model_access_mode, created_at, updated_at
            ) VALUES (?1, 'User One', 'user@example.com', 'user@example.com', 'user', 'password', 'active', 1, 'all', ?2, ?2)
            "#,
            libsql::params![user_id.to_string(), now],
        )
        .await
        .expect("user");
        let team_id = Uuid::new_v4();
        conn.execute(
            r#"
            INSERT INTO teams (team_id, team_key, team_name, status, model_access_mode, created_at, updated_at)
            VALUES (?1, 'platform', 'Platform', 'active', 'all', ?2, ?2)
            "#,
            libsql::params![team_id.to_string(), now],
        )
        .await
        .expect("team");
        conn.execute(
            r#"
            INSERT INTO service_accounts (
              service_account_id, team_id, service_account_key, service_account_name, status,
              model_access_mode, metadata_json, created_at, updated_at
            ) VALUES (?1, ?2, 'ci-indexer', 'CI Indexer', 'active', 'all', '{}', ?3, ?3)
            "#,
            libsql::params![service_account_id.to_string(), team_id.to_string(), now],
        )
        .await
        .expect("service account");

        let active_budget_id = Uuid::new_v4().to_string();
        let inactive_budget_id = Uuid::new_v4().to_string();
        let sa_budget_id = Uuid::new_v4().to_string();
        let insert_budget = r#"
            INSERT INTO budgets (
                budget_id, scope_kind, scope_key, user_id, service_account_id, model_id, upstream_model,
                cadence, amount_10000, hard_limit, timezone, is_active, created_at, updated_at,
                source_kind, source_key
            ) VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
        "#;
        conn.execute(
            insert_budget,
            libsql::params![
                active_budget_id.as_str(),
                "user",
                format!("budget:v1:user:{user_id}"),
                user_id.to_string(),
                libsql::Value::Null,
                libsql::Value::Null,
                "monthly",
                800_000_i64,
                1_i64,
                "Europe/London",
                1_i64,
                now - 100,
                now - 50,
                "config_user_override",
                "user@example.com",
            ],
        )
        .await
        .expect("active user budget");
        conn.execute(
            insert_budget,
            libsql::params![
                inactive_budget_id.as_str(),
                "user_model",
                format!("budget:v1:user:{user_id}:upstream_model:gpt-4"),
                user_id.to_string(),
                libsql::Value::Null,
                "gpt-4",
                "daily",
                400_000_i64,
                0_i64,
                "UTC",
                0_i64,
                now - 200,
                now - 150,
                "manual",
                "deactivated",
            ],
        )
        .await
        .expect("inactive user model budget");
        conn.execute(
            insert_budget,
            libsql::params![
                sa_budget_id.as_str(),
                "service_account",
                format!("budget:v1:service_account:{service_account_id}"),
                libsql::Value::Null,
                service_account_id.to_string(),
                libsql::Value::Null,
                "weekly",
                250_000_i64,
                1_i64,
                "UTC",
                1_i64,
                now - 10,
                now - 5,
                "manual",
                libsql::Value::Null,
            ],
        )
        .await
        .expect("active service account budget");

        run_migrations(&db_path).await.expect("apply v51");

        let mut rows = conn
            .query(
                r#"
                SELECT budget_id, scope_kind, scope_key, user_id, service_account_id, model_id,
                       upstream_model, cadence, amount_10000, hard_limit, timezone, is_active,
                       created_at, updated_at, source_kind, source_key
                FROM budgets ORDER BY created_at
                "#,
                (),
            )
            .await
            .expect("budgets after rebuild");
        let mut survivors: Vec<Vec<libsql::Value>> = Vec::new();
        while let Some(row) = rows.next().await.expect("row fetch") {
            survivors.push(
                (0..16)
                    .map(|index| row.get_value(index).expect("column"))
                    .collect(),
            );
        }
        use libsql::Value::{Integer, Null, Text};
        assert_eq!(
            survivors,
            vec![
                vec![
                    Text(inactive_budget_id.clone()),
                    Text("user_model".into()),
                    Text(format!("budget:v1:user:{user_id}:upstream_model:gpt-4")),
                    Text(user_id.to_string()),
                    Null,
                    Null,
                    Text("gpt-4".into()),
                    Text("daily".into()),
                    Integer(400_000),
                    Integer(0),
                    Text("UTC".into()),
                    Integer(0),
                    Integer(now - 200),
                    Integer(now - 150),
                    Text("manual".into()),
                    Text("deactivated".into()),
                ],
                vec![
                    Text(active_budget_id.clone()),
                    Text("user".into()),
                    Text(format!("budget:v1:user:{user_id}")),
                    Text(user_id.to_string()),
                    Null,
                    Null,
                    Null,
                    Text("monthly".into()),
                    Integer(800_000),
                    Integer(1),
                    Text("Europe/London".into()),
                    Integer(1),
                    Integer(now - 100),
                    Integer(now - 50),
                    Text("config_user_override".into()),
                    Text("user@example.com".into()),
                ],
                vec![
                    Text(sa_budget_id.clone()),
                    Text("service_account".into()),
                    Text(format!("budget:v1:service_account:{service_account_id}")),
                    Null,
                    Text(service_account_id.to_string()),
                    Null,
                    Null,
                    Text("weekly".into()),
                    Integer(250_000),
                    Integer(1),
                    Text("UTC".into()),
                    Integer(1),
                    Integer(now - 10),
                    Integer(now - 5),
                    Text("manual".into()),
                    Null,
                ],
            ]
        );

        // The partial unique index on active scope keys survives the rebuild.
        let duplicate_active = conn
            .execute(
                insert_budget,
                libsql::params![
                    Uuid::new_v4().to_string(),
                    "user",
                    format!("budget:v1:user:{user_id}"),
                    user_id.to_string(),
                    libsql::Value::Null,
                    libsql::Value::Null,
                    "daily",
                    1_i64,
                    1_i64,
                    "UTC",
                    1_i64,
                    now,
                    now,
                    "manual",
                    libsql::Value::Null,
                ],
            )
            .await;
        assert!(
            duplicate_active
                .as_ref()
                .is_err_and(|error| error.to_string().contains("UNIQUE constraint failed")),
            "second active budget for the same scope should be rejected: {duplicate_active:?}"
        );

        // The widened CHECK accepts the new service-account source kind.
        conn.execute(
            "UPDATE budgets SET source_kind = 'config_service_account', source_key = ?2 WHERE budget_id = ?1",
            libsql::params![sa_budget_id.as_str(), service_account_id.to_string()],
        )
        .await
        .expect("service account source kind accepted");
        let rejected = conn
            .execute(
                "UPDATE budgets SET source_kind = 'bogus' WHERE budget_id = ?1",
                [sa_budget_id.as_str()],
            )
            .await;
        assert!(
            rejected
                .as_ref()
                .is_err_and(|error| error.to_string().contains("CHECK constraint failed")),
            "unknown source kind should be rejected: {rejected:?}"
        );

        // Foreign keys are re-declared with ON DELETE CASCADE.
        conn.execute(
            "DELETE FROM service_accounts WHERE service_account_id = ?1",
            [service_account_id.to_string()],
        )
        .await
        .expect("delete service account");
        conn.execute(
            "DELETE FROM users WHERE user_id = ?1",
            [user_id.to_string()],
        )
        .await
        .expect("delete user");
        let mut remaining = conn
            .query("SELECT COUNT(*) FROM budgets", ())
            .await
            .expect("count");
        let count: i64 = remaining
            .next()
            .await
            .expect("count fetch")
            .expect("count row")
            .get(0)
            .expect("count value");
        assert_eq!(count, 0, "budgets should cascade with their owners");
    }

    #[tokio::test]
    #[serial]
    async fn libsql_migration_commands_reject_legacy_history() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        let options = StoreConnectionOptions::Libsql {
            path: db_path.clone(),
        };

        insert_libsql_history_entry(&db_path, 1, "init", "V1__init.sql")
            .await
            .expect("legacy history row");

        assert_database_reset_required(
            status_migrations_with_options(&options)
                .await
                .expect_err("status should reject legacy history"),
        );
        assert_database_reset_required(
            check_migrations_with_options(&options)
                .await
                .expect_err("check should reject legacy history"),
        );
        assert_database_reset_required(
            run_migrations_with_options(&options)
                .await
                .expect_err("apply should reject legacy history"),
        );
    }

    #[tokio::test]
    #[serial]
    async fn libsql_migration_commands_reject_empty_history_when_app_tables_exist() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        let options = StoreConnectionOptions::Libsql {
            path: db_path.clone(),
        };

        insert_libsql_application_table_without_history(&db_path)
            .await
            .expect("application table");

        assert_database_reset_required(
            status_migrations_with_options(&options)
                .await
                .expect_err("status should reject empty history with app tables"),
        );
        assert_database_reset_required(
            check_migrations_with_options(&options)
                .await
                .expect_err("check should reject empty history with app tables"),
        );
        assert_database_reset_required(
            run_migrations_with_options(&options)
                .await
                .expect_err("apply should reject empty history with app tables"),
        );
    }

    #[tokio::test]
    #[serial]
    async fn libsql_migration_status_rejects_manifest_identity_mismatch() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");

        insert_libsql_history_entry(
            &db_path,
            i64::from(MIGRATION_REGISTRY[0].version),
            MIGRATION_REGISTRY[0].name,
            "unexpected-checksum.sql",
        )
        .await
        .expect("mismatched history row");

        let error =
            status_migrations_with_options(&StoreConnectionOptions::Libsql { path: db_path })
                .await
                .expect_err("status should reject manifest mismatch");
        assert_database_reset_required(error);
    }

    #[tokio::test]
    #[serial]
    async fn migrations_rollback_when_history_write_fails() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        let baseline_version = MIGRATION_REGISTRY[0].version;

        run_migrations_with_options_for_test(
            &StoreConnectionOptions::Libsql {
                path: db_path.clone(),
            },
            MigrationTestHook {
                fail_after_apply_version: Some(baseline_version),
                ..MigrationTestHook::default()
            },
        )
        .await
        .expect_err("migration should fail");

        let db = libsql::Builder::new_local(db_path.to_str().expect("db path"))
            .build()
            .await
            .expect("db");
        let conn = db.connect().expect("connection");

        let mut history_rows = conn
            .query("SELECT COUNT(*) FROM refinery_schema_history", ())
            .await
            .expect("history count query");
        let history_row = history_rows
            .next()
            .await
            .expect("history row fetch")
            .expect("history row");
        let history_count: i64 = history_row.get(0).expect("history count");
        assert_eq!(history_count, 0);

        let mut table_rows = conn
            .query(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'providers'",
                (),
            )
            .await
            .expect("providers table query");
        let table_row = table_rows
            .next()
            .await
            .expect("providers row fetch")
            .expect("providers row");
        let table_count: i64 = table_row.get(0).expect("providers count");
        assert_eq!(table_count, 0);
    }

    #[tokio::test]
    #[serial]
    async fn migrations_rollback_when_schema_history_insert_fails() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        let baseline_version = MIGRATION_REGISTRY[0].version;

        run_migrations_with_options_for_test(
            &StoreConnectionOptions::Libsql {
                path: db_path.clone(),
            },
            MigrationTestHook {
                fail_history_insert_version: Some(baseline_version),
                ..MigrationTestHook::default()
            },
        )
        .await
        .expect_err("migration should fail when history insert fails");

        let db = libsql::Builder::new_local(db_path.to_str().expect("db path"))
            .build()
            .await
            .expect("db");
        let conn = db.connect().expect("connection");

        let mut history_rows = conn
            .query("SELECT COUNT(*) FROM refinery_schema_history", ())
            .await
            .expect("history count query");
        let history_row = history_rows
            .next()
            .await
            .expect("history row fetch")
            .expect("history row");
        let history_count: i64 = history_row.get(0).expect("history count");
        assert_eq!(history_count, 0);

        let mut compatibility_rows = conn
            .query("SELECT COUNT(*) FROM gateway_migration_compatibility", ())
            .await
            .expect("compatibility count query");
        let compatibility_count: i64 = compatibility_rows
            .next()
            .await
            .expect("compatibility row fetch")
            .expect("compatibility row")
            .get(0)
            .expect("compatibility count");
        assert_eq!(compatibility_count, 0);

        let mut table_rows = conn
            .query(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'providers'",
                (),
            )
            .await
            .expect("providers table query");
        let table_row = table_rows
            .next()
            .await
            .expect("providers row fetch")
            .expect("providers row");
        let table_count: i64 = table_row.get(0).expect("providers count");
        assert_eq!(table_count, 0);
    }

    #[tokio::test]
    #[serial]
    async fn libsql_migration_status_recovers_after_failure_and_retry() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        let options = StoreConnectionOptions::Libsql {
            path: db_path.clone(),
        };
        let baseline_version = MIGRATION_REGISTRY[0].version;

        let initial_status = status_migrations_with_options(&options)
            .await
            .expect("initial migration status");
        assert_eq!(initial_status.backend, "libsql");
        assert_eq!(initial_status.pending_count(), MIGRATION_REGISTRY.len());
        assert!(initial_status.entries.iter().all(|entry| !entry.applied));

        run_migrations_with_options_for_test(
            &options,
            MigrationTestHook {
                fail_history_insert_version: Some(baseline_version),
                ..MigrationTestHook::default()
            },
        )
        .await
        .expect_err("migration should fail when history insert fails");

        let failed_status = status_migrations_with_options(&options)
            .await
            .expect("status after failed migration");
        assert_eq!(failed_status.pending_count(), MIGRATION_REGISTRY.len());
        assert!(failed_status.entries.iter().all(|entry| !entry.applied));

        run_migrations_with_options(&options)
            .await
            .expect("retry migrations");

        let applied_status = status_migrations_with_options(&options)
            .await
            .expect("status after retry");
        assert_eq!(applied_status.pending_count(), 0);
        assert!(applied_status.entries.iter().all(|entry| entry.applied));
    }

    #[tokio::test]
    #[serial]
    async fn seed_keeps_own_rows_when_batch_referenced_routes_reprioritize() {
        let temp = tempdir().expect("tempdir");
        let db_path = temp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");
        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        exercise_batch_referenced_route_reprioritize(&store).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_seed_keeps_own_rows_when_batch_referenced_routes_reprioritize() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres route reprioritize seed test because TEST_POSTGRES_URL is not set"
            );
            return;
        };
        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");
        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        exercise_batch_referenced_route_reprioritize(&store).await;

        drop(store);
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn seed_reuses_batch_referenced_route_after_rename() {
        let temp = tempdir().expect("tempdir");
        let db_path = temp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");
        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        exercise_batch_referenced_route_rename(&store).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_seed_reuses_batch_referenced_route_after_rename() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres route rename seed test because TEST_POSTGRES_URL is not set"
            );
            return;
        };
        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");
        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        exercise_batch_referenced_route_rename(&store).await;

        drop(store);
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn seed_keeps_legacy_route_id_when_route_key_is_inferred() {
        let temp = tempdir().expect("tempdir");
        let db_path = temp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");
        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        exercise_inferred_route_key_keeps_legacy_id(&store).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_seed_keeps_legacy_route_id_when_route_key_is_inferred() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres legacy route id seed test because TEST_POSTGRES_URL is not set"
            );
            return;
        };
        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");
        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        exercise_inferred_route_key_keeps_legacy_id(&store).await;

        drop(store);
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn seeding_is_idempotent_and_queries_return_expected_records() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        let providers = vec![SeedProvider {
            provider_key: "openai-prod".to_string(),
            provider_type: "openai_compat".to_string(),
            config: json!({
                "base_url": "https://api.openai.com/v1",
                "timeout_ms": 120_000
            }),
            secrets: Some(json!({"token": "env.OPENAI_API_KEY"})),
        }];

        let mut models = vec![SeedModel {
            model_key: "fast".to_string(),
            alias_target_model_key: None,
            max_reasoning_effort: None,
            routing: None,
            description: Some("fast tier".to_string()),
            tags: vec!["fast".to_string(), "cheap".to_string()],
            rank: 10,
            routes: vec![SeedModelRoute {
                route_key: Some("primary".to_string()),
                provider_key: "openai-prod".to_string(),
                upstream_model: "gpt-4o-mini".to_string(),
                priority: 10,
                weight: 1.0,
                enabled: true,
                context_window_tokens: Some(128_000),
                pricing_override: Some(RoutePricingOverride {
                    input_cost_per_million_tokens: Money4::from_scaled(12_500),
                    output_cost_per_million_tokens: Money4::from_scaled(50_000),
                    cache_read_cost_per_million_tokens: Some(Money4::from_scaled(1_250)),
                    cache_write_cost_per_million_tokens: None,
                    cache_write_1h_cost_per_million_tokens: None,
                    image_output_cost_per_million_tokens: Some(Money4::from_scaled(300_000)),
                    service_tiers: Vec::new(),
                }),
                extra_headers: Map::new(),
                extra_body: Map::new(),
                capabilities: PartialCapabilities {
                    chat_completions: Some(true),
                    stream: Some(false),
                    tools: Some(false),
                    ..PartialCapabilities::default()
                },
                compatibility: RouteCompatibility {
                    openai_compat: Some(OpenAiCompatRouteCompatibility {
                        supports_store: false,
                        max_tokens_field: OpenAiCompatMaxTokensField::MaxTokens,
                        developer_role: OpenAiCompatDeveloperRole::System,
                        reasoning_effort: OpenAiCompatReasoningEffort::ReasoningObject,
                        supports_stream_usage: true,
                        empty_tools: OpenAiCompatEmptyTools::PreserveWithToolHistory,
                        decisions_api: None,
                    }),
                    ..Default::default()
                },
                service_tier: None,
            }],
            allowlist: None,
            service_tiers: None,
        }];

        let api_keys = vec![SeedApiKey {
            name: "dev".to_string(),
            public_id: "dev123".to_string(),
            secret_hash: "$argon2id$v=19$m=19456,t=2,p=1$8WJ6UydAx2RbDXy+zuYbAw$EF+rEtkc71VhwwvS+TS6EiZZvW6rtrjzXX4XvIsDhbU".to_string(),
            service_account_key: "seed-workloads".to_string(),
            allowed_models: vec!["fast".to_string()],
        }];

        store
            .seed_from_inputs(
                &providers,
                &models,
                &api_keys,
                &seed_api_key_service_accounts(),
                &[],
                &[],
                &seed_api_key_teams(),
                &[],
            )
            .await
            .expect("seed #1");

        let seeded_key = store
            .get_api_key_by_public_id("dev123")
            .await
            .expect("query seeded key")
            .expect("seeded key");
        let seeded_model = store
            .list_models_for_api_key(seeded_key.id)
            .await
            .expect("query seeded model")
            .into_iter()
            .next()
            .expect("seeded model");
        let seeded_route = store
            .list_routes_for_model(seeded_model.id)
            .await
            .expect("query seeded route")
            .into_iter()
            .next()
            .expect("seeded route");
        let batch_id = Uuid::new_v4();
        let batch_created_at = OffsetDateTime::now_utc();
        store
            .insert_batch(&NewBatchJob {
                job: BatchJobRecord {
                    batch_id,
                    idempotency_key: "seed-idempotency".to_string(),
                    request_hash: "seed-request-hash".to_string(),
                    api_key_id: seeded_key.id,
                    user_id: seeded_key.owner_user_id,
                    team_id: seeded_key.owner_team_id,
                    service_account_id: seeded_key.owner_service_account_id,
                    model_id: seeded_model.id,
                    model_key: seeded_model.model_key.clone(),
                    resolved_model_key: seeded_model.model_key.clone(),
                    route_id: seeded_route.id,
                    provider_key: seeded_route.provider_key.clone(),
                    upstream_model: seeded_route.upstream_model.clone(),
                    endpoint: BatchEndpoint::Responses,
                    status: BatchStatus::Queued,
                    provider_batch_id: None,
                    request_count: 1,
                    completed_count: 0,
                    failed_count: 0,
                    cost_usd: None,
                    pricing_status: BatchPricingStatus::Pending,
                    provider_usage: None,
                    error: None,
                    created_at: batch_created_at,
                    submitted_at: None,
                    completed_at: None,
                    updated_at: batch_created_at,
                    next_poll_at: None,
                    lease_owner: None,
                    lease_expires_at: None,
                    provider_context: ProviderRequestContext {
                        request_id: batch_id.to_string(),
                        model_key: seeded_model.model_key.clone(),
                        provider_key: seeded_route.provider_key.clone(),
                        upstream_model: seeded_route.upstream_model.clone(),
                        owner_user_id: None,
                        expected_provider_credential_id: None,
                        chat_protocol: Default::default(),
                        extra_headers: seeded_route.extra_headers.clone(),
                        extra_body: seeded_route.extra_body.clone(),
                        request_headers: BTreeMap::new(),
                        compatibility: seeded_route.compatibility.clone(),
                        service_tier: None,
                    },
                    pricing_snapshot: None,
                },
                items: vec![NewBatchItem {
                    batch_item_id: Uuid::new_v4(),
                    custom_id: "seed-item".to_string(),
                    request_body: json!({"input": "keep route history"}),
                }],
            })
            .await
            .expect("insert batch before reseed");

        models[0].routes[0].priority = 20;
        store
            .seed_from_inputs(
                &providers,
                &models,
                &api_keys,
                &seed_api_key_service_accounts(),
                &[],
                &[],
                &seed_api_key_teams(),
                &[],
            )
            .await
            .expect("seed #2 idempotent");

        let batch_after_reseed = store
            .get_batch(batch_id, BatchAccessScope::All)
            .await
            .expect("batch remains readable after reseed");
        assert_eq!(batch_after_reseed.route_id, seeded_route.id);

        let api_key = store
            .get_api_key_by_public_id("dev123")
            .await
            .expect("query key")
            .expect("api key should exist");
        let seed_team_id = store
            .get_team_by_key("seed-workloads")
            .await
            .expect("load seed team")
            .expect("seed team")
            .team_id;
        let seed_service_account_id =
            Uuid::new_v5(&Uuid::NAMESPACE_OID, b"service_account:seed-workloads");
        assert_eq!(api_key.owner_kind, ApiKeyOwnerKind::ServiceAccount);
        assert_eq!(api_key.owner_team_id, Some(seed_team_id));
        assert_eq!(
            api_key.owner_service_account_id,
            Some(seed_service_account_id)
        );
        assert_eq!(api_key.owner_user_id, None);

        let accessible_models = store
            .list_models_for_api_key(api_key.id)
            .await
            .expect("models by key");
        assert_eq!(accessible_models.len(), 1);
        assert_eq!(accessible_models[0].model_key, "fast");

        // Unknown ids first put the real key in the second parameter chunk.
        let mut key_ids: Vec<Uuid> = (0..600).map(|_| Uuid::new_v4()).collect();
        key_ids.push(api_key.id);
        let mut batched = store
            .list_models_for_api_keys(&key_ids)
            .await
            .expect("models by keys");
        let batched_ids = batched
            .remove(&api_key.id)
            .map(|models| models.iter().map(|model| model.id).collect::<Vec<_>>());
        assert_eq!(batched_ids, Some(vec![accessible_models[0].id]));
        assert!(batched.is_empty(), "keys without grants are absent");
        assert!(
            store
                .list_models_for_api_keys(&[])
                .await
                .expect("models for no keys")
                .is_empty()
        );

        let routes = store
            .list_routes_for_model(accessible_models[0].id)
            .await
            .expect("model routes");
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].id, seeded_route.id);
        assert_eq!(routes[0].priority, 20);
        assert_eq!(routes[0].provider_key, "openai-prod");
        assert_eq!(
            routes[0].capabilities, models[0].routes[0].capabilities,
            "unset, true, and false capability fields roundtrip"
        );

        // Rows written before tri-state capabilities hold every field; they decode as explicit.
        store
            .connection()
            .execute(
                "UPDATE model_routes SET capabilities_json = ?1 WHERE id = ?2",
                libsql::params![
                    r#"{"chat_completions":true,"responses":false,"stream":true,"embeddings":true,"images":false,"decisions":false,"tools":true,"vision":false,"json_schema":true,"developer_role":true}"#,
                    seeded_route.id.to_string()
                ],
            )
            .await
            .expect("write legacy capabilities");
        let legacy = store
            .list_routes_for_model(accessible_models[0].id)
            .await
            .expect("model routes")
            .remove(0)
            .capabilities;
        assert_eq!(
            legacy,
            PartialCapabilities {
                chat_completions: Some(true),
                responses: Some(false),
                stream: Some(true),
                embeddings: Some(true),
                images: Some(false),
                decisions: Some(false),
                tools: Some(true),
                vision: Some(false),
                json_schema: Some(true),
                developer_role: Some(true),
            }
        );
        assert_eq!(routes[0].context_window_tokens, Some(128_000));
        assert_eq!(
            routes[0]
                .pricing_override
                .as_ref()
                .expect("route pricing override")
                .cache_read_cost_per_million_tokens,
            Some(Money4::from_scaled(1_250))
        );
        assert_eq!(
            routes[0]
                .pricing_override
                .as_ref()
                .expect("route pricing override")
                .image_output_cost_per_million_tokens,
            Some(Money4::from_scaled(300_000))
        );
        let profile = routes[0]
            .compatibility
            .openai_compat
            .as_ref()
            .expect("openai compatibility profile");
        assert!(!profile.supports_store);
        assert_eq!(
            profile.max_tokens_field,
            OpenAiCompatMaxTokensField::MaxTokens
        );
        assert_eq!(profile.developer_role, OpenAiCompatDeveloperRole::System);
        assert_eq!(
            profile.reasoning_effort,
            OpenAiCompatReasoningEffort::ReasoningObject
        );
        assert!(profile.supports_stream_usage);
        assert_eq!(
            profile.empty_tools,
            OpenAiCompatEmptyTools::PreserveWithToolHistory
        );

        let occurred_at = OffsetDateTime::now_utc();
        let zero_counts_log_id = Uuid::new_v4();
        let zero_counts_log = RequestLogRecord {
            request_log_id: zero_counts_log_id,
            request_id: "req-zero-tools".to_string(),
            api_key_id: api_key.id,
            user_id: None,
            team_id: api_key.owner_team_id,
            service_account_id: None,
            model_key: "fast".to_string(),
            resolved_model_key: "fast".to_string(),
            provider_key: "openai-prod".to_string(),
            status_code: Some(200),
            latency_ms: Some(42),
            prompt_tokens: Some(1),
            completion_tokens: Some(2),
            total_tokens: Some(3),
            error_code: None,
            has_payload: false,
            request_payload_truncated: false,
            response_payload_truncated: false,
            request_tags: RequestTags::default(),
            tool_cardinality: RequestToolCardinality {
                referenced_mcp_server_count: None,
                exposed_tool_count: Some(0),
                invoked_tool_count: Some(0),
                filtered_tool_count: None,
                request_tool_count: None,
                invoked_distinct_tool_count: None,
                invoked_mcp_tool_count: None,
            },
            user_agent_raw: Some("opencode/1.2.3".to_string()),
            agent_harness_key: "opencode".to_string(),
            agent_harness_label: "Opencode".to_string(),
            metadata: Map::new(),
            occurred_at,
        };
        let null_counts_log = RequestLogRecord {
            request_log_id: Uuid::new_v4(),
            request_id: "req-null-tools".to_string(),
            tool_cardinality: RequestToolCardinality::default(),
            occurred_at: occurred_at - Duration::seconds(1),
            ..zero_counts_log.clone()
        };
        let changed_label_log = RequestLogRecord {
            request_log_id: Uuid::new_v4(),
            request_id: "req-changed-harness-label".to_string(),
            agent_harness_label: "Zpencode".to_string(),
            occurred_at: occurred_at - Duration::seconds(2),
            ..zero_counts_log.clone()
        };

        store
            .insert_request_log(&zero_counts_log, None)
            .await
            .expect("insert zero-count request log");
        store
            .insert_request_log(&null_counts_log, None)
            .await
            .expect("insert null-count request log");
        store
            .insert_request_log(&changed_label_log, None)
            .await
            .expect("insert changed-label request log");

        let page = store
            .list_request_logs(&RequestLogQuery {
                page: 1,
                page_size: 10,
                request_id: None,
                model_key: None,
                provider_key: None,
                status_code: None,
                user_id: None,
                team_id: None,
                service_account_id: None,
                service: None,
                component: None,
                env: None,
                tag_key: None,
                tag_value: None,
                q: None,
                min_cost_usd_nanos: None,
            })
            .await
            .expect("list request logs");
        let zero_summary = page
            .items
            .iter()
            .find(|log| log.request_log_id == zero_counts_log_id)
            .expect("zero count log in list");
        assert_eq!(zero_summary.tool_cardinality.exposed_tool_count, Some(0));
        assert_eq!(zero_summary.tool_cardinality.invoked_tool_count, Some(0));
        assert_eq!(
            zero_summary.user_agent_raw.as_deref(),
            Some("opencode/1.2.3")
        );
        assert_eq!(zero_summary.agent_harness_key, "opencode");
        assert_eq!(zero_summary.agent_harness_label, "Opencode");
        assert_eq!(
            zero_summary.tool_cardinality.referenced_mcp_server_count,
            None
        );
        let detail = store
            .get_request_log_detail(zero_counts_log_id)
            .await
            .expect("request log detail");
        assert_eq!(detail.log.tool_cardinality.exposed_tool_count, Some(0));
        assert_eq!(detail.log.tool_cardinality.filtered_tool_count, None);
        assert_eq!(detail.log.user_agent_raw.as_deref(), Some("opencode/1.2.3"));
        assert_eq!(detail.log.agent_harness_key, "opencode");
        assert_eq!(detail.log.agent_harness_label, "Opencode");

        let harness_leaders = store
            .list_harness_usage_leaders(
                occurred_at - Duration::hours(1),
                occurred_at + Duration::hours(1),
                10,
            )
            .await
            .expect("harness leaders");
        assert_eq!(harness_leaders.len(), 1);
        assert_eq!(harness_leaders[0].agent_harness_key, "opencode");
        assert_eq!(harness_leaders[0].agent_harness_label, "Opencode");
        assert_eq!(harness_leaders[0].request_count, 3);
        assert_eq!(harness_leaders[0].prompt_tokens, Some(3));
        assert_eq!(harness_leaders[0].completion_tokens, Some(6));
        assert_eq!(harness_leaders[0].total_tokens, Some(9));

        let harness_buckets = store
            .list_harness_usage_bucket_aggregates(
                occurred_at - Duration::hours(1),
                occurred_at + Duration::hours(1),
                12,
                &["opencode".to_string()],
            )
            .await
            .expect("harness bucket aggregates");
        assert_eq!(harness_buckets.len(), 1);
        assert_eq!(harness_buckets[0].agent_harness_key, "opencode");
        assert_eq!(harness_buckets[0].request_count, 3);

        let profile_user_id = store
            .create_identity_user(
                "Profile",
                "profile@example.com",
                "profile@example.com",
                GlobalRole::User,
                AuthMode::Password,
                UserStatus::Active,
            )
            .await
            .expect("create profile user")
            .user_id;
        // Same harness on two UTC days: rows must stay split by day, not merged per harness.
        for (request_id, logged_at, total_tokens) in [
            ("req-user-harness-day", occurred_at, 40),
            (
                "req-user-harness-next-day",
                occurred_at + Duration::days(1),
                60,
            ),
        ] {
            store
                .insert_request_log(
                    &RequestLogRecord {
                        request_log_id: Uuid::new_v4(),
                        request_id: request_id.to_string(),
                        user_id: Some(profile_user_id),
                        agent_harness_key: "codex".to_string(),
                        agent_harness_label: "Codex".to_string(),
                        total_tokens: Some(total_tokens),
                        occurred_at: logged_at,
                        ..zero_counts_log.clone()
                    },
                    None,
                )
                .await
                .expect("insert user-scoped request log");
        }
        let user_harness_days = store
            .list_user_harness_daily_usage(
                occurred_at - Duration::days(1),
                occurred_at + Duration::days(2),
                profile_user_id,
            )
            .await
            .expect("user harness daily usage");
        let first_day = occurred_at.replace_time(time::Time::MIDNIGHT);
        let days: Vec<_> = user_harness_days
            .iter()
            .map(|row| {
                (
                    row.day_start,
                    row.agent_harness_key.as_str(),
                    row.agent_harness_label.as_str(),
                    row.request_count,
                    row.total_tokens,
                )
            })
            .collect();
        assert_eq!(
            days,
            vec![
                (first_day, "codex", "Codex", 1, 40),
                (first_day + Duration::days(1), "codex", "Codex", 1, 60),
            ],
            "harness usage is bucketed by UTC day"
        );
    }

    #[tokio::test]
    #[serial]
    async fn libsql_seed_reconciles_managed_service_account_api_keys() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        exercise_managed_service_account_seed(&store).await;
    }

    #[tokio::test]
    #[serial]
    async fn libsql_seed_preserves_omitted_identity_tags_and_clears_explicit_empty_tags() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        exercise_identity_seed_tag_reconciliation(&store).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_seed_reconciles_managed_service_account_api_keys() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres managed api key seed test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        exercise_managed_service_account_seed(&store).await;

        drop(store);
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_seed_preserves_omitted_identity_tags_and_clears_explicit_empty_tags() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres identity tag seed test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        exercise_identity_seed_tag_reconciliation(&store).await;

        drop(store);
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn libsql_mcp_tool_invocations_round_trip_and_filter() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        exercise_mcp_tool_invocation_repository(&store).await;
    }

    #[tokio::test]
    #[serial]
    async fn libsql_external_mcp_registry_round_trip_and_rediscovery() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        exercise_mcp_registry_repository(&store).await;
    }

    #[tokio::test]
    #[serial]
    async fn libsql_mcp_server_ownership_round_trip_and_transfer() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        exercise_mcp_server_ownership_repository(&store).await;
    }

    #[tokio::test]
    #[serial]
    async fn libsql_mcp_tool_metadata_round_trip_and_drift() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        exercise_mcp_tool_metadata_repository(&store, async |mcp_tool_id: Uuid| {
            store
                .connection()
                .execute(
                    "UPDATE external_mcp_tools SET metadata_captured = 0, title = NULL, annotations_json = NULL, output_schema_json = NULL WHERE mcp_tool_id = ?1",
                    [mcp_tool_id.to_string()],
                )
                .await
                .expect("mark legacy tool");
        })
        .await;
    }

    #[tokio::test]
    #[serial]
    async fn libsql_mcp_upstream_credentials_round_trip_and_revoke() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        exercise_mcp_upstream_credential_repository(&store).await;
    }

    #[tokio::test]
    #[serial]
    async fn libsql_provider_user_credentials_round_trip_and_delete() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        exercise_provider_user_credential_repository(&store).await;
    }

    #[tokio::test]
    #[serial]
    async fn libsql_deletes_request_logs_and_usage_events_by_request_ids() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");
        store
            .seed_from_inputs(&[SeedProvider {
                    provider_key: "openai-prod".to_string(),
                    provider_type: "openai_compat".to_string(),
                    config: json!({}),
                    secrets: None,
                }], &[SeedModel { model_key: "fast".to_string(),
                alias_target_model_key: None,
                max_reasoning_effort: None,
                routing: None,
                description: None,
                tags: Vec::new(),
                rank: 10,
                routes: Vec::new(), allowlist: None,service_tiers: None, }], &[SeedApiKey {
                    name: "dev".to_string(),
                    public_id: "dev123".to_string(),
                    secret_hash: "$argon2id$v=19$m=19456,t=2,p=1$8WJ6UydAx2RbDXy+zuYbAw$EF+rEtkc71VhwwvS+TS6EiZZvW6rtrjzXX4XvIsDhbU".to_string(),
            service_account_key: "seed-workloads".to_string(),
                    allowed_models: vec!["fast".to_string()],
                }], &seed_api_key_service_accounts(), &[], &[], &seed_api_key_teams(), &[])
            .await
            .expect("seed");
        let api_key = store
            .get_api_key_by_public_id("dev123")
            .await
            .expect("query key")
            .expect("api key should exist");

        let now = OffsetDateTime::now_utc();
        let seeded_log = RequestLogRecord {
            request_log_id: Uuid::new_v4(),
            request_id: "demo-req-001".to_string(),
            api_key_id: api_key.id,
            user_id: None,
            team_id: api_key.owner_team_id,
            service_account_id: None,
            model_key: "fast".to_string(),
            resolved_model_key: "fast".to_string(),
            provider_key: "openai-prod".to_string(),
            status_code: Some(200),
            latency_ms: Some(42),
            prompt_tokens: Some(1),
            completion_tokens: Some(2),
            total_tokens: Some(3),
            error_code: None,
            has_payload: true,
            request_payload_truncated: false,
            response_payload_truncated: false,
            request_tags: RequestTags {
                service: Some("svc".to_string()),
                component: None,
                env: None,
                bespoke: vec![RequestTag {
                    key: "tenant".to_string(),
                    value: "alpha".to_string(),
                }],
            },
            tool_cardinality: RequestToolCardinality::default(),
            user_agent_raw: None,
            agent_harness_key: "unknown".to_string(),
            agent_harness_label: "Unknown".to_string(),
            metadata: Map::new(),
            occurred_at: now - Duration::hours(2),
        };
        let kept_log = RequestLogRecord {
            request_log_id: Uuid::new_v4(),
            request_id: "req-kept".to_string(),
            has_payload: false,
            request_tags: RequestTags::default(),
            occurred_at: now,
            ..seeded_log.clone()
        };
        let payload = RequestLogPayloadRecord {
            request_log_id: seeded_log.request_log_id,
            request_json: json!({"prompt": "seeded"}),
            response_json: json!({"ok": true}),
        };
        let attempt = RequestAttemptRecord {
            request_attempt_id: Uuid::new_v4(),
            request_log_id: seeded_log.request_log_id,
            request_id: seeded_log.request_id.clone(),
            attempt_number: 1,
            route_id: Uuid::new_v4(),
            provider_key: "openai-prod".to_string(),
            upstream_model: "gpt-4o-mini".to_string(),
            status: RequestAttemptStatus::Success,
            status_code: Some(200),
            error_code: None,
            error_detail: None,
            error_detail_truncated: false,
            retryable: false,
            terminal: true,
            produced_final_response: true,
            stream: false,
            started_at: seeded_log.occurred_at,
            completed_at: Some(seeded_log.occurred_at + Duration::milliseconds(42)),
            latency_ms: Some(42),
            metadata: Map::new(),
        };

        store
            .insert_request_log_with_attempts(&seeded_log, Some(&payload), &[attempt])
            .await
            .expect("insert seeded request log");
        store
            .insert_request_log(&kept_log, None)
            .await
            .expect("insert kept request log");

        let seeded_event = build_usage_ledger_record(
            "demo-req-001",
            "user:scope-demo".to_string(),
            api_key.id,
            None,
            None,
            None,
            None,
            "gpt-4o-mini",
            UsagePricingStatus::Priced,
            1_000,
            now - Duration::hours(2),
        );
        let mut kept_event = build_usage_ledger_record(
            "req-kept",
            "user:scope-kept".to_string(),
            api_key.id,
            None,
            None,
            None,
            None,
            "gpt-4o-mini",
            UsagePricingStatus::Priced,
            2_000,
            now,
        );
        kept_event.pricing_tier_above_input_tokens = Some(272_000);
        kept_event.requested_service_tier = Some(gateway_core::ServiceTier::Priority);
        kept_event.served_service_tier = Some(gateway_core::ServiceTier::Default);
        assert!(
            store
                .insert_usage_ledger_if_absent(&seeded_event)
                .await
                .expect("insert seeded usage event")
        );
        assert!(
            store
                .insert_usage_ledger_if_absent(&kept_event)
                .await
                .expect("insert kept usage event")
        );

        let request_ids = vec!["demo-req-001".to_string()];
        assert_eq!(
            store
                .delete_request_logs_by_request_ids(&request_ids)
                .await
                .expect("delete seeded request logs"),
            1
        );
        assert_eq!(
            store
                .delete_usage_ledger_events_by_request_ids(&request_ids)
                .await
                .expect("delete seeded usage events"),
            1
        );

        assert!(
            store
                .get_request_log_detail(seeded_log.request_log_id)
                .await
                .is_err()
        );
        assert!(
            store
                .get_request_log_detail(kept_log.request_log_id)
                .await
                .is_ok()
        );
        assert!(
            store
                .get_usage_ledger_by_request_and_scope("demo-req-001", "user:scope-demo")
                .await
                .expect("seeded usage lookup")
                .is_none()
        );
        let kept_usage = store
            .get_usage_ledger_by_request_and_scope("req-kept", "user:scope-kept")
            .await
            .expect("kept usage lookup")
            .expect("kept usage event");
        assert!(kept_usage.model_route_id.is_some());
        assert_eq!(
            kept_usage.cache_read_cost_per_million_tokens,
            Some(Money4::from_scaled(125))
        );
        assert_eq!(
            kept_usage.cache_write_cost_per_million_tokens,
            Some(Money4::from_scaled(250))
        );
        assert_eq!(kept_usage.uncached_input_tokens, Some(10));
        assert_eq!(kept_usage.cache_read_tokens, Some(80));
        assert_eq!(kept_usage.cache_write_tokens, Some(10));
        assert_eq!(kept_usage.cache_write_1h_tokens, Some(4));
        assert_eq!(
            kept_usage.cache_write_1h_cost_per_million_tokens,
            Some(Money4::from_scaled(2_500))
        );
        assert_eq!(kept_usage.image_output_tokens, Some(40));
        assert_eq!(
            kept_usage.image_output_cost_per_million_tokens,
            Some(Money4::from_scaled(300_000))
        );
        assert_eq!(kept_usage.pricing_tier_above_input_tokens, Some(272_000));
        assert_eq!(
            kept_usage.requested_service_tier,
            Some(gateway_core::ServiceTier::Priority)
        );
        assert_eq!(
            kept_usage.served_service_tier,
            Some(gateway_core::ServiceTier::Default)
        );

        // Repeat deletes are no-ops, which is what makes reseeding idempotent.
        assert_eq!(
            store
                .delete_request_logs_by_request_ids(&request_ids)
                .await
                .expect("repeat request log delete"),
            0
        );
        assert_eq!(
            store
                .delete_usage_ledger_events_by_request_ids(&request_ids)
                .await
                .expect("repeat usage event delete"),
            0
        );
        assert_eq!(
            store
                .delete_request_logs_by_request_ids(&[])
                .await
                .expect("empty request log delete"),
            0
        );

        let db = libsql::Builder::new_local(db_path)
            .build()
            .await
            .expect("libsql db");
        let connection = db.connect().expect("libsql connection");
        let mut rows = connection
            .query(
                r#"
                SELECT
                    (SELECT COUNT(*) FROM request_log_payloads),
                    (SELECT COUNT(*) FROM request_log_tags),
                    (SELECT COUNT(*) FROM request_log_attempts)
                "#,
                (),
            )
            .await
            .expect("child counts");
        let row = rows
            .next()
            .await
            .expect("child count row")
            .expect("child count row exists");
        let payload_count: i64 = row.get(0).expect("payload count");
        let tag_count: i64 = row.get(1).expect("tag count");
        let attempt_count: i64 = row.get(2).expect("attempt count");
        assert_eq!((payload_count, tag_count, attempt_count), (0, 0, 0));
    }

    #[tokio::test]
    #[serial]
    async fn postgres_deletes_request_logs_and_usage_events_by_request_ids() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres request log delete test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");
        store
            .seed_from_inputs(&[SeedProvider {
                    provider_key: "openai-prod".to_string(),
                    provider_type: "openai_compat".to_string(),
                    config: json!({}),
                    secrets: None,
                }], &[SeedModel { model_key: "fast".to_string(),
                alias_target_model_key: None,
                max_reasoning_effort: None,
                routing: None,
                description: None,
                tags: Vec::new(),
                rank: 10,
                routes: Vec::new(), allowlist: None,service_tiers: None, }], &[SeedApiKey {
                    name: "dev".to_string(),
                    public_id: "dev123".to_string(),
                    secret_hash: "$argon2id$v=19$m=19456,t=2,p=1$8WJ6UydAx2RbDXy+zuYbAw$EF+rEtkc71VhwwvS+TS6EiZZvW6rtrjzXX4XvIsDhbU".to_string(),
            service_account_key: "seed-workloads".to_string(),
                    allowed_models: vec!["fast".to_string()],
                }], &seed_api_key_service_accounts(), &[], &[], &seed_api_key_teams(), &[])
            .await
            .expect("seed");
        let api_key = store
            .get_api_key_by_public_id("dev123")
            .await
            .expect("query key")
            .expect("api key should exist");

        let now = OffsetDateTime::now_utc();
        let seeded_log = RequestLogRecord {
            request_log_id: Uuid::new_v4(),
            request_id: "demo-req-pg-001".to_string(),
            api_key_id: api_key.id,
            user_id: None,
            team_id: api_key.owner_team_id,
            service_account_id: None,
            model_key: "fast".to_string(),
            resolved_model_key: "fast".to_string(),
            provider_key: "openai-prod".to_string(),
            status_code: Some(200),
            latency_ms: Some(42),
            prompt_tokens: Some(1),
            completion_tokens: Some(2),
            total_tokens: Some(3),
            error_code: None,
            has_payload: true,
            request_payload_truncated: false,
            response_payload_truncated: false,
            request_tags: RequestTags {
                service: Some("svc".to_string()),
                component: None,
                env: None,
                bespoke: vec![RequestTag {
                    key: "tenant".to_string(),
                    value: "alpha".to_string(),
                }],
            },
            tool_cardinality: RequestToolCardinality::default(),
            user_agent_raw: None,
            agent_harness_key: "unknown".to_string(),
            agent_harness_label: "Unknown".to_string(),
            metadata: Map::new(),
            occurred_at: now - Duration::hours(2),
        };
        let kept_log = RequestLogRecord {
            request_log_id: Uuid::new_v4(),
            request_id: "req-kept-postgres".to_string(),
            has_payload: false,
            request_tags: RequestTags::default(),
            occurred_at: now,
            ..seeded_log.clone()
        };
        let payload = RequestLogPayloadRecord {
            request_log_id: seeded_log.request_log_id,
            request_json: json!({"prompt": "seeded"}),
            response_json: json!({"ok": true}),
        };
        let attempt = RequestAttemptRecord {
            request_attempt_id: Uuid::new_v4(),
            request_log_id: seeded_log.request_log_id,
            request_id: seeded_log.request_id.clone(),
            attempt_number: 1,
            route_id: Uuid::new_v4(),
            provider_key: "openai-prod".to_string(),
            upstream_model: "gpt-4o-mini".to_string(),
            status: RequestAttemptStatus::Success,
            status_code: Some(200),
            error_code: None,
            error_detail: None,
            error_detail_truncated: false,
            retryable: false,
            terminal: true,
            produced_final_response: true,
            stream: false,
            started_at: seeded_log.occurred_at,
            completed_at: Some(seeded_log.occurred_at + Duration::milliseconds(42)),
            latency_ms: Some(42),
            metadata: Map::new(),
        };

        store
            .insert_request_log_with_attempts(&seeded_log, Some(&payload), &[attempt])
            .await
            .expect("insert seeded request log");
        store
            .insert_request_log(&kept_log, None)
            .await
            .expect("insert kept request log");

        let seeded_event = build_usage_ledger_record(
            "demo-req-pg-001",
            "user:scope-demo".to_string(),
            api_key.id,
            None,
            None,
            None,
            None,
            "gpt-4o-mini",
            UsagePricingStatus::Priced,
            1_000,
            now - Duration::hours(2),
        );
        let mut kept_event = build_usage_ledger_record(
            "req-kept-postgres",
            "user:scope-kept".to_string(),
            api_key.id,
            None,
            None,
            None,
            None,
            "gpt-4o-mini",
            UsagePricingStatus::Priced,
            2_000,
            now,
        );
        kept_event.pricing_tier_above_input_tokens = Some(272_000);
        kept_event.requested_service_tier = Some(gateway_core::ServiceTier::Priority);
        kept_event.served_service_tier = Some(gateway_core::ServiceTier::Default);
        assert!(
            store
                .insert_usage_ledger_if_absent(&seeded_event)
                .await
                .expect("insert seeded usage event")
        );
        assert!(
            store
                .insert_usage_ledger_if_absent(&kept_event)
                .await
                .expect("insert kept usage event")
        );

        let request_ids = vec!["demo-req-pg-001".to_string()];
        assert_eq!(
            store
                .delete_request_logs_by_request_ids(&request_ids)
                .await
                .expect("delete seeded request logs"),
            1
        );
        assert_eq!(
            store
                .delete_usage_ledger_events_by_request_ids(&request_ids)
                .await
                .expect("delete seeded usage events"),
            1
        );

        assert!(
            store
                .get_request_log_detail(seeded_log.request_log_id)
                .await
                .is_err()
        );
        assert!(
            store
                .get_request_log_detail(kept_log.request_log_id)
                .await
                .is_ok()
        );
        assert!(
            store
                .get_usage_ledger_by_request_and_scope("demo-req-pg-001", "user:scope-demo")
                .await
                .expect("seeded usage lookup")
                .is_none()
        );
        let kept_usage = store
            .get_usage_ledger_by_request_and_scope("req-kept-postgres", "user:scope-kept")
            .await
            .expect("kept usage lookup")
            .expect("kept usage event");
        assert!(kept_usage.model_route_id.is_some());
        assert_eq!(
            kept_usage.cache_read_cost_per_million_tokens,
            Some(Money4::from_scaled(125))
        );
        assert_eq!(
            kept_usage.cache_write_cost_per_million_tokens,
            Some(Money4::from_scaled(250))
        );
        assert_eq!(kept_usage.uncached_input_tokens, Some(10));
        assert_eq!(kept_usage.cache_read_tokens, Some(80));
        assert_eq!(kept_usage.cache_write_tokens, Some(10));
        assert_eq!(kept_usage.cache_write_1h_tokens, Some(4));
        assert_eq!(
            kept_usage.cache_write_1h_cost_per_million_tokens,
            Some(Money4::from_scaled(2_500))
        );
        assert_eq!(kept_usage.image_output_tokens, Some(40));
        assert_eq!(
            kept_usage.image_output_cost_per_million_tokens,
            Some(Money4::from_scaled(300_000))
        );
        assert_eq!(kept_usage.pricing_tier_above_input_tokens, Some(272_000));
        assert_eq!(
            kept_usage.requested_service_tier,
            Some(gateway_core::ServiceTier::Priority)
        );
        assert_eq!(
            kept_usage.served_service_tier,
            Some(gateway_core::ServiceTier::Default)
        );

        // Repeat deletes are no-ops, which is what makes reseeding idempotent.
        assert_eq!(
            store
                .delete_request_logs_by_request_ids(&request_ids)
                .await
                .expect("repeat request log delete"),
            0
        );
        assert_eq!(
            store
                .delete_usage_ledger_events_by_request_ids(&request_ids)
                .await
                .expect("repeat usage event delete"),
            0
        );

        let pool = sqlx::PgPool::connect(&test_db.database_url)
            .await
            .expect("postgres pool");
        let row = sqlx::query(
            r#"
            SELECT
                (SELECT COUNT(*) FROM request_log_payloads),
                (SELECT COUNT(*) FROM request_log_tags),
                (SELECT COUNT(*) FROM request_log_attempts)
            "#,
        )
        .fetch_one(&pool)
        .await
        .expect("child counts");
        let payload_count: i64 = row.try_get(0).expect("payload count");
        let tag_count: i64 = row.try_get(1).expect("tag count");
        let attempt_count: i64 = row.try_get(2).expect("attempt count");
        assert_eq!((payload_count, tag_count, attempt_count), (0, 0, 0));

        pool.close().await;
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn libsql_alias_backed_models_round_trip_through_store() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        let providers = vec![SeedProvider {
            provider_key: "openai-prod".to_string(),
            provider_type: "openai_compat".to_string(),
            config: json!({
                "base_url": "https://api.openai.com/v1",
                "timeout_ms": 120_000
            }),
            secrets: Some(json!({"token": "env.OPENAI_API_KEY"})),
        }];

        let models = vec![
            SeedModel {
                model_key: "fast".to_string(),
                alias_target_model_key: Some("fast-v2".to_string()),
                max_reasoning_effort: Some(ReasoningEffort::Low),
                routing: None,
                description: Some("alias".to_string()),
                tags: vec!["fast".to_string()],
                rank: 10,
                routes: Vec::new(),
                allowlist: None,
                service_tiers: None,
            },
            SeedModel {
                model_key: "fast-v2".to_string(),
                alias_target_model_key: None,
                max_reasoning_effort: Some(ReasoningEffort::High),
                routing: None,
                description: Some("replacement".to_string()),
                tags: vec!["fast".to_string()],
                rank: 5,
                routes: vec![SeedModelRoute {
                    route_key: None,
                    provider_key: "openai-prod".to_string(),
                    upstream_model: "gpt-5".to_string(),
                    priority: 10,
                    weight: 1.0,
                    enabled: true,
                    context_window_tokens: None,
                    pricing_override: None,
                    extra_headers: Map::new(),
                    extra_body: Map::new(),
                    capabilities: PartialCapabilities::default(),
                    compatibility: Default::default(),
                    service_tier: None,
                }],
                allowlist: None,
                service_tiers: None,
            },
        ];

        let api_keys = vec![SeedApiKey {
            name: "dev".to_string(),
            public_id: "dev123".to_string(),
            secret_hash: "$argon2id$v=19$m=19456,t=2,p=1$8WJ6UydAx2RbDXy+zuYbAw$EF+rEtkc71VhwwvS+TS6EiZZvW6rtrjzXX4XvIsDhbU".to_string(),
            service_account_key: "seed-workloads".to_string(),
            allowed_models: vec!["fast".to_string()],
        }];

        store
            .seed_from_inputs(
                &providers,
                &models,
                &api_keys,
                &seed_api_key_service_accounts(),
                &[],
                &[],
                &seed_api_key_teams(),
                &[],
            )
            .await
            .expect("seed");

        let alias_model = store
            .get_model_by_key("fast")
            .await
            .expect("query alias")
            .expect("alias model exists");
        assert_eq!(
            alias_model.alias_target_model_key.as_deref(),
            Some("fast-v2")
        );
        assert_eq!(alias_model.max_reasoning_effort, Some(ReasoningEffort::Low));
        let selected = store
            .list_models_by_keys(&["fast".into(), "not-present".into()])
            .await
            .expect("batch models");
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].id, alias_model.id);
        assert_eq!(
            selected[0].alias_target_model_key.as_deref(),
            Some("fast-v2")
        );
        assert_eq!(selected[0].max_reasoning_effort, Some(ReasoningEffort::Low));
        assert!(
            store
                .list_models_by_keys(&[])
                .await
                .expect("empty model batch")
                .is_empty()
        );

        let api_key = store
            .get_api_key_by_public_id("dev123")
            .await
            .expect("query key")
            .expect("api key exists");
        let accessible_models = store
            .list_models_for_api_key(api_key.id)
            .await
            .expect("models by key");
        assert_eq!(accessible_models.len(), 1);
        assert_eq!(accessible_models[0].model_key, "fast");
        assert_eq!(
            accessible_models[0].alias_target_model_key.as_deref(),
            Some("fast-v2")
        );
        assert_eq!(
            accessible_models[0].max_reasoning_effort,
            Some(ReasoningEffort::Low)
        );

        let target_model = store
            .get_model_by_key("fast-v2")
            .await
            .expect("query target")
            .expect("target model exists");
        assert_eq!(
            target_model.max_reasoning_effort,
            Some(ReasoningEffort::High)
        );
        let routes = store
            .list_routes_for_model(target_model.id)
            .await
            .expect("target routes");
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].upstream_model, "gpt-5");
    }

    async fn exercise_model_allowlist_seed<S>(store: &S)
    where
        S: GatewayStore + ModelRepository + Sync,
    {
        let empty = store
            .list_model_allowlists_for_models(&[])
            .await
            .expect("empty allowlist batch");
        assert!(empty.is_empty());

        let initial_models = vec![
            SeedModel {
                model_key: "fast".to_string(),
                alias_target_model_key: Some("fast-v2".to_string()),
                max_reasoning_effort: Some(ReasoningEffort::High),
                routing: None,
                description: Some("alias".to_string()),
                tags: Vec::new(),
                rank: 10,
                routes: Vec::new(),
                allowlist: Some(ModelAllowlistPolicy {
                    users: vec!["z@example.com".to_string(), "a@example.com".to_string()],
                    teams: vec!["team-z".to_string(), "team-a".to_string()],
                }),
                service_tiers: None,
            },
            SeedModel {
                model_key: "fast-v2".to_string(),
                alias_target_model_key: None,
                max_reasoning_effort: None,
                routing: None,
                description: Some("target".to_string()),
                tags: Vec::new(),
                rank: 20,
                routes: Vec::new(),
                allowlist: Some(ModelAllowlistPolicy {
                    users: vec!["target@example.com".to_string()],
                    teams: Vec::new(),
                }),
                service_tiers: None,
            },
        ];
        store
            .seed_from_inputs(&[], &initial_models, &[], &[], &[], &[], &[], &[])
            .await
            .expect("initial seed");

        let alias_model = store
            .get_model_by_key("fast")
            .await
            .expect("query alias model")
            .expect("alias model exists");
        assert_eq!(
            alias_model.max_reasoning_effort,
            Some(ReasoningEffort::High)
        );
        let target_model = store
            .get_model_by_key("fast-v2")
            .await
            .expect("query target model")
            .expect("target model exists");
        let initial_policies = store
            .list_model_allowlists_for_models(&[target_model.id, alias_model.id])
            .await
            .expect("initial policy batch");
        assert_eq!(
            initial_policies.get(&alias_model.id),
            Some(&ModelAllowlistPolicy {
                users: vec!["a@example.com".to_string(), "z@example.com".to_string()],
                teams: vec!["team-a".to_string(), "team-z".to_string()],
            })
        );
        assert_eq!(
            initial_policies.get(&target_model.id),
            Some(&ModelAllowlistPolicy {
                users: vec!["target@example.com".to_string()],
                teams: Vec::new(),
            })
        );

        let updated_models = vec![
            SeedModel {
                model_key: "fast".to_string(),
                alias_target_model_key: Some("fast-v2".to_string()),
                max_reasoning_effort: Some(ReasoningEffort::Low),
                routing: None,
                description: Some("alias".to_string()),
                tags: Vec::new(),
                rank: 10,
                routes: Vec::new(),
                allowlist: Some(ModelAllowlistPolicy {
                    users: vec!["only@example.com".to_string()],
                    teams: vec!["team-b".to_string()],
                }),
                service_tiers: None,
            },
            SeedModel {
                model_key: "fast-v2".to_string(),
                alias_target_model_key: None,
                max_reasoning_effort: None,
                routing: None,
                description: Some("target".to_string()),
                tags: Vec::new(),
                rank: 20,
                routes: Vec::new(),
                allowlist: None,
                service_tiers: None,
            },
        ];
        store
            .seed_from_inputs(&[], &updated_models, &[], &[], &[], &[], &[], &[])
            .await
            .expect("updated seed");
        let updated_alias_model = store
            .get_model_by_key("fast")
            .await
            .expect("query updated alias model")
            .expect("updated alias model exists");
        assert_eq!(
            updated_alias_model.max_reasoning_effort,
            Some(ReasoningEffort::Low)
        );

        let updated_policies = store
            .list_model_allowlists_for_models(&[alias_model.id, target_model.id])
            .await
            .expect("updated policy batch");
        assert_eq!(
            updated_policies.get(&alias_model.id),
            Some(&ModelAllowlistPolicy {
                users: vec!["only@example.com".to_string()],
                teams: vec!["team-b".to_string()],
            })
        );
        assert!(!updated_policies.contains_key(&target_model.id));
        assert_eq!(
            store
                .get_model_allowlist(target_model.id)
                .await
                .expect("target policy lookup"),
            None
        );
    }

    async fn exercise_model_allowlist_seed_ignores_duplicate_refs<S>(store: &S)
    where
        S: GatewayStore + ModelRepository + Sync,
    {
        let models = vec![SeedModel {
            model_key: "restricted".to_string(),
            alias_target_model_key: None,
            max_reasoning_effort: None,
            routing: None,
            description: Some("restricted tier".to_string()),
            tags: Vec::new(),
            rank: 10,
            routes: Vec::new(),
            allowlist: Some(ModelAllowlistPolicy {
                users: vec![
                    "alice@example.com".to_string(),
                    "alice@example.com".to_string(),
                    "bob@example.com".to_string(),
                ],
                teams: vec![
                    "platform".to_string(),
                    "platform".to_string(),
                    "research".to_string(),
                ],
            }),
            service_tiers: None,
        }];
        store
            .seed_from_inputs(&[], &models, &[], &[], &[], &[], &[], &[])
            .await
            .expect("seed model with duplicate allowlist refs");

        let model = store
            .get_model_by_key("restricted")
            .await
            .expect("query restricted model")
            .expect("restricted model exists");
        let policies = store
            .list_model_allowlists_for_models(&[model.id])
            .await
            .expect("policy batch");

        assert_eq!(
            policies.get(&model.id),
            Some(&ModelAllowlistPolicy {
                users: vec![
                    "alice@example.com".to_string(),
                    "bob@example.com".to_string()
                ],
                teams: vec!["platform".to_string(), "research".to_string()],
            })
        );
    }

    #[tokio::test]
    #[serial]
    async fn libsql_model_allowlist_seed_ignores_duplicate_refs() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        exercise_model_allowlist_seed_ignores_duplicate_refs(&store).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_model_allowlist_seed_ignores_duplicate_refs() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres model allowlist duplicate refs test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        run_migrations_with_options(&StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        })
        .await
        .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        exercise_model_allowlist_seed_ignores_duplicate_refs(&store).await;

        store.pool().close().await;
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn libsql_model_allowlist_seed_replaces_and_clears() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        exercise_model_allowlist_seed(&store).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_model_allowlist_seed_replaces_and_clears() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres model allowlist test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        run_migrations_with_options(&StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        })
        .await
        .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        exercise_model_allowlist_seed(&store).await;

        store.pool().close().await;
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn libsql_request_log_detail_missing_returns_not_found() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        let error = store
            .get_request_log_detail(Uuid::new_v4())
            .await
            .expect_err("missing request log should fail");
        assert!(matches!(error, StoreError::NotFound(_)));
    }

    #[tokio::test]
    #[serial]
    async fn users_email_normalized_is_case_insensitive_unique() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");
        let db = libsql::Builder::new_local(db_path.to_str().expect("db path"))
            .build()
            .await
            .expect("db");
        let conn = db.connect().expect("connection");
        let now = time::OffsetDateTime::now_utc().unix_timestamp();

        conn.execute(
            r#"
            INSERT INTO users (
              user_id, name, email, email_normalized, global_role, auth_mode, status,
              request_logging_enabled, model_access_mode, created_at, updated_at
            ) VALUES (?1, 'User One', 'USER@EXAMPLE.COM', 'user@example.com', 'user', 'password', 'active', 1, 'all', ?2, ?2)
            "#,
            libsql::params![Uuid::new_v4().to_string(), now],
        )
        .await
        .expect("first user");

        let duplicate_result = conn
            .execute(
                r#"
                INSERT INTO users (
                  user_id, name, email, email_normalized, global_role, auth_mode, status,
                  request_logging_enabled, model_access_mode, created_at, updated_at
                ) VALUES (?1, 'User Two', 'user@example.com', 'user@example.com', 'user', 'password', 'active', 1, 'all', ?2, ?2)
                "#,
                libsql::params![Uuid::new_v4().to_string(), now],
            )
            .await;

        assert!(duplicate_result.is_err());
    }

    #[tokio::test]
    #[serial]
    async fn create_team_round_trips_and_accepts_zero_admins() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        let team = store
            .create_team("platform-ops", "Platform Ops")
            .await
            .expect("create team");

        assert_eq!(team.team_key, "platform-ops");
        assert_eq!(team.team_name, "Platform Ops");
        assert_eq!(team.status, "active");
        assert!(
            store
                .list_team_memberships(team.team_id)
                .await
                .expect("memberships")
                .is_empty()
        );
    }

    #[tokio::test]
    #[serial]
    async fn update_team_membership_role_promotes_and_demotes_admins() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");
        let team = store
            .create_team("core-platform", "Core Platform")
            .await
            .expect("team");

        let conn = store.connection();
        let now = time::OffsetDateTime::now_utc().unix_timestamp();
        let user_id = Uuid::new_v4();
        conn.execute(
            r#"
            INSERT INTO users (
              user_id, name, email, email_normalized, global_role, auth_mode, status,
              request_logging_enabled, model_access_mode, created_at, updated_at
            ) VALUES (?1, 'Jane Admin', 'jane@example.com', 'jane@example.com', ?2, ?3, 'active', 1, 'all', ?4, ?4)
            "#,
            libsql::params![
                user_id.to_string(),
                GlobalRole::User.as_str(),
                AuthMode::Password.as_str(),
                now
            ],
        )
        .await
        .expect("user");

        store
            .assign_team_membership(user_id, team.team_id, MembershipRole::Member)
            .await
            .expect("member");
        store
            .update_team_membership_role(
                team.team_id,
                user_id,
                MembershipRole::Admin,
                time::OffsetDateTime::now_utc(),
            )
            .await
            .expect("promote");

        let memberships = store
            .list_team_memberships(team.team_id)
            .await
            .expect("memberships");
        assert_eq!(memberships.len(), 1);
        assert_eq!(memberships[0].role, MembershipRole::Admin);

        store
            .update_team_membership_role(
                team.team_id,
                user_id,
                MembershipRole::Member,
                time::OffsetDateTime::now_utc(),
            )
            .await
            .expect("demote");

        let memberships = store
            .list_team_memberships(team.team_id)
            .await
            .expect("memberships");
        assert_eq!(memberships[0].role, MembershipRole::Member);
    }

    #[tokio::test]
    #[serial]
    async fn team_membership_enforces_single_team_per_user() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");
        let first_team = store
            .create_team("alpha", "Alpha")
            .await
            .expect("first team");
        let second_team = store
            .create_team("beta", "Beta")
            .await
            .expect("second team");

        let conn = store.connection();
        let now = time::OffsetDateTime::now_utc().unix_timestamp();
        let user_id = Uuid::new_v4();
        conn.execute(
            r#"
            INSERT INTO users (
              user_id, name, email, email_normalized, global_role, auth_mode, status,
              request_logging_enabled, model_access_mode, created_at, updated_at
            ) VALUES (?1, 'Cross Team', 'cross@example.com', 'cross@example.com', ?2, ?3, 'active', 1, 'all', ?4, ?4)
            "#,
            libsql::params![
                user_id.to_string(),
                GlobalRole::User.as_str(),
                AuthMode::Password.as_str(),
                now
            ],
        )
        .await
        .expect("user");

        store
            .assign_team_membership(user_id, first_team.team_id, MembershipRole::Member)
            .await
            .expect("first membership");

        let conflict = store
            .assign_team_membership(user_id, second_team.team_id, MembershipRole::Member)
            .await;

        assert!(conflict.is_err());
    }

    async fn assert_identity_mutation_store_helpers<S: GatewayStore>(store: &S) {
        let source_team = store
            .create_team("source", "Source")
            .await
            .expect("source team");
        let destination_team = store
            .create_team("destination", "Destination")
            .await
            .expect("destination team");
        let member = store
            .create_identity_user(
                "Member",
                "member@example.com",
                "member@example.com",
                GlobalRole::User,
                AuthMode::Password,
                UserStatus::Active,
            )
            .await
            .expect("member");
        let owner = store
            .create_identity_user(
                "Owner",
                "owner@example.com",
                "owner@example.com",
                GlobalRole::User,
                AuthMode::Password,
                UserStatus::Active,
            )
            .await
            .expect("owner");
        let admin = store
            .create_identity_user(
                "Admin",
                "admin@example.com",
                "admin@example.com",
                GlobalRole::PlatformAdmin,
                AuthMode::Password,
                UserStatus::Active,
            )
            .await
            .expect("platform admin");
        let now = OffsetDateTime::now_utc();

        assert_eq!(
            store
                .remove_team_membership(source_team.team_id, member.user_id)
                .await
                .expect("remove non-member"),
            None
        );

        store
            .assign_team_membership(member.user_id, source_team.team_id, MembershipRole::Admin)
            .await
            .expect("assign member");
        store
            .assign_team_membership(owner.user_id, source_team.team_id, MembershipRole::Owner)
            .await
            .expect("assign owner");

        store
            .transfer_team_membership(
                member.user_id,
                source_team.team_id,
                destination_team.team_id,
                MembershipRole::Member,
                now,
            )
            .await
            .expect("transfer member");
        let transferred_membership = store
            .get_team_membership_for_user(member.user_id)
            .await
            .expect("lookup membership")
            .expect("membership exists");
        assert_eq!(transferred_membership.team_id, destination_team.team_id);
        assert_eq!(transferred_membership.role, MembershipRole::Member);

        assert_eq!(
            store
                .remove_team_membership(destination_team.team_id, member.user_id)
                .await
                .expect("remove transferred member"),
            Some(MembershipRole::Member)
        );
        assert!(
            store
                .get_team_membership_for_user(member.user_id)
                .await
                .expect("load membership")
                .is_none()
        );
        assert!(matches!(
            store
                .remove_team_membership(source_team.team_id, owner.user_id)
                .await,
            Err(StoreError::Conflict(_))
        ));
        assert!(matches!(
            store
                .transfer_team_membership(
                    owner.user_id,
                    source_team.team_id,
                    destination_team.team_id,
                    MembershipRole::Member,
                    now,
                )
                .await,
            Err(StoreError::Conflict(_))
        ));

        store
            .store_user_password(member.user_id, "hash", now)
            .await
            .expect("store password");
        assert!(
            store
                .get_user_password_auth(member.user_id)
                .await
                .expect("password auth")
                .is_some()
        );
        store
            .delete_user_password_auth(member.user_id)
            .await
            .expect("delete password auth");
        assert!(
            store
                .get_user_password_auth(member.user_id)
                .await
                .expect("password auth after delete")
                .is_none()
        );

        let session = store
            .create_user_session(
                Uuid::new_v4(),
                member.user_id,
                "token-hash",
                now + Duration::days(1),
                now,
            )
            .await
            .expect("create session");
        let other_session = store
            .create_user_session(
                Uuid::new_v4(),
                member.user_id,
                "other-token-hash",
                now + Duration::days(1),
                now,
            )
            .await
            .expect("create second session");
        assert!(
            store
                .revoke_user_session(session.session_id, now)
                .await
                .expect("revoke one session")
        );
        // A second logout with the same cookie changes nothing.
        assert!(
            !store
                .revoke_user_session(session.session_id, now)
                .await
                .expect("revoke it again")
        );
        assert!(
            store
                .get_user_session(session.session_id)
                .await
                .expect("load revoked session")
                .expect("session exists")
                .revoked_at
                .is_some()
        );
        assert!(
            store
                .get_user_session(other_session.session_id)
                .await
                .expect("load other session")
                .expect("other session exists")
                .revoked_at
                .is_none()
        );
        store
            .revoke_user_sessions(member.user_id, now)
            .await
            .expect("revoke sessions");
        assert!(
            store
                .get_user_session(other_session.session_id)
                .await
                .expect("load session")
                .expect("session exists")
                .revoked_at
                .is_some()
        );

        let loaded_member = store
            .get_identity_user(member.user_id)
            .await
            .expect("load identity user")
            .expect("identity user exists");
        assert_eq!(loaded_member.user.user_id, member.user_id);

        let last_admin_disable = store.deactivate_identity_user(admin.user_id, now).await;
        assert!(matches!(last_admin_disable, Err(StoreError::Conflict(_))));

        let second_admin = store
            .create_identity_user(
                "Second Admin",
                "second-admin@example.com",
                "second-admin@example.com",
                GlobalRole::PlatformAdmin,
                AuthMode::Password,
                UserStatus::Active,
            )
            .await
            .expect("second admin");
        store
            .deactivate_identity_user(admin.user_id, now)
            .await
            .expect("disable admin with backup");
        let disabled_admin = store
            .get_user_by_id(admin.user_id)
            .await
            .expect("load disabled admin")
            .expect("disabled admin exists");
        assert_eq!(disabled_admin.status, UserStatus::Disabled);

        let last_admin_demote = store
            .update_identity_user(
                second_admin.user_id,
                GlobalRole::User,
                AuthMode::Password,
                now,
            )
            .await;
        assert!(matches!(last_admin_demote, Err(StoreError::Conflict(_))));
    }

    #[tokio::test]
    #[serial]
    async fn libsql_identity_mutation_store_helpers_cover_transfer_removal_and_revocation() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");
        assert_identity_mutation_store_helpers(&store).await;
    }

    #[tokio::test]
    #[serial]
    async fn pricing_catalog_cache_round_trips() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");
        let fetched_at =
            time::OffsetDateTime::from_unix_timestamp(1_700_000_000).expect("timestamp");

        assert!(
            store
                .compare_and_swap_pricing_catalog_cache(
                    &PricingCatalogCacheRecord {
                        catalog_key: "models_dev_supported_v1".to_string(),
                        source: "models_dev_api".to_string(),
                        etag: Some("\"etag-1\"".to_string()),
                        fetched_at,
                        snapshot_json: "{\"providers\":{}}".to_string(),
                    },
                    None,
                )
                .await
                .expect("insert pricing cache")
        );

        let inserted = store
            .get_pricing_catalog_cache("models_dev_supported_v1")
            .await
            .expect("load pricing cache")
            .expect("pricing cache should exist");
        assert_eq!(inserted.source, "models_dev_api");
        assert_eq!(inserted.etag.as_deref(), Some("\"etag-1\""));
        assert_eq!(inserted.fetched_at, fetched_at);

        assert_eq!(inserted.snapshot_json, "{\"providers\":{}}");
    }

    #[tokio::test]
    #[serial]
    async fn api_key_owner_constraint_rejects_invalid_combinations() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");
        let db = libsql::Builder::new_local(db_path.to_str().expect("db path"))
            .build()
            .await
            .expect("db");
        let conn = db.connect().expect("connection");
        let now = time::OffsetDateTime::now_utc().unix_timestamp();
        conn.execute("PRAGMA foreign_keys = ON", ())
            .await
            .expect("enable foreign keys");

        let invalid_result = conn
            .execute(
                r#"
                INSERT INTO api_keys (
                  id, public_id, secret_hash, name, status, model_grant_mode,
                  owner_kind, owner_user_id, owner_team_id, created_at
                ) VALUES (?1, 'invalid_owner', 'hash', 'invalid', 'active', 'explicit', 'user', NULL, NULL, ?2)
                "#,
                libsql::params![Uuid::new_v4().to_string(), now],
            )
            .await;

        assert!(invalid_result.is_err());

        let service_team_id = Uuid::new_v4();
        let other_team_id = Uuid::new_v4();
        let service_account_id = Uuid::new_v4();
        conn.execute(
            r#"
            INSERT INTO teams (
              team_id, team_key, team_name, status, model_access_mode, created_at, updated_at
            ) VALUES
              (?1, 'service-team', 'Service Team', 'active', 'all', ?3, ?3),
              (?2, 'other-team', 'Other Team', 'active', 'all', ?3, ?3)
            "#,
            libsql::params![service_team_id.to_string(), other_team_id.to_string(), now],
        )
        .await
        .expect("teams");
        conn.execute(
            r#"
            INSERT INTO service_accounts (
              service_account_id, team_id, service_account_key, service_account_name,
              status, model_access_mode, metadata_json, created_at, updated_at
            ) VALUES (?1, ?2, 'svc', 'Service', 'active', 'all', '{}', ?3, ?3)
            "#,
            libsql::params![
                service_account_id.to_string(),
                service_team_id.to_string(),
                now
            ],
        )
        .await
        .expect("service account");

        let mismatched_team_result = conn
            .execute(
                r#"
                INSERT INTO api_keys (
                  id, public_id, secret_hash, name, status, model_grant_mode, owner_kind,
                  owner_user_id, owner_team_id, owner_service_account_id, created_at
                ) VALUES (?1, 'invalid_service_team', 'hash', 'invalid', 'active', 'explicit',
                  'service_account', NULL, ?2, ?3, ?4)
                "#,
                libsql::params![
                    Uuid::new_v4().to_string(),
                    other_team_id.to_string(),
                    service_account_id.to_string(),
                    now
                ],
            )
            .await;
        assert!(mismatched_team_result.is_err());
    }

    #[tokio::test]
    #[serial]
    async fn libsql_service_account_migration_preserves_user_key_history() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        let db = libsql::Builder::new_local(db_path.to_str().expect("db path"))
            .build()
            .await
            .expect("db");
        let conn = db.connect().expect("connection");

        for migration in MIGRATION_REGISTRY
            .iter()
            .filter(|migration| migration.version < 21)
        {
            conn.execute_batch(migration.sql_for(MigrationBackend::Libsql))
                .await
                .unwrap_or_else(|error| panic!("apply migration {}: {error}", migration.version));
        }

        let now = time::OffsetDateTime::now_utc().unix_timestamp();
        let team_id = Uuid::new_v4();
        let user_id = Uuid::new_v4();
        let model_id = Uuid::new_v4();
        let api_key_id = Uuid::new_v4();
        let request_log_id = Uuid::new_v4();
        let usage_event_id = Uuid::new_v4();
        let request_attempt_id = Uuid::new_v4();

        conn.execute(
            r#"
            INSERT INTO providers (provider_key, provider_type, config_json, created_at, updated_at)
            VALUES ('openai-prod', 'openai_compat', '{}', ?1, ?1)
            "#,
            libsql::params![now],
        )
        .await
        .expect("provider");
        conn.execute(
            r#"
            INSERT INTO gateway_models (
              id, model_key, description, tags_json, rank, created_at, updated_at
            ) VALUES (?1, 'gpt-test', 'test', '[]', 1, ?2, ?2)
            "#,
            libsql::params![model_id.to_string(), now],
        )
        .await
        .expect("model");
        conn.execute(
            r#"
            INSERT INTO teams (
              team_id, team_key, team_name, status, model_access_mode, created_at, updated_at
            ) VALUES (?1, 'team', 'Team', 'active', 'all', ?2, ?2)
            "#,
            libsql::params![team_id.to_string(), now],
        )
        .await
        .expect("team");
        conn.execute(
            r#"
            INSERT INTO users (
              user_id, name, email, email_normalized, global_role, auth_mode, status,
              request_logging_enabled, model_access_mode, created_at, updated_at
            ) VALUES (?1, 'User', 'user@example.com', 'user@example.com', 'user', 'password', 'active', 1, 'all', ?2, ?2)
            "#,
            libsql::params![user_id.to_string(), now],
        )
        .await
        .expect("user");
        conn.execute(
            r#"
            INSERT INTO api_keys (
              id, public_id, secret_hash, name, status,
              owner_kind, owner_user_id, owner_team_id, created_at
            ) VALUES (?1, 'pub_user', 'hash', 'User key', 'active', 'user', ?2, NULL, ?3)
            "#,
            libsql::params![api_key_id.to_string(), user_id.to_string(), now],
        )
        .await
        .expect("api key");
        conn.execute(
            "INSERT INTO api_key_model_grants (api_key_id, model_id) VALUES (?1, ?2)",
            libsql::params![api_key_id.to_string(), model_id.to_string()],
        )
        .await
        .expect("grant");
        conn.execute(
            r#"
            INSERT INTO audit_logs (ts, actor_api_key_id, action, object_type, details_json)
            VALUES (?1, ?2, 'test', 'api_key', '{}')
            "#,
            libsql::params![now, api_key_id.to_string()],
        )
        .await
        .expect("audit log");
        conn.execute(
            r#"
            INSERT INTO request_logs (
              request_log_id, request_id, api_key_id, user_id, team_id, model_key, provider_key,
              status_code, latency_ms, prompt_tokens, completion_tokens, total_tokens, metadata_json,
              occurred_at, resolved_model_key, has_payload, caller_service
            ) VALUES (?1, 'req-1', ?2, ?3, ?4, 'gpt-test', 'openai-prod',
              200, 10, 1, 2, 3, '{}', ?5, 'gpt-test', 1, 'tests')
            "#,
            libsql::params![
                request_log_id.to_string(),
                api_key_id.to_string(),
                user_id.to_string(),
                team_id.to_string(),
                now
            ],
        )
        .await
        .expect("request log");
        conn.execute(
            "INSERT INTO request_log_payloads (request_log_id, request_json, response_json) VALUES (?1, '{}', '{}')",
            libsql::params![request_log_id.to_string()],
        )
        .await
        .expect("payload");
        conn.execute(
            "INSERT INTO request_log_tags (request_log_id, tag_key, tag_value) VALUES (?1, 'env', 'test')",
            libsql::params![request_log_id.to_string()],
        )
        .await
        .expect("tag");
        conn.execute(
            r#"
            INSERT INTO request_log_attempts (
              request_attempt_id, request_log_id, request_id, attempt_number, route_id,
              provider_key, upstream_model, status, retryable, terminal, produced_final_response,
              stream, started_at, completed_at, metadata_json
            ) VALUES (?1, ?2, 'req-1', 1, 'route-1', 'openai-prod', 'gpt-test',
              'success', 0, 1, 1, 0, ?3, ?3, '{}')
            "#,
            libsql::params![
                request_attempt_id.to_string(),
                request_log_id.to_string(),
                now
            ],
        )
        .await
        .expect("attempt");
        conn.execute(
            r#"
            INSERT INTO usage_cost_events (
              usage_event_id, request_id, ownership_scope_key, api_key_id, user_id, team_id,
              model_id, provider_key, upstream_model, provider_usage_json, pricing_status,
              computed_cost_10000, occurred_at
            ) VALUES (?1, 'req-1', ?2, ?3, ?4, ?5, ?6, 'openai-prod', 'gpt-test',
              '{}', 'priced', 123, ?7)
            "#,
            libsql::params![
                usage_event_id.to_string(),
                format!("user:{}", user_id),
                api_key_id.to_string(),
                user_id.to_string(),
                team_id.to_string(),
                model_id.to_string(),
                now
            ],
        )
        .await
        .expect("usage event");

        let v21 = MIGRATION_REGISTRY
            .iter()
            .find(|migration| migration.version == 21)
            .expect("v21 migration");
        conn.execute_batch(v21.sql_for(MigrationBackend::Libsql))
            .await
            .expect("apply v21");

        for table in [
            "api_key_model_grants",
            "request_logs",
            "request_log_payloads",
            "request_log_tags",
            "request_log_attempts",
            "usage_cost_events",
        ] {
            let sql = format!("SELECT COUNT(*) FROM {table}");
            let count: i64 = conn
                .query(&sql, ())
                .await
                .expect("count query")
                .next()
                .await
                .expect("count row")
                .expect("count row")
                .get(0)
                .expect("count value");
            assert_eq!(count, 1, "{table} rows should survive api_keys rebuild");
        }

        let actor_api_key_id: Option<String> = conn
            .query("SELECT actor_api_key_id FROM audit_logs", ())
            .await
            .expect("audit query")
            .next()
            .await
            .expect("audit row")
            .expect("audit row")
            .get(0)
            .expect("actor api key");
        assert_eq!(
            actor_api_key_id.as_deref(),
            Some(api_key_id.to_string().as_str())
        );
    }

    #[tokio::test]
    #[serial]
    async fn budget_scope_enforces_single_active_record_per_scope_key() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");
        let db = libsql::Builder::new_local(db_path.to_str().expect("db path"))
            .build()
            .await
            .expect("db");
        let conn = db.connect().expect("connection");
        let now = time::OffsetDateTime::now_utc().unix_timestamp();
        let user_id = Uuid::new_v4();

        conn.execute(
            r#"
            INSERT INTO users (
              user_id, name, email, email_normalized, global_role, auth_mode, status,
              request_logging_enabled, model_access_mode, created_at, updated_at
            ) VALUES (?1, 'User One', 'user@example.com', 'user@example.com', 'user', 'password', 'active', 1, 'all', ?2, ?2)
            "#,
            libsql::params![user_id.to_string(), now],
        )
        .await
        .expect("user");

        conn.execute(
            r#"
            INSERT INTO budgets (
                budget_id, scope_kind, scope_key, user_id, cadence, amount_10000,
                hard_limit, timezone, is_active, created_at, updated_at
            ) VALUES (?1, 'user', ?2, ?3, 'daily', 100000, 1, 'UTC', 1, ?4, ?4)
            "#,
            libsql::params![
                Uuid::new_v4().to_string(),
                format!("budget:v1:user:{user_id}"),
                user_id.to_string(),
                now
            ],
        )
        .await
        .expect("first budget");

        let duplicate_active_result = conn
            .execute(
                r#"
                INSERT INTO budgets (
                    budget_id, scope_kind, scope_key, user_id, cadence, amount_10000,
                    hard_limit, timezone, is_active, created_at, updated_at
                ) VALUES (?1, 'user', ?2, ?3, 'weekly', 200000, 1, 'UTC', 1, ?4, ?4)
                "#,
                libsql::params![
                    Uuid::new_v4().to_string(),
                    format!("budget:v1:user:{user_id}"),
                    user_id.to_string(),
                    now
                ],
            )
            .await;
        assert!(duplicate_active_result.is_err());

        conn.execute(
            r#"
            INSERT INTO budgets (
                budget_id, scope_kind, scope_key, user_id, cadence, amount_10000,
                hard_limit, timezone, is_active, created_at, updated_at
            ) VALUES (?1, 'user', ?2, ?3, 'weekly', 200000, 1, 'UTC', 0, ?4, ?4)
            "#,
            libsql::params![
                Uuid::new_v4().to_string(),
                format!("budget:v1:user:{user_id}"),
                user_id.to_string(),
                now
            ],
        )
        .await
        .expect("inactive budget should be allowed");
    }

    #[tokio::test]
    #[serial]
    async fn service_account_budget_scope_enforces_single_active_record_per_scope_key() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");
        let db = libsql::Builder::new_local(db_path.to_str().expect("db path"))
            .build()
            .await
            .expect("db");
        let conn = db.connect().expect("connection");
        let now = time::OffsetDateTime::now_utc().unix_timestamp();
        let team_id = Uuid::new_v4();
        let service_account_id = Uuid::new_v4();

        conn.execute(
            r#"
            INSERT INTO teams (
              team_id, team_key, team_name, status, model_access_mode, created_at, updated_at
            ) VALUES (?1, 'platform', 'Platform', 'active', 'all', ?2, ?2)
            "#,
            libsql::params![team_id.to_string(), now],
        )
        .await
        .expect("team");

        conn.execute(
            r#"
            INSERT INTO service_accounts (
              service_account_id, team_id, service_account_key, service_account_name,
              status, model_access_mode, metadata_json, created_at, updated_at
            ) VALUES (?1, ?2, 'svc', 'Service', 'active', 'all', '{}', ?3, ?3)
            "#,
            libsql::params![service_account_id.to_string(), team_id.to_string(), now],
        )
        .await
        .expect("service account");

        conn.execute(
            r#"
            INSERT INTO budgets (
                budget_id, scope_kind, scope_key, service_account_id, cadence, amount_10000,
                hard_limit, timezone, is_active, created_at, updated_at
            ) VALUES (?1, 'service_account', ?2, ?3, 'daily', 100000, 1, 'UTC', 1, ?4, ?4)
            "#,
            libsql::params![
                Uuid::new_v4().to_string(),
                format!("budget:v1:service_account:{service_account_id}"),
                service_account_id.to_string(),
                now
            ],
        )
        .await
        .expect("first budget");

        let duplicate_active_result = conn
            .execute(
                r#"
                INSERT INTO budgets (
                    budget_id, scope_kind, scope_key, service_account_id, cadence, amount_10000,
                    hard_limit, timezone, is_active, created_at, updated_at
                ) VALUES (?1, 'service_account', ?2, ?3, 'weekly', 200000, 1, 'UTC', 1, ?4, ?4)
                "#,
                libsql::params![
                    Uuid::new_v4().to_string(),
                    format!("budget:v1:service_account:{service_account_id}"),
                    service_account_id.to_string(),
                    now
                ],
            )
            .await;
        assert!(duplicate_active_result.is_err());

        conn.execute(
            r#"
            INSERT INTO budgets (
                budget_id, scope_kind, scope_key, service_account_id, cadence, amount_10000,
                hard_limit, timezone, is_active, created_at, updated_at
            ) VALUES (?1, 'service_account', ?2, ?3, 'weekly', 200000, 1, 'UTC', 0, ?4, ?4)
            "#,
            libsql::params![
                Uuid::new_v4().to_string(),
                format!("budget:v1:service_account:{service_account_id}"),
                service_account_id.to_string(),
                now
            ],
        )
        .await
        .expect("inactive budget should be allowed");
    }

    #[tokio::test]
    #[serial]
    async fn libsql_budget_alert_repository_tracks_history_and_delivery_lifecycle() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        exercise_budget_alert_repository(&store).await;
    }

    #[tokio::test]
    #[serial]
    async fn bootstrap_admin_password_state_round_trips() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");
        let created_at = time::OffsetDateTime::now_utc();

        let user = store
            .upsert_bootstrap_admin_user("Admin", "admin@local", true)
            .await
            .expect("bootstrap user");
        assert!(user.must_change_password);

        store
            .store_user_password(user.user_id, "hash-1", created_at)
            .await
            .expect("store password");

        let password_auth = store
            .get_user_password_auth(user.user_id)
            .await
            .expect("load password auth")
            .expect("password auth should exist");
        assert_eq!(password_auth.password_hash, "hash-1");

        store
            .update_user_must_change_password(user.user_id, false, created_at)
            .await
            .expect("clear forced password change");

        let refreshed = store
            .get_user_by_id(user.user_id)
            .await
            .expect("reload user")
            .expect("user should exist");
        assert!(!refreshed.must_change_password);
    }

    #[tokio::test]
    #[serial]
    async fn libsql_seed_round_trips_oauth_provider_allowed_email_domains() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        store
            .seed_from_inputs(
                &[],
                &[],
                &[],
                &[],
                &[],
                &[seed_github_oauth_provider_with_domains(vec!["test.com"])],
                &[],
                &[],
            )
            .await
            .expect("seed provider");
        let providers = store
            .list_enabled_oauth_providers()
            .await
            .expect("list oauth providers");
        assert_eq!(providers.len(), 1);
        assert_eq!(
            providers[0].allowed_email_domains,
            vec!["test.com".to_string()]
        );
        assert!(providers[0].sso_email_verification_enabled);

        let mut updated_provider =
            seed_github_oauth_provider_with_domains(vec!["example.com", "team.example.com"]);
        updated_provider.sso_email_verification_enabled = false;
        store
            .seed_from_inputs(&[], &[], &[], &[], &[], &[updated_provider], &[], &[])
            .await
            .expect("update provider");
        let provider = store
            .get_enabled_oauth_provider_by_key("github")
            .await
            .expect("get oauth provider")
            .expect("provider exists");
        assert_eq!(
            provider.allowed_email_domains,
            vec!["example.com".to_string(), "team.example.com".to_string()]
        );
        assert!(!provider.sso_email_verification_enabled);
    }

    #[tokio::test]
    #[serial]
    async fn postgres_seed_round_trips_oauth_provider_allowed_email_domains() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres oauth provider allowed email domains test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        store
            .seed_from_inputs(
                &[],
                &[],
                &[],
                &[],
                &[],
                &[seed_github_oauth_provider_with_domains(vec!["test.com"])],
                &[],
                &[],
            )
            .await
            .expect("seed provider");
        let providers = store
            .list_enabled_oauth_providers()
            .await
            .expect("list oauth providers");
        assert_eq!(providers.len(), 1);
        assert_eq!(
            providers[0].allowed_email_domains,
            vec!["test.com".to_string()]
        );
        assert!(providers[0].sso_email_verification_enabled);

        let mut updated_provider =
            seed_github_oauth_provider_with_domains(vec!["example.com", "team.example.com"]);
        updated_provider.sso_email_verification_enabled = false;
        store
            .seed_from_inputs(&[], &[], &[], &[], &[], &[updated_provider], &[], &[])
            .await
            .expect("update provider");
        let provider = store
            .get_enabled_oauth_provider_by_key("github")
            .await
            .expect("get oauth provider")
            .expect("provider exists");
        assert_eq!(
            provider.allowed_email_domains,
            vec!["example.com".to_string(), "team.example.com".to_string()]
        );
        assert!(!provider.sso_email_verification_enabled);

        store.pool().close().await;
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn libsql_seed_reconciles_declarative_teams_users_memberships_and_budgets() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        let initial_teams = vec![
            SeedTeam {
                team_key: "platform".to_string(),
                team_name: "Platform".to_string(),
                tags: None,
            },
            SeedTeam {
                team_key: "ops".to_string(),
                team_name: "Ops".to_string(),
                tags: None,
            },
        ];
        let initial_users = vec![SeedUser {
            name: "Member".to_string(),
            email: "member@example.com".to_string(),
            email_normalized: "member@example.com".to_string(),
            global_role: GlobalRole::User,
            auth_mode: AuthMode::Password,
            request_logging_enabled: false,
            tags: None,
            oidc_provider_key: None,
            oauth_provider_key: None,
            membership: Some(SeedUserMembership {
                team_key: "platform".to_string(),
                role: MembershipRole::Admin,
            }),
            budget: Some(SeedBudget {
                cadence: BudgetCadence::Weekly,
                amount_usd: Money4::from_scaled(750_000),
                hard_limit: true,
                timezone: "UTC".to_string(),
            }),
        }];

        store
            .seed_from_inputs(&[], &[], &[], &[], &[], &[], &initial_teams, &initial_users)
            .await
            .expect("initial seed");

        let platform_team = store
            .get_team_by_key("platform")
            .await
            .expect("load team")
            .expect("team exists");
        let user = store
            .get_user_by_email_normalized("member@example.com")
            .await
            .expect("load user")
            .expect("user exists");
        assert!(!user.request_logging_enabled);
        assert_eq!(user.auth_mode, AuthMode::Password);
        assert_eq!(user.status, UserStatus::Invited);
        let identity_user = store
            .get_identity_user(user.user_id)
            .await
            .expect("identity user")
            .expect("identity user exists");
        assert_eq!(identity_user.team_name.as_deref(), Some("Platform"));
        assert_eq!(identity_user.membership_role, Some(MembershipRole::Admin));
        let _platform_team_id = platform_team.team_id;
        assert_eq!(
            store
                .get_active_budget_by_scope(&BudgetScope::User {
                    user_id: user.user_id,
                })
                .await
                .expect("user budget")
                .expect("user budget exists")
                .settings
                .amount_usd,
            Money4::from_scaled(750_000)
        );

        let oidc_provider_id = insert_libsql_oidc_provider(&store, "okta").await;

        let updated_teams = vec![
            SeedTeam {
                team_key: "platform".to_string(),
                team_name: "Platform Engineering".to_string(),
                tags: None,
            },
            SeedTeam {
                team_key: "ops".to_string(),
                team_name: "Operations".to_string(),
                tags: None,
            },
        ];
        let updated_users = vec![SeedUser {
            name: "Member".to_string(),
            email: "member@example.com".to_string(),
            email_normalized: "member@example.com".to_string(),
            global_role: GlobalRole::User,
            auth_mode: AuthMode::Oidc,
            request_logging_enabled: true,
            tags: None,
            oidc_provider_key: Some("okta".to_string()),
            oauth_provider_key: None,
            membership: Some(SeedUserMembership {
                team_key: "ops".to_string(),
                role: MembershipRole::Member,
            }),
            budget: None,
        }];

        store
            .seed_from_inputs(&[], &[], &[], &[], &[], &[], &updated_teams, &updated_users)
            .await
            .expect("updated seed");
        store
            .seed_from_inputs(&[], &[], &[], &[], &[], &[], &updated_teams, &updated_users)
            .await
            .expect("updated seed idempotent");

        let refreshed_user = store
            .get_user_by_email_normalized("member@example.com")
            .await
            .expect("reload user")
            .expect("user exists");
        assert_eq!(refreshed_user.user_id, user.user_id);
        assert!(refreshed_user.request_logging_enabled);
        assert_eq!(refreshed_user.auth_mode, AuthMode::Oidc);

        let refreshed_identity = store
            .get_identity_user(user.user_id)
            .await
            .expect("reload identity user")
            .expect("identity user exists");
        assert_eq!(refreshed_identity.team_name.as_deref(), Some("Operations"));
        assert_eq!(
            refreshed_identity.membership_role,
            Some(MembershipRole::Member)
        );
        assert_eq!(
            refreshed_identity.oidc_provider_id.as_deref(),
            Some(oidc_provider_id.as_str())
        );
        assert_eq!(
            refreshed_identity.oidc_provider_key.as_deref(),
            Some("okta")
        );
        assert!(
            store
                .find_invited_oidc_user("member@example.com", &oidc_provider_id)
                .await
                .expect("find invited oidc user")
                .is_some()
        );

        let refreshed_platform = store
            .get_team_by_key("platform")
            .await
            .expect("reload platform team")
            .expect("platform team exists");
        let ops_team = store
            .get_team_by_key("ops")
            .await
            .expect("reload ops team")
            .expect("ops team exists");
        assert_eq!(refreshed_platform.team_name, "Platform Engineering");
        let _ops_team_id = ops_team.team_id;
        assert!(
            store
                .get_active_budget_by_scope(&BudgetScope::User {
                    user_id: user.user_id,
                })
                .await
                .expect("user budget after reseed")
                .is_none()
        );
    }

    #[tokio::test]
    #[serial]
    async fn libsql_guarded_config_budget_upsert_does_not_recreate_after_deactivation() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");
        let user = store
            .create_identity_user(
                "User",
                "user@example.com",
                "user@example.com",
                GlobalRole::User,
                AuthMode::Password,
                UserStatus::Active,
            )
            .await
            .expect("user");
        let scope = BudgetScope::User {
            user_id: user.user_id,
        };
        let settings = BudgetSettings {
            cadence: BudgetCadence::Daily,
            amount_usd: Money4::from_scaled(700_000),
            hard_limit: true,
            timezone: "UTC".to_string(),
        };
        let source = BudgetSource::config_user_default();
        let now = OffsetDateTime::now_utc();

        store
            .upsert_active_budget_with_source(&scope, &settings, &source, now)
            .await
            .expect("config default budget");
        store
            .deactivate_active_budget(&scope, now + Duration::seconds(1))
            .await
            .expect("manual deactivation");

        let guarded = store
            .upsert_active_budget_with_source_guard(
                &scope,
                &settings,
                &source,
                Some(&source),
                now + Duration::seconds(2),
            )
            .await
            .expect("guarded upsert");
        assert!(guarded.is_none());
        assert!(
            store
                .get_active_budget_by_scope(&scope)
                .await
                .expect("active budget")
                .is_none()
        );
        assert!(
            store
                .get_latest_budget_by_scope(&scope)
                .await
                .expect("latest budget")
                .expect("latest budget exists")
                .source
                .is_manual_deactivation()
        );
    }

    /// Seeds one gateway model plus two users, records usage rows around a
    /// one-hour window, and asserts each budget scope sums exactly the rows it
    /// owns: `UserModel::Model` matches `model_id`, `UserModel::UpstreamModel`
    /// matches unmapped upstream rows only, `User` covers both, unpriced rows
    /// and rows at `window_end` are excluded, and `window_start` is inclusive.
    async fn exercise_user_model_budget_window_sum<S>(store: &S)
    where
        S: GatewayStore + ?Sized,
    {
        let providers = vec![SeedProvider {
            provider_key: "openai-prod".to_string(),
            provider_type: "openai_compat".to_string(),
            config: json!({
                "base_url": "https://api.openai.com/v1",
                "timeout_ms": 120_000
            }),
            secrets: Some(json!({"token": "env.OPENAI_API_KEY"})),
        }];
        let models = vec![SeedModel {
            model_key: "fast".to_string(),
            alias_target_model_key: None,
            max_reasoning_effort: None,
            routing: None,
            description: None,
            tags: Vec::new(),
            rank: 10,
            routes: vec![SeedModelRoute {
                route_key: None,
                provider_key: "openai-prod".to_string(),
                upstream_model: "gpt-4o-mini".to_string(),
                priority: 10,
                weight: 1.0,
                enabled: true,
                context_window_tokens: None,
                pricing_override: None,
                extra_headers: Map::new(),
                extra_body: Map::new(),
                capabilities: PartialCapabilities::default(),
                compatibility: Default::default(),
                service_tier: None,
            }],
            allowlist: None,
            service_tiers: None,
        }];
        let api_keys = vec![SeedApiKey {
            name: "dev".to_string(),
            public_id: "dev123".to_string(),
            secret_hash: "hash".to_string(),
            service_account_key: "seed-workloads".to_string(),
            allowed_models: vec!["fast".to_string()],
        }];
        store
            .seed_from_inputs(
                &providers,
                &models,
                &api_keys,
                &seed_api_key_service_accounts(),
                &[],
                &[],
                &seed_api_key_teams(),
                &[],
            )
            .await
            .expect("seed");
        let api_key = store
            .get_api_key_by_public_id("dev123")
            .await
            .expect("load api key")
            .expect("api key");
        let model = store
            .get_model_by_key("fast")
            .await
            .expect("load model")
            .expect("model");
        let mut users = Vec::with_capacity(2);
        for email in ["member@example.com", "other@example.com"] {
            users.push(
                store
                    .create_identity_user(
                        "Member",
                        email,
                        email,
                        GlobalRole::User,
                        AuthMode::Password,
                        UserStatus::Active,
                    )
                    .await
                    .expect("create user")
                    .user_id,
            );
        }
        let (user_id, other_user_id) = (users[0], users[1]);

        let window_start = OffsetDateTime::from_unix_timestamp(1_773_486_600).expect("start");
        let window_end = window_start + Duration::hours(1);
        let inside = window_start + Duration::minutes(10);
        // (request id, owner, model_id, upstream model, status, cost, occurred_at)
        let rows = [
            (
                "gateway-at-start",
                user_id,
                Some(model.id),
                "gpt-4o-mini",
                UsagePricingStatus::Priced,
                1_000,
                window_start,
            ),
            (
                "gateway-unpriced",
                user_id,
                Some(model.id),
                "gpt-4o-mini",
                UsagePricingStatus::Unpriced,
                100_000,
                inside,
            ),
            (
                "upstream-priced",
                user_id,
                None,
                "claude-3-5-sonnet",
                UsagePricingStatus::LegacyEstimated,
                2_000,
                inside,
            ),
            (
                "upstream-other-model",
                user_id,
                None,
                "gpt-4o-mini",
                UsagePricingStatus::Priced,
                4_000,
                inside,
            ),
            (
                "other-user-gateway",
                other_user_id,
                Some(model.id),
                "gpt-4o-mini",
                UsagePricingStatus::Priced,
                8_000,
                inside,
            ),
            (
                "gateway-at-end",
                user_id,
                Some(model.id),
                "gpt-4o-mini",
                UsagePricingStatus::Priced,
                16_000,
                window_end,
            ),
            (
                "upstream-before-start",
                user_id,
                None,
                "claude-3-5-sonnet",
                UsagePricingStatus::Priced,
                32_000,
                window_start - Duration::seconds(1),
            ),
        ];
        for (request_id, owner, model_id, upstream_model, status, cost, occurred_at) in rows {
            let event = build_usage_ledger_record(
                request_id,
                format!("user:{owner}"),
                api_key.id,
                Some(owner),
                None,
                None,
                model_id,
                upstream_model,
                status,
                cost,
                occurred_at,
            );
            assert!(
                store
                    .insert_usage_ledger_if_absent(&event)
                    .await
                    .expect("insert usage ledger")
            );
        }

        let scopes = [
            BudgetScope::User { user_id },
            BudgetScope::UserModel {
                user_id,
                selector: BudgetModelSelector::Model { model_id: model.id },
            },
            BudgetScope::UserModel {
                user_id,
                selector: BudgetModelSelector::UpstreamModel {
                    upstream_model: "  claude-3-5-sonnet  ".into(),
                },
            },
            BudgetScope::User {
                user_id: other_user_id,
            },
            BudgetScope::ServiceAccount {
                service_account_id: Uuid::new_v4(),
            },
        ];
        let windows = scopes
            .iter()
            .enumerate()
            .map(|(index, scope)| gateway_core::BudgetScopeWindow {
                scope,
                // A separate model window must not inherit the user's broader window.
                window_start: if index == 1 { inside } else { window_start },
                window_end,
            })
            .collect::<Vec<_>>();
        let totals = store
            .sum_usage_cost_by_budget_scope(&windows)
            .await
            .expect("grouped sums");
        assert_eq!(totals.len(), scopes.len());
        for (scope, expected) in scopes.iter().zip([7_000, 0, 2_000, 8_000, 0]) {
            assert_eq!(
                totals[&scope.scope_key()],
                Money9::from_money4(Money4::from_scaled(expected))
                    .expect("fixture cost fits nanos")
            );
        }

        let sum = |scope: BudgetScope| async move {
            store
                .sum_usage_cost_for_budget_scope_in_window(&scope, window_start, window_end)
                .await
                .expect("window sum")
        };
        let gateway_scope = |user_id| BudgetScope::UserModel {
            user_id,
            selector: BudgetModelSelector::Model { model_id: model.id },
        };
        assert_eq!(
            sum(gateway_scope(user_id)).await,
            Money9::from_money4(Money4::from_scaled(1_000)).expect("fixture cost fits nanos")
        );
        assert_eq!(
            sum(BudgetScope::UserModel {
                user_id,
                selector: BudgetModelSelector::UpstreamModel {
                    upstream_model: "claude-3-5-sonnet".to_string(),
                },
            })
            .await,
            Money9::from_money4(Money4::from_scaled(2_000)).expect("fixture cost fits nanos")
        );
        assert_eq!(
            sum(BudgetScope::User { user_id }).await,
            Money9::from_money4(Money4::from_scaled(7_000)).expect("fixture cost fits nanos")
        );
        assert_eq!(
            sum(gateway_scope(other_user_id)).await,
            Money9::from_money4(Money4::from_scaled(8_000)).expect("fixture cost fits nanos")
        );

        // Each charge is below Money4 precision; round only the summed report value.
        let nanos_start = window_end + Duration::days(1);
        let nanos_end = nanos_start + Duration::hours(1);
        let nanos_scope = BudgetScope::User { user_id };
        for index in 0..1_000 {
            let mut event = build_usage_ledger_record(
                &format!("nanos-{index}"),
                format!("user:{user_id}"),
                api_key.id,
                Some(user_id),
                None,
                None,
                Some(model.id),
                "gpt-4o-mini",
                UsagePricingStatus::Priced,
                0,
                nanos_start,
            );
            event.computed_cost_usd = Money9::from_nanos(2_800);
            assert!(
                store
                    .insert_usage_ledger_if_absent(&event)
                    .await
                    .expect("insert nanos charge")
            );
        }
        assert_eq!(
            store
                .sum_usage_cost_for_budget_scope_in_window(&nanos_scope, nanos_start, nanos_end)
                .await
                .expect("exact nanos window"),
            Money9::from_nanos(2_800_000),
        );
        let nanos_totals = store
            .sum_usage_cost_by_budget_scope(&[gateway_core::BudgetScopeWindow {
                scope: &nanos_scope,
                window_start: nanos_start,
                window_end: nanos_end,
            }])
            .await
            .expect("exact grouped nanos window");
        assert_eq!(
            nanos_totals[&nanos_scope.scope_key()],
            Money9::from_nanos(2_800_000)
        );
        let stored = store
            .get_usage_ledger_by_request_and_scope("nanos-0", &format!("user:{user_id}"))
            .await
            .expect("read nanos charge")
            .expect("stored charge");
        assert_eq!(stored.computed_cost_usd, Money9::from_nanos(2_800));
        let daily = store
            .list_usage_daily_aggregates(
                nanos_start,
                nanos_end,
                Some(ApiKeyOwnerKind::User),
                Some(user_id),
            )
            .await
            .expect("nanos spend report");
        assert_eq!(daily.len(), 1);
        assert_eq!(daily[0].priced_cost_usd, Money9::from_nanos(2_800_000));
    }

    #[tokio::test]
    #[serial]
    async fn libsql_user_model_budget_window_sum_matches_selector_and_window_bounds() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");
        exercise_user_model_budget_window_sum(&store).await;
    }

    #[tokio::test]
    #[serial]
    async fn libsql_seed_service_account_budget_yields_to_manual_edit_but_recreates_after_deactivation()
     {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");
        let service_accounts = seed_api_key_service_accounts();
        let seed = || async {
            store
                .seed_from_inputs(
                    &[],
                    &[],
                    &[],
                    &service_accounts,
                    &[],
                    &[],
                    &seed_api_key_teams(),
                    &[],
                )
                .await
                .expect("seed")
        };
        let scope = BudgetScope::ServiceAccount {
            service_account_id: crate::seed::service_account_uuid("seed-workloads"),
        };
        let store_ref = &store;
        let scope_ref = &scope;
        let active = move || async move {
            store_ref
                .get_active_budget_by_scope(scope_ref)
                .await
                .expect("active budget")
        };
        let config_source = BudgetSource::config_service_account("seed-workloads");

        seed().await;
        let seeded = active().await.expect("seeded budget");
        assert!(seeded.source.matches(&config_source));
        assert_eq!(seeded.settings.amount_usd, Money4::from_scaled(100_000));

        let manual_settings = BudgetSettings {
            cadence: BudgetCadence::Weekly,
            amount_usd: Money4::from_scaled(250_000),
            hard_limit: false,
            timezone: "UTC".to_string(),
        };
        store
            .upsert_active_budget(&scope, &manual_settings, OffsetDateTime::now_utc())
            .await
            .expect("manual edit");
        seed().await;
        let after_manual_edit = active().await.expect("manual budget survives");
        assert_eq!(after_manual_edit.source.kind, BudgetSourceKind::Manual);
        assert_eq!(after_manual_edit.settings, manual_settings);

        assert!(
            store
                .deactivate_active_budget(&scope, OffsetDateTime::now_utc())
                .await
                .expect("manual deactivation")
        );
        assert!(active().await.is_none());
        seed().await;
        let recreated = active().await.expect("config budget recreated");
        assert!(recreated.source.matches(&config_source));
        assert_eq!(recreated.settings.amount_usd, Money4::from_scaled(100_000));
    }

    #[tokio::test]
    #[serial]
    async fn libsql_latest_budget_prefers_active_row_when_timestamps_tie() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");
        let user = store
            .create_identity_user(
                "User",
                "user@example.com",
                "user@example.com",
                GlobalRole::User,
                AuthMode::Password,
                UserStatus::Active,
            )
            .await
            .expect("user");
        let scope = BudgetScope::User {
            user_id: user.user_id,
        };
        let settings = BudgetSettings {
            cadence: BudgetCadence::Daily,
            amount_usd: Money4::from_scaled(700_000),
            hard_limit: true,
            timezone: "UTC".to_string(),
        };
        let at = OffsetDateTime::from_unix_timestamp(1_773_486_600).expect("timestamp");

        // Create, deactivate, and recreate within the same second so both rows
        // share created_at and updated_at.
        store
            .upsert_active_budget(&scope, &settings, at)
            .await
            .expect("first budget");
        assert!(
            store
                .deactivate_active_budget(&scope, at)
                .await
                .expect("deactivate")
        );
        let recreated = store
            .upsert_active_budget(&scope, &settings, at)
            .await
            .expect("recreated budget");

        let latest = store
            .get_latest_budget_by_scope(&scope)
            .await
            .expect("latest budget")
            .expect("latest budget exists");
        assert!(latest.is_active);
        assert_eq!(latest.budget_id, recreated.budget_id);
    }

    #[tokio::test]
    #[serial]
    async fn libsql_seed_rejects_illegal_auth_mode_change_without_partial_profile_updates() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        let initial_teams = vec![SeedTeam {
            team_key: "platform".to_string(),
            team_name: "Platform".to_string(),
            tags: None,
        }];
        let initial_users = vec![SeedUser {
            name: "Member".to_string(),
            email: "member@example.com".to_string(),
            email_normalized: "member@example.com".to_string(),
            global_role: GlobalRole::User,
            auth_mode: AuthMode::Password,
            request_logging_enabled: false,
            tags: None,
            oidc_provider_key: None,
            oauth_provider_key: None,
            membership: None,
            budget: None,
        }];

        store
            .seed_from_inputs(&[], &[], &[], &[], &[], &[], &initial_teams, &initial_users)
            .await
            .expect("initial seed");

        let platform_team = store
            .get_team_by_key("platform")
            .await
            .expect("load team")
            .expect("team exists");

        let user = store
            .get_user_by_email_normalized("member@example.com")
            .await
            .expect("load user")
            .expect("user exists");
        store
            .update_user_status(user.user_id, UserStatus::Active, OffsetDateTime::now_utc())
            .await
            .expect("activate user");

        insert_libsql_oidc_provider(&store, "okta").await;

        let invalid_users = vec![SeedUser {
            name: "Updated Member".to_string(),
            email: "member@example.com".to_string(),
            email_normalized: "member@example.com".to_string(),
            global_role: GlobalRole::User,
            auth_mode: AuthMode::Oidc,
            request_logging_enabled: true,
            tags: None,
            oidc_provider_key: Some("okta".to_string()),
            oauth_provider_key: None,
            membership: None,
            budget: None,
        }];
        let invalid_teams = vec![SeedTeam {
            team_key: "platform".to_string(),
            team_name: "Platform Renamed".to_string(),
            tags: None,
        }];

        let error = store
            .seed_from_inputs(&[], &[], &[], &[], &[], &[], &invalid_teams, &invalid_users)
            .await
            .expect_err("seed should fail");
        assert!(
            matches!(error, StoreError::Conflict(message) if message == "auth mode can only change while the user is invited")
        );

        let refreshed_user = store
            .get_user_by_email_normalized("member@example.com")
            .await
            .expect("reload user")
            .expect("user exists");
        assert_eq!(refreshed_user.name, "Member");
        assert!(!refreshed_user.request_logging_enabled);
        assert_eq!(refreshed_user.auth_mode, AuthMode::Password);
        let refreshed_team = store
            .get_team_by_key("platform")
            .await
            .expect("reload team")
            .expect("team exists");
        assert_eq!(refreshed_team.team_name, "Platform");
        let _platform_team_id = platform_team.team_id;
    }

    #[tokio::test]
    #[serial]
    async fn libsql_seed_rejects_non_invited_oidc_provider_swap_without_partial_profile_updates() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        let okta_provider_id = insert_libsql_oidc_provider(&store, "okta").await;
        let auth0_provider_id = insert_libsql_oidc_provider(&store, "auth0").await;

        let initial_users = vec![SeedUser {
            name: "Member".to_string(),
            email: "member@example.com".to_string(),
            email_normalized: "member@example.com".to_string(),
            global_role: GlobalRole::User,
            auth_mode: AuthMode::Oidc,
            request_logging_enabled: false,
            tags: None,
            oidc_provider_key: Some("okta".to_string()),
            oauth_provider_key: None,
            membership: None,
            budget: None,
        }];

        store
            .seed_from_inputs(&[], &[], &[], &[], &[], &[], &[], &initial_users)
            .await
            .expect("initial seed");

        let user = store
            .get_user_by_email_normalized("member@example.com")
            .await
            .expect("load user")
            .expect("user exists");
        store
            .create_user_oidc_auth(
                user.user_id,
                &okta_provider_id,
                "mock:okta:member@example.com",
                Some("member@example.com"),
                OffsetDateTime::now_utc(),
            )
            .await
            .expect("create oidc auth");
        store
            .update_user_status(user.user_id, UserStatus::Active, OffsetDateTime::now_utc())
            .await
            .expect("activate user");

        let invalid_users = vec![SeedUser {
            name: "Updated Member".to_string(),
            email: "member@example.com".to_string(),
            email_normalized: "member@example.com".to_string(),
            global_role: GlobalRole::User,
            auth_mode: AuthMode::Oidc,
            request_logging_enabled: true,
            tags: None,
            oidc_provider_key: Some("auth0".to_string()),
            oauth_provider_key: None,
            membership: None,
            budget: None,
        }];

        let error = store
            .seed_from_inputs(&[], &[], &[], &[], &[], &[], &[], &invalid_users)
            .await
            .expect_err("seed should fail");
        assert!(
            matches!(error, StoreError::Conflict(message) if message == "oidc provider can only change while the user is invited")
        );

        let refreshed_user = store
            .get_user_by_email_normalized("member@example.com")
            .await
            .expect("reload user")
            .expect("user exists");
        assert_eq!(refreshed_user.name, "Member");
        assert!(!refreshed_user.request_logging_enabled);
        assert_eq!(refreshed_user.auth_mode, AuthMode::Oidc);

        let refreshed_identity = store
            .get_identity_user(user.user_id)
            .await
            .expect("reload identity user")
            .expect("identity user exists");
        assert_eq!(
            refreshed_identity.oidc_provider_id.as_deref(),
            Some(okta_provider_id.as_str())
        );
        assert!(
            store
                .get_user_oidc_auth_by_user(user.user_id, &okta_provider_id)
                .await
                .expect("lookup okta auth")
                .is_some()
        );
        assert!(
            store
                .get_user_oidc_auth_by_user(user.user_id, &auth0_provider_id)
                .await
                .expect("lookup auth0 auth")
                .is_none()
        );
    }

    #[tokio::test]
    #[serial]
    async fn libsql_seed_rejects_last_active_platform_admin_demotion_without_partial_profile_updates()
     {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        let initial_users = vec![SeedUser {
            name: "Platform Admin".to_string(),
            email: "admin@example.com".to_string(),
            email_normalized: "admin@example.com".to_string(),
            global_role: GlobalRole::PlatformAdmin,
            auth_mode: AuthMode::Password,
            request_logging_enabled: false,
            tags: None,
            oidc_provider_key: None,
            oauth_provider_key: None,
            membership: None,
            budget: None,
        }];

        store
            .seed_from_inputs(&[], &[], &[], &[], &[], &[], &[], &initial_users)
            .await
            .expect("initial seed");

        let user = store
            .get_user_by_email_normalized("admin@example.com")
            .await
            .expect("load user")
            .expect("user exists");
        store
            .update_user_status(user.user_id, UserStatus::Active, OffsetDateTime::now_utc())
            .await
            .expect("activate user");

        let invalid_users = vec![SeedUser {
            name: "Renamed Admin".to_string(),
            email: "admin@example.com".to_string(),
            email_normalized: "admin@example.com".to_string(),
            global_role: GlobalRole::User,
            auth_mode: AuthMode::Password,
            request_logging_enabled: true,
            tags: None,
            oidc_provider_key: None,
            oauth_provider_key: None,
            membership: None,
            budget: None,
        }];

        let error = store
            .seed_from_inputs(&[], &[], &[], &[], &[], &[], &[], &invalid_users)
            .await
            .expect_err("seed should fail");
        assert!(
            matches!(error, StoreError::Conflict(message) if message == "the last active platform admin cannot be deactivated or demoted")
        );

        let refreshed_user = store
            .get_user_by_email_normalized("admin@example.com")
            .await
            .expect("reload user")
            .expect("user exists");
        assert_eq!(refreshed_user.name, "Platform Admin");
        assert!(!refreshed_user.request_logging_enabled);
        assert_eq!(refreshed_user.global_role, GlobalRole::PlatformAdmin);
    }

    #[tokio::test]
    #[serial]
    async fn postgres_seed_reconciles_declarative_teams_users_memberships_and_budgets() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres declarative seed test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        let initial_teams = vec![
            SeedTeam {
                team_key: "platform".to_string(),
                team_name: "Platform".to_string(),
                tags: None,
            },
            SeedTeam {
                team_key: "ops".to_string(),
                team_name: "Ops".to_string(),
                tags: None,
            },
        ];
        let initial_users = vec![SeedUser {
            name: "Member".to_string(),
            email: "member@example.com".to_string(),
            email_normalized: "member@example.com".to_string(),
            global_role: GlobalRole::User,
            auth_mode: AuthMode::Password,
            request_logging_enabled: false,
            tags: None,
            oidc_provider_key: None,
            oauth_provider_key: None,
            membership: Some(SeedUserMembership {
                team_key: "platform".to_string(),
                role: MembershipRole::Admin,
            }),
            budget: Some(SeedBudget {
                cadence: BudgetCadence::Weekly,
                amount_usd: Money4::from_scaled(750_000),
                hard_limit: true,
                timezone: "UTC".to_string(),
            }),
        }];

        store
            .seed_from_inputs(&[], &[], &[], &[], &[], &[], &initial_teams, &initial_users)
            .await
            .expect("initial seed");

        let platform_team = store
            .get_team_by_key("platform")
            .await
            .expect("load team")
            .expect("team exists");
        let user = store
            .get_user_by_email_normalized("member@example.com")
            .await
            .expect("load user")
            .expect("user exists");
        assert!(!user.request_logging_enabled);
        assert_eq!(user.auth_mode, AuthMode::Password);
        assert_eq!(user.status, UserStatus::Invited);
        let identity_user = store
            .get_identity_user(user.user_id)
            .await
            .expect("identity user")
            .expect("identity user exists");
        assert_eq!(identity_user.team_name.as_deref(), Some("Platform"));
        assert_eq!(identity_user.membership_role, Some(MembershipRole::Admin));
        let _platform_team_id = platform_team.team_id;
        assert_eq!(
            store
                .get_active_budget_by_scope(&BudgetScope::User {
                    user_id: user.user_id,
                })
                .await
                .expect("user budget")
                .expect("user budget exists")
                .settings
                .amount_usd,
            Money4::from_scaled(750_000)
        );

        let oidc_provider_id = insert_postgres_oidc_provider(&store, "okta").await;

        let updated_teams = vec![
            SeedTeam {
                team_key: "platform".to_string(),
                team_name: "Platform Engineering".to_string(),
                tags: None,
            },
            SeedTeam {
                team_key: "ops".to_string(),
                team_name: "Operations".to_string(),
                tags: None,
            },
        ];
        let updated_users = vec![SeedUser {
            name: "Member".to_string(),
            email: "member@example.com".to_string(),
            email_normalized: "member@example.com".to_string(),
            global_role: GlobalRole::User,
            auth_mode: AuthMode::Oidc,
            request_logging_enabled: true,
            tags: None,
            oidc_provider_key: Some("okta".to_string()),
            oauth_provider_key: None,
            membership: Some(SeedUserMembership {
                team_key: "ops".to_string(),
                role: MembershipRole::Member,
            }),
            budget: None,
        }];

        store
            .seed_from_inputs(&[], &[], &[], &[], &[], &[], &updated_teams, &updated_users)
            .await
            .expect("updated seed");
        store
            .seed_from_inputs(&[], &[], &[], &[], &[], &[], &updated_teams, &updated_users)
            .await
            .expect("updated seed idempotent");

        let refreshed_user = store
            .get_user_by_email_normalized("member@example.com")
            .await
            .expect("reload user")
            .expect("user exists");
        assert_eq!(refreshed_user.user_id, user.user_id);
        assert!(refreshed_user.request_logging_enabled);
        assert_eq!(refreshed_user.auth_mode, AuthMode::Oidc);

        let refreshed_identity = store
            .get_identity_user(user.user_id)
            .await
            .expect("reload identity user")
            .expect("identity user exists");
        assert_eq!(refreshed_identity.team_name.as_deref(), Some("Operations"));
        assert_eq!(
            refreshed_identity.membership_role,
            Some(MembershipRole::Member)
        );
        assert_eq!(
            refreshed_identity.oidc_provider_id.as_deref(),
            Some(oidc_provider_id.as_str())
        );
        assert_eq!(
            refreshed_identity.oidc_provider_key.as_deref(),
            Some("okta")
        );
        assert!(
            store
                .find_invited_oidc_user("member@example.com", &oidc_provider_id)
                .await
                .expect("find invited oidc user")
                .is_some()
        );

        let refreshed_platform = store
            .get_team_by_key("platform")
            .await
            .expect("reload platform team")
            .expect("platform team exists");
        let ops_team = store
            .get_team_by_key("ops")
            .await
            .expect("reload ops team")
            .expect("ops team exists");
        assert_eq!(refreshed_platform.team_name, "Platform Engineering");
        let _ops_team_id = ops_team.team_id;
        assert!(
            store
                .get_active_budget_by_scope(&BudgetScope::User {
                    user_id: user.user_id,
                })
                .await
                .expect("user budget after reseed")
                .is_none()
        );

        store.pool().close().await;
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_seed_rejects_illegal_auth_mode_change_without_partial_profile_updates() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres auth-mode mutability seed test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        let initial_teams = vec![SeedTeam {
            team_key: "platform".to_string(),
            team_name: "Platform".to_string(),
            tags: None,
        }];
        let initial_users = vec![SeedUser {
            name: "Member".to_string(),
            email: "member@example.com".to_string(),
            email_normalized: "member@example.com".to_string(),
            global_role: GlobalRole::User,
            auth_mode: AuthMode::Password,
            request_logging_enabled: false,
            tags: None,
            oidc_provider_key: None,
            oauth_provider_key: None,
            membership: None,
            budget: None,
        }];

        store
            .seed_from_inputs(&[], &[], &[], &[], &[], &[], &initial_teams, &initial_users)
            .await
            .expect("initial seed");

        let platform_team = store
            .get_team_by_key("platform")
            .await
            .expect("load team")
            .expect("team exists");

        let user = store
            .get_user_by_email_normalized("member@example.com")
            .await
            .expect("load user")
            .expect("user exists");
        store
            .update_user_status(user.user_id, UserStatus::Active, OffsetDateTime::now_utc())
            .await
            .expect("activate user");

        insert_postgres_oidc_provider(&store, "okta").await;

        let invalid_users = vec![SeedUser {
            name: "Updated Member".to_string(),
            email: "member@example.com".to_string(),
            email_normalized: "member@example.com".to_string(),
            global_role: GlobalRole::User,
            auth_mode: AuthMode::Oidc,
            request_logging_enabled: true,
            tags: None,
            oidc_provider_key: Some("okta".to_string()),
            oauth_provider_key: None,
            membership: None,
            budget: None,
        }];
        let invalid_teams = vec![SeedTeam {
            team_key: "platform".to_string(),
            team_name: "Platform Renamed".to_string(),
            tags: None,
        }];

        let error = store
            .seed_from_inputs(&[], &[], &[], &[], &[], &[], &invalid_teams, &invalid_users)
            .await
            .expect_err("seed should fail");
        assert!(
            matches!(error, StoreError::Conflict(message) if message == "auth mode can only change while the user is invited")
        );

        let refreshed_user = store
            .get_user_by_email_normalized("member@example.com")
            .await
            .expect("reload user")
            .expect("user exists");
        assert_eq!(refreshed_user.name, "Member");
        assert!(!refreshed_user.request_logging_enabled);
        assert_eq!(refreshed_user.auth_mode, AuthMode::Password);
        let refreshed_team = store
            .get_team_by_key("platform")
            .await
            .expect("reload team")
            .expect("team exists");
        assert_eq!(refreshed_team.team_name, "Platform");
        let _platform_team_id = platform_team.team_id;

        store.pool().close().await;
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_seed_rejects_non_invited_oidc_provider_swap_without_partial_profile_updates()
    {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres oidc-provider mutability seed test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        let okta_provider_id = insert_postgres_oidc_provider(&store, "okta").await;
        let auth0_provider_id = insert_postgres_oidc_provider(&store, "auth0").await;

        let initial_users = vec![SeedUser {
            name: "Member".to_string(),
            email: "member@example.com".to_string(),
            email_normalized: "member@example.com".to_string(),
            global_role: GlobalRole::User,
            auth_mode: AuthMode::Oidc,
            request_logging_enabled: false,
            tags: None,
            oidc_provider_key: Some("okta".to_string()),
            oauth_provider_key: None,
            membership: None,
            budget: None,
        }];

        store
            .seed_from_inputs(&[], &[], &[], &[], &[], &[], &[], &initial_users)
            .await
            .expect("initial seed");

        let user = store
            .get_user_by_email_normalized("member@example.com")
            .await
            .expect("load user")
            .expect("user exists");
        store
            .create_user_oidc_auth(
                user.user_id,
                &okta_provider_id,
                "mock:okta:member@example.com",
                Some("member@example.com"),
                OffsetDateTime::now_utc(),
            )
            .await
            .expect("create oidc auth");
        store
            .update_user_status(user.user_id, UserStatus::Active, OffsetDateTime::now_utc())
            .await
            .expect("activate user");

        let invalid_users = vec![SeedUser {
            name: "Updated Member".to_string(),
            email: "member@example.com".to_string(),
            email_normalized: "member@example.com".to_string(),
            global_role: GlobalRole::User,
            auth_mode: AuthMode::Oidc,
            request_logging_enabled: true,
            tags: None,
            oidc_provider_key: Some("auth0".to_string()),
            oauth_provider_key: None,
            membership: None,
            budget: None,
        }];

        let error = store
            .seed_from_inputs(&[], &[], &[], &[], &[], &[], &[], &invalid_users)
            .await
            .expect_err("seed should fail");
        assert!(
            matches!(error, StoreError::Conflict(message) if message == "oidc provider can only change while the user is invited")
        );

        let refreshed_user = store
            .get_user_by_email_normalized("member@example.com")
            .await
            .expect("reload user")
            .expect("user exists");
        assert_eq!(refreshed_user.name, "Member");
        assert!(!refreshed_user.request_logging_enabled);
        assert_eq!(refreshed_user.auth_mode, AuthMode::Oidc);

        let refreshed_identity = store
            .get_identity_user(user.user_id)
            .await
            .expect("reload identity user")
            .expect("identity user exists");
        assert_eq!(
            refreshed_identity.oidc_provider_id.as_deref(),
            Some(okta_provider_id.as_str())
        );
        assert!(
            store
                .get_user_oidc_auth_by_user(user.user_id, &okta_provider_id)
                .await
                .expect("lookup okta auth")
                .is_some()
        );
        assert!(
            store
                .get_user_oidc_auth_by_user(user.user_id, &auth0_provider_id)
                .await
                .expect("lookup auth0 auth")
                .is_none()
        );

        store.pool().close().await;
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_seed_rejects_last_active_platform_admin_demotion_without_partial_profile_updates()
     {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres last-platform-admin seed test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        let initial_users = vec![SeedUser {
            name: "Platform Admin".to_string(),
            email: "admin@example.com".to_string(),
            email_normalized: "admin@example.com".to_string(),
            global_role: GlobalRole::PlatformAdmin,
            auth_mode: AuthMode::Password,
            request_logging_enabled: false,
            tags: None,
            oidc_provider_key: None,
            oauth_provider_key: None,
            membership: None,
            budget: None,
        }];

        store
            .seed_from_inputs(&[], &[], &[], &[], &[], &[], &[], &initial_users)
            .await
            .expect("initial seed");

        let user = store
            .get_user_by_email_normalized("admin@example.com")
            .await
            .expect("load user")
            .expect("user exists");
        store
            .update_user_status(user.user_id, UserStatus::Active, OffsetDateTime::now_utc())
            .await
            .expect("activate user");

        let invalid_users = vec![SeedUser {
            name: "Renamed Admin".to_string(),
            email: "admin@example.com".to_string(),
            email_normalized: "admin@example.com".to_string(),
            global_role: GlobalRole::User,
            auth_mode: AuthMode::Password,
            request_logging_enabled: true,
            tags: None,
            oidc_provider_key: None,
            oauth_provider_key: None,
            membership: None,
            budget: None,
        }];

        let error = store
            .seed_from_inputs(&[], &[], &[], &[], &[], &[], &[], &invalid_users)
            .await
            .expect_err("seed should fail");
        assert!(
            matches!(error, StoreError::Conflict(message) if message == "the last active platform admin cannot be deactivated or demoted")
        );

        let refreshed_user = store
            .get_user_by_email_normalized("admin@example.com")
            .await
            .expect("reload user")
            .expect("user exists");
        assert_eq!(refreshed_user.name, "Platform Admin");
        assert!(!refreshed_user.request_logging_enabled);
        assert_eq!(refreshed_user.global_role, GlobalRole::PlatformAdmin);

        store.pool().close().await;
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn libsql_spend_reporting_aggregates_and_service_account_window_sum_filter_chargeable_statuses()
     {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        let providers = vec![SeedProvider {
            provider_key: "openai-prod".to_string(),
            provider_type: "openai_compat".to_string(),
            config: json!({
                "base_url": "https://api.openai.com/v1",
                "timeout_ms": 120_000
            }),
            secrets: Some(json!({"token": "env.OPENAI_API_KEY"})),
        }];
        let models = vec![SeedModel {
            model_key: "fast".to_string(),
            alias_target_model_key: None,
            max_reasoning_effort: None,
            routing: None,
            description: Some("fast tier".to_string()),
            tags: vec!["fast".to_string()],
            rank: 10,
            routes: vec![SeedModelRoute {
                route_key: None,
                provider_key: "openai-prod".to_string(),
                upstream_model: "gpt-4o-mini".to_string(),
                priority: 10,
                weight: 1.0,
                enabled: true,
                context_window_tokens: None,
                pricing_override: None,
                extra_headers: Map::new(),
                extra_body: Map::new(),
                capabilities: PartialCapabilities::default(),
                compatibility: Default::default(),
                service_tier: None,
            }],
            allowlist: None,
            service_tiers: None,
        }];
        let api_keys = vec![SeedApiKey {
            name: "dev".to_string(),
            public_id: "dev123".to_string(),
            secret_hash: "hash".to_string(),
            service_account_key: "seed-workloads".to_string(),
            allowed_models: vec!["fast".to_string()],
        }];
        store
            .seed_from_inputs(
                &providers,
                &models,
                &api_keys,
                &seed_api_key_service_accounts(),
                &[],
                &[],
                &seed_api_key_teams(),
                &[],
            )
            .await
            .expect("seed");

        let api_key = store
            .get_api_key_by_public_id("dev123")
            .await
            .expect("load api key")
            .expect("api key");
        let model = store
            .get_model_by_key("fast")
            .await
            .expect("load model")
            .expect("model");
        let service_account_id = api_key
            .owner_service_account_id
            .expect("seed api key has service account owner");
        let team_id = api_key
            .owner_team_id
            .expect("seed service account has owning team");
        let user = store
            .create_identity_user(
                "Member",
                "member@example.com",
                "member@example.com",
                GlobalRole::User,
                AuthMode::Password,
                UserStatus::Active,
            )
            .await
            .expect("create user");
        let (user_tags, team_tags) = focus_export_owner_tags();
        store
            .update_user_tags(user.user_id, &user_tags, OffsetDateTime::now_utc())
            .await
            .expect("update user tags");
        store
            .update_team_tags(team_id, &team_tags, OffsetDateTime::now_utc())
            .await
            .expect("update team tags");

        let now = OffsetDateTime::from_unix_timestamp(1_773_484_800).expect("timestamp");
        let budget = store
            .upsert_active_budget(
                &BudgetScope::ServiceAccount { service_account_id },
                &BudgetSettings {
                    cadence: BudgetCadence::Daily,
                    amount_usd: Money4::from_scaled(100_000),
                    hard_limit: true,
                    timezone: "UTC".to_string(),
                },
                now,
            )
            .await
            .expect("upsert service account budget");
        assert_eq!(budget.settings.amount_usd, Money4::from_scaled(100_000));

        let day_one = OffsetDateTime::from_unix_timestamp(1_773_486_600).expect("day one");
        let day_two = day_one + Duration::days(1);

        for event in [
            build_usage_ledger_record(
                "req-user-priced",
                format!("user:{}", user.user_id),
                api_key.id,
                Some(user.user_id),
                None,
                None,
                Some(model.id),
                "gpt-4o-mini",
                UsagePricingStatus::Priced,
                11_000,
                day_one,
            ),
            build_usage_ledger_record(
                "req-user-unpriced",
                format!("user:{}", user.user_id),
                api_key.id,
                Some(user.user_id),
                None,
                None,
                Some(model.id),
                "gpt-4o-mini",
                UsagePricingStatus::Unpriced,
                0,
                day_one,
            ),
            build_usage_ledger_record(
                "req-service-account-legacy",
                format!("service_account:{service_account_id}"),
                api_key.id,
                None,
                Some(team_id),
                Some(service_account_id),
                None,
                "claude-3-5-sonnet",
                UsagePricingStatus::LegacyEstimated,
                22_000,
                day_two,
            ),
            build_usage_ledger_record(
                "req-service-account-unpriced",
                format!("service_account:{service_account_id}"),
                api_key.id,
                None,
                Some(team_id),
                Some(service_account_id),
                None,
                "claude-3-5-sonnet",
                UsagePricingStatus::Unpriced,
                0,
                day_two,
            ),
            {
                // No usage at all: nothing to split, so it must not hide the day's cache buckets.
                let mut event = build_usage_ledger_record(
                    "req-user-usage-missing",
                    format!("user:{}", user.user_id),
                    api_key.id,
                    Some(user.user_id),
                    None,
                    None,
                    Some(model.id),
                    "gpt-4o-mini",
                    UsagePricingStatus::UsageMissing,
                    0,
                    day_one,
                );
                event.prompt_tokens = None;
                event.uncached_input_tokens = None;
                event.cache_read_tokens = None;
                event.cache_write_tokens = None;
                event.completion_tokens = None;
                event.total_tokens = None;
                event
            },
            {
                let mut event = build_usage_ledger_record(
                    "req-service-account-usage-missing",
                    format!("service_account:{service_account_id}"),
                    api_key.id,
                    None,
                    Some(team_id),
                    Some(service_account_id),
                    None,
                    "claude-3-5-sonnet",
                    UsagePricingStatus::UsageMissing,
                    0,
                    day_two,
                );
                event.uncached_input_tokens = None;
                event.cache_read_tokens = None;
                event.cache_write_tokens = None;
                event
            },
        ] {
            assert!(
                store
                    .insert_usage_ledger_if_absent(&event)
                    .await
                    .expect("insert usage ledger")
            );
        }

        let mut invalid_cache_event = build_usage_ledger_record(
            "req-invalid-cache-buckets",
            format!("user:{}", user.user_id),
            api_key.id,
            Some(user.user_id),
            None,
            None,
            Some(model.id),
            "gpt-4o-mini",
            UsagePricingStatus::Priced,
            1,
            day_one,
        );
        invalid_cache_event.uncached_input_tokens = Some(11);
        assert!(
            store
                .insert_usage_ledger_if_absent(&invalid_cache_event)
                .await
                .is_err(),
            "storage must reject cache buckets that do not equal prompt tokens"
        );

        let window_start = day_one - Duration::hours(1);
        let window_end = day_two + Duration::days(1);
        let service_account_sum = store
            .sum_usage_cost_for_budget_scope_in_window(
                &BudgetScope::ServiceAccount { service_account_id },
                window_start,
                window_end,
            )
            .await
            .expect("service account sum");
        assert_eq!(
            service_account_sum,
            Money9::from_money4(Money4::from_scaled(22_000)).expect("fixture cost fits nanos")
        );

        let cache_usage = store
            .get_cache_usage_aggregate(window_start, window_end, None, None)
            .await
            .expect("cache usage aggregate");
        assert_eq!(cache_usage.uncached_input_tokens, None);
        assert_eq!(cache_usage.cache_read_tokens, None);
        assert_eq!(cache_usage.cache_write_tokens, None);

        let user_cache_usage = store
            .get_cache_usage_aggregate(
                window_start,
                window_end,
                Some(ApiKeyOwnerKind::User),
                Some(user.user_id),
            )
            .await
            .expect("user cache usage aggregate");
        assert_eq!(user_cache_usage.uncached_input_tokens, Some(20));
        assert_eq!(user_cache_usage.cache_read_tokens, Some(160));
        assert_eq!(user_cache_usage.cache_write_tokens, Some(20));

        let daily = store
            .list_usage_daily_aggregates(window_start, window_end, None, None)
            .await
            .expect("daily aggregates");
        assert_eq!(daily[0].uncached_input_tokens, Some(20));
        assert_eq!(daily[0].cache_read_tokens, Some(160));
        assert_eq!(daily[0].cache_write_tokens, Some(20));
        assert_eq!(daily[1].uncached_input_tokens, None);
        assert_eq!(daily[1].cache_read_tokens, None);
        assert_eq!(daily[1].cache_write_tokens, None);
        assert_eq!(daily.len(), 2);
        let day_one_bucket = (day_one.unix_timestamp() / 86_400) * 86_400;
        let day_two_bucket = (day_two.unix_timestamp() / 86_400) * 86_400;
        let first = daily
            .iter()
            .find(|row| row.day_start.unix_timestamp() == day_one_bucket)
            .expect("day one aggregate");
        assert_eq!(first.priced_cost_usd, Money9::from_nanos(1_100_000_000));
        assert_eq!(first.priced_request_count, 1);
        assert_eq!(first.unpriced_request_count, 1);
        assert_eq!(first.usage_missing_request_count, 1);
        let second = daily
            .iter()
            .find(|row| row.day_start.unix_timestamp() == day_two_bucket)
            .expect("day two aggregate");
        assert_eq!(second.priced_cost_usd, Money9::from_nanos(2_200_000_000));
        assert_eq!(second.priced_request_count, 1);
        assert_eq!(second.unpriced_request_count, 1);
        assert_eq!(second.usage_missing_request_count, 1);

        let owners = store
            .list_usage_owner_aggregates(window_start, window_end, None, None)
            .await
            .expect("owner aggregates");
        assert_eq!(owners.len(), 2);
        let user_owner = owners
            .iter()
            .find(|row| row.owner_kind == ApiKeyOwnerKind::User)
            .expect("user owner aggregate");
        assert_eq!(user_owner.owner_id, user.user_id);
        assert_eq!(user_owner.priced_cost_usd, Money4::from_scaled(11_000));
        assert_eq!(user_owner.priced_request_count, 1);
        assert_eq!(user_owner.unpriced_request_count, 1);
        assert_eq!(user_owner.usage_missing_request_count, 1);
        let service_account_owner = owners
            .iter()
            .find(|row| row.owner_kind == ApiKeyOwnerKind::ServiceAccount)
            .expect("service account owner aggregate");
        assert_eq!(service_account_owner.owner_id, service_account_id);
        assert_eq!(
            service_account_owner.priced_cost_usd,
            Money4::from_scaled(22_000)
        );
        assert_eq!(service_account_owner.priced_request_count, 1);
        assert_eq!(service_account_owner.unpriced_request_count, 1);
        assert_eq!(service_account_owner.usage_missing_request_count, 1);

        let models = store
            .list_usage_model_aggregates(window_start, window_end, None, None)
            .await
            .expect("model aggregates");
        assert_eq!(models.len(), 2);
        let gateway_model = models
            .iter()
            .find(|row| row.model_key == "fast")
            .expect("gateway model aggregate");
        assert_eq!(gateway_model.priced_cost_usd, Money4::from_scaled(11_000));
        assert_eq!(gateway_model.priced_request_count, 1);
        assert_eq!(gateway_model.unpriced_request_count, 1);
        assert_eq!(gateway_model.usage_missing_request_count, 1);
        let upstream_model = models
            .iter()
            .find(|row| row.model_key == "claude-3-5-sonnet")
            .expect("upstream model aggregate");
        assert_eq!(upstream_model.priced_cost_usd, Money4::from_scaled(22_000));
        assert_eq!(upstream_model.priced_request_count, 1);
        assert_eq!(upstream_model.unpriced_request_count, 1);
        assert_eq!(upstream_model.usage_missing_request_count, 1);

        let user_daily = store
            .list_usage_daily_aggregates(
                window_start,
                window_end,
                Some(ApiKeyOwnerKind::User),
                Some(user.user_id),
            )
            .await
            .expect("user daily aggregates");
        assert_eq!(user_daily.len(), 1);
        assert_eq!(
            user_daily[0].priced_cost_usd,
            Money9::from_nanos(1_100_000_000)
        );
        let user_owners = store
            .list_usage_owner_aggregates(
                window_start,
                window_end,
                Some(ApiKeyOwnerKind::User),
                Some(user.user_id),
            )
            .await
            .expect("user owner aggregates");
        assert_eq!(user_owners.len(), 1);
        assert_eq!(user_owners[0].owner_id, user.user_id);
        let user_models = store
            .list_usage_model_aggregates(
                window_start,
                window_end,
                Some(ApiKeyOwnerKind::User),
                Some(user.user_id),
            )
            .await
            .expect("user model aggregates");
        assert_eq!(user_models.len(), 1);
        assert_eq!(user_models[0].model_key, "fast");

        assert_focus_export_aggregates(
            &store,
            window_start,
            window_end,
            user.user_id,
            service_account_id,
        )
        .await;
        assert_token_series_aggregates(
            &store,
            window_start,
            window_end,
            user.user_id,
            service_account_id,
        )
        .await;
    }

    #[tokio::test]
    #[serial]
    async fn libsql_usage_leaderboard_ranks_users_and_aggregates_half_day_buckets() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        exercise_usage_leaderboard_reporting(&store).await;
    }

    #[tokio::test]
    #[serial]
    async fn libsql_model_pricing_round_trips_context_tiers_and_image_rate() {
        let tmp = tempdir().expect("tempdir");
        let db_path = tmp.path().join("gateway.db");
        run_migrations(&db_path).await.expect("migrations");

        let store = LibsqlStore::new_local(db_path.to_str().expect("db path"))
            .await
            .expect("store");

        exercise_model_pricing_context_tiers_round_trip(&store).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_store_supports_migrations_and_core_operations() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!("skipping postgres store test because TEST_POSTGRES_URL is not set");
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");
        store.ping().await.expect("ping");

        let providers = vec![SeedProvider {
            provider_key: "openai-prod".to_string(),
            provider_type: "openai_compat".to_string(),
            config: json!({
                "base_url": "https://api.openai.com/v1",
                "timeout_ms": 120_000
            }),
            secrets: Some(json!({"token": "env.OPENAI_API_KEY"})),
        }];
        let models = vec![SeedModel {
            model_key: "fast".to_string(),
            alias_target_model_key: None,
            max_reasoning_effort: None,
            routing: None,
            description: Some("fast tier".to_string()),
            tags: vec!["fast".to_string(), "cheap".to_string()],
            rank: 10,
            routes: vec![SeedModelRoute {
                route_key: None,
                provider_key: "openai-prod".to_string(),
                upstream_model: "gpt-4o-mini".to_string(),
                priority: 10,
                weight: 1.0,
                enabled: true,
                context_window_tokens: Some(128_000),
                pricing_override: Some(RoutePricingOverride {
                    input_cost_per_million_tokens: Money4::from_scaled(12_500),
                    output_cost_per_million_tokens: Money4::from_scaled(50_000),
                    cache_read_cost_per_million_tokens: Some(Money4::from_scaled(1_250)),
                    cache_write_cost_per_million_tokens: Some(Money4::from_scaled(2_500)),
                    cache_write_1h_cost_per_million_tokens: None,
                    image_output_cost_per_million_tokens: Some(Money4::from_scaled(300_000)),
                    service_tiers: Vec::new(),
                }),
                extra_headers: Map::new(),
                extra_body: Map::new(),
                capabilities: PartialCapabilities {
                    stream: Some(false),
                    vision: Some(false),
                    tools: Some(true),
                    ..PartialCapabilities::default()
                },
                compatibility: Default::default(),
                service_tier: None,
            }],
            allowlist: None,
            service_tiers: None,
        }];
        let api_keys = vec![SeedApiKey {
            name: "dev".to_string(),
            public_id: "dev123".to_string(),
            secret_hash: "hash".to_string(),
            service_account_key: "seed-workloads".to_string(),
            allowed_models: vec!["fast".to_string()],
        }];

        store
            .seed_from_inputs(
                &providers,
                &models,
                &api_keys,
                &seed_api_key_service_accounts(),
                &[],
                &[],
                &seed_api_key_teams(),
                &[],
            )
            .await
            .expect("seed");

        let key = store
            .get_api_key_by_public_id("dev123")
            .await
            .expect("get key")
            .expect("api key exists");
        let seed_team_id = store
            .get_team_by_key("seed-workloads")
            .await
            .expect("load seed team")
            .expect("seed team")
            .team_id;
        let seed_service_account_id =
            Uuid::new_v5(&Uuid::NAMESPACE_OID, b"service_account:seed-workloads");
        assert_eq!(key.owner_kind, ApiKeyOwnerKind::ServiceAccount);
        assert_eq!(key.owner_team_id, Some(seed_team_id));
        assert_eq!(key.owner_service_account_id, Some(seed_service_account_id));
        assert!(
            store
                .list_models_for_api_key(key.id)
                .await
                .expect("list models")
                .iter()
                .any(|model| model.model_key == "fast")
        );

        let per_key = store
            .list_models_for_api_key(key.id)
            .await
            .expect("list models");
        // Unknown ids first put the real key in the second parameter chunk.
        let mut key_ids: Vec<Uuid> = (0..600).map(|_| Uuid::new_v4()).collect();
        key_ids.push(key.id);
        let mut batched = store
            .list_models_for_api_keys(&key_ids)
            .await
            .expect("list models for keys");
        let batched_ids = batched
            .remove(&key.id)
            .map(|models| models.iter().map(|model| model.id).collect::<Vec<_>>());
        assert_eq!(
            batched_ids,
            Some(per_key.iter().map(|model| model.id).collect())
        );
        assert!(batched.is_empty(), "keys without grants are absent");
        let model_id = store
            .list_models_for_api_key(key.id)
            .await
            .expect("list models")
            .into_iter()
            .find(|model| model.model_key == "fast")
            .expect("fast model")
            .id;
        let routes = store
            .list_routes_for_model(model_id)
            .await
            .expect("list routes");
        assert_eq!(routes.len(), 1);
        assert_eq!(
            routes[0].capabilities, models[0].routes[0].capabilities,
            "unset, true, and false capability fields roundtrip"
        );
        assert_eq!(routes[0].context_window_tokens, Some(128_000));
        assert_eq!(
            routes[0].pricing_override,
            Some(RoutePricingOverride {
                input_cost_per_million_tokens: Money4::from_scaled(12_500),
                output_cost_per_million_tokens: Money4::from_scaled(50_000),
                cache_read_cost_per_million_tokens: Some(Money4::from_scaled(1_250)),
                cache_write_cost_per_million_tokens: Some(Money4::from_scaled(2_500)),
                cache_write_1h_cost_per_million_tokens: None,
                image_output_cost_per_million_tokens: Some(Money4::from_scaled(300_000)),
                service_tiers: Vec::new(),
            })
        );

        let user = store
            .upsert_bootstrap_admin_user("Admin", "admin@local", true)
            .await
            .expect("bootstrap admin");
        store
            .store_user_password(user.user_id, "hash-1", OffsetDateTime::now_utc())
            .await
            .expect("password");
        assert!(
            store
                .get_user_password_auth(user.user_id)
                .await
                .expect("password auth")
                .is_some()
        );

        let team = store
            .create_team("platform", "Platform")
            .await
            .expect("create team");
        let member = store
            .create_identity_user(
                "Member",
                "member@example.com",
                "member@example.com",
                GlobalRole::User,
                AuthMode::Password,
                UserStatus::Invited,
            )
            .await
            .expect("create user");
        store
            .assign_team_membership(member.user_id, team.team_id, MembershipRole::Admin)
            .await
            .expect("membership");
        assert_eq!(
            store
                .list_team_memberships(team.team_id)
                .await
                .expect("memberships")
                .len(),
            1
        );

        let invitation = store
            .create_password_invitation(
                Uuid::new_v4(),
                member.user_id,
                "token-hash",
                OffsetDateTime::now_utc() + time::Duration::days(7),
                OffsetDateTime::now_utc(),
            )
            .await
            .expect("invitation");
        assert!(
            store
                .get_password_invitation(invitation.invitation_id)
                .await
                .expect("load invitation")
                .is_some()
        );
        assert!(
            store
                .revoke_password_invitations_for_user(member.user_id, OffsetDateTime::now_utc())
                .await
                .expect("revoke invitations")
        );
        assert!(
            !store
                .revoke_password_invitations_for_user(member.user_id, OffsetDateTime::now_utc())
                .await
                .expect("revoke invitations again")
        );
        let redeemable = store
            .create_password_invitation(
                Uuid::new_v4(),
                member.user_id,
                "token-hash-2",
                OffsetDateTime::now_utc() + time::Duration::days(7),
                OffsetDateTime::now_utc(),
            )
            .await
            .expect("redeemable invitation");
        for (hash, expected) in [("first-hash", true), ("second-hash", false)] {
            assert_eq!(
                store
                    .redeem_password_invitation(
                        redeemable.invitation_id,
                        member.user_id,
                        hash,
                        OffsetDateTime::now_utc(),
                    )
                    .await
                    .expect("redeem invitation"),
                expected
            );
        }
        assert_eq!(
            store
                .get_user_password_auth(member.user_id)
                .await
                .expect("load password")
                .expect("password stored")
                .password_hash,
            "first-hash"
        );
        // The redeemed user is already active, so SSO activation changes nothing.
        assert!(
            !store
                .transition_user_status(
                    member.user_id,
                    UserStatus::Invited,
                    UserStatus::Active,
                    OffsetDateTime::now_utc(),
                )
                .await
                .expect("activate redeemed user")
        );

        let cache = PricingCatalogCacheRecord {
            catalog_key: "catalog".to_string(),
            source: "test".to_string(),
            etag: Some("etag-1".to_string()),
            fetched_at: OffsetDateTime::now_utc(),
            snapshot_json: "{\"providers\":[]}".to_string(),
        };
        assert!(
            store
                .compare_and_swap_pricing_catalog_cache(&cache, None)
                .await
                .expect("insert cache")
        );
        assert_eq!(
            store
                .get_pricing_catalog_cache("catalog")
                .await
                .expect("cache lookup")
                .expect("cache row")
                .etag
                .as_deref(),
            Some("etag-1")
        );

        let pricing_time = OffsetDateTime::now_utc();
        let pricing_record = ModelPricingRecord {
            model_pricing_id: Uuid::new_v4(),
            pricing_provider_id: "openai".to_string(),
            pricing_model_id: "gpt-5".to_string(),
            display_name: "GPT-5".to_string(),
            input_cost_per_million_tokens: Some(Money4::from_scaled(1_250)),
            output_cost_per_million_tokens: Some(Money4::from_scaled(10_000)),
            cache_read_cost_per_million_tokens: None,
            cache_write_cost_per_million_tokens: None,
            cache_write_1h_cost_per_million_tokens: None,
            input_audio_cost_per_million_tokens: None,
            output_audio_cost_per_million_tokens: None,
            output_image_usd_per_million: None,
            context_tiers: Vec::new(),
            release_date: "2025-01-01".to_string(),
            last_updated: "2025-01-01".to_string(),
            effective_start_at: pricing_time,
            effective_end_at: None,
            limits: PricingLimits {
                context: Some(128_000),
                input: None,
                output: None,
            },
            modalities: PricingModalities {
                input: vec!["text".to_string()],
                output: vec!["text".to_string()],
            },
            provenance: PricingProvenance {
                source: "test".to_string(),
                etag: Some("etag-1".to_string()),
                fetched_at: pricing_time,
            },
            created_at: pricing_time,
            updated_at: pricing_time,
            service_tiers: Vec::new(),
        };
        store
            .insert_model_pricing(&pricing_record)
            .await
            .expect("insert model pricing");
        assert!(
            store
                .resolve_model_pricing_at("openai", "gpt-5", pricing_time)
                .await
                .expect("resolve model pricing")
                .is_some()
        );
        exercise_model_pricing_context_tiers_round_trip(&store).await;

        let priced_event = UsageLedgerRecord {
            usage_event_id: Uuid::new_v4(),
            request_id: "req-postgres-priced".to_string(),
            ownership_scope_key: format!("user:{}", member.user_id),
            api_key_id: key.id,
            user_id: Some(member.user_id),
            team_id: Some(team.team_id),
            service_account_id: None,
            actor_user_id: None,
            model_id: None,
            model_route_id: None,
            provider_key: "openai-prod".to_string(),
            upstream_model: "gpt-5".to_string(),
            prompt_tokens: Some(10),
            uncached_input_tokens: None,
            cache_read_tokens: None,
            cache_write_tokens: None,
            cache_write_1h_tokens: None,
            completion_tokens: Some(5),
            image_output_tokens: None,
            total_tokens: Some(15),
            provider_usage: json!({"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15}),
            pricing_status: UsagePricingStatus::Priced,
            unpriced_reason: None,
            pricing_row_id: Some(pricing_record.model_pricing_id),
            pricing_provider_id: Some("openai".to_string()),
            pricing_model_id: Some("gpt-5".to_string()),
            pricing_source: Some("test".to_string()),
            pricing_source_etag: Some("etag-1".to_string()),
            pricing_source_fetched_at: Some(pricing_time),
            pricing_last_updated: Some("2025-01-01".to_string()),
            input_cost_per_million_tokens: pricing_record.input_cost_per_million_tokens,
            output_cost_per_million_tokens: pricing_record.output_cost_per_million_tokens,
            cache_read_cost_per_million_tokens: pricing_record.cache_read_cost_per_million_tokens,
            cache_write_cost_per_million_tokens: pricing_record.cache_write_cost_per_million_tokens,
            cache_write_1h_cost_per_million_tokens: None,
            image_output_cost_per_million_tokens: None,
            pricing_tier_above_input_tokens: None,
            computed_cost_usd: Money9::from_money4(Money4::from_scaled(25))
                .expect("fixture cost fits nanos"),
            occurred_at: pricing_time,
            requested_service_tier: None,
            served_service_tier: None,
        };
        let unpriced_event = UsageLedgerRecord {
            usage_event_id: Uuid::new_v4(),
            request_id: "req-postgres-unpriced".to_string(),
            ownership_scope_key: format!("user:{}", member.user_id),
            api_key_id: key.id,
            user_id: Some(member.user_id),
            team_id: Some(team.team_id),
            service_account_id: None,
            actor_user_id: None,
            model_id: None,
            model_route_id: None,
            provider_key: "openai-prod".to_string(),
            upstream_model: "gpt-5".to_string(),
            prompt_tokens: Some(10),
            uncached_input_tokens: None,
            cache_read_tokens: None,
            cache_write_tokens: None,
            cache_write_1h_tokens: None,
            completion_tokens: Some(5),
            image_output_tokens: None,
            total_tokens: Some(15),
            provider_usage: json!({"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15}),
            pricing_status: UsagePricingStatus::Unpriced,
            unpriced_reason: Some("missing_pricing".to_string()),
            pricing_row_id: None,
            pricing_provider_id: None,
            pricing_model_id: None,
            pricing_source: None,
            pricing_source_etag: None,
            pricing_source_fetched_at: None,
            pricing_last_updated: None,
            input_cost_per_million_tokens: None,
            output_cost_per_million_tokens: None,
            cache_read_cost_per_million_tokens: None,
            cache_write_cost_per_million_tokens: None,
            cache_write_1h_cost_per_million_tokens: None,
            image_output_cost_per_million_tokens: None,
            pricing_tier_above_input_tokens: None,
            computed_cost_usd: Money9::ZERO,
            occurred_at: pricing_time,
            requested_service_tier: None,
            served_service_tier: None,
        };
        assert!(
            store
                .insert_usage_ledger_if_absent(&priced_event)
                .await
                .expect("insert priced ledger")
        );
        assert!(
            !store
                .insert_usage_ledger_if_absent(&priced_event)
                .await
                .expect("insert duplicate ledger")
        );
        assert!(
            store
                .insert_usage_ledger_if_absent(&unpriced_event)
                .await
                .expect("insert unpriced ledger")
        );
        assert!(
            store
                .get_usage_ledger_by_request_and_scope(
                    &priced_event.request_id,
                    &priced_event.ownership_scope_key,
                )
                .await
                .expect("load usage ledger")
                .is_some()
        );
        assert_eq!(
            store
                .sum_usage_cost_for_budget_scope_in_window(
                    &BudgetScope::User {
                        user_id: member.user_id,
                    },
                    pricing_time - time::Duration::minutes(1),
                    pricing_time + time::Duration::minutes(1),
                )
                .await
                .expect("sum usage cost"),
            Money9::from_money4(Money4::from_scaled(25)).expect("fixture cost fits nanos")
        );

        let log = RequestLogRecord {
            request_log_id: Uuid::new_v4(),
            request_id: "req-1".to_string(),
            api_key_id: key.id,
            user_id: Some(member.user_id),
            team_id: Some(team.team_id),
            service_account_id: None,
            model_key: "fast".to_string(),
            resolved_model_key: "fast-v2".to_string(),
            provider_key: "openai-prod".to_string(),
            status_code: Some(200),
            latency_ms: Some(42),
            prompt_tokens: Some(10),
            completion_tokens: Some(20),
            total_tokens: Some(30),
            error_code: None,
            has_payload: false,
            request_payload_truncated: false,
            response_payload_truncated: false,
            request_tags: RequestTags::default(),
            tool_cardinality: gateway_core::RequestToolCardinality::default(),
            user_agent_raw: None,
            agent_harness_key: "unknown".to_string(),
            agent_harness_label: "Unknown".to_string(),
            metadata: Map::new(),
            occurred_at: OffsetDateTime::now_utc(),
        };
        store
            .insert_request_log(&log, None)
            .await
            .expect("insert request log");

        let row = sqlx::query(
            "SELECT COUNT(*), MIN(model_key), MIN(resolved_model_key) FROM request_logs",
        )
        .fetch_one(store.pool())
        .await
        .expect("request log count");
        let count: i64 = row.try_get(0).expect("count");
        assert_eq!(count, 1);
        let model_key: String = row.try_get(1).expect("model key");
        let resolved_model_key: String = row.try_get(2).expect("resolved model key");
        assert_eq!(model_key, "fast");
        assert_eq!(resolved_model_key, "fast-v2");

        let now = OffsetDateTime::now_utc();
        let task = AgentSessionRecord {
            agent_session_id: Uuid::new_v4(),
            agent_session_source_id: None,
            ownership_scope_key: format!("user:{}", member.user_id),
            api_key_id: key.id,
            user_id: Some(member.user_id),
            team_id: Some(team.team_id),
            service_account_id: None,
            actor_user_id: None,
            requested_model_key: "fast".to_string(),
            operation: "chat_completions".to_string(),
            caller_class: "user".to_string(),
            request_tags: serde_json::json!({"environment": "test"}),
            boundary_group_key: "sha256:postgres-conflict".to_string(),
            harness_key: "codex".to_string(),
            boundary_policy_version: agent_session_analysis::SESSION_BOUNDARY_POLICY_VERSION
                .to_string(),
            lifecycle: SessionLifecycleState::Open,
            boundary_confidence: Confidence::High,
            started_at: now,
            ended_at: None,
            input_watermark_at: now,
            finalized_reason: None,
            created_at: now,
            updated_at: now,
        };
        assert!(
            store
                .insert_agent_session_if_absent(&task)
                .await
                .expect("insert agent task")
        );
        let request_link = AgentSessionRequestLinkRecord {
            agent_session_id: task.agent_session_id,
            request_id: "request-conflict".to_string(),
            request_log_id: None,
            usage_event_id: None,
            ordinal: 0,
            execution_id: Some("turn-1".to_string()),
            parent_execution_id: None,
            normalized_session_id: None,
            correlation_confidence: Confidence::High,
            limitation_codes: vec![],
            occurred_at: now,
            completed_at: Some(now + Duration::seconds(1)),
            terminal_success: Some(true),
        };
        assert!(
            store
                .append_agent_session_input(gateway_core::AgentSessionInput::request(&request_link))
                .await
                .expect("insert agent task request")
                .request_inserted
        );
        assert!(
            !store
                .append_agent_session_input(gateway_core::AgentSessionInput::request(&request_link))
                .await
                .expect("repeat identical agent task request")
                .request_inserted
        );
        let conflicting_request_link = AgentSessionRequestLinkRecord {
            terminal_success: Some(false),
            ..request_link
        };
        assert!(matches!(
            store
                .append_agent_session_input(gateway_core::AgentSessionInput::request(
                    &conflicting_request_link
                ))
                .await,
            Err(StoreError::Conflict(_))
        ));

        drop(store);
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_identity_mutation_store_helpers_cover_transfer_removal_and_revocation() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!("skipping postgres store test because TEST_POSTGRES_URL is not set");
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");
        assert_identity_mutation_store_helpers(&store).await;

        drop(store);
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_service_account_budget_enforces_single_active_record_per_scope_key() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres service account budget uniqueness test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 2,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&test_db.database_url)
            .await
            .expect("postgres pool");
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let team_id = Uuid::new_v4();
        let service_account_id = Uuid::new_v4();

        sqlx::query(
            r#"
            INSERT INTO teams (
              team_id, team_key, team_name, status, model_access_mode, created_at, updated_at
            ) VALUES ($1, 'platform', 'Platform', 'active', 'all', $2, $2)
            "#,
        )
        .bind(team_id.to_string())
        .bind(now)
        .execute(&pool)
        .await
        .expect("team");

        sqlx::query(
            r#"
            INSERT INTO service_accounts (
              service_account_id, team_id, service_account_key, service_account_name,
              status, model_access_mode, metadata_json, created_at, updated_at
            ) VALUES ($1, $2, 'svc', 'Service', 'active', 'all', '{}', $3, $3)
            "#,
        )
        .bind(service_account_id.to_string())
        .bind(team_id.to_string())
        .bind(now)
        .execute(&pool)
        .await
        .expect("service account");

        sqlx::query(
            r#"
            INSERT INTO budgets (
                budget_id, scope_kind, scope_key, service_account_id, cadence, amount_10000,
                hard_limit, timezone, is_active, created_at, updated_at
            ) VALUES ($1, 'service_account', $2, $3, 'daily', 100000, 1, 'UTC', 1, $4, $4)
            "#,
        )
        .bind(Uuid::new_v4().to_string())
        .bind(format!("budget:v1:service_account:{service_account_id}"))
        .bind(service_account_id.to_string())
        .bind(now)
        .execute(&pool)
        .await
        .expect("first budget");

        let duplicate_active_result = sqlx::query(
            r#"
            INSERT INTO budgets (
                budget_id, scope_kind, scope_key, service_account_id, cadence, amount_10000,
                hard_limit, timezone, is_active, created_at, updated_at
            ) VALUES ($1, 'service_account', $2, $3, 'weekly', 200000, 1, 'UTC', 1, $4, $4)
            "#,
        )
        .bind(Uuid::new_v4().to_string())
        .bind(format!("budget:v1:service_account:{service_account_id}"))
        .bind(service_account_id.to_string())
        .bind(now)
        .execute(&pool)
        .await;
        assert!(duplicate_active_result.is_err());

        sqlx::query(
            r#"
            INSERT INTO budgets (
                budget_id, scope_kind, scope_key, service_account_id, cadence, amount_10000,
                hard_limit, timezone, is_active, created_at, updated_at
            ) VALUES ($1, 'service_account', $2, $3, 'weekly', 200000, 1, 'UTC', 0, $4, $4)
            "#,
        )
        .bind(Uuid::new_v4().to_string())
        .bind(format!("budget:v1:service_account:{service_account_id}"))
        .bind(service_account_id.to_string())
        .bind(now)
        .execute(&pool)
        .await
        .expect("inactive budget should be allowed");

        pool.close().await;
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_budget_alert_repository_tracks_history_and_delivery_lifecycle() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres budget alert repository test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        exercise_budget_alert_repository(&store).await;

        drop(store);
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_spend_reporting_aggregates_and_service_account_window_sum_filter_chargeable_statuses()
     {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres spend reporting parity test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        let providers = vec![SeedProvider {
            provider_key: "openai-prod".to_string(),
            provider_type: "openai_compat".to_string(),
            config: json!({
                "base_url": "https://api.openai.com/v1",
                "timeout_ms": 120_000
            }),
            secrets: Some(json!({"token": "env.OPENAI_API_KEY"})),
        }];
        let models = vec![SeedModel {
            model_key: "fast".to_string(),
            alias_target_model_key: None,
            max_reasoning_effort: None,
            routing: None,
            description: Some("fast tier".to_string()),
            tags: vec!["fast".to_string()],
            rank: 10,
            routes: vec![SeedModelRoute {
                route_key: None,
                provider_key: "openai-prod".to_string(),
                upstream_model: "gpt-4o-mini".to_string(),
                priority: 10,
                weight: 1.0,
                enabled: true,
                context_window_tokens: None,
                pricing_override: None,
                extra_headers: Map::new(),
                extra_body: Map::new(),
                capabilities: PartialCapabilities::default(),
                compatibility: Default::default(),
                service_tier: None,
            }],
            allowlist: None,
            service_tiers: None,
        }];
        let api_keys = vec![SeedApiKey {
            name: "dev".to_string(),
            public_id: "dev123".to_string(),
            secret_hash: "hash".to_string(),
            service_account_key: "seed-workloads".to_string(),
            allowed_models: vec!["fast".to_string()],
        }];
        store
            .seed_from_inputs(
                &providers,
                &models,
                &api_keys,
                &seed_api_key_service_accounts(),
                &[],
                &[],
                &seed_api_key_teams(),
                &[],
            )
            .await
            .expect("seed");

        let api_key = store
            .get_api_key_by_public_id("dev123")
            .await
            .expect("load api key")
            .expect("api key");
        let model = store
            .get_model_by_key("fast")
            .await
            .expect("load model")
            .expect("model");
        let service_account_id = api_key
            .owner_service_account_id
            .expect("seed api key has service account owner");
        let team_id = api_key
            .owner_team_id
            .expect("seed service account has owning team");
        let user = store
            .create_identity_user(
                "Member",
                "member@example.com",
                "member@example.com",
                GlobalRole::User,
                AuthMode::Password,
                UserStatus::Active,
            )
            .await
            .expect("create user");
        let (user_tags, team_tags) = focus_export_owner_tags();
        store
            .update_user_tags(user.user_id, &user_tags, OffsetDateTime::now_utc())
            .await
            .expect("update user tags");
        store
            .update_team_tags(team_id, &team_tags, OffsetDateTime::now_utc())
            .await
            .expect("update team tags");

        let now = OffsetDateTime::from_unix_timestamp(1_773_484_800).expect("timestamp");
        let budget = store
            .upsert_active_budget(
                &BudgetScope::ServiceAccount { service_account_id },
                &BudgetSettings {
                    cadence: BudgetCadence::Daily,
                    amount_usd: Money4::from_scaled(100_000),
                    hard_limit: true,
                    timezone: "UTC".to_string(),
                },
                now,
            )
            .await
            .expect("upsert service account budget");
        assert_eq!(budget.settings.amount_usd, Money4::from_scaled(100_000));

        let day_one = OffsetDateTime::from_unix_timestamp(1_773_486_600).expect("day one");
        let day_two = day_one + Duration::days(1);

        for event in [
            build_usage_ledger_record(
                "req-user-priced",
                format!("user:{}", user.user_id),
                api_key.id,
                Some(user.user_id),
                None,
                None,
                Some(model.id),
                "gpt-4o-mini",
                UsagePricingStatus::Priced,
                11_000,
                day_one,
            ),
            build_usage_ledger_record(
                "req-user-unpriced",
                format!("user:{}", user.user_id),
                api_key.id,
                Some(user.user_id),
                None,
                None,
                Some(model.id),
                "gpt-4o-mini",
                UsagePricingStatus::Unpriced,
                0,
                day_one,
            ),
            build_usage_ledger_record(
                "req-service-account-legacy",
                format!("service_account:{service_account_id}"),
                api_key.id,
                None,
                Some(team_id),
                Some(service_account_id),
                None,
                "claude-3-5-sonnet",
                UsagePricingStatus::LegacyEstimated,
                22_000,
                day_two,
            ),
            build_usage_ledger_record(
                "req-service-account-unpriced",
                format!("service_account:{service_account_id}"),
                api_key.id,
                None,
                Some(team_id),
                Some(service_account_id),
                None,
                "claude-3-5-sonnet",
                UsagePricingStatus::Unpriced,
                0,
                day_two,
            ),
            {
                // No usage at all: nothing to split, so it must not hide the day's cache buckets.
                let mut event = build_usage_ledger_record(
                    "req-user-usage-missing",
                    format!("user:{}", user.user_id),
                    api_key.id,
                    Some(user.user_id),
                    None,
                    None,
                    Some(model.id),
                    "gpt-4o-mini",
                    UsagePricingStatus::UsageMissing,
                    0,
                    day_one,
                );
                event.prompt_tokens = None;
                event.uncached_input_tokens = None;
                event.cache_read_tokens = None;
                event.cache_write_tokens = None;
                event.completion_tokens = None;
                event.total_tokens = None;
                event
            },
            {
                let mut event = build_usage_ledger_record(
                    "req-service-account-usage-missing",
                    format!("service_account:{service_account_id}"),
                    api_key.id,
                    None,
                    Some(team_id),
                    Some(service_account_id),
                    None,
                    "claude-3-5-sonnet",
                    UsagePricingStatus::UsageMissing,
                    0,
                    day_two,
                );
                event.uncached_input_tokens = None;
                event.cache_read_tokens = None;
                event.cache_write_tokens = None;
                event
            },
        ] {
            assert!(
                store
                    .insert_usage_ledger_if_absent(&event)
                    .await
                    .expect("insert usage ledger")
            );
        }

        let mut invalid_cache_event = build_usage_ledger_record(
            "req-invalid-cache-buckets",
            format!("user:{}", user.user_id),
            api_key.id,
            Some(user.user_id),
            None,
            None,
            Some(model.id),
            "gpt-4o-mini",
            UsagePricingStatus::Priced,
            1,
            day_one,
        );
        invalid_cache_event.uncached_input_tokens = Some(11);
        assert!(
            store
                .insert_usage_ledger_if_absent(&invalid_cache_event)
                .await
                .is_err(),
            "storage must reject cache buckets that do not equal prompt tokens"
        );

        let window_start = day_one - Duration::hours(1);
        let window_end = day_two + Duration::days(1);
        let service_account_sum = store
            .sum_usage_cost_for_budget_scope_in_window(
                &BudgetScope::ServiceAccount { service_account_id },
                window_start,
                window_end,
            )
            .await
            .expect("service account sum");
        assert_eq!(
            service_account_sum,
            Money9::from_money4(Money4::from_scaled(22_000)).expect("fixture cost fits nanos")
        );

        let cache_usage = store
            .get_cache_usage_aggregate(window_start, window_end, None, None)
            .await
            .expect("cache usage aggregate");
        assert_eq!(cache_usage.uncached_input_tokens, None);
        assert_eq!(cache_usage.cache_read_tokens, None);
        assert_eq!(cache_usage.cache_write_tokens, None);

        let user_cache_usage = store
            .get_cache_usage_aggregate(
                window_start,
                window_end,
                Some(ApiKeyOwnerKind::User),
                Some(user.user_id),
            )
            .await
            .expect("user cache usage aggregate");
        assert_eq!(user_cache_usage.uncached_input_tokens, Some(20));
        assert_eq!(user_cache_usage.cache_read_tokens, Some(160));
        assert_eq!(user_cache_usage.cache_write_tokens, Some(20));

        let daily = store
            .list_usage_daily_aggregates(window_start, window_end, None, None)
            .await
            .expect("daily aggregates");
        assert_eq!(daily[0].uncached_input_tokens, Some(20));
        assert_eq!(daily[0].cache_read_tokens, Some(160));
        assert_eq!(daily[0].cache_write_tokens, Some(20));
        assert_eq!(daily[1].uncached_input_tokens, None);
        assert_eq!(daily[1].cache_read_tokens, None);
        assert_eq!(daily[1].cache_write_tokens, None);
        assert_eq!(daily.len(), 2);
        let day_one_bucket = (day_one.unix_timestamp() / 86_400) * 86_400;
        let day_two_bucket = (day_two.unix_timestamp() / 86_400) * 86_400;
        let first = daily
            .iter()
            .find(|row| row.day_start.unix_timestamp() == day_one_bucket)
            .expect("day one aggregate");
        assert_eq!(first.priced_cost_usd, Money9::from_nanos(1_100_000_000));
        assert_eq!(first.priced_request_count, 1);
        assert_eq!(first.unpriced_request_count, 1);
        assert_eq!(first.usage_missing_request_count, 1);
        let second = daily
            .iter()
            .find(|row| row.day_start.unix_timestamp() == day_two_bucket)
            .expect("day two aggregate");
        assert_eq!(second.priced_cost_usd, Money9::from_nanos(2_200_000_000));
        assert_eq!(second.priced_request_count, 1);
        assert_eq!(second.unpriced_request_count, 1);
        assert_eq!(second.usage_missing_request_count, 1);

        let owners = store
            .list_usage_owner_aggregates(window_start, window_end, None, None)
            .await
            .expect("owner aggregates");
        assert_eq!(owners.len(), 2);
        let user_owner = owners
            .iter()
            .find(|row| row.owner_kind == ApiKeyOwnerKind::User)
            .expect("user owner aggregate");
        assert_eq!(user_owner.owner_id, user.user_id);
        assert_eq!(user_owner.priced_cost_usd, Money4::from_scaled(11_000));
        assert_eq!(user_owner.priced_request_count, 1);
        assert_eq!(user_owner.unpriced_request_count, 1);
        assert_eq!(user_owner.usage_missing_request_count, 1);
        let service_account_owner = owners
            .iter()
            .find(|row| row.owner_kind == ApiKeyOwnerKind::ServiceAccount)
            .expect("service account owner aggregate");
        assert_eq!(service_account_owner.owner_id, service_account_id);
        assert_eq!(
            service_account_owner.priced_cost_usd,
            Money4::from_scaled(22_000)
        );
        assert_eq!(service_account_owner.priced_request_count, 1);
        assert_eq!(service_account_owner.unpriced_request_count, 1);
        assert_eq!(service_account_owner.usage_missing_request_count, 1);

        let models = store
            .list_usage_model_aggregates(window_start, window_end, None, None)
            .await
            .expect("model aggregates");
        assert_eq!(models.len(), 2);
        let gateway_model = models
            .iter()
            .find(|row| row.model_key == "fast")
            .expect("gateway model aggregate");
        assert_eq!(gateway_model.priced_cost_usd, Money4::from_scaled(11_000));
        assert_eq!(gateway_model.priced_request_count, 1);
        assert_eq!(gateway_model.unpriced_request_count, 1);
        assert_eq!(gateway_model.usage_missing_request_count, 1);
        let upstream_model = models
            .iter()
            .find(|row| row.model_key == "claude-3-5-sonnet")
            .expect("upstream model aggregate");
        assert_eq!(upstream_model.priced_cost_usd, Money4::from_scaled(22_000));
        assert_eq!(upstream_model.priced_request_count, 1);
        assert_eq!(upstream_model.unpriced_request_count, 1);
        assert_eq!(upstream_model.usage_missing_request_count, 1);

        let user_daily = store
            .list_usage_daily_aggregates(
                window_start,
                window_end,
                Some(ApiKeyOwnerKind::User),
                Some(user.user_id),
            )
            .await
            .expect("user daily aggregates");
        assert_eq!(user_daily.len(), 1);
        assert_eq!(
            user_daily[0].priced_cost_usd,
            Money9::from_nanos(1_100_000_000)
        );
        let user_owners = store
            .list_usage_owner_aggregates(
                window_start,
                window_end,
                Some(ApiKeyOwnerKind::User),
                Some(user.user_id),
            )
            .await
            .expect("user owner aggregates");
        assert_eq!(user_owners.len(), 1);
        assert_eq!(user_owners[0].owner_id, user.user_id);
        let user_models = store
            .list_usage_model_aggregates(
                window_start,
                window_end,
                Some(ApiKeyOwnerKind::User),
                Some(user.user_id),
            )
            .await
            .expect("user model aggregates");
        assert_eq!(user_models.len(), 1);
        assert_eq!(user_models[0].model_key, "fast");

        assert_focus_export_aggregates(
            &store,
            window_start,
            window_end,
            user.user_id,
            service_account_id,
        )
        .await;
        assert_token_series_aggregates(
            &store,
            window_start,
            window_end,
            user.user_id,
            service_account_id,
        )
        .await;

        drop(store);
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_user_model_budget_window_sum_matches_selector_and_window_bounds() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres user model budget window sum test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");
        exercise_user_model_budget_window_sum(&store).await;

        drop(store);
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_usage_leaderboard_ranks_users_and_aggregates_half_day_buckets() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres leaderboard parity test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        exercise_usage_leaderboard_reporting(&store).await;

        drop(store);
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_alias_backed_models_round_trip_through_store() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!("skipping postgres alias store test because TEST_POSTGRES_URL is not set");
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        let providers = vec![SeedProvider {
            provider_key: "openai-prod".to_string(),
            provider_type: "openai_compat".to_string(),
            config: json!({
                "base_url": "https://api.openai.com/v1",
                "timeout_ms": 120_000
            }),
            secrets: Some(json!({"token": "env.OPENAI_API_KEY"})),
        }];
        let models = vec![
            SeedModel {
                model_key: "fast".to_string(),
                alias_target_model_key: Some("fast-v2".to_string()),
                max_reasoning_effort: Some(ReasoningEffort::Low),
                routing: None,
                description: Some("alias".to_string()),
                tags: vec!["fast".to_string()],
                rank: 10,
                routes: Vec::new(),
                allowlist: None,
                service_tiers: None,
            },
            SeedModel {
                model_key: "fast-v2".to_string(),
                alias_target_model_key: None,
                max_reasoning_effort: Some(ReasoningEffort::High),
                routing: None,
                description: Some("replacement".to_string()),
                tags: vec!["fast".to_string()],
                rank: 5,
                routes: vec![SeedModelRoute {
                    route_key: None,
                    provider_key: "openai-prod".to_string(),
                    upstream_model: "gpt-5".to_string(),
                    priority: 10,
                    weight: 1.0,
                    enabled: true,
                    context_window_tokens: None,
                    pricing_override: None,
                    extra_headers: Map::new(),
                    extra_body: Map::new(),
                    capabilities: PartialCapabilities::default(),
                    compatibility: Default::default(),
                    service_tier: None,
                }],
                allowlist: None,
                service_tiers: None,
            },
        ];
        let api_keys = vec![SeedApiKey {
            name: "dev".to_string(),
            public_id: "dev123".to_string(),
            secret_hash: "hash".to_string(),
            service_account_key: "seed-workloads".to_string(),
            allowed_models: vec!["fast".to_string()],
        }];

        store
            .seed_from_inputs(
                &providers,
                &models,
                &api_keys,
                &seed_api_key_service_accounts(),
                &[],
                &[],
                &seed_api_key_teams(),
                &[],
            )
            .await
            .expect("seed");

        let alias_model = store
            .get_model_by_key("fast")
            .await
            .expect("query alias")
            .expect("alias model exists");
        assert_eq!(
            alias_model.alias_target_model_key.as_deref(),
            Some("fast-v2")
        );
        assert_eq!(alias_model.max_reasoning_effort, Some(ReasoningEffort::Low));
        let selected = store
            .list_models_by_keys(&["fast".into(), "not-present".into()])
            .await
            .expect("batch models");
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].id, alias_model.id);
        assert_eq!(
            selected[0].alias_target_model_key.as_deref(),
            Some("fast-v2")
        );
        assert_eq!(selected[0].max_reasoning_effort, Some(ReasoningEffort::Low));
        assert!(
            store
                .list_models_by_keys(&[])
                .await
                .expect("empty model batch")
                .is_empty()
        );

        let api_key = store
            .get_api_key_by_public_id("dev123")
            .await
            .expect("query key")
            .expect("api key exists");
        let accessible_models = store
            .list_models_for_api_key(api_key.id)
            .await
            .expect("models by key");
        assert_eq!(accessible_models.len(), 1);
        assert_eq!(accessible_models[0].model_key, "fast");
        assert_eq!(
            accessible_models[0].alias_target_model_key.as_deref(),
            Some("fast-v2")
        );
        assert_eq!(
            accessible_models[0].max_reasoning_effort,
            Some(ReasoningEffort::Low)
        );

        let target_model = store
            .get_model_by_key("fast-v2")
            .await
            .expect("query target")
            .expect("target model exists");
        assert_eq!(
            target_model.max_reasoning_effort,
            Some(ReasoningEffort::High)
        );
        let routes = store
            .list_routes_for_model(target_model.id)
            .await
            .expect("target routes");
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].upstream_model, "gpt-5");

        drop(store);
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_request_log_detail_missing_returns_not_found() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres request log detail missing test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        run_migrations_with_options(&StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 2,
        })
        .await
        .expect("apply postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 2)
            .await
            .expect("postgres store");

        let error = store
            .get_request_log_detail(Uuid::new_v4())
            .await
            .expect_err("missing request log should fail");
        assert!(matches!(error, StoreError::NotFound(_)));

        drop(store);
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_mcp_tool_invocations_round_trip_and_filter() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!("skipping postgres MCP invocation test because TEST_POSTGRES_URL is not set");
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        exercise_mcp_tool_invocation_repository(&store).await;

        drop(store);
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_external_mcp_registry_round_trip_and_rediscovery() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!("skipping postgres MCP registry test because TEST_POSTGRES_URL is not set");
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        exercise_mcp_registry_repository(&store).await;

        drop(store);
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_mcp_server_ownership_round_trip_and_transfer() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!("skipping postgres MCP ownership test because TEST_POSTGRES_URL is not set");
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        exercise_mcp_server_ownership_repository(&store).await;

        drop(store);
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_mcp_tool_metadata_round_trip_and_drift() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres MCP tool metadata test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        exercise_mcp_tool_metadata_repository(&store, async |mcp_tool_id: Uuid| {
            sqlx::query(
                "UPDATE external_mcp_tools SET metadata_captured = 0, title = NULL, annotations_json = NULL, output_schema_json = NULL WHERE mcp_tool_id = $1",
            )
            .bind(mcp_tool_id.to_string())
            .execute(store.pool())
            .await
            .expect("mark legacy tool");
        })
        .await;

        drop(store);
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_mcp_upstream_credentials_round_trip_and_revoke() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!("skipping postgres MCP credential test because TEST_POSTGRES_URL is not set");
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        exercise_mcp_upstream_credential_repository(&store).await;

        drop(store);
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_provider_user_credentials_round_trip_and_delete() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres provider user credential test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 4,
        };
        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let store = PostgresStore::connect(&test_db.database_url, 4)
            .await
            .expect("postgres store");

        exercise_provider_user_credential_repository(&store).await;

        drop(store);
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_migration_status_reports_pending_and_applied_versions() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres migration status test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 2,
        };

        let initial_status = status_migrations_with_options(&options)
            .await
            .expect("initial postgres status");
        assert_eq!(initial_status.backend, "postgres");
        assert_eq!(initial_status.pending_count(), MIGRATION_REGISTRY.len());
        assert!(initial_status.entries.iter().all(|entry| !entry.applied));

        run_migrations_with_options(&options)
            .await
            .expect("postgres migrations");

        let applied_status = status_migrations_with_options(&options)
            .await
            .expect("applied postgres status");
        assert_eq!(applied_status.backend, "postgres");
        assert_eq!(applied_status.pending_count(), 0);
        assert!(applied_status.entries.iter().all(|entry| entry.applied));

        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_migration_commands_reject_legacy_history() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres legacy migration history test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 2,
        };

        insert_postgres_history_entry(&test_db.database_url, 1, "init", "V1__init.sql")
            .await
            .expect("legacy history row");

        assert_database_reset_required(
            status_migrations_with_options(&options)
                .await
                .expect_err("status should reject legacy history"),
        );
        assert_database_reset_required(
            check_migrations_with_options(&options)
                .await
                .expect_err("check should reject legacy history"),
        );
        assert_database_reset_required(
            run_migrations_with_options(&options)
                .await
                .expect_err("apply should reject legacy history"),
        );

        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_migration_commands_reject_empty_history_when_app_tables_exist() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres empty-history migration test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 2,
        };

        insert_postgres_application_table_without_history(&test_db.database_url)
            .await
            .expect("application table");

        assert_database_reset_required(
            status_migrations_with_options(&options)
                .await
                .expect_err("status should reject empty history with app tables"),
        );
        assert_database_reset_required(
            check_migrations_with_options(&options)
                .await
                .expect_err("check should reject empty history with app tables"),
        );
        assert_database_reset_required(
            run_migrations_with_options(&options)
                .await
                .expect_err("apply should reject empty history with app tables"),
        );

        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_migrations_rollback_when_history_write_fails() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres migration rollback test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 2,
        };
        let baseline_version = MIGRATION_REGISTRY[0].version;
        run_migrations_with_options_for_test(
            &options,
            MigrationTestHook {
                fail_after_apply_version: Some(baseline_version),
                ..MigrationTestHook::default()
            },
        )
        .await
        .expect_err("postgres migration should fail");

        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&test_db.database_url)
            .await
            .expect("postgres pool");
        let history_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM refinery_schema_history")
            .fetch_one(&pool)
            .await
            .expect("history count");
        assert_eq!(history_count, 0);

        let providers_exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM information_schema.tables WHERE table_name = 'providers')",
        )
        .fetch_one(&pool)
        .await
        .expect("providers table exists");
        assert!(!providers_exists);

        pool.close().await;
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_migrations_rollback_when_schema_history_insert_fails() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres migration rollback test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 2,
        };
        let baseline_version = MIGRATION_REGISTRY[0].version;
        run_migrations_with_options_for_test(
            &options,
            MigrationTestHook {
                fail_history_insert_version: Some(baseline_version),
                ..MigrationTestHook::default()
            },
        )
        .await
        .expect_err("postgres migration should fail when history insert fails");

        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&test_db.database_url)
            .await
            .expect("postgres pool");
        let history_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM refinery_schema_history")
            .fetch_one(&pool)
            .await
            .expect("history count");
        assert_eq!(history_count, 0);

        let compatibility_count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM gateway_migration_compatibility")
                .fetch_one(&pool)
                .await
                .expect("compatibility count");
        assert_eq!(compatibility_count, 0);

        let providers_exists: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM information_schema.tables WHERE table_name = 'providers')",
        )
        .fetch_one(&pool)
        .await
        .expect("providers table exists");
        assert!(!providers_exists);

        pool.close().await;
        drop_postgres_test_database(&test_db).await;
    }

    #[tokio::test]
    #[serial]
    async fn postgres_migration_status_recovers_after_failure_and_retry() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres migration status retry test because TEST_POSTGRES_URL is not set"
            );
            return;
        };

        let options = StoreConnectionOptions::Postgres {
            url: test_db.database_url.clone(),
            max_connections: 2,
        };
        let baseline_version = MIGRATION_REGISTRY[0].version;

        let initial_status = status_migrations_with_options(&options)
            .await
            .expect("initial postgres status");
        assert_eq!(initial_status.pending_count(), MIGRATION_REGISTRY.len());
        assert!(initial_status.entries.iter().all(|entry| !entry.applied));

        run_migrations_with_options_for_test(
            &options,
            MigrationTestHook {
                fail_history_insert_version: Some(baseline_version),
                ..MigrationTestHook::default()
            },
        )
        .await
        .expect_err("postgres migration should fail when history insert fails");

        let failed_status = status_migrations_with_options(&options)
            .await
            .expect("status after failed migration");
        assert_eq!(failed_status.pending_count(), MIGRATION_REGISTRY.len());
        assert!(failed_status.entries.iter().all(|entry| !entry.applied));

        run_migrations_with_options(&options)
            .await
            .expect("postgres retry migrations");

        let applied_status = status_migrations_with_options(&options)
            .await
            .expect("status after retry");
        assert_eq!(applied_status.pending_count(), 0);
        assert!(applied_status.entries.iter().all(|entry| entry.applied));

        drop_postgres_test_database(&test_db).await;
    }

    async fn insert_libsql_history_entry(
        db_path: &std::path::Path,
        version: i64,
        name: &str,
        checksum: &str,
    ) -> anyhow::Result<()> {
        let db = libsql::Builder::new_local(db_path)
            .build()
            .await
            .expect("libsql db");
        let conn = db.connect().expect("libsql connection");
        conn.execute(
            r#"
            CREATE TABLE IF NOT EXISTS refinery_schema_history (
                version INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                applied_on INTEGER NOT NULL,
                checksum TEXT NOT NULL
            )
            "#,
            (),
        )
        .await
        .expect("schema history");
        conn.execute(
            r#"
            INSERT INTO refinery_schema_history (version, name, applied_on, checksum)
            VALUES (?1, ?2, unixepoch(), ?3)
            "#,
            libsql::params![version, name, checksum],
        )
        .await
        .expect("history row");

        Ok(())
    }

    async fn insert_postgres_history_entry(
        database_url: &str,
        version: i64,
        name: &str,
        checksum: &str,
    ) -> anyhow::Result<()> {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(database_url)
            .await
            .expect("postgres pool");
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS refinery_schema_history (
                version BIGINT PRIMARY KEY,
                name TEXT NOT NULL,
                applied_on BIGINT NOT NULL,
                checksum TEXT NOT NULL
            )
            "#,
        )
        .execute(&pool)
        .await
        .expect("schema history");
        sqlx::query(
            r#"
            INSERT INTO refinery_schema_history (version, name, applied_on, checksum)
            VALUES ($1, $2, extract(epoch from now())::bigint, $3)
            "#,
        )
        .bind(version)
        .bind(name)
        .bind(checksum)
        .execute(&pool)
        .await
        .expect("history row");

        pool.close().await;
        Ok(())
    }

    async fn insert_libsql_application_table_without_history(
        db_path: &std::path::Path,
    ) -> anyhow::Result<()> {
        let db = libsql::Builder::new_local(db_path)
            .build()
            .await
            .expect("libsql db");
        let conn = db.connect().expect("libsql connection");
        conn.execute(
            r#"
            CREATE TABLE providers (
                provider_key TEXT PRIMARY KEY
            )
            "#,
            (),
        )
        .await
        .expect("providers table");
        Ok(())
    }

    async fn insert_postgres_application_table_without_history(
        database_url: &str,
    ) -> anyhow::Result<()> {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(database_url)
            .await
            .expect("postgres pool");
        sqlx::query(
            r#"
            CREATE TABLE providers (
                provider_key TEXT PRIMARY KEY
            )
            "#,
        )
        .execute(&pool)
        .await
        .expect("providers table");
        pool.close().await;
        Ok(())
    }

    fn assert_database_reset_required(error: anyhow::Error) {
        let message = error.to_string();
        assert!(
            message.contains("database reset required"),
            "expected reset-required error, got: {message}"
        );
        assert!(
            message.contains("recreate the database"),
            "expected recreation guidance, got: {message}"
        );
    }

    pub(crate) struct PostgresTestDatabase {
        admin_url: String,
        pub(crate) database_url: String,
        database_name: String,
    }

    pub(crate) async fn create_postgres_test_database() -> Option<PostgresTestDatabase> {
        let base_url = env::var("TEST_POSTGRES_URL").ok()?;
        let mut admin_url = Url::parse(&base_url).expect("valid postgres url");
        admin_url.set_path("/postgres");

        let admin_pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(admin_url.as_str())
            .await
            .expect("admin postgres pool");

        let database_name = format!("gateway_store_test_{}", Uuid::new_v4().simple());
        sqlx::query(&format!("CREATE DATABASE {database_name}"))
            .execute(&admin_pool)
            .await
            .expect("create test database");
        admin_pool.close().await;

        let mut database_url = Url::parse(&base_url).expect("valid postgres url");
        database_url.set_path(&format!("/{database_name}"));

        Some(PostgresTestDatabase {
            admin_url: admin_url.to_string(),
            database_url: database_url.to_string(),
            database_name,
        })
    }

    pub(crate) async fn drop_postgres_test_database(database: &PostgresTestDatabase) {
        let admin_pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&database.admin_url)
            .await
            .expect("admin postgres pool");

        sqlx::query(
            r#"
            SELECT pg_terminate_backend(pid)
            FROM pg_stat_activity
            WHERE datname = $1
              AND pid <> pg_backend_pid()
            "#,
        )
        .bind(database.database_name.as_str())
        .execute(&admin_pool)
        .await
        .expect("terminate sessions");

        sqlx::query(&format!(
            "DROP DATABASE IF EXISTS {}",
            database.database_name
        ))
        .execute(&admin_pool)
        .await
        .expect("drop test database");
        admin_pool.close().await;
    }

    #[tokio::test]
    #[serial]
    async fn libsql_usage_cost_nanos_migration_preserves_totals_and_indexes() {
        let tmp = tempdir().expect("tempdir");
        let db = libsql::Builder::new_local(tmp.path().join("gateway.db"))
            .build()
            .await
            .expect("db");
        let conn = db.connect().expect("connection");
        conn.execute_batch("CREATE TABLE usage_cost_events (computed_cost_10000 INTEGER NOT NULL);
            CREATE INDEX usage_budget_spend_migration_test ON usage_cost_events(computed_cost_10000);
            INSERT INTO usage_cost_events VALUES (0), (1), (12345);")
            .await.expect("legacy charges");
        let migration = MIGRATION_REGISTRY
            .iter()
            .find(|migration| migration.version == 84)
            .expect("nanos migration");
        conn.execute_batch(migration.sql_for(MigrationBackend::Libsql))
            .await
            .expect("migrate charges");
        let mut rows = conn
            .query(
                "SELECT SUM(computed_cost_nanos), COUNT(*) FROM usage_cost_events
            INDEXED BY usage_budget_spend_migration_test",
                (),
            )
            .await
            .expect("migrated totals");
        let row = rows.next().await.expect("row").expect("totals");
        assert_eq!(row.get::<i64>(0).expect("nanos"), 1_234_600_000);
        assert_eq!(row.get::<i64>(1).expect("count"), 3);
        assert_eq!(
            Money9::from_nanos(row.get(0).expect("nanos")).round_half_up_to_money4(),
            Money4::from_scaled(12_346)
        );
    }

    #[tokio::test]
    #[serial]
    async fn postgres_usage_cost_nanos_migration_preserves_totals_and_indexes() {
        let Some(test_db) = create_postgres_test_database().await else {
            eprintln!(
                "skipping postgres nanos migration test because TEST_POSTGRES_URL is not set"
            );
            return;
        };
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&test_db.database_url)
            .await
            .expect("postgres pool");
        sqlx::raw_sql("CREATE TABLE usage_cost_events (computed_cost_10000 BIGINT NOT NULL);
            CREATE INDEX usage_budget_spend_migration_test ON usage_cost_events(computed_cost_10000);
            INSERT INTO usage_cost_events VALUES (0), (1), (12345);")
            .execute(&pool).await.expect("legacy charges");
        let migration = MIGRATION_REGISTRY
            .iter()
            .find(|migration| migration.version == 84)
            .expect("nanos migration");
        let mut tx = pool.begin().await.expect("migration transaction");
        sqlx::raw_sql(migration.sql_for(MigrationBackend::Postgres))
            .execute(&mut *tx)
            .await
            .expect("migrate charges");
        tx.commit().await.expect("commit migration");
        let row =
            sqlx::query("SELECT SUM(computed_cost_nanos)::BIGINT, COUNT(*) FROM usage_cost_events")
                .fetch_one(&pool)
                .await
                .expect("migrated totals");
        assert_eq!(row.try_get::<i64, _>(0).expect("nanos"), 1_234_600_000);
        assert_eq!(row.try_get::<i64, _>(1).expect("count"), 3);
        assert_eq!(
            Money9::from_nanos(row.try_get(0).expect("nanos")).round_half_up_to_money4(),
            Money4::from_scaled(12_346)
        );
        let index = sqlx::query(
            "SELECT indexdef FROM pg_indexes WHERE indexname = 'usage_budget_spend_migration_test'",
        )
        .fetch_one(&pool)
        .await
        .expect("preserved index");
        assert!(
            index
                .try_get::<String, _>(0)
                .expect("index definition")
                .contains("computed_cost_nanos")
        );
        pool.close().await;
        drop_postgres_test_database(&test_db).await;
    }
}
