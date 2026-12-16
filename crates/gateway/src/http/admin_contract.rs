use std::{fs, path::Path};

use anyhow::Context;
use gateway_core::{
    ContextPricingTier, ModelRoutingPolicy, RoutingStrategy, ServiceTier, ServiceTierPricing,
};
use gateway_service::{
    AdminModelStatus as ServiceAdminModelStatus, BenchmarkMatchKind, BenchmarkMetric,
    ModelIconKey as ServiceModelIconKey, ProviderIconKey as ServiceProviderIconKey,
};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use utoipa::{
    IntoParams, Modify, OpenApi, ToSchema,
    openapi::{
        Components,
        security::{ApiKey, ApiKeyValue, SecurityScheme},
    },
};

use crate::config::{AdminAction, AdminPage, AdminPermissionGroup};

pub const ADMIN_OPENAPI_PATH: &str = "crates/gateway/openapi/admin-api.json";
const ADMIN_OPENAPI_DOCUMENT_VERSION: &str = "0.0.0";

#[derive(Debug, Serialize, ToSchema)]
#[schema(bound = "T: ToSchema")]
pub struct Envelope<T> {
    pub data: T,
    pub meta: ResponseMeta,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ResponseMeta {
    pub generated_at: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OpenAiErrorBodyView {
    pub message: String,
    #[schema(rename = "type")]
    pub error_type: String,
    pub code: Option<String>,
    pub param: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct OpenAiErrorEnvelopeView {
    pub error: OpenAiErrorBodyView,
}

/// Raw ZIP bytes used by skill upload and download operations.
#[derive(ToSchema)]
#[schema(value_type = String, format = Binary)]
#[allow(dead_code)]
pub struct SkillArchiveBody(Vec<u8>);

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminIdentityPayload {
    pub users: Vec<AdminIdentityUserView>,
    pub teams: Vec<AdminTeamView>,
    pub oidc_providers: Vec<AdminOidcProviderView>,
    pub oauth_providers: Vec<AdminOauthProviderView>,
    pub copilot_user_providers: Vec<AdminCopilotUserProviderView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminCopilotUserProviderView {
    pub provider_key: String,
    pub credentials: Vec<AdminProviderCredentialStatusView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminProviderCredentialStatusView {
    pub user_id: String,
    pub configured: bool,
    pub updated_at: Option<String>,
    pub last_used_at: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminIdentityUserView {
    pub id: String,
    pub name: String,
    pub email: String,
    pub auth_mode: String,
    pub global_role: String,
    pub request_logging_enabled: bool,
    pub team_id: Option<String>,
    pub team_name: Option<String>,
    pub team_role: Option<String>,
    pub status: String,
    pub tags: Vec<AdminEntityTagView>,
    pub onboarding: Option<AdminOnboardingActionView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IdentityDirectoryUsersPayload {
    pub users: Vec<IdentityDirectoryUserView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IdentityDirectoryUserView {
    pub id: String,
    pub name: String,
    pub email: String,
    pub global_role: String,
    pub team_id: Option<String>,
    pub team_name: Option<String>,
    pub team_role: Option<String>,
    pub status: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminTeamView {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminTeamsPayload {
    pub teams: Vec<AdminTeamManagementView>,
    pub users: Vec<AdminTeamAssignableUserView>,
    pub oidc_providers: Vec<AdminOidcProviderView>,
    pub oauth_providers: Vec<AdminOauthProviderView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IdentityDirectoryTeamsPayload {
    pub teams: Vec<IdentityDirectoryTeamView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IdentityDirectoryTeamView {
    pub id: String,
    pub name: String,
    pub status: String,
    pub member_count: usize,
    pub members: Vec<AdminTeamMemberView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminServiceAccountsPayload {
    pub service_accounts: Vec<AdminServiceAccountView>,
    pub teams: Vec<AdminTeamView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminServiceAccountView {
    pub id: String,
    pub key: String,
    pub name: String,
    pub status: String,
    #[schema(value_type = Vec<AdminEntityTagView>)]
    pub tags: Vec<AdminEntityTagView>,
    pub team_id: String,
    pub team_key: String,
    pub team_name: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateServiceAccountRequest {
    pub team_id: String,
    pub name: String,
    #[serde(default)]
    #[schema(value_type = Vec<AdminEntityTagView>)]
    pub tags: Vec<AdminEntityTagView>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateServiceAccountRequest {
    pub name: String,
    #[schema(value_type = Option<Vec<AdminEntityTagView>>)]
    pub tags: Option<Vec<AdminEntityTagView>>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminTeamManagementView {
    pub id: String,
    pub name: String,
    pub key: String,
    pub status: String,
    pub tags: Vec<AdminEntityTagView>,
    pub member_count: usize,
    pub admins: Vec<AdminTeamAdminView>,
    pub members: Vec<AdminTeamMemberView>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AdminEntityTagView {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminTeamAdminView {
    pub id: String,
    pub name: String,
    pub email: String,
    pub status: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminTeamMemberView {
    pub id: String,
    pub name: String,
    pub email: String,
    pub status: String,
    pub role: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminTeamAssignableUserView {
    pub id: String,
    pub name: String,
    pub email: String,
    pub status: String,
    pub team_id: Option<String>,
    pub team_name: Option<String>,
    pub team_role: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminOidcProviderView {
    pub id: String,
    pub key: String,
    pub label: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminOauthProviderView {
    pub id: String,
    pub key: String,
    pub label: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PublicOidcProvidersPayload {
    pub providers: Vec<PublicOidcProviderView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PublicOidcProviderView {
    pub key: String,
    pub label: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PublicOauthProvidersPayload {
    pub providers: Vec<PublicOauthProviderView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PublicOauthProviderView {
    pub key: String,
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum AdminModelStatusView {
    Healthy,
    Degraded,
}

impl From<ServiceAdminModelStatus> for AdminModelStatusView {
    fn from(value: ServiceAdminModelStatus) -> Self {
        match value {
            ServiceAdminModelStatus::Healthy => Self::Healthy,
            ServiceAdminModelStatus::Degraded => Self::Degraded,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ProviderIconKeyView {
    Anthropic,
    AWS,
    OpenAI,
    OpenRouter,
    TypeSafe,
    VertexAI,
}

impl From<ServiceProviderIconKey> for ProviderIconKeyView {
    fn from(value: ServiceProviderIconKey) -> Self {
        match value {
            ServiceProviderIconKey::Anthropic => Self::Anthropic,
            ServiceProviderIconKey::AWS => Self::AWS,
            ServiceProviderIconKey::OpenAI => Self::OpenAI,
            ServiceProviderIconKey::OpenRouter => Self::OpenRouter,
            ServiceProviderIconKey::TypeSafe => Self::TypeSafe,
            ServiceProviderIconKey::VertexAI => Self::VertexAI,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ModelIconKeyView {
    Anthropic,
    Claude,
    DeepSeek,
    Gemini,
    OpenAI,
    OpenRouter,
    Qwen,
    TypeSafe,
    VertexAI,
}

impl From<ServiceModelIconKey> for ModelIconKeyView {
    fn from(value: ServiceModelIconKey) -> Self {
        match value {
            ServiceModelIconKey::Anthropic => Self::Anthropic,
            ServiceModelIconKey::Claude => Self::Claude,
            ServiceModelIconKey::DeepSeek => Self::DeepSeek,
            ServiceModelIconKey::Gemini => Self::Gemini,
            ServiceModelIconKey::OpenAI => Self::OpenAI,
            ServiceModelIconKey::OpenRouter => Self::OpenRouter,
            ServiceModelIconKey::Qwen => Self::Qwen,
            ServiceModelIconKey::TypeSafe => Self::TypeSafe,
            ServiceModelIconKey::VertexAI => Self::VertexAI,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminModelAllowlistView {
    pub users: Vec<String>,
    pub teams: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminModelRoutingPolicyView {
    pub strategy: AdminModelRoutingStrategyView,
    pub affinity: Option<AdminModelSessionAffinityView>,
}

impl From<ModelRoutingPolicy> for AdminModelRoutingPolicyView {
    fn from(policy: ModelRoutingPolicy) -> Self {
        Self {
            strategy: match policy.strategy {
                RoutingStrategy::Preferred => AdminModelRoutingStrategyView::Preferred,
                RoutingStrategy::WeightedRandom => AdminModelRoutingStrategyView::WeightedRandom,
                RoutingStrategy::RoundRobin => AdminModelRoutingStrategyView::RoundRobin,
            },
            affinity: policy
                .affinity
                .map(|affinity| AdminModelSessionAffinityView {
                    idle_timeout_seconds: affinity.idle_timeout_seconds,
                }),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AdminModelRoutingStrategyView {
    Preferred,
    WeightedRandom,
    RoundRobin,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminModelSessionAffinityView {
    pub idle_timeout_seconds: u32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminModelRouteView {
    pub id: String,
    pub provider_key: String,
    pub provider_label: String,
    pub provider_icon_key: ProviderIconKeyView,
    pub upstream_model: String,
    pub priority: i32,
    pub weight: f64,
    pub enabled: bool,
    pub provider_configured: bool,
    /// The tier this route forces on every request, overriding the caller's. Null serves
    /// the tier the caller asks for.
    pub service_tier: Option<ServiceTierView>,
}

/// A provider capacity grade. `priority` is the tier providers call Fast.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ServiceTierView {
    Default,
    Flex,
    Priority,
    Ultrafast,
}

impl From<ServiceTier> for ServiceTierView {
    fn from(tier: ServiceTier) -> Self {
        match tier {
            ServiceTier::Default => Self::Default,
            ServiceTier::Flex => Self::Flex,
            ServiceTier::Priority => Self::Priority,
            ServiceTier::Ultrafast => Self::Ultrafast,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum EffectiveMetadataSourceKindView {
    ConfiguredOverride,
    Catalog,
    Mixed,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EffectiveMetadataSourceView {
    pub kind: EffectiveMetadataSourceKindView,
    pub catalog_source: Option<String>,
    pub catalog_etag: Option<String>,
    pub catalog_fetched_at: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminModelView {
    pub id: String,
    pub model_id: String,
    pub resolved_model_key: String,
    pub alias_of: Option<String>,
    /// Other model IDs resolving to the same execution model, excluding this model ID.
    pub aliases: Vec<String>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub allowlist: Option<AdminModelAllowlistView>,
    /// Non-default service tiers callers may request. Null allows every tier.
    pub service_tiers: Option<Vec<ServiceTierView>>,
    /// Every tier a request can be served at, ascending: the tiers the routes' adapters can
    /// send and routing can bill, limited to the allow-list except for a tier a route forces.
    /// Empty when no route serves chat.
    pub available_service_tiers: Vec<ServiceTierView>,
    /// Configured policy. Only visible to platform admins.
    pub routing: Option<AdminModelRoutingPolicyView>,
    /// Configured routes, including disabled routes. Only visible to platform admins.
    pub routes: Option<Vec<AdminModelRouteView>>,
    pub status: AdminModelStatusView,
    pub provider_key: Option<String>,
    pub provider_label: Option<String>,
    pub provider_icon_key: Option<ProviderIconKeyView>,
    pub upstream_model: Option<String>,
    pub model_icon_key: Option<ModelIconKeyView>,
    pub input_cost_per_million_tokens_usd_10000: Option<i64>,
    pub output_cost_per_million_tokens_usd_10000: Option<i64>,
    pub cache_read_cost_per_million_tokens_usd_10000: Option<i64>,
    pub cache_write_cost_per_million_tokens_usd_10000: Option<i64>,
    /// Catalog context tiers for the same primary route as the base prices, ascending by
    /// threshold. Empty when the price comes from a route pricing override.
    pub pricing_tiers: Vec<AdminPricingTierView>,
    /// Rates for non-default service tiers on the same primary route, sorted by tier. A
    /// request these rates can't price is estimated at the default tier's rates.
    pub pricing_service_tiers: Vec<AdminServiceTierPricingView>,
    pub pricing_source: Option<EffectiveMetadataSourceView>,
    pub pricing_varies_by_route: bool,
    pub context_window_tokens: Option<i64>,
    pub context_window_source: Option<EffectiveMetadataSourceView>,
    pub input_window_tokens: Option<i64>,
    pub output_window_tokens: Option<i64>,
    pub supports_streaming: Option<bool>,
    pub supports_vision: Option<bool>,
    pub supports_tool_calling: Option<bool>,
    pub supports_structured_output: Option<bool>,
    pub supports_attachments: Option<bool>,
    pub benchmark_scores: Vec<AdminModelBenchmarkScoreView>,
    pub supports_decisions: Option<bool>,
    pub supports_image_generation: Option<bool>,
    pub client_configurations: Vec<AdminModelClientConfigView>,
}

/// Rates that replace the base prices for a whole request whose prompt tokens (cache
/// included) exceed `above_input_tokens`. A null rate inherits the base rate.
#[derive(Debug, Serialize, ToSchema)]
pub struct AdminPricingTierView {
    pub above_input_tokens: i64,
    pub input_cost_per_million_tokens_usd_10000: Option<i64>,
    pub output_cost_per_million_tokens_usd_10000: Option<i64>,
    pub cache_read_cost_per_million_tokens_usd_10000: Option<i64>,
    pub cache_write_cost_per_million_tokens_usd_10000: Option<i64>,
}

impl From<ContextPricingTier> for AdminPricingTierView {
    fn from(tier: ContextPricingTier) -> Self {
        Self {
            above_input_tokens: tier.above_input_tokens,
            input_cost_per_million_tokens_usd_10000: tier.input.map(|value| value.as_scaled_i64()),
            output_cost_per_million_tokens_usd_10000: tier
                .output
                .map(|value| value.as_scaled_i64()),
            cache_read_cost_per_million_tokens_usd_10000: tier
                .cache_read
                .map(|value| value.as_scaled_i64()),
            cache_write_cost_per_million_tokens_usd_10000: tier
                .cache_write
                .map(|value| value.as_scaled_i64()),
        }
    }
}

/// Rates that replace the base prices for a request billed at `service_tier`. Unlike a
/// context tier, a null rate does not inherit the base rate: the tier has no rate for
/// that bucket.
#[derive(Debug, Serialize, ToSchema)]
pub struct AdminServiceTierPricingView {
    pub service_tier: ServiceTierView,
    pub input_cost_per_million_tokens_usd_10000: Option<i64>,
    pub output_cost_per_million_tokens_usd_10000: Option<i64>,
    pub cache_read_cost_per_million_tokens_usd_10000: Option<i64>,
    pub cache_write_cost_per_million_tokens_usd_10000: Option<i64>,
    /// Context tiers within this service tier, ascending by threshold.
    pub context_tiers: Vec<AdminPricingTierView>,
}

impl From<ServiceTierPricing> for AdminServiceTierPricingView {
    fn from(tier: ServiceTierPricing) -> Self {
        Self {
            service_tier: tier.service_tier.into(),
            input_cost_per_million_tokens_usd_10000: tier.input.map(|value| value.as_scaled_i64()),
            output_cost_per_million_tokens_usd_10000: tier
                .output
                .map(|value| value.as_scaled_i64()),
            cache_read_cost_per_million_tokens_usd_10000: tier
                .cache_read
                .map(|value| value.as_scaled_i64()),
            cache_write_cost_per_million_tokens_usd_10000: tier
                .cache_write
                .map(|value| value.as_scaled_i64()),
            context_tiers: tier.context_tiers.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminModelBenchmarkScoreView {
    pub metric_key: AdminModelBenchmarkMetricKeyView,
    pub label: String,
    pub value: f64,
    pub source: String,
    pub source_model_id: String,
    pub source_url: String,
    pub match_kind: AdminModelBenchmarkMatchKindView,
    pub updated_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AdminModelBenchmarkMetricKeyView {
    ArtificialAnalysisIntelligenceIndex,
    ArtificialAnalysisCodingIndex,
    ArtificialAnalysisAgenticIndex,
}

impl From<BenchmarkMetric> for AdminModelBenchmarkMetricKeyView {
    fn from(value: BenchmarkMetric) -> Self {
        match value {
            BenchmarkMetric::IntelligenceIndex => Self::ArtificialAnalysisIntelligenceIndex,
            BenchmarkMetric::CodingIndex => Self::ArtificialAnalysisCodingIndex,
            BenchmarkMetric::AgenticIndex => Self::ArtificialAnalysisAgenticIndex,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum AdminModelBenchmarkMatchKindView {
    Explicit,
    Derived,
}

impl From<BenchmarkMatchKind> for AdminModelBenchmarkMatchKindView {
    fn from(value: BenchmarkMatchKind) -> Self {
        match value {
            BenchmarkMatchKind::Explicit => Self::Explicit,
            BenchmarkMatchKind::Derived => Self::Derived,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminModelClientConfigView {
    pub key: String,
    pub label: String,
    pub model_ids: Vec<String>,
    pub setup: Vec<AdminModelClientConfigSetupItemView>,
    pub blocks: Vec<AdminModelClientConfigBlockView>,
    pub notes: Vec<String>,
}

impl From<gateway_client_config::ClientConfig> for AdminModelClientConfigView {
    fn from(config: gateway_client_config::ClientConfig) -> Self {
        Self {
            key: config.key,
            label: config.label,
            model_ids: config.model_ids,
            setup: config
                .setup
                .into_iter()
                .map(|item| AdminModelClientConfigSetupItemView {
                    label: item.label,
                    value: item.value,
                    href: item.href,
                })
                .collect(),
            blocks: config
                .blocks
                .into_iter()
                .map(|block| AdminModelClientConfigBlockView {
                    label: block.label,
                    filename: block.filename,
                    content: block.content,
                })
                .collect(),
            notes: config.notes,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminModelClientConfigSetupItemView {
    pub label: String,
    pub value: String,
    pub href: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminModelClientConfigBlockView {
    pub label: String,
    pub filename: String,
    pub content: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct GenerateModelClientConfigsRequest {
    pub model_keys: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GenerateModelClientConfigsResponse {
    pub client_configurations: Vec<AdminModelClientConfigView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RefreshModelPricingCatalogResponse {
    /// One entry per catalog source, in the order models_dev, openrouter, litellm.
    pub sources: Vec<PricingCatalogSourceRefreshView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PricingCatalogSourceRefreshView {
    pub source: PricingCatalogSourceView,
    pub outcome: PricingCatalogRefreshOutcomeView,
    /// RFC 3339 generation of the source snapshot now in use, cached or vendored.
    pub fetched_at: Option<String>,
    /// Stable error code of a failed refresh; never upstream response text.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PricingCatalogSourceView {
    ModelsDev,
    Openrouter,
    Litellm,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PricingCatalogRefreshOutcomeView {
    Updated,
    Unchanged,
    Failed,
}

#[derive(Debug, Deserialize, Default, IntoParams)]
pub struct AdminModelListQuery {
    pub page: Option<u32>,
    pub page_size: Option<u32>,
    /// Include alias models in the list. Defaults to true; alias metadata is always retained.
    #[param(default = true)]
    pub include_aliases: Option<bool>,
    /// Trimmed, case-insensitive substring search across model IDs, aliases, visible providers, upstream IDs, and tags.
    pub q: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AdminModelPageView {
    pub items: Vec<AdminModelView>,
    pub page: u32,
    pub page_size: u32,
    pub total: u64,
}

/// One model as a selector lists it. Carries no route, pricing, or allow-list detail, so every
/// authenticated role receives the same fields.
#[derive(Debug, Serialize, ToSchema)]
pub struct AdminModelOptionView {
    /// The model key that requests name and request logs store.
    pub id: String,
    /// The model's UUID, which model-scoped budgets store.
    pub model_id: String,
    /// The model key an alias finally resolves to; the model's own key otherwise.
    pub resolved_model_key: String,
    pub alias_of: Option<String>,
    pub provider_label: Option<String>,
}

/// The whole catalog, aliases included, in one response.
#[derive(Debug, Serialize, ToSchema)]
pub struct AdminModelOptionListView {
    pub items: Vec<AdminModelOptionView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AuthSessionUserView {
    pub id: String,
    pub name: String,
    pub email: String,
    pub global_role: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AuthSessionCapabilitiesView {
    pub platform_admin: bool,
    pub agent_analysis: bool,
    pub passive_analysis_enabled: bool,
    pub shadow_diagnostics_visible: bool,
    pub calibrated_score_visible: bool,
    pub team_admin_analytics_enabled: bool,
    /// Attribution tabs the gateway config turns on, in display order.
    pub attribution_tabs: Vec<AttributionTab>,
}

/// A tab of the admin Attribution page. `attribution.pages` in the gateway config turns each on
/// or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AttributionTab {
    Impact,
    Delivery,
    PullRequests,
    Repositories,
    Durability,
    MyWork,
    /// Design mockups on generated sample data.
    Concepts,
}

impl AttributionTab {
    /// The tabs `pages` turns on, in display order.
    #[must_use]
    pub fn enabled(pages: &crate::config::AttributionPagesConfig) -> Vec<Self> {
        [
            (pages.impact, Self::Impact),
            (pages.delivery, Self::Delivery),
            (pages.pull_requests, Self::PullRequests),
            (pages.repositories, Self::Repositories),
            (pages.durability, Self::Durability),
            (pages.my_work, Self::MyWork),
            (pages.concepts, Self::Concepts),
        ]
        .into_iter()
        .filter_map(|(on, tab)| on.then_some(tab))
        .collect()
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AuthSessionView {
    pub user: AuthSessionUserView,
    pub team_id: Option<String>,
    pub team_role: Option<String>,
    pub capabilities: AuthSessionCapabilitiesView,
    pub must_change_password: bool,
    pub permissions: AuthSessionPermissionsView,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AuthSessionPermissionsView {
    pub group: AdminPermissionGroup,
    pub pages: Vec<AdminPage>,
    pub actions: Vec<AdminAction>,
    pub default_page: Option<AdminPage>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AdminOnboardingActionView {
    PasswordInvite {
        invite_url: Option<String>,
        expires_at: Option<String>,
        can_resend: bool,
    },
    OidcSignIn {
        sign_in_url: String,
        provider_key: String,
        provider_label: String,
    },
    OauthSignIn {
        sign_in_url: String,
        provider_key: String,
        provider_label: String,
    },
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateUserRequest {
    pub name: String,
    pub email: String,
    pub auth_mode: String,
    pub global_role: String,
    pub team_id: Option<String>,
    pub team_role: Option<String>,
    pub oidc_provider_key: Option<String>,
    pub oauth_provider_key: Option<String>,
    #[serde(default)]
    pub tags: Vec<AdminEntityTagView>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateTeamRequest {
    pub name: String,
    pub admin_user_ids: Vec<String>,
    #[serde(default)]
    pub tags: Vec<AdminEntityTagView>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateTeamRequest {
    pub name: String,
    pub admin_user_ids: Vec<String>,
    pub tags: Option<Vec<AdminEntityTagView>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct AddTeamMembersRequest {
    pub user_ids: Vec<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateUserRequest {
    pub global_role: String,
    pub auth_mode: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_nullable_string")]
    pub team_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "deserialize_optional_nullable_string")]
    pub team_role: Option<Option<String>>,
    pub oidc_provider_key: Option<String>,
    pub oauth_provider_key: Option<String>,
    pub tags: Option<Vec<AdminEntityTagView>>,
}

#[derive(Deserialize, ToSchema)]
pub struct UpsertProviderCredentialRequest {
    pub token: String,
}

fn deserialize_optional_nullable_string<'de, D>(
    deserializer: D,
) -> Result<Option<Option<String>>, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<String>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct TransferTeamMemberRequest {
    pub destination_team_id: String,
    pub destination_role: String,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CreateUserResponse {
    PasswordInvite {
        user: AdminIdentityUserView,
        invite_url: String,
        expires_at: String,
    },
    OidcSignIn {
        user: AdminIdentityUserView,
        sign_in_url: String,
        provider_label: String,
    },
    OauthSignIn {
        user: AdminIdentityUserView,
        sign_in_url: String,
        provider_label: String,
    },
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IdentityActionStatus {
    pub status: &'static str,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PasswordInviteResponse {
    pub user_id: String,
    pub invite_url: String,
    pub expires_at: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct InvitationView {
    pub state: String,
    pub email: Option<String>,
    pub name: Option<String>,
    pub expires_at: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CompleteInvitationRequest {
    pub password: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PasswordLoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CompleteInvitationResponse {
    pub status: &'static str,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct OidcStartQuery {
    pub provider_key: String,
    pub login_hint: Option<String>,
    pub redirect_to: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct OidcCallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct OauthStartQuery {
    pub provider_key: String,
    pub login_hint: Option<String>,
    pub redirect_to: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct OauthCallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct SpendReportQuery {
    pub days: Option<u16>,
    pub owner_kind: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct FocusExportQuery {
    /// Inclusive UTC start date as YYYY-MM-DD. If present, end must also be supplied.
    pub start: Option<String>,
    /// Inclusive UTC end date as YYYY-MM-DD. If present, start must also be supplied.
    pub end: Option<String>,
    /// Convenience single-day export date as YYYY-MM-DD. Mutually exclusive with start/end.
    pub day: Option<String>,
    /// Admin-only owner filter: all, user, or service_account.
    pub owner_kind: Option<String>,
    /// Explicit export granularity. Only daily is supported in v1.
    pub granularity: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct FocusSelfExportQuery {
    /// Inclusive UTC start date as YYYY-MM-DD. If present, end must also be supplied.
    pub start: Option<String>,
    /// Inclusive UTC end date as YYYY-MM-DD. If present, start must also be supplied.
    pub end: Option<String>,
    /// Convenience single-day export date as YYYY-MM-DD. Mutually exclusive with start/end.
    pub day: Option<String>,
    /// Explicit export granularity. Only daily is supported in v1.
    pub granularity: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct LeaderboardQuery {
    #[param(value_type = ObservabilityRangeQueryValue, required = false)]
    pub range: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct HarnessUsageQuery {
    #[param(value_type = ObservabilityRangeQueryValue, required = false)]
    pub range: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub enum ObservabilityRangeQueryValue {
    #[serde(rename = "7d")]
    SevenDays,
    #[serde(rename = "31d")]
    ThirtyOneDays,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct BudgetAlertHistoryRequestQuery {
    pub page: Option<u32>,
    pub page_size: Option<u32>,
    pub owner_kind: Option<String>,
    pub channel: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SpendTotalsView {
    pub priced_cost_usd_10000: i64,
    pub priced_request_count: i64,
    pub unpriced_request_count: i64,
    pub usage_missing_request_count: i64,
    pub uncached_input_tokens: Option<i64>,
    pub cache_read_tokens: Option<i64>,
    pub cache_write_tokens: Option<i64>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SpendDailyPointView {
    pub day_start: String,
    pub priced_cost_usd_10000: i64,
    pub priced_request_count: i64,
    pub unpriced_request_count: i64,
    pub usage_missing_request_count: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SpendOwnerBreakdownView {
    pub owner_kind: String,
    pub owner_id: String,
    pub owner_name: String,
    pub priced_cost_usd_10000: i64,
    pub priced_request_count: i64,
    pub unpriced_request_count: i64,
    pub usage_missing_request_count: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SpendModelBreakdownView {
    pub model_key: String,
    pub priced_cost_usd_10000: i64,
    pub priced_request_count: i64,
    pub unpriced_request_count: i64,
    pub usage_missing_request_count: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SpendReportView {
    pub window_days: u16,
    pub owner_kind: String,
    pub window_start: String,
    pub window_end: String,
    pub totals: SpendTotalsView,
    pub daily: Vec<SpendDailyPointView>,
    pub owners: Vec<SpendOwnerBreakdownView>,
    pub models: Vec<SpendModelBreakdownView>,
    /// Daily token volumes for the heaviest owners by total tokens, zero-filled across the window.
    pub owner_token_series: Vec<SpendOwnerTokenSeriesView>,
    /// Daily token volumes for the heaviest models; the remainder is folded into one `is_other` series.
    pub model_token_series: Vec<SpendModelTokenSeriesView>,
}

/// One day of token volume. Cache buckets only cover events whose provider reported a cache split,
/// so `input_tokens` can exceed `uncached_input_tokens + cache_read_tokens + cache_write_tokens`.
#[derive(Debug, Clone, Default, Serialize, ToSchema)]
pub struct SpendTokenPointView {
    pub day_start: String,
    pub request_count: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub uncached_input_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_write_tokens: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SpendOwnerTokenSeriesView {
    pub owner_kind: String,
    pub owner_id: String,
    pub owner_name: String,
    pub points: Vec<SpendTokenPointView>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SpendModelTokenSeriesView {
    pub model_key: String,
    pub is_other: bool,
    pub points: Vec<SpendTokenPointView>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LeaderboardChartUserView {
    pub rank: u32,
    pub user_id: String,
    pub user_name: String,
    pub total_spend_usd_10000: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LeaderboardSeriesValueView {
    pub user_id: String,
    pub spend_usd_10000: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LeaderboardSeriesPointView {
    pub bucket_start: String,
    pub values: Vec<LeaderboardSeriesValueView>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LeaderboardHarnessView {
    pub key: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LeaderboardLeaderView {
    pub rank: u32,
    pub user_id: String,
    pub user_name: String,
    pub total_spend_usd_10000: i64,
    pub most_used_model: Option<String>,
    pub most_used_harness: Option<LeaderboardHarnessView>,
    pub total_requests: i64,
    pub tool_cardinality_averages: RequestToolCardinalityAveragesView,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LeaderboardView {
    pub range: String,
    pub bucket_hours: u8,
    pub window_start: String,
    pub window_end: String,
    pub chart_users: Vec<LeaderboardChartUserView>,
    pub series: Vec<LeaderboardSeriesPointView>,
    pub leaders: Vec<LeaderboardLeaderView>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct HarnessUsageChartHarnessView {
    pub rank: u32,
    pub agent_harness_key: String,
    pub agent_harness_label: String,
    pub total_requests: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct HarnessUsageSeriesValueView {
    pub agent_harness_key: String,
    pub request_count: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct HarnessUsageSeriesPointView {
    pub bucket_start: String,
    pub values: Vec<HarnessUsageSeriesValueView>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct HarnessUsageLeaderView {
    pub rank: u32,
    pub agent_harness_key: String,
    pub agent_harness_label: String,
    pub total_requests: i64,
    pub prompt_tokens: Option<i64>,
    pub completion_tokens: Option<i64>,
    pub total_tokens: Option<i64>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct HarnessUsageView {
    pub range: String,
    pub bucket_hours: u8,
    pub window_start: String,
    pub window_end: String,
    pub chart_harnesses: Vec<HarnessUsageChartHarnessView>,
    pub series: Vec<HarnessUsageSeriesPointView>,
    pub leaders: Vec<HarnessUsageLeaderView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BudgetSettingsView {
    pub cadence: String,
    pub amount_usd: String,
    pub amount_usd_10000: i64,
    pub hard_limit: bool,
    pub timezone: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BudgetSourceView {
    pub kind: String,
    pub key: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SpendBudgetUserView {
    pub user_id: String,
    pub name: String,
    pub email: String,
    pub team_id: Option<String>,
    pub team_name: Option<String>,
    pub budget: Option<BudgetSettingsView>,
    pub budget_source: Option<BudgetSourceView>,
    pub current_window_spend_usd_10000: i64,
    /// Temporary amount added to `budget` until `expires_at`. Enforcement uses
    /// `budget.amount_usd_10000 + active_increase.amount_usd_10000`.
    pub active_increase: Option<BudgetIncreaseView>,
    pub alert_email_ready: bool,
    pub alert_recipient_summary: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BudgetIncreaseView {
    pub budget_increase_id: String,
    pub amount_usd: String,
    pub amount_usd_10000: i64,
    pub starts_at: String,
    pub expires_at: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SpendBudgetUserModelView {
    pub budget_id: String,
    pub scope_key: String,
    pub user_id: String,
    pub model_id: Option<String>,
    pub upstream_model: Option<String>,
    pub budget: BudgetSettingsView,
    pub budget_source: BudgetSourceView,
    pub current_window_spend_usd_10000: i64,
    pub alert_email_ready: bool,
    pub alert_recipient_summary: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SpendBudgetServiceAccountView {
    pub service_account_id: String,
    pub service_account_name: String,
    pub service_account_key: String,
    pub team_id: String,
    pub team_name: String,
    pub team_key: String,
    pub budget: Option<BudgetSettingsView>,
    pub budget_source: Option<BudgetSourceView>,
    pub current_window_spend_usd_10000: i64,
    pub alert_email_ready: bool,
    pub alert_recipient_summary: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SpendBudgetsView {
    pub users: Vec<SpendBudgetUserView>,
    pub service_accounts: Vec<SpendBudgetServiceAccountView>,
    pub user_model_budgets: Vec<SpendBudgetUserModelView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BudgetAlertHistoryItemView {
    pub budget_alert_id: String,
    pub owner_kind: String,
    pub owner_id: String,
    pub owner_name: String,
    pub channel: String,
    pub delivery_status: String,
    pub recipient_summary: String,
    pub threshold_bps: i32,
    pub cadence: String,
    pub window_start: String,
    pub window_end: String,
    pub spend_before_usd_10000: i64,
    pub spend_after_usd_10000: i64,
    pub remaining_budget_usd_10000: i64,
    pub created_at: String,
    pub last_attempted_at: Option<String>,
    pub sent_at: Option<String>,
    pub failure_reason: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BudgetAlertHistoryView {
    pub items: Vec<BudgetAlertHistoryItemView>,
    pub page: u32,
    pub page_size: u32,
    pub total: u64,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(untagged)]
pub enum BudgetScopeView {
    User(BudgetUserScopeView),
    ServiceAccount(BudgetServiceAccountScopeView),
    UserModelByModel(BudgetUserModelByModelScopeView),
    UserModelByUpstreamModel(BudgetUserModelByUpstreamModelScopeView),
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(untagged)]
pub enum BudgetScopeRequest {
    User(BudgetUserScopeRequest),
    ServiceAccount(BudgetServiceAccountScopeRequest),
    UserModelByModel(BudgetUserModelByModelScopeRequest),
    UserModelByUpstreamModel(BudgetUserModelByUpstreamModelScopeRequest),
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BudgetUserScopeView {
    pub kind: BudgetUserScopeKind,
    pub user_id: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BudgetUserScopeRequest {
    pub kind: BudgetUserScopeKind,
    pub user_id: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BudgetServiceAccountScopeView {
    pub kind: BudgetServiceAccountScopeKind,
    pub service_account_id: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BudgetServiceAccountScopeRequest {
    pub kind: BudgetServiceAccountScopeKind,
    pub service_account_id: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BudgetUserModelByModelScopeView {
    pub kind: BudgetUserModelScopeKind,
    pub user_id: String,
    pub model_id: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BudgetUserModelByModelScopeRequest {
    pub kind: BudgetUserModelScopeKind,
    pub user_id: String,
    pub model_id: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BudgetUserModelByUpstreamModelScopeView {
    pub kind: BudgetUserModelScopeKind,
    pub user_id: String,
    pub upstream_model: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BudgetUserModelByUpstreamModelScopeRequest {
    pub kind: BudgetUserModelScopeKind,
    pub user_id: String,
    pub upstream_model: String,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BudgetUserScopeKind {
    User,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BudgetServiceAccountScopeKind {
    ServiceAccount,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BudgetUserModelScopeKind {
    UserModel,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct UpsertBudgetResultView {
    pub budget_id: String,
    pub scope: BudgetScopeView,
    pub scope_key: String,
    pub budget: BudgetSettingsView,
    pub budget_source: BudgetSourceView,
    pub current_window_spend_usd_10000: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DeactivateBudgetResultView {
    pub scope: BudgetScopeView,
    pub scope_key: String,
    pub deactivated: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpsertBudgetRequest {
    pub scope: BudgetScopeRequest,
    pub cadence: String,
    pub amount_usd: String,
    pub hard_limit: bool,
    pub timezone: Option<String>,
}

/// How long a budget increase lasts from the moment it is created.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BudgetIncreasePeriod {
    /// Until the first instant of the next calendar month (UTC).
    EndOfMonth,
    SevenDays,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateBudgetIncreaseRequest {
    pub user_id: String,
    /// Amount added to the base budget, at most three times the base amount.
    pub amount_usd: String,
    pub period: BudgetIncreasePeriod,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct CreateBudgetIncreaseResultView {
    pub user_id: String,
    pub budget_id: String,
    pub budget: BudgetSettingsView,
    pub increase: BudgetIncreaseView,
    pub effective_amount_usd_10000: i64,
    pub current_window_spend_usd_10000: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct DeactivateBudgetRequest {
    pub scope: BudgetScopeRequest,
}

#[derive(Debug, Deserialize, Default, IntoParams)]
pub struct RequestLogListQuery {
    pub page: Option<u32>,
    pub page_size: Option<u32>,
    pub request_id: Option<String>,
    pub model_key: Option<String>,
    pub provider_key: Option<String>,
    pub status_code: Option<i64>,
    pub user_id: Option<String>,
    pub team_id: Option<String>,
    pub service_account_id: Option<String>,
    pub service: Option<String>,
    pub component: Option<String>,
    pub env: Option<String>,
    pub tag_key: Option<String>,
    pub tag_value: Option<String>,
    /// Trimmed, case-insensitive substring search across the requested or resolved model key and
    /// the caller's user name or email.
    pub q: Option<String>,
    /// Only requests whose priced cost is strictly above this amount in US dollars, such as `2`
    /// or `0.05`. Unpriced requests never match.
    pub min_cost_usd: Option<String>,
}

#[derive(Debug, Deserialize, Default, IntoParams)]
pub struct McpToolInvocationListQuery {
    pub page: Option<u32>,
    pub page_size: Option<u32>,
    pub request_id: Option<String>,
    pub server_display_key: Option<String>,
    pub server_display_name: Option<String>,
    pub tool_display_key: Option<String>,
    pub tool_display_name: Option<String>,
    pub api_key_id: Option<String>,
    pub user_id: Option<String>,
    pub team_id: Option<String>,
    pub status: Option<String>,
    pub policy_result: Option<String>,
    pub occurred_at_start: Option<String>,
    pub occurred_at_end: Option<String>,
    /// MCP JSON-RPC method, such as `tools/call` or `resources/read`.
    pub mcp_method: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct McpToolInvocationPageView {
    pub items: Vec<McpToolInvocationSummaryView>,
    pub page: u32,
    pub page_size: u32,
    pub total: u64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct McpToolInvocationSummaryView {
    pub mcp_tool_invocation_id: String,
    pub request_log_id: Option<String>,
    pub request_id: String,
    pub api_key_id: Option<String>,
    pub user_id: Option<String>,
    pub team_id: Option<String>,
    pub owner_kind: String,
    pub server_id: Option<String>,
    pub server_display_key: String,
    pub server_display_name: String,
    pub tool_id: Option<String>,
    pub tool_display_key: String,
    pub tool_display_name: String,
    /// MCP JSON-RPC method this row records, such as `tools/call`,
    /// `resources/read`, or `prompts/get`. Unparseable requests use `invalid`.
    pub mcp_method: String,
    /// Served schema version of the tool a `tools/call` used; null otherwise.
    pub tool_schema_version: Option<i64>,
    pub status: String,
    pub policy_result: String,
    pub latency_ms: Option<i64>,
    pub error_code: Option<String>,
    pub has_payload: bool,
    pub arguments_payload_truncated: bool,
    pub result_payload_truncated: bool,
    pub arguments_payload_redacted: bool,
    pub result_payload_redacted: bool,
    #[schema(additional_properties = true)]
    pub metadata: Map<String, Value>,
    pub occurred_at: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct McpToolInvocationPayloadView {
    pub arguments_json: Value,
    pub result_json: Value,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct McpToolInvocationDetailView {
    pub invocation: McpToolInvocationSummaryView,
    pub payload: Option<McpToolInvocationPayloadView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RequestLogPageView {
    pub items: Vec<RequestLogSummaryView>,
    pub page: u32,
    pub page_size: u32,
    pub total: u64,
    /// True when `total` is a lower-bound cap (e.g. `10,000+`) rather than an exact count.
    pub total_capped: bool,
    /// True when at least one additional matching row exists beyond the current page.
    pub has_more: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RequestLogSummaryView {
    pub request_log_id: String,
    pub request_id: String,
    pub api_key_id: String,
    pub api_key_name: Option<String>,
    pub user_id: Option<String>,
    pub user_name: Option<String>,
    pub user_email: Option<String>,
    pub team_id: Option<String>,
    pub service_account_id: Option<String>,
    pub service_account_name: Option<String>,
    pub model_key: String,
    pub resolved_model_key: String,
    pub model_icon_key: Option<ModelIconKeyView>,
    pub provider_key: String,
    pub provider_icon_key: Option<ProviderIconKeyView>,
    pub status_code: Option<i64>,
    pub latency_ms: Option<i64>,
    pub prompt_tokens: Option<i64>,
    pub completion_tokens: Option<i64>,
    pub total_tokens: Option<i64>,
    /// Prompt tokens served from the provider cache, from the usage ledger.
    pub cache_read_tokens: Option<i64>,
    /// Computed request cost in USD scaled by 10,000, rounded half up from the ledger.
    /// Null when no usage was recorded or the request could not be priced.
    pub cost_usd_10000: Option<i64>,
    /// Computed request cost in USD nanos (one billionth of a dollar), from the ledger.
    /// Null when no usage was recorded or the request could not be priced.
    pub cost_usd_nanos: Option<i64>,
    /// The effective tier the request asked for: the route's forced tier, else the
    /// caller's. Null when neither set one.
    pub service_tier: Option<ServiceTierView>,
    /// The tier the provider reported serving. Null when the provider reported none.
    pub served_service_tier: Option<ServiceTierView>,
    pub error_code: Option<String>,
    pub has_payload: bool,
    pub request_payload_truncated: bool,
    pub response_payload_truncated: bool,
    pub payload_policy: RequestLogPayloadPolicyView,
    pub request_tags: RequestTagsView,
    pub tool_cardinality: RequestToolCardinalityView,
    pub agent_harness_key: String,
    pub agent_harness_label: String,
    #[schema(additional_properties = true)]
    pub metadata: Map<String, Value>,
    pub occurred_at: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RequestToolCardinalityView {
    pub referenced_mcp_server_count: Option<i64>,
    pub exposed_tool_count: Option<i64>,
    pub invoked_tool_count: Option<i64>,
    pub filtered_tool_count: Option<i64>,
    /// Tools declared in the request body's `tools` array: native client tools plus any MCP
    /// tools the client loaded. Null for requests logged before this was recorded.
    pub request_tool_count: Option<i64>,
    /// Distinct tool names the model called; `invoked_tool_count` counts every call. Null for
    /// requests logged before this was recorded.
    pub invoked_distinct_tool_count: Option<i64>,
    /// Calls among `invoked_tool_count` that target MCP tools: provider-run MCP calls and client
    /// tools named `mcp__<server>__<tool>`. Null for requests logged before this was recorded.
    pub invoked_mcp_tool_count: Option<i64>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct RequestToolCardinalityAveragesView {
    pub referenced_mcp_server_count: Option<f64>,
    pub exposed_tool_count: Option<f64>,
    pub invoked_tool_count: Option<f64>,
    pub filtered_tool_count: Option<f64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RequestLogPayloadPolicyView {
    pub capture_mode: RequestLogPayloadCaptureModeView,
    #[schema(minimum = 1)]
    pub request_max_bytes: u64,
    #[schema(minimum = 1)]
    pub response_max_bytes: u64,
    #[schema(minimum = 1)]
    pub stream_max_events: u64,
    pub version: String,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RequestLogPayloadCaptureModeView {
    Disabled,
    SummaryOnly,
    RedactedPayloads,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RequestTagsView {
    pub service: Option<String>,
    pub component: Option<String>,
    pub env: Option<String>,
    pub bespoke: Vec<RequestTagView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RequestTagView {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RequestLogDetailView {
    pub log: RequestLogSummaryView,
    pub user_agent_raw: Option<String>,
    pub payload: Option<RequestLogPayloadView>,
    pub attempts: Vec<RequestAttemptView>,
    pub mcp_token_overhead: Option<RequestMcpTokenOverheadView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RequestMcpTokenOverheadView {
    pub provider_family: String,
    pub model_or_encoding: String,
    pub exposed_tool_count: i64,
    pub estimated_definition_tokens: i64,
    pub estimated_result_tokens: Option<i64>,
    pub estimator_source: String,
    pub confidence: String,
    pub cache_hit_count: i64,
    pub cache_miss_count: i64,
    pub context_window_tokens: Option<i64>,
    pub context_window_percent_bps: Option<i64>,
    #[schema(additional_properties = true)]
    pub metadata: Map<String, Value>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RequestAttemptView {
    pub request_attempt_id: String,
    pub request_log_id: String,
    pub request_id: String,
    pub attempt_number: i64,
    pub route_id: String,
    pub provider_key: String,
    pub upstream_model: String,
    pub status: String,
    pub status_code: Option<i64>,
    pub error_code: Option<String>,
    pub error_detail: Option<String>,
    pub error_detail_truncated: bool,
    pub retryable: bool,
    pub terminal: bool,
    pub produced_final_response: bool,
    pub stream: bool,
    pub started_at: String,
    pub completed_at: Option<String>,
    pub latency_ms: Option<i64>,
    #[schema(additional_properties = true)]
    pub metadata: Map<String, Value>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct RequestLogPayloadView {
    pub request_json: Value,
    pub response_json: Value,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct AgentSessionListRequestQuery {
    pub page: Option<u32>,
    pub page_size: Option<u32>,
    pub user_id: Option<String>,
    pub team_id: Option<String>,
    pub service_account_id: Option<String>,
    pub harness_key: Option<String>,
    pub requested_model_key: Option<String>,
    pub operation: Option<String>,
    pub caller_class: Option<String>,
    pub gateway_outcome: Option<String>,
    pub score_maturity: Option<String>,
    pub minimum_coverage_percent: Option<u8>,
    pub session_source_id: Option<String>,
    pub session_source_hash: Option<String>,
    pub request_tag_key: Option<String>,
    pub request_tag_value: Option<String>,
    pub lifecycle: Option<String>,
    pub started_after: Option<String>,
    pub started_before: Option<String>,
    pub score_confidence: Option<String>,
    /// Trimmed, case-insensitive substring search across the requested model key and the
    /// session owner's user name or email.
    pub q: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentSessionSourceView {
    pub session_source_id: String,
    pub session_source_hash: String,
    pub adapter_namespace: String,
    pub adapter_version: String,
    pub source_provenance: String,
    pub harness_key: String,
    pub harness_label: String,
    pub first_seen_at: String,
    pub last_seen_at: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentSessionSummaryView {
    pub session_id: String,
    pub session_source_id: Option<String>,
    pub session_source_hash: Option<String>,
    pub ownership_scope_key: String,
    pub user_id: Option<String>,
    pub team_id: Option<String>,
    pub service_account_id: Option<String>,
    pub harness_key: Option<String>,
    pub harness_label: Option<String>,
    pub requested_model_key: String,
    pub model_icon_key: Option<ModelIconKeyView>,
    /// Provider of the session's most recent request that has a request log.
    pub provider_key: Option<String>,
    pub provider_icon_key: Option<ProviderIconKeyView>,
    pub user_name: Option<String>,
    pub user_email: Option<String>,
    pub service_account_name: Option<String>,
    pub operation: String,
    pub caller_class: String,
    pub session_source_observed: bool,
    pub lifecycle: String,
    pub boundary_confidence: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub request_count: u64,
    pub tool_call_count: Option<u32>,
    pub mcp_call_count: Option<u32>,
    pub efficiency_score: Option<u8>,
    pub score_confidence: Option<String>,
    pub score_maturity: Option<String>,
    pub gateway_outcome: Option<String>,
    pub telemetry_coverage_percent: Option<u8>,
    pub cohort_version: Option<String>,
    pub cohort_fallback_level: Option<u8>,
    pub cohort_sample_size: Option<usize>,
    pub calibration_approval_id: Option<String>,
    pub normalized_cost_usd: Option<f64>,
    /// Priced usage cost across the session's requests, in nano-dollars, read from the usage
    /// ledger. Unlike `normalized_cost_usd` it is live while the session is open, and leaves out
    /// unpriced requests rather than voiding the total. Null when no request is priced.
    pub cost_usd_nanos: Option<i64>,
    /// Requests the session links that have no priced usage, so `cost_usd_nanos` leaves them out.
    pub unpriced_request_count: u64,
    pub active_time_ms: Option<u64>,
    pub wall_time_ms: Option<u64>,
    pub report_schema_version: Option<String>,
    pub analyzer_version: Option<String>,
    pub score_policy_version: Option<String>,
    pub pricing_policy_version: Option<String>,
    pub limitations: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentSessionPageView {
    pub items: Vec<AgentSessionSummaryView>,
    pub page: u32,
    pub page_size: u32,
    pub total: u64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentSessionRequestView {
    pub request_id: String,
    pub request_log_id: Option<String>,
    pub usage_event_id: Option<String>,
    pub ordinal: i64,
    pub execution_id: Option<String>,
    pub parent_execution_id: Option<String>,
    pub correlation_confidence: String,
    pub limitation_codes: Vec<String>,
    pub occurred_at: String,
    pub completed_at: Option<String>,
    pub terminal_success: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentSuppliedToolFactView {
    pub name: String,
    pub server_key: Option<String>,
    pub token_estimate: u64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentSuppliedSkillFactView {
    pub name: String,
    pub description_token_estimate: Option<u64>,
    pub body_token_estimate: Option<u64>,
    pub resource_token_estimate: Option<u64>,
    pub used: bool,
    pub abandoned: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentFileInteractionFactView {
    pub opaque_file_id: String,
    pub operation: String,
    pub tool_name: Option<String>,
    pub succeeded: Option<bool>,
    pub error_signature: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentObservationFactsView {
    pub message_count: Option<u32>,
    pub prompt_bytes: Option<u64>,
    pub supplied_tool_count: Option<u32>,
    pub tool_schema_bytes: Option<u64>,
    pub tool_schema_token_estimate: Option<u64>,
    pub supplied_tools: Vec<AgentSuppliedToolFactView>,
    pub supplied_skills: Vec<AgentSuppliedSkillFactView>,
    pub file_interactions: Vec<AgentFileInteractionFactView>,
    pub reasoning_config_hash: Option<String>,
    pub cache_requested: Option<bool>,
    pub finish_reason: Option<String>,
    pub incomplete_reason: Option<String>,
    pub tool_name: Option<String>,
    pub tool_schema_hash: Option<String>,
    pub opaque_file_id: Option<String>,
    pub file_kind: Option<String>,
    pub result_bytes: Option<u64>,
    pub error_signature: Option<String>,
    pub attributes: Value,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentObservationView {
    pub observation_id: String,
    pub kind: String,
    pub source_request_id: String,
    pub parser_version: String,
    pub evidence: String,
    pub occurred_at: String,
    pub facts: AgentObservationFactsView,
    pub limitations: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentObservationCoverageView {
    pub request_metadata: bool,
    pub response_payload: bool,
    pub response_payload_truncated: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentSessionOutcomeView {
    pub state: String,
    pub factor_basis_points: u16,
    pub successful_requests: u32,
    pub determinate_requests: u32,
    pub incomplete_requests: u32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentSessionEfficiencyComponentsView {
    pub outcome: AgentSessionOutcomeView,
    pub cost_efficiency_basis_points: Option<u16>,
    pub active_time_efficiency_basis_points: Option<u16>,
    pub actual_cost_10000: Option<i64>,
    pub active_time_ms: i64,
    pub wall_time_ms: i64,
    pub summed_work_time_ms: i64,
    pub excluded_gap_time_ms: i64,
    pub overlap_savings_ms: i64,
    pub unknown_wait_time_ms: Option<i64>,
    pub cohort_version: Option<String>,
    pub cohort_fallback_level: Option<u8>,
    pub cohort_sample_size: usize,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentTelemetryCoverageView {
    pub outcome_percent: u8,
    pub cost_percent: u8,
    pub timing_percent: u8,
    pub payload_percent: u8,
    pub response_payload_count: u32,
    pub truncated_response_count: u32,
    pub cohort_percent: u8,
    pub overall_percent: u8,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentTokenAndCacheDiagnosticsView {
    pub fresh_input_tokens: Option<i64>,
    pub cache_read_tokens: Option<i64>,
    pub cache_creation_tokens: Option<i64>,
    pub total_input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    pub reasoning_tokens: Option<i64>,
    pub visible_output_tokens: Option<i64>,
    pub cache_creation_5m_tokens: Option<i64>,
    pub cache_creation_30m_tokens: Option<i64>,
    pub cache_creation_1h_tokens: Option<i64>,
    pub provider_total_tokens: Option<i64>,
    pub legacy_cost_10000: Option<i64>,
    pub normalized_cost_10000: Option<i64>,
    pub cache_read_cost_10000: Option<i64>,
    pub cache_creation_cost_10000: Option<i64>,
    pub uncached_input_cost_10000: Option<i64>,
    pub cache_savings_10000: Option<i64>,
    pub cache_savings_basis_points: Option<i32>,
    pub cache_read_write_ratio_basis_points: Option<i32>,
    pub cache_write_amplification_basis_points: Option<i32>,
    pub silent_cache_threshold_miss_requests: Option<u32>,
    pub provider_model_switches: u32,
    #[schema(deprecated)]
    pub cache_key_switches: u32,
    pub reasoning_config_switches: Option<u32>,
    pub pricing_policy_versions: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentContextDiagnosticsView {
    pub initial_prompt_tokens: Option<i64>,
    pub median_prompt_tokens: Option<i64>,
    pub p90_prompt_tokens: Option<i64>,
    pub maximum_prompt_tokens: Option<i64>,
    pub input_boundary_tokens: i64,
    pub reserved_output_tokens: i64,
    pub peak_input_utilization_basis_points: Option<i32>,
    pub requests_over_input_boundary: u32,
    pub repeated_requests_over_input_boundary: u32,
    pub score_penalty_points: u8,
    pub prompt_growth_per_turn: Option<i64>,
    pub prompt_growth_per_active_minute: Option<i64>,
    pub suspected_compactions: u32,
    pub suspected_context_resets: u32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentToolServerDiagnosticsView {
    pub server_key: String,
    pub exposed_tool_definitions: u32,
    pub invoked_tool_definitions: u32,
    pub invocation_count: u32,
    pub failed_count: u32,
    pub schema_token_estimate_per_request: u64,
    pub estimated_uncached_schema_cost_10000: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentToolAndChangeDiagnosticsView {
    pub supplied_tool_definitions: Option<u64>,
    pub supplied_tool_schema_bytes: Option<u64>,
    pub observed_tool_calls: u32,
    pub classified_tool_calls: u32,
    pub file_reads_suspected: u32,
    pub file_searches_suspected: u32,
    pub file_creates_suspected: u32,
    pub file_edits_suspected: u32,
    pub file_overwrites_suspected: u32,
    pub unique_opaque_files: u32,
    pub verification_results_classified: u32,
    pub rework_spans_suspected: u32,
    pub direct_mcp_calls: u32,
    pub direct_mcp_duration_ms: Option<i64>,
    pub tool_servers: Vec<AgentToolServerDiagnosticsView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentRequestAttemptView {
    pub request_id: String,
    pub attempt_number: i64,
    pub produced_final_response: bool,
    pub retryable: bool,
    pub status: String,
    pub status_code: Option<i64>,
    pub error_code: Option<String>,
    pub latency_ms: Option<i64>,
    pub provider_key: String,
    pub upstream_model: String,
    pub occurred_at_unix_ms: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentToolReliabilityItemView {
    pub server_key: Option<String>,
    pub tool_key: String,
    pub invocation_count: u32,
    pub failed_count: u32,
    pub truncated_result_count: u32,
    pub latency_ms: i64,
    pub post_error_input_tokens: Option<i64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentReliabilityDiagnosticsView {
    pub attempt_coverage_percent: u8,
    pub total_attempts: u32,
    pub wasted_attempts: u32,
    pub wasted_attempt_latency_ms: i64,
    pub wasted_attempt_cost_10000: Option<i64>,
    pub tool_invocations: u32,
    pub failed_tool_invocations: u32,
    pub truncated_tool_results: u32,
    pub attempts: Vec<AgentRequestAttemptView>,
    pub tools: Vec<AgentToolReliabilityItemView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentSkillDiagnosticItemView {
    pub name: String,
    pub available_request_count: u32,
    pub used_request_count: u32,
    pub abandoned_request_count: u32,
    pub description_token_estimate: Option<u64>,
    pub loaded_body_tokens: Option<u64>,
    pub loaded_resource_tokens: Option<u64>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentSkillDiagnosticsView {
    pub instrumented_request_count: u32,
    pub available_skill_count: Option<u32>,
    pub used_skill_count: Option<u32>,
    pub unused_skill_count: Option<u32>,
    pub description_tokens_per_request: Option<u64>,
    pub loaded_body_tokens: Option<u64>,
    pub loaded_resource_tokens: Option<u64>,
    pub items: Vec<AgentSkillDiagnosticItemView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentOutcomeDiagnosticsView {
    pub file_signal_coverage_percent: u8,
    pub cost_per_file_touched_10000: Option<i64>,
    pub cost_per_successful_session_10000: Option<i64>,
    pub rework_ratio_basis_points: Option<i32>,
    pub verification_rate_basis_points: Option<i32>,
    pub zero_outcome: Option<bool>,
    pub repeated_file_interactions_suspected: Option<u32>,
    pub files_with_repeated_interactions_suspected: Option<u32>,
    pub failed_file_interactions: Option<u32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentFinishReasonItemView {
    pub reason: String,
    pub count: u32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentFinishReasonDiagnosticsView {
    pub instrumented_request_count: u32,
    pub length_limited_requests: u32,
    pub items: Vec<AgentFinishReasonItemView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentAnalysisMetricPolicyView {
    pub token_metrics: bool,
    pub cache_metrics: bool,
    pub context_metrics: bool,
    pub tool_metrics: bool,
    pub skill_metrics: bool,
    pub reliability_metrics: bool,
    pub outcome_metrics: bool,
    pub finish_reason_metrics: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentSessionDiagnosticsView {
    pub token_and_cache: AgentTokenAndCacheDiagnosticsView,
    pub context: AgentContextDiagnosticsView,
    pub tools_and_changes: AgentToolAndChangeDiagnosticsView,
    pub skills: AgentSkillDiagnosticsView,
    pub reliability: AgentReliabilityDiagnosticsView,
    pub outcome: AgentOutcomeDiagnosticsView,
    pub finish_reasons: AgentFinishReasonDiagnosticsView,
    pub enabled_metrics: AgentAnalysisMetricPolicyView,
    pub semantic_verification_available: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentSessionEfficiencyReportView {
    pub report_schema_version: String,
    pub analyzer_version: String,
    pub score_policy_version: String,
    pub observation_parser_version: String,
    pub calibration_approval_id: Option<String>,
    pub configuration_version: String,
    pub maturity: String,
    pub confidence: String,
    pub gateway_outcome: String,
    pub score: Option<u8>,
    pub coverage: AgentTelemetryCoverageView,
    pub components: AgentSessionEfficiencyComponentsView,
    pub diagnostics: AgentSessionDiagnosticsView,
    pub limitations: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentSessionAnalysisIdentityView {
    pub analysis_id: String,
    pub input_watermark_at: String,
    pub observation_set_id: String,
    pub boundary_policy_version: String,
    pub observation_parser_version: String,
    pub pricing_policy_version: String,
    pub cohort_version: String,
    pub cohort_fallback_level: u8,
    pub cohort_sample_size: u64,
    pub cohort_snapshot_digest: String,
    pub analyzed_at: String,
    pub expires_at: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct AgentSessionDetailView {
    pub session: AgentSessionSummaryView,
    pub session_source: Option<AgentSessionSourceView>,
    pub requests: Vec<AgentSessionRequestView>,
    pub observations: Vec<AgentObservationView>,
    pub request_history_truncated: bool,
    pub observation_history_truncated: bool,
    pub analysis: Option<AgentSessionAnalysisIdentityView>,
    pub report: Option<AgentSessionEfficiencyReportView>,
    pub coverage: Option<AgentObservationCoverageView>,
}

#[derive(OpenApi)]
#[openapi(
    paths(
        crate::http::api_keys::list_api_keys,
        crate::http::api_keys::create_api_key,
        crate::http::api_keys::update_api_key,
        crate::http::api_keys::update_api_key_scopes,
        crate::http::api_keys::revoke_api_key,
        crate::http::api_keys::reveal_api_key_secret,
        crate::http::identity::list_identity_users,
        crate::http::identity::list_identity_teams,
        crate::http::identity::list_identity_directory_users,
        crate::http::identity::list_identity_directory_teams,
        crate::http::models::list_models,
        crate::http::models::list_model_options,
        crate::http::models::generate_model_client_configs,
        crate::http::models::refresh_model_pricing_catalog,
        crate::http::identity::create_identity_team,
        crate::http::identity::update_identity_team,
        crate::http::identity::add_identity_team_members,
        crate::http::identity::remove_identity_team_member,
        crate::http::identity::transfer_identity_team_member,
        crate::http::identity::list_identity_service_accounts,
        crate::http::identity::create_identity_service_account,
        crate::http::identity::update_identity_service_account,
        crate::http::identity::disable_identity_service_account,
        crate::http::identity::get_auth_session,
        crate::http::identity::login_with_password,
        crate::http::identity::logout_current_session,
        crate::http::identity::change_password,
        crate::http::identity::create_identity_user,
        crate::http::identity::update_identity_user,
        crate::http::provider_credentials::upsert_identity_user_provider_credential,
        crate::http::provider_credentials::delete_identity_user_provider_credential,
        crate::http::provider_credentials::list_my_provider_credentials,
        crate::http::provider_credentials::set_my_provider_credential,
        crate::http::identity::deactivate_identity_user,
        crate::http::identity::reactivate_identity_user,
        crate::http::identity::reset_identity_user_onboarding,
        crate::http::identity::regenerate_password_invite,
        crate::http::identity::validate_password_invitation,
        crate::http::identity::complete_password_invitation,
        crate::http::identity::list_public_oidc_providers,
        crate::http::identity::oidc_start,
        crate::http::identity::oidc_callback,
        crate::http::identity::list_public_oauth_providers,
        crate::http::identity::oauth_start,
        crate::http::identity::oauth_callback_github,
        crate::http::spend::get_spend_report,
        crate::http::attribution::ingest::get_my_attribution_ownership,
        crate::http::attribution::ingest::post_attribution_entries,
        crate::http::attribution::report::get_attribution_report,
        crate::http::review_agent::list_review_agent_repositories,
        crate::http::review_agent::create_review_agent_repository,
        crate::http::review_agent::get_review_agent_repository,
        crate::http::review_agent::update_review_agent_repository,
        crate::http::review_agent::disable_review_agent_repository,
        crate::http::review_agent::reactivate_review_agent_repository,
        crate::http::review_agent::list_review_agent_runs,
        crate::http::review_agent::render_review_agent_workflow,
        crate::http::review_agent::resolve_review_agent_action_config,
        crate::http::review_agent::start_review_agent_action_run,
        crate::http::review_agent::heartbeat_review_agent_action_run,
        crate::http::review_agent::complete_review_agent_action_run,
        crate::http::review_agent::fail_review_agent_action_run,
        crate::http::spend::get_admin_focus_export,
        crate::http::spend::get_my_focus_export,
        crate::http::profile::get_my_profile,
        crate::http::spend::list_spend_budgets,
        crate::http::spend::list_budget_alert_history,
        crate::http::spend::upsert_budget,
        crate::http::spend::deactivate_budget,
        crate::http::spend_budget_increases::create_budget_increase,
        crate::http::rate_limit_policies::list_rate_limit_policies,
        crate::http::rate_limit_policies::create_rate_limit_policy,
        crate::http::rate_limit_policies::update_rate_limit_policy,
        crate::http::rate_limit_policies::delete_rate_limit_policy,
        crate::http::observability::get_usage_leaderboard,
        crate::http::observability::get_harness_usage,
        crate::http::observability::agent_sessions::list_agent_sessions,
        crate::http::observability::agent_sessions::get_agent_session_detail,
        crate::http::observability::request_logs::list_request_logs,
        crate::http::observability::request_logs::get_request_log_detail,
        crate::http::batches::create_batch,
        crate::http::batches::list_batches,
        crate::http::batches::get_batch,
        crate::http::batches::get_batch_results,
        crate::http::batches::cancel_batch,
        crate::http::skills::get_skill_namespace,
        crate::http::skills::get_skill_limits,
        crate::http::skills::claim_skill_namespace,
        crate::http::skills::list_skills,
        crate::http::skills::create_skill,
        crate::http::skills::get_skill_by_name,
        crate::http::skills::get_skill,
        crate::http::skills::list_skill_versions,
        crate::http::skills::append_skill_version,
        crate::http::skills::get_skill_version,
        crate::http::skills::download_skill_archive,
        crate::http::skills::get_skill_file,
        crate::http::skills::set_skill_default_version,
        crate::http::observability::list_mcp_tool_invocations,
        crate::http::observability::get_mcp_tool_invocation_detail,
        crate::http::guardrails::evaluate_guardrail,
        crate::http::guardrails::get_guardrail_policies,
        crate::http::guardrails::list_guardrail_decisions,
        crate::http::audit::list_audit_logs,
        crate::http::audit::get_audit_log,
        crate::http::mcp_registry::get_mcp_connection_info,
        crate::http::mcp_registry::list_recommended_mcp_servers,
        crate::http::mcp_registry::list_mcp_servers,
        crate::http::mcp_registry::create_mcp_server,
        crate::http::mcp_registry::update_mcp_server,
        crate::http::mcp_registry::disable_mcp_server,
        crate::http::mcp_registry::enable_mcp_server,
        crate::http::mcp_registry::list_mcp_server_tools,
        crate::http::mcp_registry::refresh_mcp_server_discovery,
        crate::http::mcp_registry::transfer_mcp_server_ownership,
        crate::http::mcp_registry::discover_mcp_server_oauth,
        crate::http::mcp_registry::list_mcp_toolsets,
        crate::http::mcp_registry::create_mcp_toolset,
        crate::http::mcp_registry::update_mcp_toolset,
        crate::http::mcp_registry::disable_mcp_toolset,
        crate::http::mcp_registry::list_mcp_toolset_tools,
        crate::http::mcp_registry::replace_mcp_toolset_tools,
        crate::http::mcp_registry::list_mcp_grants,
        crate::http::mcp_registry::upsert_mcp_grant,
        crate::http::mcp_registry::revoke_mcp_grant,
        crate::http::mcp_registry::list_mcp_credential_bindings,
        crate::http::mcp_registry::upsert_mcp_credential_binding,
        crate::http::mcp_registry::revoke_mcp_credential_binding,
        crate::http::mcp_registry::preview_mcp_effective_access,
        crate::http::mcp_registry::set_mcp_tool_tags,
        crate::http::mcp_registry::set_mcp_tool_annotation_overrides,
        crate::http::mcp_registry::list_mcp_tag_rules,
        crate::http::mcp_registry::create_mcp_tag_rule,
        crate::http::mcp_registry::revoke_mcp_tag_rule,
        crate::http::mcp_registry::preview_mcp_tag_rule,
        crate::http::mcp_registry::list_mcp_tool_versions,
        crate::http::mcp_registry::approve_mcp_tool_version,
        crate::http::mcp_registry::reject_mcp_tool_version,
        crate::http::mcp_oauth::list_mcp_oauth_connections,
        crate::http::mcp_oauth::start_mcp_oauth_connection,
        crate::http::mcp_oauth::revoke_mcp_oauth_connection,
        crate::http::mcp_oauth::mcp_oauth_callback,
        crate::http::mcp_oauth::mcp_oauth_server_callback,
        crate::http::mcp_oauth::mcp_oauth_client_metadata_document,
        crate::http::mcp_client_oauth::get_oauth_authorization_request,
        crate::http::mcp_client_oauth::decide_oauth_authorization_request,
        crate::http::mcp_client_oauth::list_my_authorized_mcp_clients,
        crate::http::mcp_client_oauth::revoke_my_authorized_mcp_client,
        crate::http::mcp_client_oauth::admin_list_authorized_mcp_clients,
        crate::http::mcp_client_oauth::admin_revoke_authorized_mcp_clients
    ),
    components(schemas(ObservabilityRangeQueryValue)),
    modifiers(&AdminApiSecurity)
)]
pub struct AdminApiDoc;

struct AdminApiSecurity;

impl Modify for AdminApiSecurity {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Components::new);
        components.add_security_scheme(
            "session_cookie",
            SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new("ogw_session"))),
        );
        let mut gateway_api_key =
            utoipa::openapi::security::Http::new(utoipa::openapi::security::HttpAuthScheme::Bearer);
        gateway_api_key.bearer_format = Some("Gateway API key".to_string());
        components.add_security_scheme("gateway_api_key", SecurityScheme::Http(gateway_api_key));
    }
}

pub fn admin_openapi() -> utoipa::openapi::OpenApi {
    let mut openapi = AdminApiDoc::openapi();
    openapi.info.version = ADMIN_OPENAPI_DOCUMENT_VERSION.to_string();
    openapi
}

pub fn write_admin_openapi(path: &Path) -> anyhow::Result<()> {
    let mut document = serde_json::to_string_pretty(&admin_openapi())
        .context("failed serializing admin OpenAPI document")?;
    document.push('\n');

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).with_context(|| {
            format!(
                "failed creating OpenAPI output directory `{}`",
                parent.display()
            )
        })?;
    }

    fs::write(path, document).with_context(|| {
        format!(
            "failed writing admin OpenAPI document to `{}`",
            path.display()
        )
    })?;
    Ok(())
}

pub fn envelope<T>(data: T) -> Envelope<T> {
    Envelope {
        data,
        meta: ResponseMeta {
            generated_at: format_timestamp(OffsetDateTime::now_utc()),
        },
    }
}

pub fn format_timestamp(value: OffsetDateTime) -> String {
    value
        .format(&Rfc3339)
        .unwrap_or_else(|_| value.unix_timestamp().to_string())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{
        HarnessUsageLeaderView, LeaderboardHarnessView, LeaderboardLeaderView,
        RequestToolCardinalityAveragesView, UpdateUserRequest, admin_openapi,
    };

    #[test]
    fn openapi_document_version_is_release_agnostic() {
        let openapi = admin_openapi();

        assert_eq!(openapi.info.version, "0.0.0");
    }

    #[test]
    fn models_query_documents_optional_case_insensitive_search() {
        let document = serde_json::to_value(admin_openapi()).expect("serialize OpenAPI");
        let parameters = document["paths"]["/api/v1/admin/models"]["get"]["parameters"]
            .as_array()
            .expect("models query parameters");
        let query = parameters
            .iter()
            .find(|parameter| parameter["name"] == "q")
            .expect("q query parameter");

        assert_eq!(query["in"], "query");
        assert_eq!(query["required"], false);
        assert_eq!(query["schema"]["type"], json!(["string", "null"]));
        let description = query["description"]
            .as_str()
            .expect("search query description")
            .to_ascii_lowercase();
        assert!(description.contains("case-insensitive"));
        assert!(description.contains("trim"));
    }

    #[test]
    fn models_query_documents_optional_alias_filter_enabled_by_default() {
        let document = serde_json::to_value(admin_openapi()).expect("serialize OpenAPI");
        let parameters = document["paths"]["/api/v1/admin/models"]["get"]["parameters"]
            .as_array()
            .expect("models query parameters");
        let include_aliases = parameters
            .iter()
            .find(|parameter| parameter["name"] == "include_aliases")
            .expect("include_aliases query parameter");

        assert_eq!(include_aliases["in"], "query");
        assert_eq!(include_aliases["required"], false);
        assert_eq!(
            include_aliases["schema"]["type"],
            serde_json::json!(["boolean", "null"])
        );
        assert_eq!(include_aliases["schema"]["default"], true);
        assert!(
            include_aliases["description"]
                .as_str()
                .expect("alias filter description")
                .to_ascii_lowercase()
                .contains("alias")
        );
    }

    #[test]
    fn openapi_document_includes_live_admin_paths_and_envelopes() {
        let openapi = admin_openapi();
        let paths = openapi.paths.paths;
        let components = openapi.components.expect("components");

        assert!(paths.contains_key("/api/v1/admin/identity/users"));
        assert!(paths.contains_key("/api/v1/admin/models"));
        assert!(paths.contains_key("/api/v1/admin/models/pricing-catalog/refresh"));
        assert!(paths.contains_key("/api/v1/admin/spend/report"));
        assert!(paths.contains_key("/api/v1/admin/attribution/report"));
        assert!(paths.contains_key("/api/v1/attribution/entries"));
        assert!(paths.contains_key("/api/v1/me/ownership"));
        assert!(paths.contains_key("/api/v1/admin/observability/leaderboard"));
        assert!(paths.contains_key("/api/v1/admin/observability/request-logs/{request_log_id}"));
        assert!(paths.contains_key("/api/v1/admin/observability/agent-sessions/{session_id}"));
        assert!(paths.contains_key("/api/v1/admin/observability/mcp-invocations"));
        assert!(
            paths.contains_key(
                "/api/v1/admin/observability/mcp-invocations/{mcp_tool_invocation_id}"
            )
        );
        assert!(paths.contains_key("/api/v1/admin/mcp/connection-info"));
        assert!(paths.contains_key("/api/v1/admin/mcp/recommended-servers"));
        assert!(paths.contains_key("/api/v1/admin/mcp/servers"));
        assert!(paths.contains_key("/api/v1/admin/mcp/servers/{server_id}"));
        assert!(paths.contains_key("/api/v1/admin/mcp/servers/{server_id}/disable"));
        assert!(paths.contains_key("/api/v1/admin/mcp/servers/{server_id}/enable"));
        assert!(paths.contains_key("/api/v1/admin/mcp/servers/{server_id}/tools"));
        assert!(paths.contains_key("/api/v1/admin/mcp/servers/{server_id}/discovery-refresh"));
        assert!(paths.contains_key("/api/v1/admin/mcp/toolsets"));
        assert!(paths.contains_key("/api/v1/admin/mcp/toolsets/{toolset_id}"));
        assert!(paths.contains_key("/api/v1/admin/mcp/toolsets/{toolset_id}/disable"));
        let membership_path = paths
            .get("/api/v1/admin/mcp/toolsets/{toolset_id}/tools")
            .expect("tool set membership path");
        assert!(membership_path.get.is_some());
        assert!(membership_path.put.is_some());
        assert!(paths.contains_key("/api/v1/admin/mcp/grants"));
        assert!(paths.contains_key("/api/v1/admin/mcp/credential-bindings"));
        assert!(
            paths.contains_key("/api/v1/admin/mcp/credential-bindings/{credential_binding_id}")
        );
        assert!(paths.contains_key("/api/v1/admin/mcp/effective-access"));
        assert!(paths.contains_key("/api/v1/admin/mcp/servers/{server_id}/tools/{tool_id}/tags"));
        assert!(paths.contains_key(
            "/api/v1/admin/mcp/servers/{server_id}/tools/{tool_id}/annotation-overrides"
        ));
        assert!(paths.contains_key("/api/v1/admin/mcp/tag-rules"));
        assert!(paths.contains_key("/api/v1/admin/mcp/tag-rules/{rule_id}"));
        assert!(paths.contains_key("/api/v1/admin/mcp/tag-rules/preview"));
        assert!(
            paths.contains_key("/api/v1/admin/mcp/servers/{server_id}/tools/{tool_id}/versions")
        );
        assert!(paths.contains_key(
            "/api/v1/admin/mcp/servers/{server_id}/tools/{tool_id}/versions/{schema_version}/approve"
        ));
        assert!(paths.contains_key("/api/v1/mcp/oauth/connections"));
        assert!(paths.contains_key("/api/v1/mcp/servers/{server_id}/oauth/start"));
        assert!(paths.contains_key("/api/v1/mcp/servers/{server_id}/oauth/connection"));
        assert!(paths.contains_key("/api/v1/mcp/oauth/{provider_key}/callback"));
        assert!(paths.contains_key("/api/v1/auth/session"));
        assert!(paths.contains_key("/api/v1/auth/logout"));
        assert!(paths.contains_key("/api/v1/skills"));
        assert!(paths.contains_key("/api/v1/skills/namespace"));
        assert!(paths.contains_key("/api/v1/skills/limits"));
        assert!(paths.contains_key("/api/v1/skills/by-name/{namespace}/{name}"));
        assert!(paths.contains_key("/api/v1/skills/{skill_id}"));
        assert!(paths.contains_key("/api/v1/skills/{skill_id}/versions"));
        assert!(paths.contains_key("/api/v1/skills/{skill_id}/versions/{version}"));
        assert!(paths.contains_key("/api/v1/skills/{skill_id}/versions/{version}/archive"));
        assert!(paths.contains_key("/api/v1/skills/{skill_id}/versions/{version}/files"));
        assert!(paths.contains_key("/api/v1/skills/{skill_id}/default-version"));

        assert!(
            components
                .schemas
                .contains_key("Envelope_AdminIdentityPayload")
        );
        assert!(components.schemas.contains_key("Envelope_SpendReportView"));
        assert!(
            components
                .schemas
                .contains_key("Envelope_AttributionReportView")
        );
        assert!(components.schemas.contains_key("Envelope_LeaderboardView"));
        assert!(
            components
                .schemas
                .contains_key("Envelope_RequestLogDetailView")
        );
        assert!(
            components
                .schemas
                .contains_key("Envelope_McpToolInvocationDetailView")
        );
        assert!(components.schemas.contains_key("AdminModelAllowlistView"));
        assert!(
            components
                .schemas
                .contains_key("AdminModelRoutingPolicyView")
        );
        assert!(
            components
                .schemas
                .contains_key("AdminModelRoutingStrategyView")
        );
        assert!(
            components
                .schemas
                .contains_key("AdminModelSessionAffinityView")
        );
        assert!(components.schemas.contains_key("AdminModelRouteView"));
        assert!(components.schemas.contains_key("AdminModelView"));
    }

    #[test]
    fn skill_archives_use_a_binary_schema() {
        let document = serde_json::to_value(admin_openapi()).expect("OpenAPI JSON");
        let archive = &document["components"]["schemas"]["SkillArchiveBody"];
        assert_eq!(archive["type"], "string");
        assert_eq!(archive["format"], "binary");

        let upload = &document["paths"]["/api/v1/skills"]["post"]["requestBody"];
        assert_eq!(
            upload["content"]["application/zip"]["schema"]["$ref"],
            "#/components/schemas/SkillArchiveBody"
        );
    }

    #[test]
    fn observability_leader_views_serialize_the_live_contract() {
        let leaderboard = serde_json::to_value(LeaderboardLeaderView {
            rank: 1,
            user_id: "user-1".to_string(),
            user_name: "Ada".to_string(),
            total_spend_usd_10000: 12_500,
            most_used_model: Some("fast".to_string()),
            most_used_harness: Some(LeaderboardHarnessView {
                key: "opencode".to_string(),
                label: "Opencode".to_string(),
            }),
            total_requests: 7,
            tool_cardinality_averages: RequestToolCardinalityAveragesView {
                referenced_mcp_server_count: None,
                exposed_tool_count: Some(2.0),
                invoked_tool_count: Some(1.0),
                filtered_tool_count: None,
            },
        })
        .expect("serialize leaderboard leader");
        assert_eq!(
            leaderboard,
            json!({
                "rank": 1,
                "user_id": "user-1",
                "user_name": "Ada",
                "total_spend_usd_10000": 12_500,
                "most_used_model": "fast",
                "most_used_harness": {
                    "key": "opencode",
                    "label": "Opencode"
                },
                "total_requests": 7,
                "tool_cardinality_averages": {
                    "referenced_mcp_server_count": null,
                    "exposed_tool_count": 2.0,
                    "invoked_tool_count": 1.0,
                    "filtered_tool_count": null
                }
            })
        );

        let harness = serde_json::to_value(HarnessUsageLeaderView {
            rank: 2,
            agent_harness_key: "mastra".to_string(),
            agent_harness_label: "Mastra".to_string(),
            total_requests: 3,
            prompt_tokens: Some(120),
            completion_tokens: None,
            total_tokens: Some(180),
        })
        .expect("serialize harness usage leader");
        assert_eq!(
            harness,
            json!({
                "rank": 2,
                "agent_harness_key": "mastra",
                "agent_harness_label": "Mastra",
                "total_requests": 3,
                "prompt_tokens": 120,
                "completion_tokens": null,
                "total_tokens": 180
            })
        );
    }

    #[test]
    fn update_user_request_distinguishes_omitted_and_null_team_fields() {
        let omitted: UpdateUserRequest =
            serde_json::from_value(json!({ "global_role": "user" })).expect("request");
        assert_eq!(omitted.team_id, None);
        assert_eq!(omitted.team_role, None);

        let cleared: UpdateUserRequest = serde_json::from_value(json!({
            "global_role": "user",
            "team_id": null,
            "team_role": null
        }))
        .expect("request");
        assert_eq!(cleared.team_id, Some(None));
        assert_eq!(cleared.team_role, Some(None));

        let assigned: UpdateUserRequest = serde_json::from_value(json!({
            "global_role": "user",
            "team_id": "team_1",
            "team_role": "admin"
        }))
        .expect("request");
        assert_eq!(assigned.team_id, Some(Some("team_1".to_string())));
        assert_eq!(assigned.team_role, Some(Some("admin".to_string())));
    }
}
