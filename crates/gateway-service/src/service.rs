use agent_session_analysis::AnalysisPolicy;
use std::sync::Arc;
use tokio::sync::Semaphore;

use gateway_core::{
    AgentAnalysisDesiredVersions, AgentSessionAnalysisRepository, AuthenticatedApiKey,
    BatchJobRecord, BatchPricingStatus, BudgetAlertRepository, BudgetExceededStatus, BudgetRecord,
    BudgetRepository, ChatCompletionsRequest, ContextPricingTier, GatewayError, GatewayModel,
    IdentityRepository, McpToolInvocationDetail, McpToolInvocationPage, McpToolInvocationQuery,
    McpToolInvocationRepository, ModelRepository, ModelRoute, Money4, Money9,
    PricingCatalogRepository, PricingResolution, PricingUnpricedReason, ProviderBatchResult,
    ProviderRepository, RequestLogDetail, RequestLogPage, RequestLogPurgeResult, RequestLogQuery,
    RequestLogRepository, RequestLogRetentionWindow, RequestTags, ResponsesRequest, RouteError,
    RoutePlanner, ServiceTier, ServiceTierOutcome, StoreHealth, UsageLedgerRecord,
    UsagePricingStatus,
};
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};
use tracing::warn;
use uuid::Uuid;

use crate::{
    Authenticator, LoggedRequest, ModelAccess, ModelResolver, PricingCatalog, RateLimiter,
    RequestLogContext, RequestLogIconMetadata, RequestLogPayloadPolicy, RequestLogging,
    ResolvedGatewayRequest, ResolvedProviderConnection, StreamFailureSummary, StreamLogResultInput,
    StreamResponseCollector,
    admin_audit::AuditProgress,
    agent_analysis::{
        PassiveRequestRecord, REPORT_RETENTION, desired_versions_for_policy,
        finalize_idle_sessions, process_next_analysis, record_prepared_passive_request,
        session_boundary_group_key,
    },
    budget_alerts::{BudgetAlertSender, BudgetAlertService, SinkBudgetAlertSender},
    budget_guard::{BudgetGuard, BudgetOverrun},
    budget_scopes::usage_ownership_scope_key,
    effective_route_metadata::{EffectiveRouteMetadata, resolve_effective_route_metadata},
    mcp_invocation_logging::{McpInvocationLogInput, McpInvocationLogging},
    usage::{CacheUsageNormalization, UsageEstimateInput, UsageSummary, usage_summary_from_value},
};

mod route_overrides;
pub use route_overrides::OverriddenRoutes;
mod reported_usage_cost;
mod route_tier_passthrough;
mod tier_pricing;

use reported_usage_cost::{apply_provider_reported_cost, provider_reported_cost};
pub(crate) use tier_pricing::fallback_cache_write_1h_rate;
use tier_pricing::{
    apply_configured_pricing, apply_exact_pricing, apply_regional_vertex_estimate, mark_estimated,
};

const AGENT_ANALYSIS_MAX_IN_FLIGHT_INGESTIONS: usize = 64;
const AGENT_ANALYSIS_QUEUE_RETENTION: Duration = Duration::days(7);

#[derive(Debug, Clone)]
pub struct RecordedChatUsage {
    pub pricing_status: UsagePricingStatus,
    pub unpriced_reason: Option<String>,
    pub prompt_tokens: Option<i64>,
    pub uncached_input_tokens: Option<i64>,
    pub cache_read_tokens: Option<i64>,
    pub cache_write_tokens: Option<i64>,
    pub completion_tokens: Option<i64>,
    pub total_tokens: Option<i64>,
    pub cost_usd: Option<f64>,
}

pub struct BatchUsageInput<'a> {
    pub results: &'a [ProviderBatchResult],
    pub provider_usage: Option<&'a Value>,
    pub pricing_status: BatchPricingStatus,
    pub cost_usd: Option<Money9>,
    /// What a gateway before V84 may have stored for the same results. A retry
    /// accepts a ledger row with such a value as the same charge.
    pub pre_v84_cost_usd: Option<PreV84Charge>,
    pub occurred_at: OffsetDateTime,
}

/// Nano-dollars in one $0.0001 step.
const NANOS_PER_MONEY4: i64 = Money9::SCALE / Money4::SCALE;

/// The values a gateway before V84 may have stored for a batch charge. It rounded
/// each part half-up to $0.0001 from the part's exact value. Rounding the part's
/// nano-dollar value instead gives the same result, except when the nano-dollar
/// value is exactly $0.00005 past a step: the exact value may have been up to half
/// a nano-dollar lower, which rounded down. Each such part may lower the stored
/// value by one step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreV84Charge {
    highest: Money9,
    boundary_parts: i64,
}

impl PreV84Charge {
    /// The charge made of `parts`, or `None` without parts.
    pub fn of_parts(parts: impl IntoIterator<Item = Money9>) -> Result<Option<Self>, GatewayError> {
        let overflow = || GatewayError::Internal("batch cost overflow".to_string());
        let mut charge: Option<Self> = None;
        for part in parts {
            let rounded =
                Money9::from_money4(part.round_half_up_to_money4()).ok_or_else(overflow)?;
            let at_boundary = part.as_nanos().rem_euclid(NANOS_PER_MONEY4) == NANOS_PER_MONEY4 / 2;
            let sum = charge.unwrap_or(Self {
                highest: Money9::ZERO,
                boundary_parts: 0,
            });
            charge = Some(Self {
                highest: sum.highest.checked_add(rounded).ok_or_else(overflow)?,
                boundary_parts: sum.boundary_parts + i64::from(at_boundary),
            });
        }
        Ok(charge)
    }

    fn matches(self, stored: Money9) -> bool {
        let Some(below) = self.highest.as_nanos().checked_sub(stored.as_nanos()) else {
            return false;
        };
        below >= 0
            && below % NANOS_PER_MONEY4 == 0
            && below / NANOS_PER_MONEY4 <= self.boundary_parts
    }
}

struct PassiveRequestOutcome<'a> {
    request_log_id: Option<Uuid>,
    response_body: Option<&'a Value>,
    terminal_success: Option<bool>,
    response_payload_truncated: bool,
    completed_at: OffsetDateTime,
}

fn stream_terminal_success(
    collector: &mut StreamResponseCollector,
    explicit_failure: Option<&StreamFailureSummary>,
) -> Option<bool> {
    collector.finish();
    let failure = explicit_failure.or_else(|| collector.failure());
    if failure.is_none() {
        Some(true)
    } else if collector.usage().is_some() {
        None
    } else {
        Some(false)
    }
}

#[derive(Clone)]
pub struct GatewayService<S, P> {
    store: Arc<S>,
    authenticator: Authenticator<S>,
    budget_alerts: BudgetAlertService<S>,
    budget_guard: BudgetGuard<S>,
    model_access: ModelAccess<S>,
    model_resolver: ModelResolver<S>,
    pricing_catalog: PricingCatalog<S>,
    request_logging: RequestLogging<S>,
    mcp_invocation_logging: McpInvocationLogging<S>,
    planner: Arc<P>,
    rate_limiter: Arc<RateLimiter>,
    agent_analysis_enabled: bool,
    agent_analysis_ingestion_limit: Arc<Semaphore>,
    agent_analysis_report_retention: Duration,
    agent_analysis_queue_retention: Duration,
    agent_analysis_policy: AnalysisPolicy,
    agent_analysis_desired_versions: AgentAnalysisDesiredVersions,
}

impl<S, P> GatewayService<S, P>
where
    S: gateway_core::ApiKeyRepository
        + BudgetAlertRepository
        + BudgetRepository
        + ModelRepository
        + IdentityRepository
        + PricingCatalogRepository
        + RequestLogRepository
        + McpToolInvocationRepository
        + ProviderRepository
        + StoreHealth
        + Send
        + Sync
        + 'static,
    P: RoutePlanner + Send + Sync + 'static,
{
    #[must_use]
    pub fn new(store: Arc<S>, planner: Arc<P>) -> Self {
        Self::new_with_budget_alert_sender(store, planner, Arc::new(SinkBudgetAlertSender))
    }

    #[must_use]
    pub fn new_with_budget_alert_sender(
        store: Arc<S>,
        planner: Arc<P>,
        sender: Arc<dyn BudgetAlertSender>,
    ) -> Self {
        Self::new_with_budget_alert_sender_and_payload_policy(
            store,
            planner,
            sender,
            RequestLogPayloadPolicy::default(),
        )
    }

    #[must_use]
    pub fn new_with_budget_alert_sender_and_payload_policy(
        store: Arc<S>,
        planner: Arc<P>,
        sender: Arc<dyn BudgetAlertSender>,
        payload_policy: RequestLogPayloadPolicy,
    ) -> Self {
        let authenticator = Authenticator::new(store.clone());
        let budget_alerts = BudgetAlertService::new(store.clone(), sender);
        let budget_guard = BudgetGuard::new(store.clone());
        let model_access = ModelAccess::new(store.clone());
        let model_resolver = ModelResolver::new(store.clone());
        let pricing_catalog = PricingCatalog::new(store.clone());
        let request_logging =
            RequestLogging::new_with_payload_policy(store.clone(), payload_policy.clone());
        let mcp_invocation_logging = McpInvocationLogging::new_with_payload_policy(
            store.clone(),
            crate::McpInvocationPayloadPolicy::from_request_log_policy(payload_policy),
        );

        let agent_analysis_policy = AnalysisPolicy::default();
        let agent_analysis_desired_versions = desired_versions_for_policy(&agent_analysis_policy);
        Self {
            store,
            authenticator,
            budget_alerts,
            budget_guard,
            model_access,
            model_resolver,
            pricing_catalog,
            request_logging,
            mcp_invocation_logging,
            planner,
            rate_limiter: Arc::new(RateLimiter::disabled()),
            agent_analysis_enabled: false,
            agent_analysis_ingestion_limit: Arc::new(Semaphore::new(
                AGENT_ANALYSIS_MAX_IN_FLIGHT_INGESTIONS,
            )),
            agent_analysis_report_retention: REPORT_RETENTION,
            agent_analysis_queue_retention: AGENT_ANALYSIS_QUEUE_RETENTION,
            agent_analysis_policy,
            agent_analysis_desired_versions,
        }
    }

    /// Sets the HTTP status that hard-budget rejections carry.
    #[must_use]
    pub fn with_budget_exceeded_status(mut self, status: BudgetExceededStatus) -> Self {
        self.budget_guard = self.budget_guard.with_exceeded_status(status);
        self
    }

    /// Enforces rate limits and quotas on the request path.
    #[must_use]
    pub fn with_rate_limiter(mut self, rate_limiter: Arc<RateLimiter>) -> Self {
        self.rate_limiter = rate_limiter;
        self
    }

    #[must_use]
    pub fn rate_limiter(&self) -> &Arc<RateLimiter> {
        &self.rate_limiter
    }

    #[must_use]
    pub fn with_agent_analysis_enabled(mut self, enabled: bool) -> Self {
        self.agent_analysis_enabled = enabled;
        self
    }

    #[must_use]
    pub fn with_agent_analysis_retention(
        mut self,
        report_retention: Duration,
        queue_retention: Duration,
    ) -> Self {
        self.agent_analysis_report_retention = report_retention;
        self.agent_analysis_queue_retention = queue_retention;
        self
    }

    #[must_use]
    pub fn with_agent_analysis_policy(mut self, policy: AnalysisPolicy) -> Self {
        self.agent_analysis_desired_versions = desired_versions_for_policy(&policy);
        self.agent_analysis_policy = policy;
        self
    }

    pub async fn check_readiness(&self) -> Result<(), GatewayError> {
        self.store.ping().await?;
        Ok(())
    }

    #[must_use]
    pub fn store(&self) -> &Arc<S> {
        &self.store
    }

    /// Authenticates a key for a route outside the scope catalogue, which only
    /// a key with full access may call. Routes that belong to a scope use
    /// [`Self::authenticate_for_scope`].
    pub async fn authenticate(
        &self,
        authorization_header: Option<&str>,
    ) -> Result<AuthenticatedApiKey, GatewayError> {
        let key = self
            .authenticator
            .authenticate_authorization_header(authorization_header)
            .await?;
        require_access(key, None)
    }

    /// Authenticates a key that must carry `scope`.
    pub async fn authenticate_for_scope(
        &self,
        authorization_header: Option<&str>,
        scope: &str,
    ) -> Result<AuthenticatedApiKey, GatewayError> {
        let key = self
            .authenticator
            .authenticate_authorization_header(authorization_header)
            .await?;
        require_access(key, Some(scope))
    }

    /// Like [`Self::authenticate`], for a raw token: requires full access.
    pub async fn authenticate_bearer_token(
        &self,
        bearer_token: &str,
    ) -> Result<AuthenticatedApiKey, GatewayError> {
        let key = self
            .authenticator
            .authenticate_bearer_token(bearer_token)
            .await?;
        require_access(key, None)
    }

    /// Like [`Self::authenticate_for_scope`], for a raw token.
    pub async fn authenticate_bearer_token_for_scope(
        &self,
        bearer_token: &str,
        scope: &str,
    ) -> Result<AuthenticatedApiKey, GatewayError> {
        let key = self
            .authenticator
            .authenticate_bearer_token(bearer_token)
            .await?;
        require_access(key, Some(scope))
    }

    pub async fn model_metadata_for_api_key(
        &self,
        auth: &AuthenticatedApiKey,
        adapter: &dyn crate::model_metadata::AdapterServiceTiers,
    ) -> Result<crate::model_metadata::ModelMetadataResponse, GatewayError> {
        let models = self.model_access.list_models_for_api_key(auth).await?;
        let snapshot = self.pricing_catalog.metadata_snapshot().await?;
        crate::model_metadata::list_metadata(self.store.as_ref(), models, &snapshot, adapter).await
    }

    /// The `/v1/models` listing: OpenAI and Anthropic list shapes plus harness hints.
    pub async fn models_list_for_api_key(
        &self,
        auth: &AuthenticatedApiKey,
        adapter: &dyn crate::model_metadata::AdapterServiceTiers,
    ) -> Result<crate::model_metadata::ModelsListResponse, GatewayError> {
        let models = self.model_access.list_models_for_api_key(auth).await?;
        let snapshot = self.pricing_catalog.metadata_snapshot().await?;
        crate::model_metadata::listing::list_models(self.store.as_ref(), models, &snapshot, adapter)
            .await
    }

    /// The LiteLLM `/model_group/info` listing: the same models as `/v1/models`, with
    /// per-token costs and the flags omp `discovery.type: litellm` reads.
    pub async fn model_group_info_for_api_key(
        &self,
        auth: &AuthenticatedApiKey,
        adapter: &dyn crate::model_metadata::AdapterServiceTiers,
    ) -> Result<crate::model_metadata::ModelGroupInfoResponse, GatewayError> {
        let models = self.model_access.list_models_for_api_key(auth).await?;
        let snapshot = self.pricing_catalog.metadata_snapshot().await?;
        crate::model_metadata::litellm::list_model_groups(
            self.store.as_ref(),
            models,
            &snapshot,
            adapter,
        )
        .await
    }

    pub async fn list_models_for_api_key(
        &self,
        auth: &AuthenticatedApiKey,
    ) -> Result<Vec<GatewayModel>, GatewayError> {
        self.model_access.list_models_for_api_key(auth).await
    }

    /// Capability hints from the current catalog snapshot, for admin model views.
    pub async fn catalog_capability_hints(
        &self,
    ) -> Result<crate::CatalogCapabilityHints, GatewayError> {
        Ok(crate::CatalogCapabilityHints::new(
            self.pricing_catalog.metadata_snapshot().await?,
        ))
    }

    #[tracing::instrument(
        name = "gateway.request.resolve",
        skip_all,
        fields(gen_ai.request.model = requested_model)
    )]
    pub async fn resolve_request(
        &self,
        auth: &AuthenticatedApiKey,
        requested_model: &str,
    ) -> Result<ResolvedGatewayRequest, GatewayError> {
        let requested_model = self
            .model_access
            .resolve_requested_model(auth, requested_model)
            .await?;
        let selection = self
            .model_resolver
            .canonicalize_requested_model(requested_model)
            .await?;

        let routes = self
            .store
            .list_routes_for_model(selection.execution_model.id)
            .await?;
        let planned_routes = self.planner.plan_routes(&routes)?;

        let catalog = self.pricing_catalog.metadata_snapshot().await?;
        let mut viable_routes = Vec::new();
        let mut provider_connections = std::collections::HashMap::new();
        let mut capability_hints = std::collections::HashMap::new();
        let mut billable_service_tiers = std::collections::HashMap::new();
        for route in planned_routes {
            if let Some(provider) = self.store.get_provider_by_key(&route.provider_key).await? {
                provider_connections
                    .entry(route.provider_key.clone())
                    .or_insert_with(|| {
                        ResolvedProviderConnection::from_provider_connection(&provider)
                    });
                let hints = crate::capability_hints::hints_for_route(&catalog, &provider, &route);
                if hints != gateway_core::PartialCapabilities::default() {
                    capability_hints.insert(route.id, hints);
                }
                let tiers =
                    crate::pricing_catalog::billable_service_tiers(&catalog, &provider, &route);
                if !tiers.is_empty() {
                    billable_service_tiers.insert(route.id, tiers);
                }
                viable_routes.push(route);
            } else {
                warn!(
                    provider_key = %route.provider_key,
                    requested_model_key = %selection.requested_model.model_key,
                    execution_model_key = %selection.execution_model.model_key,
                    "route references missing provider"
                );
            }
        }

        if viable_routes.is_empty() {
            return Err(
                RouteError::NoRoutesAvailable(selection.requested_model.model_key.clone()).into(),
            );
        }

        Ok(ResolvedGatewayRequest {
            auth: auth.clone(),
            selection,
            routes: viable_routes,
            provider_connections,
            capability_hints,
            billable_service_tiers,
        })
    }

    #[must_use]
    pub fn begin_chat_request_log(
        &self,
        request_id: &str,
        requested_model_key: &str,
        resolved_model_key: &str,
        request: &ChatCompletionsRequest,
        request_headers: &std::collections::BTreeMap<String, String>,
        request_tags: RequestTags,
    ) -> RequestLogContext {
        self.request_logging.begin_chat_request(
            request_id,
            requested_model_key,
            resolved_model_key,
            request,
            request_headers,
            request_tags,
        )
    }

    #[must_use]
    pub fn begin_messages_request_log(
        &self,
        request_id: &str,
        requested_model_key: &str,
        resolved_model_key: &str,
        request: &ChatCompletionsRequest,
        request_headers: &std::collections::BTreeMap<String, String>,
        request_tags: RequestTags,
    ) -> RequestLogContext {
        self.request_logging.begin_messages_request(
            request_id,
            requested_model_key,
            resolved_model_key,
            request,
            request_headers,
            request_tags,
        )
    }

    #[must_use]
    pub fn begin_responses_request_log(
        &self,
        request_id: &str,
        requested_model_key: &str,
        resolved_model_key: &str,
        request: &ResponsesRequest,
        request_headers: &std::collections::BTreeMap<String, String>,
        request_tags: RequestTags,
    ) -> RequestLogContext {
        self.request_logging.begin_responses_request(
            request_id,
            requested_model_key,
            resolved_model_key,
            request,
            request_headers,
            request_tags,
        )
    }

    #[must_use]
    pub fn begin_embeddings_request_log(
        &self,
        request_id: &str,
        requested_model_key: &str,
        resolved_model_key: &str,
        request: &gateway_core::EmbeddingsRequest,
        request_headers: &std::collections::BTreeMap<String, String>,
        request_tags: RequestTags,
    ) -> RequestLogContext {
        self.request_logging.begin_embeddings_request(
            request_id,
            requested_model_key,
            resolved_model_key,
            request,
            request_headers,
            request_tags,
        )
    }

    #[must_use]
    pub fn begin_images_request_log(
        &self,
        request_id: &str,
        requested_model_key: &str,
        resolved_model_key: &str,
        request: &gateway_core::ImagesRequest,
        request_headers: &std::collections::BTreeMap<String, String>,
        request_tags: RequestTags,
    ) -> RequestLogContext {
        self.request_logging.begin_images_request(
            request_id,
            requested_model_key,
            resolved_model_key,
            request,
            request_headers,
            request_tags,
        )
    }

    #[must_use]
    pub fn begin_decisions_request_log(
        &self,
        request_id: &str,
        requested_model_key: &str,
        resolved_model_key: &str,
        request: &Value,
        request_headers: &std::collections::BTreeMap<String, String>,
        request_tags: RequestTags,
    ) -> RequestLogContext {
        self.request_logging.begin_decisions_request(
            request_id,
            requested_model_key,
            resolved_model_key,
            request,
            request_headers,
            request_tags,
        )
    }

    #[must_use]
    pub fn new_stream_response_collector(&self) -> StreamResponseCollector {
        self.request_logging.new_stream_response_collector()
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn log_non_stream_success(
        &self,
        auth: &AuthenticatedApiKey,
        context: &RequestLogContext,
        provider_key: &str,
        icon_metadata: RequestLogIconMetadata,
        latency_ms: i64,
        invoked_tool_count: i64,
        response_body: &Value,
        attempts: Vec<gateway_core::RequestAttemptRecord>,
    ) -> Result<LoggedRequest, GatewayError>
    where
        S: AgentSessionAnalysisRepository,
    {
        let completed_at = OffsetDateTime::now_utc();
        let logged = self
            .request_logging
            .log_non_stream_success(
                auth,
                context,
                provider_key,
                icon_metadata,
                latency_ms,
                invoked_tool_count,
                response_body,
                attempts,
            )
            .await?;
        if logged.wrote {
            self.record_passive_request(
                auth,
                context,
                PassiveRequestOutcome {
                    request_log_id: Some(logged.request_log_id),
                    response_body: logged.analysis_response.as_ref(),
                    terminal_success: Some(true),
                    response_payload_truncated: logged.response_payload_truncated,
                    completed_at,
                },
            )
            .await;
        }
        Ok(logged)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn log_failure(
        &self,
        auth: &AuthenticatedApiKey,
        context: &RequestLogContext,
        provider_key: &str,
        icon_metadata: RequestLogIconMetadata,
        stream: bool,
        latency_ms: i64,
        gateway_error: &GatewayError,
        attempts: Vec<gateway_core::RequestAttemptRecord>,
    ) -> Result<LoggedRequest, GatewayError>
    where
        S: AgentSessionAnalysisRepository,
    {
        let completed_at = OffsetDateTime::now_utc();
        let logged = self
            .request_logging
            .log_failure(
                auth,
                context,
                provider_key,
                icon_metadata,
                stream,
                latency_ms,
                gateway_error,
                attempts,
            )
            .await?;
        if logged.wrote {
            self.record_passive_request(
                auth,
                context,
                PassiveRequestOutcome {
                    request_log_id: Some(logged.request_log_id),
                    response_body: None,
                    terminal_success: Some(false),
                    response_payload_truncated: logged.response_payload_truncated,
                    completed_at,
                },
            )
            .await;
        }
        Ok(logged)
    }

    pub async fn log_stream_result(
        &self,
        auth: &AuthenticatedApiKey,
        context: &RequestLogContext,
        stream_result: StreamLogResultInput,
    ) -> Result<LoggedRequest, GatewayError>
    where
        S: AgentSessionAnalysisRepository,
    {
        let mut stream_result = stream_result;
        let terminal_success =
            stream_terminal_success(&mut stream_result.collector, stream_result.failure.as_ref());
        let completed_at = OffsetDateTime::now_utc();
        let logged = self
            .request_logging
            .log_stream_result(auth, context, stream_result)
            .await?;
        if logged.wrote {
            self.record_passive_request(
                auth,
                context,
                PassiveRequestOutcome {
                    request_log_id: Some(logged.request_log_id),
                    response_body: logged.analysis_response.as_ref(),
                    terminal_success,
                    response_payload_truncated: logged.response_payload_truncated,
                    completed_at,
                },
            )
            .await;
        }
        Ok(logged)
    }

    async fn record_passive_request(
        &self,
        auth: &AuthenticatedApiKey,
        context: &RequestLogContext,
        outcome: PassiveRequestOutcome<'_>,
    ) where
        S: AgentSessionAnalysisRepository,
    {
        if !self.agent_analysis_enabled {
            return;
        }
        let Ok(permit) = Arc::clone(&self.agent_analysis_ingestion_limit).try_acquire_owned()
        else {
            warn!(
                request_id = context.request_id,
                "passive agent request correlation skipped because the ingestion limit is full"
            );
            return;
        };
        let store = Arc::clone(&self.store);
        let auth = auth.clone();
        let request_id = context.request_id.clone();
        let requested_model_key = context.requested_model_key.clone();
        let request_tags = context.request_tags.clone();
        let request_tags_value = match serde_json::to_value(&request_tags) {
            Ok(value) => value,
            Err(error) => {
                warn!(
                    request_id = context.request_id,
                    error = %error,
                    "passive agent request correlation skipped because request tags were invalid"
                );
                return;
            }
        };
        let operation = context.operation;
        let harness_key = context.agent_harness_key.clone();
        let harness_label = context.agent_harness_label.clone();
        let metadata = context.analysis_metadata.clone();
        let analysis_payload_permitted = context.analysis_payload_permitted;
        let occurred_at = context.started_at;
        let payload_truncated = outcome.response_payload_truncated;
        let response_body = outcome.response_body.cloned();
        let request_log_id = outcome.request_log_id;
        let completed_at = outcome.completed_at;
        let terminal_success = outcome.terminal_success;
        let desired_versions = self.agent_analysis_desired_versions.clone();
        tokio::spawn(async move {
            let boundary_group_key = session_boundary_group_key(&request_tags);
            let input = PassiveRequestRecord {
                auth: &auth,
                request_id: &request_id,
                request_log_id,
                harness_key: &harness_key,
                harness_label: &harness_label,
                metadata: &metadata,
                response_body: analysis_payload_permitted
                    .then_some(response_body.as_ref())
                    .flatten(),
                occurred_at,
                completed_at,
                terminal_success,
                payload_truncated,
                requested_model_key: &requested_model_key,
                operation,
                request_tags: request_tags_value,
                boundary_group_key: &boundary_group_key,
            }
            .prepare();
            if let Err(error) =
                record_prepared_passive_request(store.as_ref(), input, &desired_versions).await
            {
                warn!(
                    request_id,
                    error = %error,
                    "passive agent request correlation failed"
                );
            }
            drop(permit);
        });
    }
    pub async fn finalize_idle_agent_sessions(
        &self,
        now: OffsetDateTime,
    ) -> Result<u64, GatewayError>
    where
        S: AgentSessionAnalysisRepository,
    {
        finalize_idle_sessions(
            self.store.as_ref(),
            now,
            &self.agent_analysis_desired_versions,
        )
        .await
    }

    pub async fn process_next_agent_analysis(
        &self,
        lease_owner: &str,
        now: OffsetDateTime,
    ) -> Result<bool, GatewayError>
    where
        S: AgentSessionAnalysisRepository,
    {
        process_next_analysis(
            self.store.as_ref(),
            lease_owner,
            now,
            self.agent_analysis_report_retention,
            &self.agent_analysis_policy,
        )
        .await
    }

    pub async fn purge_expired_agent_analysis(
        &self,
        now: OffsetDateTime,
    ) -> Result<u64, GatewayError>
    where
        S: AgentSessionAnalysisRepository,
    {
        self.store
            .purge_expired_agent_analysis(now, now - self.agent_analysis_queue_retention)
            .await
            .map_err(Into::into)
    }

    pub async fn list_request_logs(
        &self,
        query: &RequestLogQuery,
    ) -> Result<RequestLogPage, GatewayError> {
        self.request_logging.list_request_logs(query).await
    }

    pub async fn get_request_log_detail(
        &self,
        request_log_id: Uuid,
    ) -> Result<RequestLogDetail, GatewayError> {
        self.request_logging
            .get_request_log_detail(request_log_id)
            .await
    }

    pub async fn log_mcp_tool_invocation(
        &self,
        auth: &AuthenticatedApiKey,
        input: McpInvocationLogInput,
    ) -> Result<crate::LoggedMcpToolInvocation, GatewayError> {
        self.mcp_invocation_logging
            .log_invocation(auth, input)
            .await
    }

    pub async fn list_mcp_tool_invocations(
        &self,
        query: &McpToolInvocationQuery,
    ) -> Result<McpToolInvocationPage, GatewayError> {
        self.mcp_invocation_logging.list_invocations(query).await
    }

    pub async fn get_mcp_tool_invocation_detail(
        &self,
        mcp_tool_invocation_id: Uuid,
    ) -> Result<McpToolInvocationDetail, GatewayError> {
        self.mcp_invocation_logging
            .get_invocation_detail(mcp_tool_invocation_id)
            .await
    }

    pub async fn purge_request_logs(
        &self,
        retention_window: RequestLogRetentionWindow,
        dry_run: bool,
    ) -> Result<RequestLogPurgeResult, GatewayError>
    where
        S: AgentSessionAnalysisRepository,
    {
        let result = self
            .request_logging
            .purge_request_logs(retention_window, dry_run)
            .await?;
        if !dry_run {
            self.store
                .purge_agent_analysis_before(result.cutoff)
                .await?;
        }
        Ok(result)
    }

    /// Startup refresh. It skips the context-override warning that periodic refreshes log,
    /// because startup runs [`Self::validate_route_overrides`] next, which rejects the same
    /// conflicts and reads the routes only once.
    pub async fn initialize_pricing_catalog(&self) -> Result<(), GatewayError> {
        self.pricing_catalog.refresh_if_stale_and_sync().await
    }

    pub async fn refresh_pricing_catalog_if_stale(&self) -> Result<(), GatewayError> {
        self.pricing_catalog.refresh_if_stale_and_sync().await?;
        self.warn_on_route_context_override_conflicts().await
    }

    /// Refresh every catalog source and reconcile pricing, marking `progress` once a
    /// source's snapshot is cached. Returns one result per source.
    pub async fn refresh_pricing_catalog_now_tracked(
        &self,
        progress: &AuditProgress,
    ) -> Result<Vec<crate::PricingCatalogSourceRefresh>, GatewayError> {
        let sources = self
            .pricing_catalog
            .refresh_now_and_sync_tracked(progress)
            .await?;
        self.warn_on_route_context_override_conflicts().await?;
        Ok(sources)
    }

    pub async fn dispatch_pending_budget_alert_deliveries(
        &self,
        limit: u32,
    ) -> Result<usize, GatewayError> {
        self.budget_alerts.dispatch_pending_deliveries(limit).await
    }

    /// Makes the next budget check read active budgets from the store. Call it
    /// after a budget is created, changed or deactivated.
    pub fn invalidate_budget_cache(&self) {
        self.budget_guard.invalidate_cached_budgets();
    }

    pub async fn evaluate_budget_alert_after_budget_upsert(
        &self,
        budget: &BudgetRecord,
        current_spend: Money9,
        occurred_at: OffsetDateTime,
    ) -> Result<(), GatewayError> {
        self.budget_alerts
            .evaluate_after_budget_upsert(budget, current_spend, occurred_at)
            .await
    }

    pub async fn resolve_route_pricing(
        &self,
        route: &ModelRoute,
        occurred_at: OffsetDateTime,
    ) -> Result<PricingResolution, GatewayError> {
        self.resolve_route_pricing_and_provider(route, occurred_at)
            .await
            .map(|(resolution, _)| resolution)
    }

    /// [`Self::resolve_route_pricing`], plus the provider it loaded to resolve the catalog.
    async fn resolve_route_pricing_and_provider(
        &self,
        route: &ModelRoute,
        occurred_at: OffsetDateTime,
    ) -> Result<(PricingResolution, Option<gateway_core::ProviderConnection>), GatewayError> {
        if let Some(pricing) = &route.pricing_override {
            let resolution = PricingResolution::ConfiguredOverride {
                pricing: pricing.clone(),
            };
            return Ok((resolution, None));
        }

        let Some(provider) = self.store.get_provider_by_key(&route.provider_key).await? else {
            let resolution = PricingResolution::Unpriced {
                reason: PricingUnpricedReason::UnsupportedPricingProviderId(
                    route.provider_key.clone(),
                ),
            };
            return Ok((resolution, None));
        };

        let resolution = self
            .pricing_catalog
            .resolve_for_provider_connection(&provider, route, occurred_at)
            .await?;
        Ok((resolution, Some(provider)))
    }

    pub async fn resolve_route_metadata(
        &self,
        route: &ModelRoute,
        occurred_at: OffsetDateTime,
    ) -> Result<EffectiveRouteMetadata, GatewayError> {
        let provider = self.store.get_provider_by_key(&route.provider_key).await?;
        resolve_effective_route_metadata(self.store.as_ref(), provider.as_ref(), route, occurred_at)
            .await
    }

    pub async fn resolve_route_metadata_with_provider(
        &self,
        route: &ModelRoute,
        provider: Option<&ResolvedProviderConnection>,
        occurred_at: OffsetDateTime,
    ) -> Result<EffectiveRouteMetadata, GatewayError> {
        let provider = provider.map(|provider| gateway_core::ProviderConnection {
            provider_key: provider.provider_key.clone(),
            provider_type: provider.provider_type.clone(),
            config: provider.config.clone(),
            secrets: None,
        });
        resolve_effective_route_metadata(self.store.as_ref(), provider.as_ref(), route, occurred_at)
            .await
    }

    pub async fn enforce_pre_provider_budget(
        &self,
        auth: &AuthenticatedApiKey,
        request_id: &str,
        model_id: Option<Uuid>,
        upstream_model: Option<&str>,
        occurred_at: OffsetDateTime,
    ) -> Result<(), GatewayError> {
        self.budget_guard
            .enforce_pre_provider_budget(auth, request_id, model_id, upstream_model, occurred_at)
            .await
    }

    #[tracing::instrument(
        name = "gateway.usage.accounting",
        skip_all,
        fields(
            gen_ai.response.model = %model.model_key,
            gateway.provider.key = %route.provider_key,
            gateway.usage.pricing_status = tracing::field::Empty,
            gateway.usage.total_tokens = tracing::field::Empty,
            gateway.usage.cost_usd = tracing::field::Empty,
        )
    )]
    #[allow(clippy::too_many_arguments)]
    pub async fn record_chat_usage(
        &self,
        auth: &AuthenticatedApiKey,
        model: &GatewayModel,
        route: &ModelRoute,
        request_id: &str,
        provider_usage: Option<Value>,
        service_tiers: ServiceTierOutcome,
        usage_estimate: UsageEstimateInput,
        occurred_at: OffsetDateTime,
    ) -> Result<RecordedChatUsage, GatewayError> {
        let ownership_scope_key = usage_ownership_scope_key(auth)?;
        let usage_summary = usage_summary_from_value(provider_usage.as_ref())?;
        let provider_usage = provider_usage.unwrap_or_else(|| json!({}));

        let mut record = UsageLedgerRecord {
            usage_event_id: Uuid::new_v4(),
            request_id: request_id.to_string(),
            ownership_scope_key,
            api_key_id: auth.id,
            user_id: auth.owner_user_id,
            team_id: auth.owner_team_id,
            service_account_id: auth.owner_service_account_id,
            actor_user_id: None,
            model_id: Some(model.id),
            model_route_id: Some(route.id),
            provider_key: route.provider_key.clone(),
            upstream_model: route.upstream_model.clone(),
            prompt_tokens: usage_summary.prompt_tokens,
            uncached_input_tokens: usage_summary.uncached_input_tokens,
            cache_read_tokens: usage_summary.cache_read_tokens,
            cache_write_tokens: usage_summary.cache_write_tokens,
            cache_write_1h_tokens: usage_summary.cache_write_1h_tokens,
            completion_tokens: usage_summary.completion_tokens,
            image_output_tokens: usage_summary.image_output_tokens,
            total_tokens: usage_summary.total_tokens,
            provider_usage,
            pricing_status: UsagePricingStatus::UsageMissing,
            unpriced_reason: usage_summary.cache_usage.reason(),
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
            occurred_at,
            requested_service_tier: service_tiers.requested,
            served_service_tier: service_tiers.served,
        };
        self.price_usage(
            &mut record,
            &usage_summary,
            usage_estimate,
            model,
            route,
            occurred_at,
        )
        .await?;

        self.budget_guard
            .record_incurred_usage(auth, &record)
            .await?;
        self.observe_budgets_after_usage(auth, &record).await;

        let recorded = RecordedChatUsage {
            pricing_status: record.pricing_status,
            unpriced_reason: record.unpriced_reason,
            prompt_tokens: record.prompt_tokens,
            uncached_input_tokens: record.uncached_input_tokens,
            cache_read_tokens: record.cache_read_tokens,
            cache_write_tokens: record.cache_write_tokens,
            completion_tokens: record.completion_tokens,
            total_tokens: record.total_tokens,
            cost_usd: money_to_f64(record.computed_cost_usd),
        };
        let span = tracing::Span::current();
        span.record(
            "gateway.usage.pricing_status",
            tracing::field::display(recorded.pricing_status.as_str()),
        );
        if let Some(total_tokens) = recorded.total_tokens {
            span.record("gateway.usage.total_tokens", total_tokens);
        }
        span.record("gateway.usage.cost_usd", recorded.cost_usd);

        Ok(recorded)
    }

    /// Prices `record`. A provider-reported cost is the provider's own bill, so
    /// it wins over the route override and the catalog; token rates price the
    /// request only when the provider reports no cost. Without token counts, the
    /// request's sizes estimate them.
    async fn price_usage(
        &self,
        record: &mut UsageLedgerRecord,
        usage_summary: &UsageSummary,
        usage_estimate: UsageEstimateInput,
        model: &GatewayModel,
        route: &ModelRoute,
        occurred_at: OffsetDateTime,
    ) -> Result<(), GatewayError> {
        let reported_cost =
            provider_reported_cost(&record.provider_usage).unwrap_or_else(|reason| {
                warn!(
                    request_id = %record.request_id,
                    provider_key = %route.provider_key,
                    model_key = %model.model_key,
                    reason = %reason,
                    "ignoring malformed provider-reported usage cost; pricing from token rates"
                );
                None
            });
        if let Some(cost_usd) = reported_cost {
            apply_provider_reported_cost(record, cost_usd);
            return Ok(());
        }
        // A bare `total_tokens` has no input/output split to price, so it is estimated too.
        if usage_summary.prompt_tokens.is_none() && usage_summary.completion_tokens.is_none() {
            warn!(
                request_id = %record.request_id,
                provider_key = %route.provider_key,
                model_key = %model.model_key,
                "usage ledger recorded without provider usage details"
            );
            return self
                .price_estimated_usage(record, usage_estimate, model, route, occurred_at)
                .await;
        }
        self.price_tokens(
            record,
            &usage_summary.cache_usage,
            model,
            route,
            occurred_at,
        )
        .await
    }

    /// Prices a request the provider reported no token counts for from its sizes, as an
    /// estimate. Without the request size, or rates that price the estimate, it stays
    /// `usage_missing` at no cost.
    async fn price_estimated_usage(
        &self,
        record: &mut UsageLedgerRecord,
        usage_estimate: UsageEstimateInput,
        model: &GatewayModel,
        route: &ModelRoute,
        occurred_at: OffsetDateTime,
    ) -> Result<(), GatewayError> {
        let Some((prompt_tokens, completion_tokens)) = usage_estimate.tokens() else {
            return Ok(());
        };
        let mut estimated = record.clone();
        estimated.prompt_tokens = Some(prompt_tokens);
        estimated.completion_tokens = Some(completion_tokens);
        estimated.total_tokens = prompt_tokens.checked_add(completion_tokens);
        let cache_usage = CacheUsageNormalization::Unavailable;
        self.price_tokens(&mut estimated, &cache_usage, model, route, occurred_at)
            .await?;
        if estimated.pricing_status.counts_toward_spend() {
            mark_estimated(&mut estimated, "estimated_usage_missing");
            *record = estimated;
        }
        Ok(())
    }

    /// Prices `record`'s token counts at the route's rates: its override, else the catalog's.
    async fn price_tokens(
        &self,
        record: &mut UsageLedgerRecord,
        cache_usage: &CacheUsageNormalization,
        model: &GatewayModel,
        route: &ModelRoute,
        occurred_at: OffsetDateTime,
    ) -> Result<(), GatewayError> {
        let (resolution, provider) = self
            .resolve_route_pricing_and_provider(route, occurred_at)
            .await?;
        let reason = match resolution {
            PricingResolution::Exact { pricing } => {
                return apply_exact_pricing(record, &pricing, cache_usage);
            }
            PricingResolution::ConfiguredOverride { pricing } => {
                let route_tier = route.service_tier.unwrap_or(ServiceTier::Default);
                return apply_configured_pricing(record, &pricing, route_tier, cache_usage);
            }
            PricingResolution::Unpriced { reason } => reason,
        };
        // The catalog prices Vertex Anthropic only at the global endpoint; a regional
        // route bills at its global rates plus the regional premium, as an estimate.
        if let PricingUnpricedReason::UnsupportedVertexLocation(location) = &reason
            && let Some(provider) = &provider
            && let Some(global) = self
                .pricing_catalog
                .resolve_global_location_pricing(provider, route, occurred_at)
                .await?
            && apply_regional_vertex_estimate(record, &global, location, cache_usage)?
        {
            return Ok(());
        }
        record.pricing_status = UsagePricingStatus::Unpriced;
        let pricing_reason = unpriced_reason_string(&reason);
        record.unpriced_reason = Some(match record.unpriced_reason.take() {
            Some(normalization_reason) => {
                format!("{normalization_reason};pricing_unavailable:{pricing_reason}")
            }
            None => pricing_reason,
        });
        warn!(
            request_id = %record.request_id,
            provider_key = %route.provider_key,
            model_key = %model.model_key,
            reason = %record.unpriced_reason.as_deref().unwrap_or("unknown"),
            "usage ledger recorded without matching pricing"
        );
        Ok(())
    }

    pub async fn record_batch_usage(
        &self,
        auth: &AuthenticatedApiKey,
        job: &BatchJobRecord,
        input: BatchUsageInput<'_>,
    ) -> Result<(), GatewayError> {
        let BatchUsageInput {
            results,
            provider_usage,
            pricing_status,
            cost_usd,
            pre_v84_cost_usd,
            occurred_at,
        } = input;
        if matches!(
            pricing_status,
            BatchPricingStatus::Priced | BatchPricingStatus::ProviderReported
        ) && cost_usd.is_none()
        {
            return Err(GatewayError::Internal(format!(
                "batch `{}` is marked as priced without a cost",
                job.batch_id
            )));
        }
        let request_id = format!("batch:{}", job.batch_id);
        let ownership_scope_key = usage_ownership_scope_key(auth)?;
        let cost_usd = cost_usd.unwrap_or(Money9::ZERO);
        if let Some(existing) = self
            .store
            .get_usage_ledger_by_request_and_scope(&request_id, &ownership_scope_key)
            .await?
        {
            if is_same_batch_charge(existing.computed_cost_usd, cost_usd, pre_v84_cost_usd) {
                return Ok(());
            }
            return Err(GatewayError::BatchUsageConflict {
                batch_id: job.batch_id.to_string(),
            });
        }
        let (usage, usage_totals_complete) = aggregate_batch_usage(results, provider_usage)?;
        let result_set_complete = i64::try_from(results.len()).ok() == Some(job.request_count);
        let usage_complete = usage_totals_complete && result_set_complete;
        let (ledger_pricing_status, mut unpriced_reason) = match pricing_status {
            BatchPricingStatus::Priced | BatchPricingStatus::ProviderReported => {
                (UsagePricingStatus::Priced, None)
            }
            BatchPricingStatus::PartiallyPriced => (
                UsagePricingStatus::LegacyEstimated,
                Some("batch_partially_priced".to_string()),
            ),
            BatchPricingStatus::Unpriced | BatchPricingStatus::Pending => (
                UsagePricingStatus::Unpriced,
                Some("batch_pricing_unavailable".to_string()),
            ),
        };
        if !usage_complete {
            unpriced_reason = Some(match unpriced_reason {
                Some(reason) => format!("{reason};batch_usage_partial"),
                None => "batch_usage_partial".to_string(),
            });
        }
        let record = UsageLedgerRecord {
            usage_event_id: Uuid::new_v4(),
            request_id,
            ownership_scope_key,
            api_key_id: auth.id,
            user_id: auth.owner_user_id,
            team_id: auth.owner_team_id,
            service_account_id: auth.owner_service_account_id,
            actor_user_id: None,
            model_id: Some(job.model_id),
            model_route_id: Some(job.route_id),
            provider_key: job.provider_key.clone(),
            upstream_model: job.upstream_model.clone(),
            prompt_tokens: usage.prompt_tokens,
            uncached_input_tokens: usage.uncached_input_tokens,
            cache_read_tokens: usage.cache_read_tokens,
            cache_write_tokens: usage.cache_write_tokens,
            cache_write_1h_tokens: usage.cache_write_1h_tokens,
            completion_tokens: usage.completion_tokens,
            image_output_tokens: usage.image_output_tokens,
            total_tokens: usage.total_tokens,
            provider_usage: json!({
                "processing_mode": "batch",
                "batch_id": job.batch_id,
                "item_count": results.len(),
                "provider_batch_usage": provider_usage,
            }),
            pricing_status: ledger_pricing_status,
            unpriced_reason,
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
            computed_cost_usd: cost_usd,
            occurred_at,
            requested_service_tier: None,
            served_service_tier: None,
        };
        match self.budget_guard.record_incurred_usage(auth, &record).await {
            Ok(()) => {}
            Err(GatewayError::DuplicateUsageRecord { .. }) => {
                // Two workers finalized the same batch; accept only an identical cost.
                let existing = self
                    .store
                    .get_usage_ledger_by_request_and_scope(
                        &record.request_id,
                        &record.ownership_scope_key,
                    )
                    .await?;
                if existing.is_none_or(|existing| {
                    !is_same_batch_charge(existing.computed_cost_usd, cost_usd, pre_v84_cost_usd)
                }) {
                    return Err(GatewayError::BatchUsageConflict {
                        batch_id: job.batch_id.to_string(),
                    });
                }
                return Ok(());
            }
            Err(error) => return Err(error),
        }
        self.observe_budgets_after_usage(auth, &record).await;
        Ok(())
    }

    /// Logs the hard budgets a recorded charge overran and raises its budget alerts, from one
    /// window spend read per budget. The ledger row is already stored, so a failure here only
    /// loses the log line or the alert.
    async fn observe_budgets_after_usage(
        &self,
        auth: &AuthenticatedApiKey,
        record: &UsageLedgerRecord,
    ) {
        let spend = match self.budget_guard.spend_after_usage(auth, record).await {
            Ok(spend) => spend,
            Err(error) => {
                warn!(
                    request_id = %record.request_id,
                    ownership_scope_key = %record.ownership_scope_key,
                    error = %error,
                    "budget spend read failed after usage ledger insert"
                );
                return;
            }
        };
        warn_budget_overruns(
            &spend.overruns,
            &record.request_id,
            &record.ownership_scope_key,
        );
        if let Err(error) = self
            .budget_alerts
            .evaluate_after_usage(record, &spend.budgets)
            .await
        {
            warn!(
                request_id = %record.request_id,
                ownership_scope_key = %record.ownership_scope_key,
                error = %error,
                "budget alert evaluation failed after usage ledger insert"
            );
        }
    }
}

/// The access check shared by the `authenticate*` methods: `scope` for a
/// route in the scope catalogue, or full access when it is `None`.
fn require_access(
    key: AuthenticatedApiKey,
    scope: Option<&str>,
) -> Result<AuthenticatedApiKey, GatewayError> {
    match scope {
        Some(scope) => key.require_scope(scope)?,
        None => key.require_full_access()?,
    }
    Ok(key)
}

fn warn_budget_overruns(overruns: &[BudgetOverrun], request_id: &str, ownership_scope_key: &str) {
    for overrun in overruns {
        warn!(
            request_id = %request_id,
            ownership_scope_key = %ownership_scope_key,
            budget_scope_key = %overrun.scope_key,
            spent_usd = %overrun.spent_usd,
            limit_usd = %overrun.limit_usd,
            "recorded incurred spend past a hard budget; next chargeable request will be blocked"
        );
    }
}

fn aggregate_batch_usage(
    results: &[ProviderBatchResult],
    provider_usage: Option<&Value>,
) -> Result<(UsageSummary, bool), GatewayError> {
    let mut aggregate = UsageSummary::default();
    let mut complete = true;
    for result in results {
        if result.error.is_some() {
            continue;
        }
        let usage = usage_summary_from_value(result.provider_usage.as_ref())?;
        complete &= usage.has_usage();
        aggregate.prompt_tokens = add_optional(aggregate.prompt_tokens, usage.prompt_tokens)?;
        aggregate.uncached_input_tokens =
            add_optional(aggregate.uncached_input_tokens, usage.uncached_input_tokens)?;
        aggregate.cache_read_tokens =
            add_optional(aggregate.cache_read_tokens, usage.cache_read_tokens)?;
        aggregate.cache_write_tokens =
            add_optional(aggregate.cache_write_tokens, usage.cache_write_tokens)?;
        aggregate.cache_write_1h_tokens =
            add_optional(aggregate.cache_write_1h_tokens, usage.cache_write_1h_tokens)?;
        aggregate.completion_tokens =
            add_optional(aggregate.completion_tokens, usage.completion_tokens)?;
        aggregate.image_output_tokens =
            add_optional(aggregate.image_output_tokens, usage.image_output_tokens)?;
        aggregate.total_tokens = add_optional(aggregate.total_tokens, usage.total_tokens)?;
    }
    if !complete || !aggregate.has_usage() {
        let provider_aggregate = usage_summary_from_value(provider_usage)?;
        if provider_aggregate.has_usage() {
            let provider_totals_complete = provider_aggregate.prompt_tokens.is_some()
                && provider_aggregate.completion_tokens.is_some()
                && provider_aggregate.total_tokens.is_some();
            warn!(
                result_count = results.len(),
                "using provider aggregate batch usage because item usage is incomplete"
            );
            return Ok((
                UsageSummary {
                    prompt_tokens: provider_aggregate.prompt_tokens.or(aggregate.prompt_tokens),
                    uncached_input_tokens: provider_aggregate
                        .uncached_input_tokens
                        .or(aggregate.uncached_input_tokens),
                    cache_read_tokens: provider_aggregate
                        .cache_read_tokens
                        .or(aggregate.cache_read_tokens),
                    cache_write_tokens: provider_aggregate
                        .cache_write_tokens
                        .or(aggregate.cache_write_tokens),
                    // The 1-hour share comes from the same source as the writes it is part of.
                    cache_write_1h_tokens: if provider_aggregate.cache_write_tokens.is_some() {
                        provider_aggregate.cache_write_1h_tokens
                    } else {
                        aggregate.cache_write_1h_tokens
                    },
                    completion_tokens: provider_aggregate
                        .completion_tokens
                        .or(aggregate.completion_tokens),
                    // Image tokens are part of completion tokens, so take both from one source.
                    image_output_tokens: if provider_aggregate.completion_tokens.is_some() {
                        provider_aggregate.image_output_tokens
                    } else {
                        aggregate.image_output_tokens
                    },
                    total_tokens: provider_aggregate.total_tokens.or(aggregate.total_tokens),
                    cache_usage: provider_aggregate.cache_usage,
                },
                provider_totals_complete,
            ));
        }
    }
    if !complete {
        warn!(
            result_count = results.len(),
            "recording partial aggregate batch usage because a successful result omitted usage"
        );
    }
    Ok((aggregate, complete))
}

fn add_optional(left: Option<i64>, right: Option<i64>) -> Result<Option<i64>, GatewayError> {
    match (left, right) {
        (None, None) => Ok(None),
        (left, right) => left
            .unwrap_or_default()
            .checked_add(right.unwrap_or_default())
            .map(Some)
            .ok_or_else(|| GatewayError::Internal("batch token total overflow".to_string())),
    }
}

fn money_to_f64(value: Money9) -> Option<f64> {
    if value == Money9::ZERO {
        None
    } else {
        Some(value.as_nanos() as f64 / Money9::SCALE as f64)
    }
}

/// The context tier billing a whole request: the one with the greatest threshold strictly
/// below its normalized prompt tokens (cache included). A request of exactly a threshold,
/// or with unknown prompt tokens, stays on the lower schedule.
pub(crate) fn select_context_tier(
    tiers: &[ContextPricingTier],
    prompt_tokens: Option<i64>,
) -> Option<&ContextPricingTier> {
    let prompt_tokens = prompt_tokens?;
    tiers
        .iter()
        .filter(|tier| tier.above_input_tokens < prompt_tokens)
        .max_by_key(|tier| tier.above_input_tokens)
}

/// The cost of `record`'s tokens at the rates on it. Without valid cache counters, every
/// prompt token bills at the input rate.
fn token_cost(
    record: &UsageLedgerRecord,
    rate_numerator: i64,
    rate_denominator: i64,
) -> Result<Money9, GatewayError> {
    let image_rate = record.image_output_cost_per_million_tokens;
    let (text_output_tokens, image_output_tokens) = output_token_buckets(record, image_rate);
    let output = [
        (
            text_output_tokens,
            record.output_cost_per_million_tokens,
            RATE_QUARTERS,
        ),
        (image_output_tokens, image_rate, RATE_QUARTERS),
    ];
    let input_rate = record.input_cost_per_million_tokens;
    if record.uncached_input_tokens.is_none() {
        let input = (record.prompt_tokens, input_rate, RATE_QUARTERS);
        return sum_component_costs(
            std::iter::once(input).chain(output),
            rate_numerator,
            rate_denominator,
        );
    }
    let (cache_write_5m_tokens, cache_write_1h_tokens) = cache_write_buckets(record);
    let input = [
        (record.uncached_input_tokens, input_rate, RATE_QUARTERS),
        (
            record.cache_read_tokens,
            record.cache_read_cost_per_million_tokens.or(input_rate),
            RATE_QUARTERS,
        ),
        (
            Some(cache_write_5m_tokens),
            record.cache_write_cost_per_million_tokens.or(input_rate),
            if record.cache_write_cost_per_million_tokens.is_some() {
                RATE_QUARTERS
            } else {
                CACHE_WRITE_RATE_QUARTERS
            },
        ),
        (
            Some(cache_write_1h_tokens),
            record.cache_write_1h_cost_per_million_tokens.or(input_rate),
            if record.cache_write_1h_cost_per_million_tokens.is_some() {
                RATE_QUARTERS
            } else {
                CACHE_WRITE_1H_RATE_QUARTERS
            },
        ),
    ];
    sum_component_costs(
        input.into_iter().chain(output),
        rate_numerator,
        rate_denominator,
    )
}

/// Splits completion tokens into text and image buckets. Only an image output
/// rate splits them; without one, every completion token bills at the output
/// rate. `UsageSummary` keeps image tokens within the completion tokens.
fn output_token_buckets(
    record: &UsageLedgerRecord,
    image_output_rate: Option<Money4>,
) -> (Option<i64>, Option<i64>) {
    match (
        record.completion_tokens,
        record.image_output_tokens,
        image_output_rate,
    ) {
        (Some(completion), Some(image), Some(_)) => (Some(completion - image), Some(image)),
        (completion, _, _) => (completion, None),
    }
}

/// Splits cache writes, which `cache_write_tokens` counts in full, into 5-minute and
/// 1-hour buckets.
fn cache_write_buckets(record: &UsageLedgerRecord) -> (i64, i64) {
    let cache_write_1h_tokens = record.cache_write_1h_tokens.unwrap_or_default();
    let cache_write_tokens = record.cache_write_tokens.unwrap_or_default();
    (
        cache_write_tokens - cache_write_1h_tokens,
        cache_write_1h_tokens,
    )
}

/// Rate quarters preserve the exact 1.25-times fallback write rate.
const RATE_QUARTERS: i128 = 4;
/// Five-minute cache writes cost five quarters of the input rate.
const CACHE_WRITE_RATE_QUARTERS: i128 = 5;
/// One-hour cache writes cost twice the input rate.
const CACHE_WRITE_1H_RATE_QUARTERS: i128 = 8;

/// Adds exact component numerators, then rounds the charge once to nano-dollars.
fn sum_component_costs(
    components: impl IntoIterator<Item = (Option<i64>, Option<Money4>, i128)>,
    rate_numerator: i64,
    rate_denominator: i64,
) -> Result<Money9, GatewayError> {
    let numerator =
        components
            .into_iter()
            .try_fold(0_i128, |total, (tokens, rate, quarters)| {
                let component = match (tokens, rate) {
                    (Some(tokens), Some(rate)) => token_cost_numerator(tokens, rate)?
                        .checked_mul(quarters)
                        .ok_or_else(|| GatewayError::Internal("usage cost overflow".to_string()))?,
                    _ => 0,
                };
                total
                    .checked_add(component)
                    .ok_or_else(|| GatewayError::Internal("usage cost overflow".to_string()))
            })?;
    let numerator = numerator
        .checked_mul(i128::from(rate_numerator))
        .ok_or_else(|| GatewayError::Internal("usage cost overflow".to_string()))?;
    round_token_cost(
        numerator,
        TOKEN_COST_NANOS_DIVISOR * RATE_QUARTERS * i128::from(rate_denominator),
    )
}

/// The exact token-rate numerator contains tenths of one nano-dollar.
const TOKEN_COST_NANOS_DIVISOR: i128 = 10;

fn token_cost_numerator(tokens: i64, rate_per_million: Money4) -> Result<i128, GatewayError> {
    if tokens < 0 {
        return Err(GatewayError::Internal(
            "token count cannot be negative".to_string(),
        ));
    }
    i128::from(tokens)
        .checked_mul(i128::from(rate_per_million.as_scaled_i64()))
        .ok_or_else(|| GatewayError::Internal("usage cost overflow".to_string()))
}

fn round_token_cost(numerator: i128, divisor: i128) -> Result<Money9, GatewayError> {
    let rounded = numerator
        .checked_add(divisor / 2)
        .ok_or_else(|| GatewayError::Internal("usage cost overflow".to_string()))?
        / divisor;
    i64::try_from(rounded)
        .map(Money9::from_nanos)
        .map_err(|_| GatewayError::Internal("usage cost overflow".to_string()))
}

pub(crate) fn scaled_cost_for_tokens(
    tokens: i64,
    rate_per_million: Money4,
) -> Result<Money9, GatewayError> {
    round_token_cost(
        token_cost_numerator(tokens, rate_per_million)?,
        TOKEN_COST_NANOS_DIVISOR,
    )
}

/// Whether a stored batch charge is the one a retry priced: the exact charge, or
/// a value a gateway before V84 may have stored for the same results.
fn is_same_batch_charge(stored: Money9, priced: Money9, pre_v84: Option<PreV84Charge>) -> bool {
    stored == priced || pre_v84.is_some_and(|charge| charge.matches(stored))
}

fn unpriced_reason_string(reason: &PricingUnpricedReason) -> String {
    match reason {
        PricingUnpricedReason::ProviderPricingSourceMissing => {
            "provider_pricing_source_missing".to_string()
        }
        PricingUnpricedReason::UnsupportedPricingProviderId(value) => {
            format!("unsupported_pricing_provider_id:{value}")
        }
        PricingUnpricedReason::UnsupportedVertexPublisher(value) => {
            format!("unsupported_vertex_publisher:{value}")
        }
        PricingUnpricedReason::UnsupportedVertexLocation(value) => {
            format!("unsupported_vertex_location:{value}")
        }
        PricingUnpricedReason::ModelNotFound => "model_not_found".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use gateway_core::{
        ApiKeyModelGrantMode, ApiKeyOwnerKind, ApiKeyRecord, ApiKeyRepository, AuthMode,
        AuthenticatedApiKey, BatchEndpoint, BatchJobRecord, BatchPricingStatus, BatchStatus,
        BudgetAlertDeliveryRecord, BudgetAlertRecord, BudgetAlertRepository, BudgetCadence,
        BudgetRecord, BudgetRepository, BudgetScope, BudgetSettings, BudgetSource, GatewayError,
        GatewayModel, GlobalRole, IdentityRepository, McpToolInvocationDetail,
        McpToolInvocationPage, McpToolInvocationPayloadRecord, McpToolInvocationQuery,
        McpToolInvocationRecord, McpToolInvocationRepository, ModelAccessMode, ModelPricingRecord,
        ModelPricingSyncChanges, ModelRepository, ModelRoute, Money4, Money9,
        OpenAiCompatDecisionsApi, OpenAiCompatRouteCompatibility, PricingCatalogCacheRecord,
        PricingCatalogRepository, PricingLimits, PricingModalities, PricingProvenance,
        ProviderBatchResult, ProviderCapabilities, ProviderConnection, ProviderRepository,
        ProviderRequestContext, RequestLogDetail, RequestLogPage, RequestLogPayloadRecord,
        RequestLogPurgeResult, RequestLogQuery, RequestLogRecord, RequestLogRepository, RouteError,
        RoutePlanner, RoutePricingOverride, StoreError, StoreHealth, TeamMembershipRecord,
        TeamRecord, UsageLedgerRecord, UsagePricingStatus, UserRecord, UserStatus,
    };
    use serde_json::{Map, json};
    use time::OffsetDateTime;
    use uuid::Uuid;

    use crate::{
        batches::{BatchPricingPolicy, BatchRates, compute_batch_usage_cost},
        usage::{CacheUsageNormalization, UsageEstimateInput, usage_summary_from_value},
    };

    use super::{
        BatchUsageInput, GatewayService, PreV84Charge, aggregate_batch_usage, is_same_batch_charge,
    };

    #[test]
    fn a_pre_v84_batch_charge_matches_its_rounding_of_each_part() {
        let charge = |parts: &[i64]| {
            PreV84Charge::of_parts(parts.iter().copied().map(Money9::from_nanos))
                .expect("no overflow")
        };
        let same = |stored: i64, priced: i64, pre_v84| {
            is_same_batch_charge(
                Money9::from_nanos(stored),
                Money9::from_nanos(priced),
                pre_v84,
            )
        };
        // Two $0.00006 parts: each rounded to $0.0001 on its own.
        let parts = charge(&[60_000, 60_000]);
        assert!(same(200_000, 120_000, parts));
        assert!(!same(100_000, 120_000, parts), "not the total rounded once");
        // $0.0000499995 prices to 50,000 nanos, but before V84 rounded down to $0.0000.
        let boundary = charge(&[60_000, 50_000]);
        assert!(same(100_000, 110_000, boundary));
        assert!(same(200_000, 110_000, boundary));
        assert!(
            !same(0, 110_000, boundary),
            "only the boundary part may round down"
        );
        assert!(same(0, 0, charge(&[])), "an unpriced batch stores zero");
    }

    #[test]
    fn batch_pricing_halves_openai_cache_reads_but_not_vertex_cache_reads() {
        let usage = usage_summary_from_value(Some(&json!({
            "input_tokens": 100_000,
            "output_tokens": 10_000,
            "input_tokens_details": {"cached_tokens": 90_000}
        })))
        .expect("usage");
        let rates = BatchRates {
            input: Some(Money4::from_scaled(10_000)),
            output: Some(Money4::from_scaled(20_000)),
            cache_read: Some(Money4::from_scaled(1_000)),
            cache_write: Some(Money4::from_scaled(12_500)),
            cache_write_1h: None,
            image_output: None,
        };

        assert_eq!(
            compute_batch_usage_cost(&usage, rates, BatchPricingPolicy::HalfAllTokenRates,)
                .expect("OpenAI price"),
            Some(Money9::from_nanos(19_500_000))
        );
        assert_eq!(
            compute_batch_usage_cost(&usage, rates, BatchPricingPolicy::VertexHalfNonCachedRates,)
                .expect("Vertex price"),
            Some(Money9::from_nanos(24_000_000))
        );
    }

    #[test]
    fn batch_pricing_charges_image_tokens_at_configured_image_rate() {
        let usage = usage_summary_from_value(Some(&json!({
            "prompt_tokens": 0,
            "completion_tokens": 1_200,
            "completion_tokens_details": {"image_tokens": 1_000},
            "total_tokens": 1_200
        })))
        .expect("usage");
        let mut rates = BatchRates {
            input: Some(Money4::from_scaled(10_000)),
            output: Some(Money4::from_scaled(15_000)),
            cache_read: None,
            cache_write: None,
            cache_write_1h: None,
            image_output: Some(Money4::from_scaled(300_000)),
        };

        // (200 * $1.50 + 1000 * $30) / 1M, halved: exactly $0.01515.
        assert_eq!(
            compute_batch_usage_cost(&usage, rates, BatchPricingPolicy::HalfAllTokenRates)
                .expect("image batch price"),
            Some(Money9::from_nanos(15_150_000))
        );
        rates.image_output = None;
        assert_eq!(
            compute_batch_usage_cost(&usage, rates, BatchPricingPolicy::HalfAllTokenRates)
                .expect("text batch price"),
            Some(Money9::from_nanos(900_000))
        );
    }

    #[test]
    fn batch_discount_is_applied_before_money_rounding() {
        let usage = usage_summary_from_value(Some(&json!({
            "prompt_tokens": 50,
            "completion_tokens": 0,
            "total_tokens": 50
        })))
        .expect("usage");
        let rates = BatchRates {
            input: Some(Money4::from_scaled(10_000)),
            output: Some(Money4::ZERO),
            cache_read: None,
            cache_write: None,
            cache_write_1h: None,
            image_output: None,
        };

        assert_eq!(
            compute_batch_usage_cost(&usage, rates, BatchPricingPolicy::HalfAllTokenRates)
                .expect("batch price"),
            Some(Money9::from_nanos(25_000))
        );
    }

    #[test]
    fn aggregate_batch_usage_preserves_known_tokens_when_one_result_omits_usage() {
        let results = vec![
            ProviderBatchResult {
                custom_id: "with-usage".to_string(),
                response_body: Some(json!({"id": "response-1"})),
                error: None,
                provider_request_id: Some("request-1".to_string()),
                provider_usage: Some(json!({
                    "input_tokens": 100,
                    "output_tokens": 20,
                })),
                completed_at: None,
                cost_usd: Some(Money9::from_nanos(1_000_000)),
            },
            ProviderBatchResult {
                custom_id: "without-usage".to_string(),
                response_body: Some(json!({"id": "response-2"})),
                error: None,
                provider_request_id: Some("request-2".to_string()),
                provider_usage: None,
                completed_at: None,
                cost_usd: Some(Money9::from_nanos(1_000_000)),
            },
        ];

        let (usage, complete) = aggregate_batch_usage(&results, None).expect("aggregate usage");

        assert!(!complete);
        assert_eq!(usage.prompt_tokens, Some(100));
        assert_eq!(usage.completion_tokens, Some(20));
        assert_eq!(usage.total_tokens, Some(120));
    }

    #[test]
    fn aggregate_batch_usage_uses_provider_totals_when_item_usage_is_incomplete() {
        let results = vec![ProviderBatchResult {
            custom_id: "without-usage".to_string(),
            response_body: Some(json!({"id": "response-1"})),
            error: None,
            provider_request_id: Some("request-1".to_string()),
            provider_usage: None,
            completed_at: None,
            cost_usd: Some(Money9::from_nanos(1_000_000)),
        }];
        let provider_usage = json!({
            "input_tokens": 240,
            "output_tokens": 60,
            "total_tokens": 300,
        });

        let (usage, complete) = aggregate_batch_usage(&results, Some(&provider_usage))
            .expect("aggregate provider usage");

        assert!(complete);
        assert_eq!(usage.prompt_tokens, Some(240));
        assert_eq!(usage.completion_tokens, Some(60));
        assert_eq!(usage.total_tokens, Some(300));
    }

    #[tokio::test]
    async fn batch_usage_records_incurred_cost_after_hard_budget() {
        let auth = auth();
        let occurred_at = OffsetDateTime::now_utc();
        let scope = BudgetScope::User {
            user_id: auth.owner_user_id.expect("user owner"),
        };
        let repo = Arc::new(UsageAccountingRepo {
            budget: Some(BudgetRecord {
                budget_id: Uuid::new_v4(),
                scope_key: scope.scope_key(),
                scope,
                settings: BudgetSettings {
                    cadence: BudgetCadence::Daily,
                    amount_usd: Money4::from_scaled(100),
                    hard_limit: true,
                    timezone: "UTC".to_string(),
                },
                source: BudgetSource::manual(),
                is_active: true,
                created_at: occurred_at,
                updated_at: occurred_at,
            }),
            ..Default::default()
        });
        let service = GatewayService::new(repo.clone(), Arc::new(PassThroughPlanner));
        let model_id = Uuid::new_v4();
        let job = BatchJobRecord {
            batch_id: Uuid::new_v4(),
            idempotency_key: "batch-budget".to_string(),
            request_hash: "hash".to_string(),
            api_key_id: auth.id,
            user_id: auth.owner_user_id,
            team_id: None,
            service_account_id: None,
            model_id,
            model_key: "fast".to_string(),
            resolved_model_key: "fast".to_string(),
            route_id: Uuid::new_v4(),
            provider_key: "openai-prod".to_string(),
            upstream_model: "gpt-5.6-sol".to_string(),
            endpoint: BatchEndpoint::Responses,
            status: BatchStatus::Completed,
            provider_batch_id: Some("batch-provider".to_string()),
            request_count: 0,
            completed_count: 0,
            failed_count: 0,
            cost_usd: Some(Money4::from_scaled(200)),
            pricing_status: BatchPricingStatus::ProviderReported,
            provider_usage: None,
            error: None,
            created_at: occurred_at,
            submitted_at: Some(occurred_at),
            completed_at: Some(occurred_at),
            updated_at: occurred_at,
            next_poll_at: None,
            lease_owner: None,
            lease_expires_at: None,
            provider_context: ProviderRequestContext {
                request_id: "batch-budget-request".to_string(),
                model_key: "fast".to_string(),
                provider_key: "openai-prod".to_string(),
                upstream_model: "gpt-5.6-sol".to_string(),
                owner_user_id: None,
                expected_provider_credential_id: None,
                chat_protocol: Default::default(),
                extra_headers: Map::new(),
                extra_body: Map::new(),
                request_headers: Default::default(),
                compatibility: Default::default(),
                service_tier: None,
            },
            pricing_snapshot: None,
        };

        service
            .record_batch_usage(
                &auth,
                &job,
                BatchUsageInput {
                    results: &[],
                    provider_usage: None,
                    pricing_status: BatchPricingStatus::ProviderReported,
                    cost_usd: Some(Money9::from_nanos(20_000_000)),
                    pre_v84_cost_usd: None,
                    occurred_at,
                },
            )
            .await
            .expect("incurred provider spend must be recorded");

        {
            let events = repo.events.lock().expect("events lock");
            assert_eq!(events.len(), 1);
            assert_eq!(events[0].computed_cost_usd, Money9::from_nanos(20_000_000));
        }
        let error = service
            .enforce_pre_provider_budget(
                &auth,
                "next-batch-request",
                Some(model_id),
                Some("gpt-5.6-sol"),
                occurred_at,
            )
            .await
            .expect_err("recorded overrun must block later traffic");
        assert!(matches!(
            error,
            GatewayError::BudgetExceeded {
                projected_cost_usd,
                limit_usd,
                ..
            } if projected_cost_usd == Money4::from_scaled(200)
                && limit_usd == Money4::from_scaled(100)
        ));
    }

    #[tokio::test]
    async fn chat_usage_records_incurred_cost_after_hard_budget() {
        // Budget $1.00 with nothing spent; a $2.00 completion lands anyway and
        // the caller's next request is blocked. Dropping the row here would let
        // every later request slip under the cap.
        let auth = auth();
        let model_id = Uuid::new_v4();
        let model = model(model_id);
        let mut route = vertex_embedding_route(model_id);
        route.upstream_model = "gpt-5".to_string();
        route.pricing_override = Some(RoutePricingOverride {
            input_cost_per_million_tokens: Money4::from_scaled(10_000),
            output_cost_per_million_tokens: Money4::from_scaled(20_000),
            cache_read_cost_per_million_tokens: None,
            cache_write_cost_per_million_tokens: None,
            cache_write_1h_cost_per_million_tokens: None,
            image_output_cost_per_million_tokens: None,
            service_tiers: Vec::new(),
        });
        let occurred_at = OffsetDateTime::now_utc();
        let scope = BudgetScope::User {
            user_id: auth.owner_user_id.expect("user owner"),
        };
        let repo = Arc::new(UsageAccountingRepo {
            budget: Some(BudgetRecord {
                budget_id: Uuid::new_v4(),
                scope_key: scope.scope_key(),
                scope,
                settings: BudgetSettings {
                    cadence: BudgetCadence::Daily,
                    amount_usd: Money4::from_scaled(10_000),
                    hard_limit: true,
                    timezone: "UTC".to_string(),
                },
                source: BudgetSource::manual(),
                is_active: true,
                created_at: occurred_at,
                updated_at: occurred_at,
            }),
            provider: Some(openai_provider(&route.provider_key)),
            ..Default::default()
        });
        let service = GatewayService::new(repo.clone(), Arc::new(PassThroughPlanner));

        let recorded = service
            .record_chat_usage(
                &auth,
                &model,
                &route,
                "req_overrun",
                Some(json!({
                    "prompt_tokens": 1_000_000,
                    "completion_tokens": 500_000,
                    "total_tokens": 1_500_000
                })),
                gateway_core::ServiceTierOutcome::default(),
                UsageEstimateInput::default(),
                occurred_at,
            )
            .await
            .expect("incurred spend is recorded even past a hard budget");
        assert_eq!(recorded.cost_usd, Some(2.0));
        assert_eq!(repo.events.lock().expect("events lock").len(), 1);

        let error = service
            .enforce_pre_provider_budget(
                &auth,
                "req_after_overrun",
                Some(model_id),
                Some("gpt-5"),
                occurred_at,
            )
            .await
            .expect_err("recorded overrun must block later traffic");
        assert!(matches!(
            error,
            GatewayError::BudgetExceeded {
                projected_cost_usd,
                limit_usd,
                ..
            } if projected_cost_usd == Money4::from_scaled(20_000)
                && limit_usd == Money4::from_scaled(10_000)
        ));
    }

    #[derive(Clone, Default)]
    struct UsageAccountingRepo {
        events: Arc<Mutex<Vec<UsageLedgerRecord>>>,
        alerts: Arc<Mutex<Vec<BudgetAlertRecord>>>,
        models: Vec<GatewayModel>,
        routes: Vec<ModelRoute>,
        budget: Option<BudgetRecord>,
        users: Vec<UserRecord>,
        provider: Option<ProviderConnection>,
        pricing: Option<ModelPricingRecord>,
        pricing_lookup_fails: bool,
        pricing_lookups: Arc<std::sync::atomic::AtomicUsize>,
    }

    struct PassThroughPlanner;

    impl RoutePlanner for PassThroughPlanner {
        fn plan_routes(&self, routes: &[ModelRoute]) -> Result<Vec<ModelRoute>, RouteError> {
            Ok(routes.to_vec())
        }
    }

    #[async_trait]
    impl ApiKeyRepository for UsageAccountingRepo {
        async fn get_api_key_by_public_id(
            &self,
            _public_id: &str,
        ) -> Result<Option<ApiKeyRecord>, StoreError> {
            Ok(None)
        }

        async fn touch_api_key_last_used(&self, _api_key_id: Uuid) -> Result<(), StoreError> {
            Ok(())
        }
    }

    #[async_trait]
    impl BudgetAlertRepository for UsageAccountingRepo {
        async fn create_budget_alert_with_deliveries(
            &self,
            alert: &BudgetAlertRecord,
            _deliveries: &[BudgetAlertDeliveryRecord],
        ) -> Result<bool, StoreError> {
            self.alerts.lock().expect("alerts lock").push(alert.clone());
            Ok(true)
        }
    }

    #[async_trait]
    impl BudgetRepository for UsageAccountingRepo {
        async fn get_budget_states_by_scope_keys(
            &self,
            _scope_keys: &[String],
        ) -> Result<Vec<BudgetRecord>, StoreError> {
            unreachable!("batch operations are not used by this fixture")
        }

        async fn upsert_active_budgets_with_source_guard(
            &self,
            _upserts: &[gateway_core::BudgetUpsert<'_>],
            _updated_at: OffsetDateTime,
        ) -> Result<(), StoreError> {
            unreachable!("batch operations are not used by this fixture")
        }

        async fn deactivate_budgets_by_source(
            &self,
            _budgets: &[&BudgetRecord],
            _updated_at: OffsetDateTime,
        ) -> Result<(), StoreError> {
            unreachable!("batch operations are not used by this fixture")
        }

        async fn sum_usage_cost_by_budget_scope(
            &self,
            _windows: &[gateway_core::BudgetScopeWindow<'_>],
        ) -> Result<std::collections::HashMap<String, Money9>, StoreError> {
            unreachable!("batch operations are not used by this fixture")
        }

        async fn get_active_budget_by_scope(
            &self,
            scope: &BudgetScope,
        ) -> Result<Option<BudgetRecord>, StoreError> {
            Ok(self
                .budget
                .as_ref()
                .filter(|budget| &budget.scope == scope)
                .cloned())
        }

        async fn get_latest_budget_by_scope(
            &self,
            _scope: &BudgetScope,
        ) -> Result<Option<BudgetRecord>, StoreError> {
            Ok(None)
        }

        async fn upsert_active_budget(
            &self,
            _scope: &BudgetScope,
            _settings: &BudgetSettings,
            _updated_at: OffsetDateTime,
        ) -> Result<BudgetRecord, StoreError> {
            Err(StoreError::Unexpected(
                "upsert_active_budget is not used by usage accounting tests".to_string(),
            ))
        }

        async fn set_manual_budget(
            &self,
            _scope: &BudgetScope,
            _settings: &BudgetSettings,
            _updated_at: OffsetDateTime,
        ) -> Result<gateway_core::ManualBudgetSave, StoreError> {
            unimplemented!()
        }

        async fn upsert_active_budget_with_source(
            &self,
            _scope: &BudgetScope,
            _settings: &BudgetSettings,
            _source: &BudgetSource,
            _updated_at: OffsetDateTime,
        ) -> Result<BudgetRecord, StoreError> {
            Err(StoreError::Unexpected(
                "upsert_active_budget_with_source is not used by usage accounting tests"
                    .to_string(),
            ))
        }

        async fn upsert_active_budget_with_source_guard(
            &self,
            _scope: &BudgetScope,
            _settings: &BudgetSettings,
            _source: &BudgetSource,
            _expected_current_source: Option<&BudgetSource>,
            _updated_at: OffsetDateTime,
        ) -> Result<Option<BudgetRecord>, StoreError> {
            Ok(None)
        }

        async fn deactivate_active_budget(
            &self,
            _scope: &BudgetScope,
            _updated_at: OffsetDateTime,
        ) -> Result<bool, StoreError> {
            Ok(false)
        }

        async fn deactivate_active_budget_returning(
            &self,
            _scope: &BudgetScope,
            _updated_at: OffsetDateTime,
        ) -> Result<Option<BudgetRecord>, StoreError> {
            Ok(None)
        }

        async fn deactivate_active_budget_by_source(
            &self,
            _scope: &BudgetScope,
            _source: &BudgetSource,
            _updated_at: OffsetDateTime,
        ) -> Result<bool, StoreError> {
            Ok(false)
        }

        async fn get_usage_ledger_by_request_and_scope(
            &self,
            request_id: &str,
            ownership_scope_key: &str,
        ) -> Result<Option<UsageLedgerRecord>, StoreError> {
            Ok(self
                .events
                .lock()
                .expect("events lock")
                .iter()
                .find(|event| {
                    event.request_id == request_id
                        && event.ownership_scope_key == ownership_scope_key
                })
                .cloned())
        }

        async fn sum_usage_cost_for_budget_scope_in_window(
            &self,
            scope: &BudgetScope,
            window_start: OffsetDateTime,
            window_end: OffsetDateTime,
        ) -> Result<Money9, StoreError> {
            let mut total = Money9::ZERO;
            for event in self
                .events
                .lock()
                .expect("events lock")
                .iter()
                .filter(|event| {
                    let in_scope = match scope {
                        BudgetScope::User { user_id } => event.user_id == Some(*user_id),
                        _ => false,
                    };
                    in_scope
                        && event.occurred_at >= window_start
                        && event.occurred_at < window_end
                        && event.pricing_status.counts_toward_spend()
                })
            {
                total = total.checked_add(event.computed_cost_usd).ok_or_else(|| {
                    StoreError::Unexpected("usage accounting test cost overflow".to_string())
                })?;
            }
            Ok(total)
        }

        async fn insert_usage_ledger_if_absent(
            &self,
            event: &UsageLedgerRecord,
        ) -> Result<bool, StoreError> {
            let mut events = self.events.lock().expect("events lock");
            if events.iter().any(|existing| {
                existing.request_id == event.request_id
                    && existing.ownership_scope_key == event.ownership_scope_key
            }) {
                return Ok(false);
            }
            events.push(event.clone());
            Ok(true)
        }
    }

    #[async_trait]
    impl ModelRepository for UsageAccountingRepo {
        async fn list_models(&self) -> Result<Vec<GatewayModel>, StoreError> {
            Ok(self.models.clone())
        }

        async fn get_model_by_key(
            &self,
            _model_key: &str,
        ) -> Result<Option<GatewayModel>, StoreError> {
            Ok(None)
        }

        async fn list_models_for_api_key(
            &self,
            _api_key_id: Uuid,
        ) -> Result<Vec<GatewayModel>, StoreError> {
            Ok(Vec::new())
        }

        async fn list_model_allowlists_for_models(
            &self,
            _model_ids: &[Uuid],
        ) -> Result<std::collections::HashMap<Uuid, gateway_core::ModelAllowlistPolicy>, StoreError>
        {
            Ok(std::collections::HashMap::new())
        }

        async fn list_routes_for_model(
            &self,
            model_id: Uuid,
        ) -> Result<Vec<ModelRoute>, StoreError> {
            Ok(self
                .routes
                .iter()
                .filter(|route| route.model_id == model_id)
                .cloned()
                .collect())
        }
    }

    #[async_trait]
    impl IdentityRepository for UsageAccountingRepo {
        async fn get_user_by_id(&self, user_id: Uuid) -> Result<Option<UserRecord>, StoreError> {
            Ok(self
                .users
                .iter()
                .find(|user| user.user_id == user_id)
                .cloned())
        }

        async fn get_team_by_id(&self, _team_id: Uuid) -> Result<Option<TeamRecord>, StoreError> {
            Ok(None)
        }

        async fn get_team_membership_for_user(
            &self,
            _user_id: Uuid,
        ) -> Result<Option<TeamMembershipRecord>, StoreError> {
            Ok(None)
        }

        async fn list_allowed_model_keys_for_user(
            &self,
            _user_id: Uuid,
        ) -> Result<Vec<String>, StoreError> {
            Ok(Vec::new())
        }

        async fn list_allowed_model_keys_for_team(
            &self,
            _team_id: Uuid,
        ) -> Result<Vec<String>, StoreError> {
            Ok(Vec::new())
        }
    }

    #[async_trait]
    impl PricingCatalogRepository for UsageAccountingRepo {
        async fn get_pricing_catalog_cache(
            &self,
            _catalog_key: &str,
        ) -> Result<Option<PricingCatalogCacheRecord>, StoreError> {
            Ok(None)
        }

        async fn compare_and_swap_pricing_catalog_cache(
            &self,
            _cache: &PricingCatalogCacheRecord,
            _expected_fetched_at: Option<OffsetDateTime>,
        ) -> Result<bool, StoreError> {
            Ok(true)
        }

        async fn list_active_model_pricing(
            &self,
        ) -> Result<Vec<gateway_core::ModelPricingRecord>, StoreError> {
            Ok(Vec::new())
        }

        async fn insert_model_pricing(
            &self,
            _record: &gateway_core::ModelPricingRecord,
        ) -> Result<(), StoreError> {
            Ok(())
        }

        async fn close_model_pricing(
            &self,
            _model_pricing_id: Uuid,
            _effective_end_at: OffsetDateTime,
            _updated_at: OffsetDateTime,
        ) -> Result<(), StoreError> {
            Ok(())
        }

        async fn apply_model_pricing_sync(
            &self,
            _changes: &ModelPricingSyncChanges,
            _effective_at: OffsetDateTime,
        ) -> Result<(), StoreError> {
            Ok(())
        }

        async fn resolve_model_pricing_at(
            &self,
            _pricing_provider_id: &str,
            _pricing_model_id: &str,
            _occurred_at: OffsetDateTime,
        ) -> Result<Option<ModelPricingRecord>, StoreError> {
            self.pricing_lookups
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if self.pricing_lookup_fails {
                return Err(StoreError::Unavailable(
                    "pricing catalog unavailable".to_string(),
                ));
            }
            Ok(self.pricing.clone())
        }
    }

    #[async_trait]
    impl RequestLogRepository for UsageAccountingRepo {
        async fn insert_request_log(
            &self,
            _log: &RequestLogRecord,
            _payload: Option<&RequestLogPayloadRecord>,
        ) -> Result<(), StoreError> {
            Ok(())
        }

        async fn list_request_logs(
            &self,
            _query: &RequestLogQuery,
        ) -> Result<RequestLogPage, StoreError> {
            Ok(RequestLogPage {
                items: Vec::new(),
                page: 1,
                page_size: 50,
                total: 0,
                total_capped: false,
                has_more: false,
            })
        }

        async fn get_request_log_detail(
            &self,
            _request_log_id: Uuid,
        ) -> Result<RequestLogDetail, StoreError> {
            Err(StoreError::NotFound("request log not found".to_string()))
        }

        async fn purge_request_logs_older_than(
            &self,
            cutoff: OffsetDateTime,
            dry_run: bool,
        ) -> Result<RequestLogPurgeResult, StoreError> {
            Ok(RequestLogPurgeResult {
                cutoff,
                dry_run,
                matched_count: 0,
                deleted_count: 0,
            })
        }
    }

    #[async_trait]
    impl McpToolInvocationRepository for UsageAccountingRepo {
        async fn insert_mcp_tool_invocation(
            &self,
            _invocation: &McpToolInvocationRecord,
            _payload: Option<&McpToolInvocationPayloadRecord>,
        ) -> Result<(), StoreError> {
            Ok(())
        }

        async fn list_mcp_tool_invocations(
            &self,
            _query: &McpToolInvocationQuery,
        ) -> Result<McpToolInvocationPage, StoreError> {
            Ok(McpToolInvocationPage {
                items: Vec::new(),
                page: 1,
                page_size: 50,
                total: 0,
            })
        }

        async fn list_mcp_tool_invocations_by_request_ids(
            &self,
            _query: &gateway_core::McpToolInvocationBatchQuery<'_>,
        ) -> Result<Vec<McpToolInvocationRecord>, StoreError> {
            Ok(Vec::new())
        }

        async fn get_mcp_tool_invocation_detail(
            &self,
            _mcp_tool_invocation_id: Uuid,
        ) -> Result<McpToolInvocationDetail, StoreError> {
            Err(StoreError::NotFound("mcp invocation not found".to_string()))
        }
    }

    #[async_trait]
    impl ProviderRepository for UsageAccountingRepo {
        async fn get_provider_by_key(
            &self,
            provider_key: &str,
        ) -> Result<Option<ProviderConnection>, StoreError> {
            Ok(self
                .provider
                .as_ref()
                .filter(|provider| provider.provider_key == provider_key)
                .cloned())
        }
    }

    #[async_trait]
    impl StoreHealth for UsageAccountingRepo {
        async fn ping(&self) -> Result<(), StoreError> {
            Ok(())
        }
    }

    fn auth() -> AuthenticatedApiKey {
        AuthenticatedApiKey {
            id: Uuid::new_v4(),
            public_id: "dev123".to_string(),
            name: "dev".to_string(),
            model_grant_mode: ApiKeyModelGrantMode::Explicit,
            owner_kind: ApiKeyOwnerKind::User,
            owner_user_id: Some(Uuid::new_v4()),
            owner_team_id: None,
            owner_service_account_id: None,
            access: Default::default(),
            oauth: None,
        }
    }

    fn model(model_id: Uuid) -> GatewayModel {
        GatewayModel {
            id: model_id,
            model_key: "embeddings".to_string(),
            alias_target_model_key: None,
            max_reasoning_effort: None,
            routing: None,
            description: None,
            tags: Vec::new(),
            rank: 0,
            service_tiers: None,
        }
    }

    fn vertex_embedding_route(model_id: Uuid) -> ModelRoute {
        ModelRoute {
            id: Uuid::new_v4(),
            model_id,
            provider_key: "vertex-prod".to_string(),
            upstream_model: "google/gemini-embedding-001".to_string(),
            priority: 0,
            weight: 1.0,
            enabled: true,
            context_window_tokens: None,
            pricing_override: None,
            extra_headers: Map::new(),
            extra_body: Map::new(),
            capabilities: ProviderCapabilities::all_enabled().into(),
            compatibility: Default::default(),
            service_tier: None,
        }
    }

    fn openai_provider(provider_key: &str) -> ProviderConnection {
        ProviderConnection {
            provider_key: provider_key.to_string(),
            provider_type: "openai_compat".to_string(),
            config: json!({"pricing_provider_id": "openai"}),
            secrets: None,
        }
    }

    fn pricing_record(context_window_tokens: Option<i64>) -> ModelPricingRecord {
        let now = OffsetDateTime::UNIX_EPOCH;
        ModelPricingRecord {
            model_pricing_id: Uuid::new_v4(),
            pricing_provider_id: "openai".to_string(),
            pricing_model_id: "gpt-5".to_string(),
            display_name: "GPT-5".to_string(),
            input_cost_per_million_tokens: Some(Money4::from_scaled(10_000)),
            output_cost_per_million_tokens: Some(Money4::from_scaled(20_000)),
            cache_read_cost_per_million_tokens: None,
            cache_write_cost_per_million_tokens: None,
            cache_write_1h_cost_per_million_tokens: None,
            input_audio_cost_per_million_tokens: None,
            output_audio_cost_per_million_tokens: None,
            output_image_usd_per_million: None,
            context_tiers: Vec::new(),
            release_date: "2026-01-01".to_string(),
            last_updated: "2026-01-01".to_string(),
            effective_start_at: now,
            effective_end_at: None,
            limits: PricingLimits {
                context: context_window_tokens,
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
                fetched_at: now,
            },
            created_at: now,
            updated_at: now,
            service_tiers: Vec::new(),
        }
    }

    #[tokio::test]
    async fn startup_rejects_context_override_above_known_catalog_limit() {
        let model_id = Uuid::new_v4();
        let model = model(model_id);
        let mut route = vertex_embedding_route(model_id);
        route.upstream_model = "gpt-5".to_string();
        route.context_window_tokens = Some(128_000);
        let provider = openai_provider(&route.provider_key);
        let repo = Arc::new(UsageAccountingRepo {
            models: vec![model],
            routes: vec![route],
            provider: Some(provider),
            pricing: Some(pricing_record(Some(64_000))),
            ..Default::default()
        });
        let service = GatewayService::new(repo, Arc::new(PassThroughPlanner));

        let error = service
            .validate_route_overrides()
            .await
            .expect_err("startup validation must reject conflicting cap");

        assert!(
            error
                .to_string()
                .contains("context_window_tokens `128000` exceeds catalog context `64000`"),
            "unexpected error: {error}"
        );
    }

    #[tokio::test]
    async fn startup_override_check_tolerates_lookup_failures_only_for_pricing_overrides() {
        let model_id = Uuid::new_v4();
        let mut route = vertex_embedding_route(model_id);
        route.upstream_model = "gpt-5".to_string();
        route.pricing_override = Some(RoutePricingOverride {
            input_cost_per_million_tokens: Money4::from_scaled(10_000),
            output_cost_per_million_tokens: Money4::from_scaled(20_000),
            cache_read_cost_per_million_tokens: None,
            cache_write_cost_per_million_tokens: None,
            cache_write_1h_cost_per_million_tokens: None,
            image_output_cost_per_million_tokens: None,
            service_tiers: Vec::new(),
        });
        let service_with = |route: ModelRoute| {
            GatewayService::new(
                Arc::new(UsageAccountingRepo {
                    models: vec![model(model_id)],
                    provider: Some(openai_provider(&route.provider_key)),
                    routes: vec![route],
                    pricing_lookup_fails: true,
                    ..Default::default()
                }),
                Arc::new(PassThroughPlanner),
            )
        };

        let service = service_with(route.clone());
        let routes = service
            .validate_route_overrides()
            .await
            .expect("a pricing-only override does not reach the catalog during startup");
        service.warn_on_redundant_route_overrides(routes).await;

        route.context_window_tokens = Some(128_000);
        service_with(route)
            .validate_route_overrides()
            .await
            .expect_err("a context override must still be checked against the catalog");
    }

    #[tokio::test]
    async fn redundant_override_scan_does_not_retry_a_failed_catalog_target() {
        let model_id = Uuid::new_v4();
        let mut first = vertex_embedding_route(model_id);
        first.upstream_model = "gpt-5".to_string();
        first.pricing_override = Some(RoutePricingOverride {
            input_cost_per_million_tokens: Money4::from_scaled(10_000),
            output_cost_per_million_tokens: Money4::from_scaled(20_000),
            cache_read_cost_per_million_tokens: None,
            cache_write_cost_per_million_tokens: None,
            cache_write_1h_cost_per_million_tokens: None,
            image_output_cost_per_million_tokens: None,
            service_tiers: Vec::new(),
        });
        let mut second = first.clone();
        second.id = Uuid::new_v4();
        let lookups = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let service = GatewayService::new(
            Arc::new(UsageAccountingRepo {
                models: vec![model(model_id)],
                provider: Some(openai_provider(&first.provider_key)),
                routes: vec![first, second],
                pricing_lookup_fails: true,
                pricing_lookups: lookups.clone(),
                ..Default::default()
            }),
            Arc::new(PassThroughPlanner),
        );

        let routes = service
            .validate_route_overrides()
            .await
            .expect("pricing-only overrides cannot block startup");
        service.warn_on_redundant_route_overrides(routes).await;
        assert_eq!(
            lookups.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "routes sharing a failed target look it up once"
        );
    }

    #[tokio::test]
    async fn startup_override_check_looks_up_each_catalog_target_once() {
        let model_id = Uuid::new_v4();
        let mut first = vertex_embedding_route(model_id);
        first.upstream_model = "gpt-5".to_string();
        first.pricing_override = Some(RoutePricingOverride {
            input_cost_per_million_tokens: Money4::from_scaled(10_000),
            output_cost_per_million_tokens: Money4::from_scaled(20_000),
            cache_read_cost_per_million_tokens: None,
            cache_write_cost_per_million_tokens: None,
            cache_write_1h_cost_per_million_tokens: None,
            image_output_cost_per_million_tokens: None,
            service_tiers: Vec::new(),
        });
        let mut second = first.clone();
        second.id = Uuid::new_v4();
        // A context override below the catalog limit makes startup validation resolve this
        // target; the warning pass must reuse that result.
        second.context_window_tokens = Some(32_000);
        let mut other_target = first.clone();
        other_target.id = Uuid::new_v4();
        other_target.upstream_model = "gpt-5-mini".to_string();
        // A forced tier selects a different catalog schedule, so it is its own target.
        let mut other_tier = first.clone();
        other_tier.id = Uuid::new_v4();
        other_tier.service_tier = Some(gateway_core::ServiceTier::Priority);
        let lookups = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let service = GatewayService::new(
            Arc::new(UsageAccountingRepo {
                models: vec![model(model_id)],
                provider: Some(openai_provider(&first.provider_key)),
                routes: vec![first, second, other_target, other_tier],
                pricing: Some(pricing_record(Some(64_000))),
                pricing_lookups: lookups.clone(),
                ..Default::default()
            }),
            Arc::new(PassThroughPlanner),
        );

        let routes = service
            .validate_route_overrides()
            .await
            .expect("overrides within the catalog limit cannot block startup");
        assert_eq!(
            lookups.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "startup validation resolves only the context-override target"
        );
        service.warn_on_redundant_route_overrides(routes).await;
        assert_eq!(
            lookups.load(std::sync::atomic::Ordering::SeqCst),
            3,
            "the warning pass resolves only the targets validation did not, one per tier"
        );
    }

    #[tokio::test]
    async fn startup_context_validation_skips_non_selectable_routes() {
        let model_id = Uuid::new_v4();
        let model = model(model_id);
        let mut disabled_route = vertex_embedding_route(model_id);
        disabled_route.upstream_model = "gpt-5".to_string();
        disabled_route.context_window_tokens = Some(128_000);
        disabled_route.enabled = false;
        let mut zero_weight_route = disabled_route.clone();
        zero_weight_route.id = Uuid::new_v4();
        zero_weight_route.enabled = true;
        zero_weight_route.weight = 0.0;
        let provider = openai_provider(&disabled_route.provider_key);
        let service = GatewayService::new(
            Arc::new(UsageAccountingRepo {
                models: vec![model],
                routes: vec![disabled_route, zero_weight_route],
                provider: Some(provider),
                pricing: Some(pricing_record(Some(64_000))),
                ..Default::default()
            }),
            Arc::new(PassThroughPlanner),
        );

        service
            .validate_route_overrides()
            .await
            .expect("disabled and zero-weight routes cannot block startup");
    }

    #[tokio::test]
    async fn configured_pricing_does_not_bypass_context_validation() {
        let model_id = Uuid::new_v4();
        let model = model(model_id);
        let mut route = vertex_embedding_route(model_id);
        route.upstream_model = "gpt-5".to_string();
        route.context_window_tokens = Some(128_000);
        route.pricing_override = Some(RoutePricingOverride {
            input_cost_per_million_tokens: Money4::from_scaled(10_000),
            output_cost_per_million_tokens: Money4::from_scaled(20_000),
            cache_read_cost_per_million_tokens: None,
            cache_write_cost_per_million_tokens: None,
            cache_write_1h_cost_per_million_tokens: None,
            image_output_cost_per_million_tokens: None,
            service_tiers: Vec::new(),
        });
        let provider = openai_provider(&route.provider_key);
        let service = GatewayService::new(
            Arc::new(UsageAccountingRepo {
                models: vec![model.clone()],
                routes: vec![route.clone()],
                provider: Some(provider.clone()),
                pricing: Some(pricing_record(Some(256_000))),
                ..Default::default()
            }),
            Arc::new(PassThroughPlanner),
        );

        service
            .validate_route_overrides()
            .await
            .expect("configured cap below catalog context should be valid");
        assert!(matches!(
            service
                .resolve_route_pricing(&route, OffsetDateTime::now_utc())
                .await
                .expect("configured pricing"),
            gateway_core::PricingResolution::ConfiguredOverride { .. }
        ));

        let conflicting_service = GatewayService::new(
            Arc::new(UsageAccountingRepo {
                models: vec![model],
                routes: vec![route],
                provider: Some(provider),
                pricing: Some(pricing_record(Some(64_000))),
                ..Default::default()
            }),
            Arc::new(PassThroughPlanner),
        );
        let error = conflicting_service
            .validate_route_overrides()
            .await
            .expect_err("configured pricing must not bypass an oversized context cap");
        assert!(
            error
                .to_string()
                .contains("context_window_tokens `128000` exceeds catalog context `64000`"),
            "unexpected error: {error}"
        );
    }

    #[tokio::test]
    async fn startup_context_validation_uses_catalog_limits_for_forced_tier_routes() {
        let model_id = Uuid::new_v4();
        let model = model(model_id);
        let mut route = vertex_embedding_route(model_id);
        route.upstream_model = "gpt-5".to_string();
        route.context_window_tokens = Some(128_000);
        route.service_tier = Some(gateway_core::ServiceTier::Priority);
        let provider = openai_provider(&route.provider_key);
        let repo = Arc::new(UsageAccountingRepo {
            models: vec![model],
            routes: vec![route.clone()],
            provider: Some(provider),
            pricing: Some(pricing_record(Some(64_000))),
            ..Default::default()
        });
        let service = GatewayService::new(repo, Arc::new(PassThroughPlanner));

        let error = service
            .validate_route_overrides()
            .await
            .expect_err("a forced tier must not hide catalog context");
        assert!(
            error
                .to_string()
                .contains("context_window_tokens `128000` exceeds catalog context `64000`"),
            "unexpected error: {error}"
        );

        let pricing = service
            .resolve_route_pricing(&route, OffsetDateTime::now_utc())
            .await
            .expect("pricing resolution");
        assert!(
            matches!(pricing, gateway_core::PricingResolution::Exact { .. }),
            "billing reads the tier's schedule from the catalog row: {pricing:?}"
        );

        let metadata = service
            .resolve_route_metadata(&route, OffsetDateTime::now_utc())
            .await
            .expect("effective metadata");
        assert_eq!(metadata.limits.context, Some(64_000));
        assert_eq!(
            metadata.pricing, None,
            "the catalog row has no priority schedule"
        );
        assert_eq!(metadata.pricing_source, None);
    }

    #[tokio::test]
    async fn startup_context_validation_uses_catalog_limits_for_regional_vertex_routes() {
        let model_id = Uuid::new_v4();
        let model = model(model_id);
        let mut route = vertex_embedding_route(model_id);
        route.upstream_model = "anthropic/claude-sonnet-4-6".to_string();
        route.context_window_tokens = Some(128_000);
        let provider = ProviderConnection {
            provider_key: route.provider_key.clone(),
            provider_type: "gcp_vertex".to_string(),
            config: json!({"location": "us-central1"}),
            secrets: None,
        };
        let repo = Arc::new(UsageAccountingRepo {
            models: vec![model],
            routes: vec![route.clone()],
            provider: Some(provider),
            pricing: Some(pricing_record(Some(64_000))),
            ..Default::default()
        });
        let service = GatewayService::new(repo, Arc::new(PassThroughPlanner));

        let error = service
            .validate_route_overrides()
            .await
            .expect_err("regional pricing limits must not hide catalog context");
        assert!(
            error
                .to_string()
                .contains("context_window_tokens `128000` exceeds catalog context `64000`"),
            "unexpected error: {error}"
        );

        let pricing = service
            .resolve_route_pricing(&route, OffsetDateTime::now_utc())
            .await
            .expect("pricing resolution");
        assert!(matches!(
            pricing,
            gateway_core::PricingResolution::Unpriced {
                reason: gateway_core::PricingUnpricedReason::UnsupportedVertexLocation(_)
            }
        ));

        let metadata = service
            .resolve_route_metadata(&route, OffsetDateTime::now_utc())
            .await
            .expect("effective metadata");
        assert_eq!(metadata.limits.context, Some(64_000));
        assert_eq!(metadata.pricing, None);
        assert_eq!(metadata.pricing_source, None);
    }

    #[tokio::test]
    async fn startup_accepts_context_override_when_catalog_context_is_unknown() {
        let model_id = Uuid::new_v4();
        let model = model(model_id);
        let mut route = vertex_embedding_route(model_id);
        route.upstream_model = "gpt-5".to_string();
        route.context_window_tokens = Some(128_000);
        let provider = openai_provider(&route.provider_key);
        let repo = Arc::new(UsageAccountingRepo {
            models: vec![model],
            routes: vec![route],
            provider: Some(provider),
            pricing: Some(pricing_record(None)),
            ..Default::default()
        });
        let service = GatewayService::new(repo, Arc::new(PassThroughPlanner));

        service
            .validate_route_overrides()
            .await
            .expect("unknown catalog context should accept configured cap");
    }

    #[tokio::test]
    async fn record_chat_usage_keeps_embedding_usage_missing_without_token_counts() {
        let repo = Arc::new(UsageAccountingRepo::default());
        let service = GatewayService::new(repo.clone(), Arc::new(PassThroughPlanner));
        let auth = auth();
        let model_id = Uuid::new_v4();
        let model = model(model_id);
        let route = vertex_embedding_route(model_id);

        let recorded = service
            .record_chat_usage(
                &auth,
                &model,
                &route,
                "req_missing_embedding_usage",
                Some(json!({"statistics": {"billable_character_count": 999}})),
                gateway_core::ServiceTierOutcome::default(),
                UsageEstimateInput::default(),
                OffsetDateTime::now_utc(),
            )
            .await
            .expect("usage should be recorded");

        assert_eq!(recorded.pricing_status, UsagePricingStatus::UsageMissing);
        assert_eq!(recorded.prompt_tokens, None);
        assert_eq!(recorded.completion_tokens, None);
        assert_eq!(recorded.total_tokens, None);
        assert_eq!(recorded.cost_usd, None);

        let events = repo.events.lock().expect("events lock");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].pricing_status, UsagePricingStatus::UsageMissing);
        assert_eq!(events[0].prompt_tokens, None);
        assert_eq!(events[0].completion_tokens, None);
        assert_eq!(events[0].total_tokens, None);
        assert_eq!(
            events[0].provider_usage["statistics"]["billable_character_count"],
            999
        );
    }

    #[tokio::test]
    async fn configured_route_pricing_is_charged_and_snapshotted_when_catalog_is_unavailable() {
        let auth = auth();
        let model_id = Uuid::new_v4();
        let model = model(model_id);
        let mut route = vertex_embedding_route(model_id);
        route.upstream_model = "gpt-5".to_string();
        route.pricing_override = Some(RoutePricingOverride {
            input_cost_per_million_tokens: Money4::from_scaled(10_000),
            output_cost_per_million_tokens: Money4::from_scaled(20_000),
            cache_read_cost_per_million_tokens: Some(Money4::from_scaled(1_000)),
            cache_write_cost_per_million_tokens: None,
            cache_write_1h_cost_per_million_tokens: None,
            image_output_cost_per_million_tokens: None,
            service_tiers: Vec::new(),
        });
        let provider = openai_provider(&route.provider_key);
        let mut conflicting_catalog_pricing = pricing_record(Some(256_000));
        conflicting_catalog_pricing.input_cost_per_million_tokens =
            Some(Money4::from_scaled(90_000));
        conflicting_catalog_pricing.output_cost_per_million_tokens =
            Some(Money4::from_scaled(300_000));
        let occurred_at = OffsetDateTime::now_utc();
        let scope = BudgetScope::User {
            user_id: auth.owner_user_id.expect("user owner"),
        };
        let budget = BudgetRecord {
            budget_id: Uuid::new_v4(),
            scope_key: scope.scope_key(),
            scope,
            settings: BudgetSettings {
                cadence: BudgetCadence::Daily,
                amount_usd: Money4::from_scaled(20_000),
                hard_limit: true,
                timezone: "UTC".to_string(),
            },
            source: BudgetSource::manual(),
            is_active: true,
            created_at: occurred_at,
            updated_at: occurred_at,
        };
        let repo = Arc::new(UsageAccountingRepo {
            budget: Some(budget),
            provider: Some(provider),
            pricing: Some(conflicting_catalog_pricing),
            pricing_lookup_fails: true,
            ..Default::default()
        });
        let service = GatewayService::new(repo.clone(), Arc::new(PassThroughPlanner));

        let recorded = service
            .record_chat_usage(
                &auth,
                &model,
                &route,
                "req_configured_pricing",
                Some(json!({
                    "prompt_tokens": 1_000_000,
                    "completion_tokens": 500_000,
                    "total_tokens": 1_500_000
                })),
                gateway_core::ServiceTierOutcome::default(),
                UsageEstimateInput::default(),
                occurred_at,
            )
            .await
            .expect("usage should be recorded");

        assert_eq!(recorded.pricing_status, UsagePricingStatus::Priced);
        assert_eq!(recorded.cost_usd, Some(2.0));

        {
            let events = repo.events.lock().expect("events lock");
            let event = events.first().expect("usage event");
            assert_eq!(event.model_route_id, Some(route.id));
            assert_eq!(event.pricing_source.as_deref(), Some("configured_override"));
            assert_eq!(event.pricing_row_id, None);
            assert_eq!(event.pricing_provider_id, None);
            assert_eq!(event.pricing_model_id, None);
            assert_eq!(event.pricing_source_etag, None);
            assert_eq!(event.pricing_source_fetched_at, None);
            assert_eq!(
                event.input_cost_per_million_tokens,
                Some(Money4::from_scaled(10_000))
            );
            assert_eq!(
                event.output_cost_per_million_tokens,
                Some(Money4::from_scaled(20_000))
            );
            assert_eq!(
                event.cache_read_cost_per_million_tokens,
                Some(Money4::from_scaled(1_000))
            );
            assert_eq!(event.cache_write_cost_per_million_tokens, None);
            assert_eq!(event.computed_cost_usd, Money9::from_nanos(2_000_000_000));
        }

        let error = service
            .enforce_pre_provider_budget(
                &auth,
                "req_after_configured_pricing",
                Some(model.id),
                Some(&route.upstream_model),
                occurred_at,
            )
            .await
            .expect_err("configured spend should consume the hard budget");
        assert!(matches!(
            error,
            GatewayError::BudgetExceeded {
                projected_cost_usd,
                limit_usd,
                ..
            } if projected_cost_usd == Money4::from_scaled(20_000)
                && limit_usd == Money4::from_scaled(20_000)
        ));
    }

    /// A user with a $5 soft daily budget, which alerts at 20% remaining, and a route
    /// where each [`record_alert_test_usage`] call costs $2.
    fn alert_fixture() -> (
        AuthenticatedApiKey,
        GatewayModel,
        ModelRoute,
        Arc<UsageAccountingRepo>,
        OffsetDateTime,
    ) {
        let auth = auth();
        let user_id = auth.owner_user_id.expect("user owner");
        let model_id = Uuid::new_v4();
        let model = model(model_id);
        let mut route = vertex_embedding_route(model_id);
        route.upstream_model = "gpt-5".to_string();
        route.pricing_override = Some(RoutePricingOverride {
            input_cost_per_million_tokens: Money4::from_scaled(10_000),
            output_cost_per_million_tokens: Money4::from_scaled(20_000),
            cache_read_cost_per_million_tokens: None,
            cache_write_cost_per_million_tokens: None,
            cache_write_1h_cost_per_million_tokens: None,
            image_output_cost_per_million_tokens: None,
            service_tiers: Vec::new(),
        });
        let occurred_at = OffsetDateTime::now_utc();
        let scope = BudgetScope::User { user_id };
        let budget = BudgetRecord {
            budget_id: Uuid::new_v4(),
            scope_key: scope.scope_key(),
            scope,
            settings: BudgetSettings {
                cadence: BudgetCadence::Daily,
                amount_usd: Money4::from_scaled(50_000),
                hard_limit: false,
                timezone: "UTC".to_string(),
            },
            source: BudgetSource::manual(),
            is_active: true,
            created_at: occurred_at,
            updated_at: occurred_at,
        };
        let repo = Arc::new(UsageAccountingRepo {
            budget: Some(budget),
            users: vec![UserRecord {
                user_id,
                name: "User".to_string(),
                email: "user@example.com".to_string(),
                email_normalized: "user@example.com".to_string(),
                global_role: GlobalRole::User,
                auth_mode: AuthMode::Password,
                status: UserStatus::Active,
                must_change_password: false,
                request_logging_enabled: true,
                model_access_mode: ModelAccessMode::All,
                tags: Vec::new(),
                created_at: occurred_at,
                updated_at: occurred_at,
            }],
            provider: Some(openai_provider(&route.provider_key)),
            ..Default::default()
        });
        (auth, model, route, repo, occurred_at)
    }

    async fn record_alert_test_usage(
        service: &GatewayService<UsageAccountingRepo, PassThroughPlanner>,
        (auth, model, route, occurred_at): (
            &AuthenticatedApiKey,
            &GatewayModel,
            &ModelRoute,
            OffsetDateTime,
        ),
        request_id: &str,
    ) {
        let recorded = service
            .record_chat_usage(
                auth,
                model,
                route,
                request_id,
                Some(json!({
                    "prompt_tokens": 1_000_000,
                    "completion_tokens": 500_000,
                    "total_tokens": 1_500_000
                })),
                gateway_core::ServiceTierOutcome::default(),
                UsageEstimateInput::default(),
                occurred_at,
            )
            .await
            .expect("usage should be recorded");
        assert_eq!(recorded.cost_usd, Some(2.0));
    }

    #[tokio::test]
    async fn budget_alert_fires_once_when_recorded_spend_crosses_the_threshold() {
        let (auth, model, route, repo, occurred_at) = alert_fixture();
        let service = GatewayService::new(repo.clone(), Arc::new(PassThroughPlanner));

        // $4 of $5 leaves 20% after the second request; the third starts below it.
        for (request_id, alerts_after) in
            [("req_alert_1", 0), ("req_alert_2", 1), ("req_alert_3", 1)]
        {
            record_alert_test_usage(&service, (&auth, &model, &route, occurred_at), request_id)
                .await;
            assert_eq!(
                repo.alerts.lock().expect("alerts lock").len(),
                alerts_after,
                "alerts after {request_id}"
            );
        }

        let alerts = repo.alerts.lock().expect("alerts lock");
        assert_eq!(alerts[0].spend_before_usd, Money4::from_scaled(20_000));
        assert_eq!(alerts[0].spend_after_usd, Money4::from_scaled(40_000));
        assert_eq!(alerts[0].remaining_budget_usd, Money4::from_scaled(10_000));
    }

    #[tokio::test]
    async fn budget_alert_fires_when_a_reload_shows_the_threshold_already_passed() {
        let (auth, model, route, repo, occurred_at) = alert_fixture();
        let request = (&auth, &model, &route, occurred_at);
        let replica_a = GatewayService::new(repo.clone(), Arc::new(PassThroughPlanner));
        record_alert_test_usage(&replica_a, request, "req_replica_a").await;
        // Another replica's $2.50, which no charge seen by replica B crosses into.
        {
            let mut events = repo.events.lock().expect("events lock");
            let mut other = events[0].clone();
            other.usage_event_id = Uuid::new_v4();
            other.request_id = "req_other_replica".to_string();
            other.computed_cost_usd = Money9::from_nanos(2_500_000_000);
            events.push(other);
        }
        let replica_b = GatewayService::new(repo.clone(), Arc::new(PassThroughPlanner));

        // Replica B loads $4.50 of $5 before its own $2: past the threshold already.
        record_alert_test_usage(&replica_b, request, "req_replica_b_1").await;
        assert_eq!(repo.alerts.lock().expect("alerts lock").len(), 1);
        record_alert_test_usage(&replica_b, request, "req_replica_b_2").await;
        assert_eq!(
            repo.alerts.lock().expect("alerts lock").len(),
            1,
            "later charges in the window do not ask the store again"
        );
    }

    #[tokio::test]
    async fn configured_route_pricing_does_not_require_a_catalog_match() {
        let model_id = Uuid::new_v4();
        let mut route = vertex_embedding_route(model_id);
        route.pricing_override = Some(RoutePricingOverride {
            input_cost_per_million_tokens: Money4::from_scaled(12_500),
            output_cost_per_million_tokens: Money4::from_scaled(50_000),
            cache_read_cost_per_million_tokens: None,
            cache_write_cost_per_million_tokens: Some(Money4::from_scaled(15_000)),
            cache_write_1h_cost_per_million_tokens: None,
            image_output_cost_per_million_tokens: None,
            service_tiers: Vec::new(),
        });
        let service = GatewayService::new(
            Arc::new(UsageAccountingRepo::default()),
            Arc::new(PassThroughPlanner),
        );

        let resolution = service
            .resolve_route_pricing(&route, OffsetDateTime::now_utc())
            .await
            .expect("configured pricing should resolve without a catalog row");

        assert!(matches!(
            resolution,
            gateway_core::PricingResolution::ConfiguredOverride { pricing }
                if pricing == route.pricing_override.expect("pricing override")
        ));
    }

    #[tokio::test]
    async fn openai_decisions_usage_is_priced_input_only_with_cached_tokens() {
        let auth = auth();
        let model_id = Uuid::new_v4();
        let model = model(model_id);
        let mut route = vertex_embedding_route(model_id);
        route.provider_key = "openai-prod".to_string();
        route.upstream_model = "gpt-6-luna".to_string();
        route.compatibility.openai_compat = Some(OpenAiCompatRouteCompatibility {
            decisions_api: Some(OpenAiCompatDecisionsApi::OpenAi),
            ..Default::default()
        });
        // Decisions bill input only, so the route override zeroes output.
        route.pricing_override = Some(RoutePricingOverride {
            input_cost_per_million_tokens: Money4::from_scaled(10_000),
            output_cost_per_million_tokens: Money4::ZERO,
            cache_read_cost_per_million_tokens: Some(Money4::from_scaled(1_000)),
            cache_write_cost_per_million_tokens: None,
            cache_write_1h_cost_per_million_tokens: None,
            image_output_cost_per_million_tokens: None,
            service_tiers: Vec::new(),
        });
        let repo = Arc::new(UsageAccountingRepo::default());
        let service = GatewayService::new(repo.clone(), Arc::new(PassThroughPlanner));

        let recorded = service
            .record_chat_usage(
                &auth,
                &model,
                &route,
                "req_openai_decisions_usage",
                Some(json!({
                    "input_tokens": 120_000,
                    "input_tokens_details": {"cached_tokens": 100_000, "cache_write_tokens": 0},
                    "output_tokens": 2_000,
                    "output_tokens_details": {"reasoning_tokens": 1_500},
                    "total_tokens": 122_000
                })),
                gateway_core::ServiceTierOutcome::default(),
                UsageEstimateInput::default(),
                OffsetDateTime::now_utc(),
            )
            .await
            .expect("decisions usage should be recorded");

        assert_eq!(recorded.pricing_status, UsagePricingStatus::Priced);
        assert_eq!(recorded.uncached_input_tokens, Some(20_000));
        assert_eq!(recorded.cache_read_tokens, Some(100_000));
        assert_eq!(recorded.cache_write_tokens, Some(0));
        // 20k uncached at $1/M plus 100k cached at $0.10/M; output is free.
        assert_eq!(recorded.cost_usd, Some(0.03));

        let events = repo.events.lock().expect("events lock");
        let event = events.first().expect("usage event");
        assert_eq!(event.completion_tokens, Some(2_000));
        assert_eq!(
            event.provider_usage["output_tokens_details"]["reasoning_tokens"],
            1_500
        );
        assert_eq!(event.computed_cost_usd, Money9::from_nanos(30_000_000));
    }

    #[tokio::test]
    async fn responses_cache_tokens_are_disjoint_and_priced_by_bucket() {
        let auth = auth();
        let model_id = Uuid::new_v4();
        let model = model(model_id);
        let mut route = vertex_embedding_route(model_id);
        route.pricing_override = Some(RoutePricingOverride {
            input_cost_per_million_tokens: Money4::from_scaled(10_000),
            output_cost_per_million_tokens: Money4::from_scaled(20_000),
            cache_read_cost_per_million_tokens: Some(Money4::from_scaled(1_000)),
            cache_write_cost_per_million_tokens: Some(Money4::from_scaled(12_500)),
            cache_write_1h_cost_per_million_tokens: None,
            image_output_cost_per_million_tokens: None,
            service_tiers: Vec::new(),
        });
        let repo = Arc::new(UsageAccountingRepo::default());
        let service = GatewayService::new(repo.clone(), Arc::new(PassThroughPlanner));

        let recorded = service
            .record_chat_usage(
                &auth,
                &model,
                &route,
                "req_responses_cache_usage",
                Some(json!({
                    "input_tokens": 3_618,
                    "output_tokens": 303,
                    "total_tokens": 3_921,
                    "input_tokens_details": {
                        "cached_tokens": 3_340,
                        "cache_write_tokens": 276
                    },
                    "output_tokens_details": {"reasoning_tokens": 95}
                })),
                gateway_core::ServiceTierOutcome::default(),
                UsageEstimateInput::default(),
                OffsetDateTime::now_utc(),
            )
            .await
            .expect("cache usage should be recorded");

        assert_eq!(recorded.pricing_status, UsagePricingStatus::Priced);
        assert_eq!(recorded.uncached_input_tokens, Some(2));
        assert_eq!(recorded.cache_read_tokens, Some(3_340));
        assert_eq!(recorded.cache_write_tokens, Some(276));
        assert_eq!(recorded.cost_usd, Some(0.001287));

        let events = repo.events.lock().expect("events lock");
        let event = events.first().expect("usage event");
        assert_eq!(
            event.provider_usage["input_tokens_details"]["cached_tokens"],
            3_340
        );
        assert_eq!(event.computed_cost_usd, Money9::from_nanos(1_287_000));
    }

    #[test]
    fn responses_cache_tokens_normalize_from_nested_raw_provider_usage() {
        let summary = usage_summary_from_value(Some(&json!({
            "input_tokens": 1_200,
            "output_tokens": 40,
            "provider_usage": {
                "input_tokens_details": {
                    "cached_tokens": 900,
                    "cache_write_tokens": 200
                }
            }
        })))
        .expect("nested raw provider usage should normalize");

        assert_eq!(summary.uncached_input_tokens, Some(100));
        assert_eq!(summary.cache_read_tokens, Some(900));
        assert_eq!(summary.cache_write_tokens, Some(200));
        assert!(matches!(
            summary.cache_usage,
            CacheUsageNormalization::Valid(_)
        ));
    }

    #[test]
    fn responses_cache_tokens_normalize_from_root_raw_provider_usage() {
        let summary = usage_summary_from_value(Some(&json!({
            "input_tokens": 1_200,
            "output_tokens": 40,
            "provider_usage": {
                "cached_tokens": 900,
                "cache_write_tokens": 200
            }
        })))
        .expect("root raw provider usage should normalize");

        assert_eq!(summary.prompt_tokens, Some(1_200));
        assert_eq!(summary.uncached_input_tokens, Some(100));
        assert_eq!(summary.cache_read_tokens, Some(900));
        assert_eq!(summary.cache_write_tokens, Some(200));
    }

    #[test]
    fn bedrock_converse_cache_tokens_add_to_exclusive_input_total() {
        let summary = usage_summary_from_value(Some(&json!({
            "prompt_tokens": 100,
            "completion_tokens": 20,
            "total_tokens": 120,
            "provider_usage": {
                "inputTokens": 100,
                "cacheReadInputTokens": 900,
                "cacheWriteInputTokens": 200
            }
        })))
        .expect("Bedrock cache usage should normalize");

        assert_eq!(summary.prompt_tokens, Some(1_200));
        assert_eq!(summary.total_tokens, Some(1_220));
        assert_eq!(summary.uncached_input_tokens, Some(100));
        assert_eq!(summary.cache_read_tokens, Some(900));
        assert_eq!(summary.cache_write_tokens, Some(200));
    }

    #[test]
    fn mixed_ttl_cache_usage_counts_one_hour_writes_within_all_writes() {
        let native = json!({
            "input_tokens": 100,
            "output_tokens": 20,
            "cache_read_input_tokens": 900,
            "cache_creation_input_tokens": 200,
            "cache_creation": {
                "ephemeral_5m_input_tokens": 80,
                "ephemeral_1h_input_tokens": 120
            }
        });
        for usage in [
            native.clone(),
            json!({
                "prompt_tokens": 100, "completion_tokens": 20, "total_tokens": 120,
                "provider_usage": native
            }),
            json!({
                "prompt_tokens": 100, "completion_tokens": 20,
                "provider_usage": {
                    "inputTokens": 100, "cacheReadInputTokens": 900, "cacheWriteInputTokens": 200,
                    "cacheDetails": [
                        {"ttl": "5m", "inputTokens": 80},
                        {"ttl": "1h", "inputTokens": 120}
                    ]
                }
            }),
        ] {
            let summary = usage_summary_from_value(Some(&usage)).unwrap();
            assert_eq!(summary.prompt_tokens, Some(1_200));
            assert_eq!(summary.total_tokens, Some(1_220));
            assert_eq!(summary.uncached_input_tokens, Some(100));
            assert_eq!(summary.cache_read_tokens, Some(900));
            assert_eq!(summary.cache_write_tokens, Some(200));
            assert_eq!(summary.cache_write_1h_tokens, Some(120));
            assert_eq!(summary.cache_usage.reason(), None);
        }
    }

    #[test]
    fn one_hour_writes_above_all_writes_count_every_write_as_one_hour() {
        for usage in [
            json!({
                "input_tokens": 100, "output_tokens": 20, "cache_creation_input_tokens": 100,
                "cache_creation": {"ephemeral_1h_input_tokens": 120}
            }),
            json!({
                "prompt_tokens": 100, "completion_tokens": 20,
                "provider_usage": {
                    "inputTokens": 100, "cacheWriteInputTokens": 100,
                    "cacheDetails": [{"ttl": "1h", "inputTokens": 120}]
                }
            }),
        ] {
            let summary = usage_summary_from_value(Some(&usage)).unwrap();
            assert_eq!(summary.prompt_tokens, Some(200), "{usage}");
            assert_eq!(summary.cache_write_1h_tokens, Some(100), "{usage}");
            assert_eq!(summary.cache_usage.reason(), None, "{usage}");
        }
    }

    #[test]
    fn mixed_ttl_metadata_does_not_hide_invalid_or_overflowing_cache_counters() {
        for (input, read, write) in [(100, -1, 200), (i64::MAX, 1, 0)] {
            let summary = usage_summary_from_value(Some(&json!({
                "input_tokens": input, "output_tokens": 0,
                "cache_read_input_tokens": read, "cache_creation_input_tokens": write,
                "cache_creation": {"ephemeral_5m_input_tokens": 80, "ephemeral_1h_input_tokens": 120}
            })))
            .unwrap();
            assert_eq!(summary.prompt_tokens, Some(input));
            assert_eq!(summary.uncached_input_tokens, None);
            assert_eq!(summary.cache_read_tokens, None);
            assert_eq!(summary.cache_write_tokens, None);
            assert!(matches!(
                summary.cache_usage,
                CacheUsageNormalization::Invalid(_)
            ));
        }
    }

    #[tokio::test]
    async fn a_cache_write_without_a_rate_is_estimated_from_the_input_rate() {
        let auth = auth();
        let model_id = Uuid::new_v4();
        let model = model(model_id);
        let mut route = vertex_embedding_route(model_id);
        route.pricing_override = Some(RoutePricingOverride {
            input_cost_per_million_tokens: Money4::from_scaled(10_000),
            output_cost_per_million_tokens: Money4::from_scaled(20_000),
            cache_read_cost_per_million_tokens: Some(Money4::from_scaled(1_000)),
            cache_write_cost_per_million_tokens: None,
            cache_write_1h_cost_per_million_tokens: None,
            image_output_cost_per_million_tokens: None,
            service_tiers: Vec::new(),
        });
        let repo = Arc::new(UsageAccountingRepo::default());
        let service = GatewayService::new(repo.clone(), Arc::new(PassThroughPlanner));

        let recorded = service
            .record_chat_usage(
                &auth,
                &model,
                &route,
                "req_missing_cache_write_rate",
                Some(json!({
                    "input_tokens": 2_000,
                    "output_tokens": 10,
                    "input_tokens_details": {
                        "cached_tokens": 1_000,
                        "cache_write_tokens": 500
                    }
                })),
                gateway_core::ServiceTierOutcome::default(),
                UsageEstimateInput::default(),
                OffsetDateTime::now_utc(),
            )
            .await
            .expect("cache usage should be recorded");

        assert_eq!(recorded.pricing_status, UsagePricingStatus::LegacyEstimated);
        let events = repo.events.lock().expect("events lock");
        assert_eq!(
            events[0].unpriced_reason.as_deref(),
            Some("estimated_missing_cache_write_rate")
        );
        assert_eq!(
            events[0].cache_write_cost_per_million_tokens,
            Some(Money4::from_scaled(12_500)),
            "5-minute writes estimate at 1.25 times the $1 input rate"
        );
        // 500 uncached at $1 + 1,000 reads at $0.10 + 500 writes at $1.25 + 10 output at
        // $2: exactly $0.001245, with no per-bucket Money4 rounding.
        assert_eq!(events[0].computed_cost_usd, Money9::from_nanos(1_245_000));
    }

    #[tokio::test]
    async fn inconsistent_cache_counters_use_legacy_estimate_with_diagnostic() {
        let auth = auth();
        let model_id = Uuid::new_v4();
        let model = model(model_id);
        let mut route = vertex_embedding_route(model_id);
        route.pricing_override = Some(RoutePricingOverride {
            input_cost_per_million_tokens: Money4::from_scaled(10_000),
            output_cost_per_million_tokens: Money4::from_scaled(20_000),
            cache_read_cost_per_million_tokens: Some(Money4::from_scaled(1_000)),
            cache_write_cost_per_million_tokens: Some(Money4::from_scaled(12_500)),
            cache_write_1h_cost_per_million_tokens: None,
            image_output_cost_per_million_tokens: None,
            service_tiers: Vec::new(),
        });
        let repo = Arc::new(UsageAccountingRepo::default());
        let service = GatewayService::new(repo.clone(), Arc::new(PassThroughPlanner));

        let recorded = service
            .record_chat_usage(
                &auth,
                &model,
                &route,
                "req_invalid_cache_usage",
                Some(json!({
                    "input_tokens": 100_000,
                    "output_tokens": 10_000,
                    "input_tokens_details": {
                        "cached_tokens": 90_000,
                        "cache_write_tokens": 20_000
                    }
                })),
                gateway_core::ServiceTierOutcome::default(),
                UsageEstimateInput::default(),
                OffsetDateTime::now_utc(),
            )
            .await
            .expect("invalid cache usage should still be recorded");

        assert_eq!(recorded.pricing_status, UsagePricingStatus::LegacyEstimated);
        let events = repo.events.lock().expect("events lock");
        assert!(
            events[0]
                .unpriced_reason
                .as_deref()
                .is_some_and(|reason| reason.starts_with("invalid_cache_token_usage:"))
        );
        assert_eq!(events[0].uncached_input_tokens, None);
        assert_eq!(events[0].computed_cost_usd, Money9::from_nanos(120_000_000));
    }

    #[tokio::test]
    async fn invalid_cache_counters_preserve_pricing_resolution_failure() {
        let auth = auth();
        let model_id = Uuid::new_v4();
        let model = model(model_id);
        let route = vertex_embedding_route(model_id);
        let repo = Arc::new(UsageAccountingRepo::default());
        let service = GatewayService::new(repo.clone(), Arc::new(PassThroughPlanner));

        let recorded = service
            .record_chat_usage(
                &auth,
                &model,
                &route,
                "req_invalid_cache_usage_without_pricing",
                Some(json!({
                    "input_tokens": 100,
                    "output_tokens": 10,
                    "input_tokens_details": {
                        "cached_tokens": 90,
                        "cache_write_tokens": 20
                    }
                })),
                gateway_core::ServiceTierOutcome::default(),
                UsageEstimateInput::default(),
                OffsetDateTime::now_utc(),
            )
            .await
            .expect("invalid cache usage should still be recorded");

        assert_eq!(recorded.pricing_status, UsagePricingStatus::Unpriced);
        let reason = recorded
            .unpriced_reason
            .as_deref()
            .expect("combined unpriced reason");
        assert!(reason.starts_with("invalid_cache_token_usage:"));
        assert!(reason.contains(";pricing_unavailable:"));
    }

    mod cache_ttl_and_estimates;
    mod context_tier_pricing;
    mod reported_cost_and_image_usage;
    mod route_tier_passthrough;
    mod service_tier_pricing;
}
