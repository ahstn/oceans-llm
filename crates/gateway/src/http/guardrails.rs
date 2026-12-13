use std::collections::BTreeMap;

use axum::{
    Json,
    extract::{Query, State},
    http::HeaderMap,
};
use gateway_core::{
    GuardrailDecisionEventRecord, GuardrailDecisionQuery, GuardrailDecisionRepository,
    MAX_GUARDRAIL_DECISION_PAGE_SIZE,
};
use gateway_guardrails::{
    DecisionAction, DecisionId, EffectivePolicy, EvaluationInput, EvaluationPayload,
    FailureDisposition, GuardPhase, GuardrailConfig, ManagedCheckKind, PackRegistry,
    PolicyOverride, PolicyResolver, PolicyTarget, StreamRelease,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use utoipa::ToSchema;

use crate::http::{
    admin_auth::require_platform_admin,
    admin_contract::{Envelope, envelope},
    error::AppError,
    guardrail_events::record_guardrail_evaluation,
    state::AppState,
};

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct GuardEvaluationRequest {
    pub tool_name: String,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub arguments: Option<Value>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GuardEvaluationResponse {
    pub decision_id: String,
    pub action: String,
    pub allowed: bool,
    pub matched_rule: Option<MatchedRuleResponse>,
    pub reason_code: Option<String>,
    pub failure_disposition: Option<String>,
    pub transformed: bool,
    pub output_command: Option<String>,
    pub output_arguments: Option<Value>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct MatchedRuleResponse {
    pub pack_id: String,
    pub rule_id: String,
    pub matched_field: String,
    pub description: String,
    pub safer_action: String,
}

#[utoipa::path(
    post,
    path = "/api/v1/guardrails/evaluate",
    request_body = GuardEvaluationRequest,
    responses(
        (status = 200, description = "Guardrail decision", body = GuardEvaluationResponse),
        (status = 401, description = "Missing or invalid API key"),
        (status = 400, description = "Invalid evaluation request")
    ),
    security(("gateway_api_key" = [])),
    tag = "Guardrails"
)]
pub async fn evaluate_guardrail(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<GuardEvaluationRequest>,
) -> Result<Json<GuardEvaluationResponse>, AppError> {
    let authorization = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok());
    // Harness hooks call this with the key they use for model traffic.
    let _auth = state
        .service
        .authenticate_for_scope(authorization, gateway_core::SCOPE_INFERENCE)
        .await?;

    let payload = match (request.command, request.arguments) {
        (Some(command), None) => EvaluationPayload::ShellCommand { command },
        (None, Some(arguments)) => EvaluationPayload::ToolCall {
            name: request.tool_name,
            arguments,
        },
        (Some(_), Some(_)) => {
            return Err(AppError(gateway_core::GatewayError::InvalidRequest(
                "guard evaluation accepts either command or arguments, not both".to_string(),
            )));
        }
        (None, None) => {
            return Err(AppError(gateway_core::GatewayError::InvalidRequest(
                "guard evaluation requires command or arguments".to_string(),
            )));
        }
    };
    let policy = PolicyResolver::new(&state.guardrail_config).resolve(PolicyTarget::Global);
    let evaluation = state
        .guardrail_engine
        .evaluate(
            &policy,
            &state.guardrail_config,
            EvaluationInput::new(GuardPhase::HarnessPreTool, payload),
        )
        .await;
    record_guardrail_evaluation(&state, None, None, &evaluation).await;
    let relevant = evaluation
        .decisions
        .iter()
        .rev()
        .find(|decision| decision.action != DecisionAction::Allow)
        .or_else(|| evaluation.decisions.last());
    let matched_rule = relevant
        .and_then(|decision| decision.matched_rule.as_ref())
        .map(|matched| MatchedRuleResponse {
            pack_id: matched.pack_id.clone(),
            rule_id: matched.rule_id.clone(),
            matched_field: matched.matched_field.clone(),
            description: matched.description.clone(),
            safer_action: matched.safer_action.clone(),
        });

    let (output_command, output_arguments) = match &evaluation.output {
        EvaluationPayload::ShellCommand { command } => (Some(command.clone()), None),
        EvaluationPayload::ToolCall { arguments, .. } => (None, Some(arguments.clone())),
        _ => (None, None),
    };
    Ok(Json(GuardEvaluationResponse {
        decision_id: relevant
            .map(|decision| decision.decision_id.to_string())
            .unwrap_or_else(|| DecisionId::new().to_string()),
        action: action_name(evaluation.action).to_string(),
        allowed: !evaluation.denied(),
        matched_rule,
        reason_code: relevant.map(|decision| decision.reason_code.to_string()),
        failure_disposition: relevant
            .and_then(|decision| decision.failure_disposition)
            .map(failure_disposition_name)
            .map(str::to_string),
        transformed: evaluation
            .decisions
            .iter()
            .any(|decision| decision.transformed),
        output_command,
        output_arguments,
    }))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GuardrailPoliciesView {
    pub default: EffectiveGuardrailPolicyView,
    pub model_routes: BTreeMap<String, EffectiveGuardrailPolicyView>,
    pub mcp_servers: BTreeMap<String, EffectiveGuardrailPolicyView>,
    pub managed_checks: Vec<ManagedCheckView>,
    pub built_in_packs: Vec<BuiltInPackView>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct EffectiveGuardrailPolicyView {
    pub enabled: bool,
    pub mode: String,
    pub packs: Vec<String>,
    pub managed_checks: Vec<String>,
    pub stream_buffer_bytes: usize,
    pub stream_buffer_timeout_ms: u64,
    pub secret_redaction: SecretRedactionView,
    /// When streamed model output reaches the client under this policy. Set for
    /// the default, which every model route without an override uses, and for
    /// model-route overrides; null for MCP servers, which do not stream output.
    pub stream_release: Option<StreamReleaseView>,
    pub scope: String,
    /// Settings this scope's override sets itself, named as in `gateway.yaml`
    /// (`mode`, `secret_redaction.enabled`). Empty for the default policy; the
    /// rest are inherited from it, even where the values happen to match.
    pub overridden_fields: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum StreamReleaseView {
    /// Guardrails are off, so chunks pass through uninspected.
    Live,
    /// Chunks pass through as they arrive; checks on a bounded copy after
    /// delivery can record matches but cannot stop or change the output.
    LiveAudited,
    /// Chunks are held until output checks finish, because deny mode or a
    /// managed output check can block or rewrite them.
    Buffered,
}

impl From<StreamRelease> for StreamReleaseView {
    fn from(release: StreamRelease) -> Self {
        match release {
            StreamRelease::Live => Self::Live,
            StreamRelease::LiveAudited => Self::LiveAudited,
            StreamRelease::Buffered => Self::Buffered,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SecretRedactionView {
    pub enabled: bool,
    pub tiers: Vec<String>,
    pub disabled_rules: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ManagedCheckView {
    pub name: String,
    pub kind: String,
    pub phases: Vec<String>,
    pub timeout_ms: u64,
    pub failure_disposition: String,
    pub max_content_bytes: usize,
    pub resource: String,
    pub prompt_resource: Option<String>,
    pub response_resource: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BuiltInPackView {
    pub id: String,
    pub version: String,
}

#[derive(Debug, Deserialize, utoipa::IntoParams)]
pub struct GuardrailDecisionListQuery {
    pub page: Option<u32>,
    pub page_size: Option<u32>,
    pub request_id: Option<String>,
    pub phase: Option<String>,
    pub action: Option<String>,
    pub evaluator: Option<String>,
    pub occurred_at_start: Option<String>,
    pub occurred_at_end: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GuardrailDecisionPageView {
    pub items: Vec<GuardrailDecisionView>,
    pub page: u32,
    pub page_size: u32,
    pub total: u64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GuardrailDecisionView {
    pub decision_id: String,
    pub request_id: Option<String>,
    pub mcp_tool_invocation_id: Option<String>,
    pub phase: String,
    pub effective_scope: String,
    pub evaluator: String,
    pub managed_service: Option<String>,
    pub pack_id: Option<String>,
    pub rule_id: Option<String>,
    pub action: String,
    pub reason_code: String,
    pub latency_micros: i64,
    pub failure_disposition: Option<String>,
    pub transformed: bool,
    pub content_hash: String,
    pub occurred_at: String,
}

#[utoipa::path(
    get,
    path = "/api/v1/admin/guardrails/policies",
    responses((status = 200, body = Envelope<GuardrailPoliciesView>)),
    security(("session_cookie" = [])),
    tag = "Guardrails"
)]
pub async fn get_guardrail_policies(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Envelope<GuardrailPoliciesView>>, AppError> {
    require_platform_admin(&state, &headers).await?;
    Ok(Json(envelope(policies_view(&state.guardrail_config))))
}

fn policies_view(config: &GuardrailConfig) -> GuardrailPoliciesView {
    let resolver = PolicyResolver::new(config);
    let model_policy_view = |target, policy_override| {
        let policy = resolver.resolve(target);
        let release = policy.stream_release(&config.managed_checks);
        policy_view(policy, policy_override, Some(release.into()))
    };
    let model_routes = config
        .model_routes
        .iter()
        .map(|(route, policy_override)| {
            (
                route.clone(),
                model_policy_view(PolicyTarget::ModelRoute(route), Some(policy_override)),
            )
        })
        .collect();
    let mcp_servers = config
        .mcp_servers
        .iter()
        .map(|(server, policy_override)| {
            (
                server.clone(),
                policy_view(
                    resolver.resolve(PolicyTarget::McpServer(server)),
                    Some(policy_override),
                    None,
                ),
            )
        })
        .collect();
    let managed_checks = config
        .managed_checks
        .iter()
        .map(|(name, check)| {
            let (kind, resource, prompt_resource, response_resource) = match check.kind {
                ManagedCheckKind::AmazonBedrock => (
                    "amazon_bedrock",
                    check
                        .bedrock
                        .as_ref()
                        .map(|config| config.guardrail_identifier.clone())
                        .unwrap_or_default(),
                    None,
                    None,
                ),
                ManagedCheckKind::GoogleModelArmor => {
                    let config = check.model_armor.as_ref();
                    (
                        "google_model_armor",
                        String::new(),
                        config.and_then(|config| config.prompt_template.clone()),
                        config.and_then(|config| config.response_template.clone()),
                    )
                }
            };
            ManagedCheckView {
                name: name.clone(),
                kind: kind.to_string(),
                phases: check
                    .phases
                    .iter()
                    .copied()
                    .map(phase_name)
                    .map(str::to_string)
                    .collect(),
                timeout_ms: check.timeout_ms,
                failure_disposition: failure_disposition_name(check.failure_disposition)
                    .to_string(),
                max_content_bytes: check.max_content_bytes,
                resource,
                prompt_resource,
                response_resource,
            }
        })
        .collect();
    let built_in_packs = PackRegistry::built_in()
        .into_iter()
        .map(|pack| BuiltInPackView {
            id: pack.id.to_string(),
            version: pack.version.to_string(),
        })
        .collect();
    GuardrailPoliciesView {
        default: model_policy_view(PolicyTarget::Global, None),
        model_routes,
        mcp_servers,
        managed_checks,
        built_in_packs,
    }
}

#[utoipa::path(
    get,
    path = "/api/v1/admin/guardrails/decisions",
    params(GuardrailDecisionListQuery),
    responses((status = 200, body = Envelope<GuardrailDecisionPageView>)),
    security(("session_cookie" = [])),
    tag = "Guardrails"
)]
pub async fn list_guardrail_decisions(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<GuardrailDecisionListQuery>,
) -> Result<Json<Envelope<GuardrailDecisionPageView>>, AppError> {
    require_platform_admin(&state, &headers).await?;
    let page = state
        .store
        .list_guardrail_decisions(&GuardrailDecisionQuery {
            page: query.page.unwrap_or(1).max(1),
            page_size: query
                .page_size
                .unwrap_or(50)
                .clamp(1, MAX_GUARDRAIL_DECISION_PAGE_SIZE),
            request_id: non_empty(query.request_id),
            phase: non_empty(query.phase),
            action: non_empty(query.action),
            evaluator: non_empty(query.evaluator),
            occurred_at_start: parse_timestamp(query.occurred_at_start.as_deref())?,
            occurred_at_end: parse_timestamp(query.occurred_at_end.as_deref())?,
        })
        .await?;
    Ok(Json(envelope(GuardrailDecisionPageView {
        items: page.items.into_iter().map(decision_view).collect(),
        page: page.page,
        page_size: page.page_size,
        total: page.total,
    })))
}

fn policy_view(
    policy: EffectivePolicy,
    policy_override: Option<&PolicyOverride>,
    stream_release: Option<StreamReleaseView>,
) -> EffectiveGuardrailPolicyView {
    EffectiveGuardrailPolicyView {
        overridden_fields: policy_override.map(overridden_fields).unwrap_or_default(),
        stream_release,
        enabled: policy.enabled,
        mode: match policy.mode {
            gateway_guardrails::PolicyMode::Audit => "audit",
            gateway_guardrails::PolicyMode::Deny => "deny",
        }
        .to_string(),
        packs: policy
            .packs
            .into_iter()
            .map(|pack| pack.to_string())
            .collect(),
        managed_checks: policy.managed_checks,
        stream_buffer_bytes: policy.stream_buffer_bytes,
        stream_buffer_timeout_ms: policy.stream_buffer_timeout_ms,
        secret_redaction: SecretRedactionView {
            enabled: policy.secret_redaction.enabled,
            tiers: policy
                .secret_redaction
                .tiers
                .into_iter()
                .map(|tier| {
                    match tier {
                        gateway_guardrails::SecretTier::ProviderTokens => "provider_tokens",
                        gateway_guardrails::SecretTier::Credentials => "credentials",
                        gateway_guardrails::SecretTier::Generic => "generic",
                    }
                    .to_string()
                })
                .collect(),
            disabled_rules: policy.secret_redaction.disabled_rules.into_iter().collect(),
        },
        scope: match policy.scope {
            gateway_guardrails::EffectiveScope::Global => "global".to_string(),
            gateway_guardrails::EffectiveScope::ModelRoute(route) => {
                format!("model_route:{route}")
            }
            gateway_guardrails::EffectiveScope::McpServer(server) => {
                format!("mcp_server:{server}")
            }
        },
    }
}

fn overridden_fields(policy: &PolicyOverride) -> Vec<String> {
    let redaction = &policy.secret_redaction;
    [
        ("enabled", policy.enabled.is_some()),
        ("mode", policy.mode.is_some()),
        ("packs", policy.packs.is_some()),
        ("managed_checks", policy.managed_checks.is_some()),
        ("stream_buffer_bytes", policy.stream_buffer_bytes.is_some()),
        (
            "stream_buffer_timeout_ms",
            policy.stream_buffer_timeout_ms.is_some(),
        ),
        ("secret_redaction.enabled", redaction.enabled.is_some()),
        ("secret_redaction.tiers", redaction.tiers.is_some()),
        (
            "secret_redaction.disabled_rules",
            redaction.disabled_rules.is_some(),
        ),
    ]
    .into_iter()
    .filter(|(_, set)| *set)
    .map(|(field, _)| field.to_string())
    .collect()
}

fn decision_view(record: GuardrailDecisionEventRecord) -> GuardrailDecisionView {
    GuardrailDecisionView {
        decision_id: record.decision_id.to_string(),
        request_id: record.request_id,
        mcp_tool_invocation_id: record.mcp_tool_invocation_id.map(|value| value.to_string()),
        phase: record.phase,
        effective_scope: record.effective_scope,
        evaluator: record.evaluator,
        managed_service: record.managed_service,
        pack_id: record.pack_id,
        rule_id: record.rule_id,
        action: record.action,
        reason_code: record.reason_code,
        latency_micros: record.latency_micros,
        failure_disposition: record.failure_disposition,
        transformed: record.transformed,
        content_hash: record.content_hash,
        occurred_at: record
            .occurred_at
            .format(&Rfc3339)
            .unwrap_or_else(|_| record.occurred_at.to_string()),
    }
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.trim().is_empty())
}

fn parse_timestamp(value: Option<&str>) -> Result<Option<OffsetDateTime>, AppError> {
    value
        .filter(|value| !value.trim().is_empty())
        .map(|value| {
            OffsetDateTime::parse(value, &Rfc3339).map_err(|error| {
                AppError(gateway_core::GatewayError::InvalidRequest(format!(
                    "invalid guardrail timestamp `{value}`: {error}"
                )))
            })
        })
        .transpose()
}

fn phase_name(phase: GuardPhase) -> &'static str {
    match phase {
        GuardPhase::Prompt => "prompt",
        GuardPhase::ModelResponse => "model_response",
        GuardPhase::GeneratedToolCall => "generated_tool_call",
        GuardPhase::McpCall => "mcp_call",
        GuardPhase::McpResult => "mcp_result",
        GuardPhase::HarnessPreTool => "harness_pre_tool",
    }
}

fn action_name(action: DecisionAction) -> &'static str {
    match action {
        DecisionAction::Allow => "allow",
        DecisionAction::Audit => "audit",
        DecisionAction::Deny => "deny",
        DecisionAction::Transformed => "transformed",
    }
}

fn failure_disposition_name(disposition: FailureDisposition) -> &'static str {
    match disposition {
        FailureDisposition::FailOpen => "fail_open",
        FailureDisposition::FailClosed => "fail_closed",
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use gateway_guardrails::{
        FailureDisposition, GuardPhase, GuardrailConfig, ManagedCheckConfig, ManagedCheckKind,
        PolicyConfig, PolicyMode, PolicyOverride, SecretRedactionOverride,
    };

    use super::StreamReleaseView;

    #[test]
    fn policies_report_when_each_model_scope_releases_streamed_output() {
        let response_check = ManagedCheckConfig {
            kind: ManagedCheckKind::AmazonBedrock,
            phases: BTreeSet::from([GuardPhase::ModelResponse]),
            timeout_ms: 100,
            failure_disposition: FailureDisposition::FailOpen,
            max_content_bytes: 100,
            bedrock: None,
            model_armor: None,
        };
        let config = GuardrailConfig {
            default: PolicyConfig {
                enabled: true,
                ..PolicyConfig::default()
            },
            managed_checks: BTreeMap::from([("armor".into(), response_check)]),
            model_routes: BTreeMap::from([
                (
                    "checked".into(),
                    PolicyOverride {
                        managed_checks: Some(vec!["armor".into()]),
                        ..PolicyOverride::default()
                    },
                ),
                (
                    "strict".into(),
                    PolicyOverride {
                        mode: Some(PolicyMode::Deny),
                        ..PolicyOverride::default()
                    },
                ),
                (
                    "off".into(),
                    PolicyOverride {
                        enabled: Some(false),
                        ..PolicyOverride::default()
                    },
                ),
            ]),
            mcp_servers: BTreeMap::from([(
                "notion".into(),
                PolicyOverride {
                    mode: Some(PolicyMode::Deny),
                    ..PolicyOverride::default()
                },
            )]),
        };

        let view = super::policies_view(&config);

        assert_eq!(
            view.default.stream_release,
            Some(StreamReleaseView::LiveAudited)
        );
        let release = |route: &str| view.model_routes[route].stream_release;
        assert_eq!(release("checked"), Some(StreamReleaseView::Buffered));
        assert_eq!(release("strict"), Some(StreamReleaseView::Buffered));
        assert_eq!(release("off"), Some(StreamReleaseView::Live));
        assert_eq!(view.mcp_servers["notion"].stream_release, None);
        assert_eq!(
            serde_json::to_value(&view.default).unwrap()["stream_release"],
            "live_audited"
        );
    }

    #[test]
    fn overridden_fields_name_only_what_the_override_sets() {
        // Values equal to the default still count: presence is what makes a field explicit.
        let policy = PolicyOverride {
            enabled: Some(true),
            secret_redaction: SecretRedactionOverride {
                enabled: Some(false),
                ..Default::default()
            },
            ..Default::default()
        };

        assert_eq!(
            super::overridden_fields(&policy),
            ["enabled", "secret_redaction.enabled"]
        );
        assert!(super::overridden_fields(&PolicyOverride::default()).is_empty());
    }
}
