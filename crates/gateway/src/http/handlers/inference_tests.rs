use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::{Extension, body::to_bytes, extract::State, http::HeaderMap, response::Response};
use gateway_core::{
    BudgetCadence, BudgetRepository, BudgetScope, BudgetSettings, CoreChatRequest,
    CoreEmbeddingsRequest, CoreResponsesRequest, ImagesRequest, Money4, ProviderCapabilities,
    ProviderClient, ProviderError, ProviderRequestContext, ProviderStream, RequestAttemptStatus,
    RequestLogDetail, RequestLogQuery,
};
use serde_json::{Value, json};
use tower_http::request_id::RequestId;

use super::{
    AppError, messages::v1_messages_inner, v1_chat_completions, v1_decisions, v1_embeddings,
    v1_images, v1_responses,
};
use crate::http::{
    request_body::TracedJson,
    state::AppState,
    test_support::{app_state, seed_stream_cancellation_test},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Endpoint {
    Chat,
    Responses,
    Messages,
    Embeddings,
    Images,
    Decisions,
}

impl Endpoint {
    async fn call(self, state: AppState, stream: bool) -> Result<Response, AppError> {
        let mut headers = HeaderMap::new();
        headers.insert(
            "authorization",
            "Bearer gwk_streamtest.cancel-secret".parse().unwrap(),
        );
        let request_id = Some(Extension(RequestId::new("inference-test".parse().unwrap())));
        let auth = super::InferenceAuth(
            state
                .service
                .authenticate(Some("Bearer gwk_streamtest.cancel-secret"))
                .await
                .unwrap(),
        );
        match self {
            Self::Chat => {
                let request = serde_json::from_value(json!({
                    "model": "fast", "messages": [{"role": "user", "content": "hello"}],
                    "stream": stream,
                }))
                .unwrap();
                v1_chat_completions(
                    State(state),
                    request_id,
                    headers,
                    Default::default(),
                    auth,
                    TracedJson(request),
                )
                .await
            }
            Self::Responses => {
                let request = serde_json::from_value(json!({
                    "model": "fast", "input": "hello", "stream": stream,
                }))
                .unwrap();
                v1_responses(
                    State(state),
                    request_id,
                    headers,
                    Default::default(),
                    auth,
                    TracedJson(request),
                )
                .await
            }
            Self::Messages => {
                let request = serde_json::from_value(json!({
                    "model": "fast", "max_tokens": 16, "stream": stream,
                    "messages": [{"role": "user", "content": "hello"}],
                }))
                .unwrap();
                v1_messages_inner(
                    state,
                    request_id,
                    headers,
                    Default::default(),
                    auth.0,
                    request,
                )
                .await
            }
            Self::Embeddings => {
                let request = serde_json::from_value(json!({
                    "model": "fast", "input": "hello",
                }))
                .unwrap();
                v1_embeddings(
                    State(state),
                    request_id,
                    headers,
                    Default::default(),
                    auth,
                    TracedJson(request),
                )
                .await
            }
            Self::Images => {
                let request = serde_json::from_value(json!({
                    "model": "fast", "prompt": "hello",
                }))
                .unwrap();
                v1_images(
                    State(state),
                    request_id,
                    headers,
                    Default::default(),
                    auth,
                    TracedJson(request),
                )
                .await
            }
            Self::Decisions => {
                let request = serde_json::from_value(json!({
                    "model": "fast", "state": {"ticket": "hello"},
                    "questions": {"urgent": {"type": "noul", "instructions": "Is it urgent?"}},
                }))
                .unwrap();
                v1_decisions(
                    State(state),
                    request_id,
                    headers,
                    Default::default(),
                    auth,
                    TracedJson(request),
                )
                .await
            }
        }
    }
}

#[derive(Default)]
struct RecordingProvider {
    calls: Mutex<Vec<(Endpoint, bool)>>,
    chat_protocols: Mutex<Vec<gateway_core::ChatRequestProtocol>>,
    native_messages: bool,
    truncate_native_stream: bool,
    chat_stream: Mutex<Option<ProviderStream>>,
}

#[async_trait]
impl ProviderClient for RecordingProvider {
    fn supports_native_messages(&self, _context: &ProviderRequestContext) -> bool {
        self.native_messages
    }

    async fn messages(
        &self,
        _request: &CoreChatRequest,
        context: &ProviderRequestContext,
    ) -> Result<gateway_core::NativeMessagesResponse<Value>, ProviderError> {
        assert_eq!(
            context.chat_protocol,
            gateway_core::ChatRequestProtocol::AnthropicMessages
        );
        self.calls.lock().unwrap().push((Endpoint::Messages, false));
        Ok(gateway_core::NativeMessagesResponse {
            body: native_message(),
            headers: native_headers(),
        })
    }

    async fn messages_stream(
        &self,
        _request: &CoreChatRequest,
        context: &ProviderRequestContext,
    ) -> Result<gateway_core::NativeMessagesResponse<ProviderStream>, ProviderError> {
        assert_eq!(
            context.chat_protocol,
            gateway_core::ChatRequestProtocol::AnthropicMessages
        );
        self.calls.lock().unwrap().push((Endpoint::Messages, true));
        let frames = [
            json!({"type":"message_start","message":{"model":"upstream-model","usage":{"input_tokens":2,"cache_read_input_tokens":8}}}),
            json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"ok"}}),
            json!({"type":"content_block_stop","index":0}),
            json!({"type":"future_event","opaque":true}),
            json!({"type":"message_delta","delta":{"stop_reason":"pause_turn"},"usage":{"output_tokens":1}}),
            json!({"type":"message_stop"}),
        ];
        let frame_count = if self.truncate_native_stream {
            3
        } else {
            frames.len()
        };
        let bytes = frames.into_iter().take(frame_count).map(|frame| {
            Ok(axum::body::Bytes::from(format!(
                "event: {}\ndata: {frame}\n\n",
                frame["type"].as_str().unwrap()
            )))
        });
        Ok(gateway_core::NativeMessagesResponse {
            body: Box::pin(futures_util::stream::iter(bytes)),
            headers: native_headers(),
        })
    }

    fn provider_key(&self) -> &str {
        "vertex"
    }

    fn provider_type(&self) -> &str {
        "openai_compat"
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities::all_enabled()
    }

    async fn chat_completions(
        &self,
        request: &CoreChatRequest,
        context: &ProviderRequestContext,
    ) -> Result<Value, ProviderError> {
        assert_eq!(request.model, "fast");
        assert_eq!(context.upstream_model, "fast-upstream");
        self.calls.lock().unwrap().push((Endpoint::Chat, false));
        self.chat_protocols
            .lock()
            .unwrap()
            .push(context.chat_protocol);
        Ok(json!({
            "model": "fast-upstream", "choices": [{"message": {"role": "assistant", "content": "ok"}}],
            "usage": {"prompt_tokens": 2, "completion_tokens": 1, "total_tokens": 3},
        }))
    }

    async fn responses(
        &self,
        request: &CoreResponsesRequest,
        context: &ProviderRequestContext,
    ) -> Result<Value, ProviderError> {
        assert_eq!(request.model, "fast");
        assert_eq!(context.upstream_model, "fast-upstream");
        self.calls
            .lock()
            .unwrap()
            .push((Endpoint::Responses, false));
        Ok(json!({
            "model": "fast-upstream", "output": [],
            "usage": {"input_tokens": 2, "output_tokens": 1, "total_tokens": 3},
        }))
    }

    async fn chat_completions_stream(
        &self,
        _request: &CoreChatRequest,
        context: &ProviderRequestContext,
    ) -> Result<ProviderStream, ProviderError> {
        self.calls.lock().unwrap().push((Endpoint::Chat, true));
        if let Some(stream) = self.chat_stream.lock().unwrap().take() {
            return Ok(stream);
        }
        self.chat_protocols
            .lock()
            .unwrap()
            .push(context.chat_protocol);
        Err(ProviderError::Transport("connection reset".to_string()))
    }

    async fn responses_stream(
        &self,
        _request: &CoreResponsesRequest,
        _context: &ProviderRequestContext,
    ) -> Result<ProviderStream, ProviderError> {
        self.calls.lock().unwrap().push((Endpoint::Responses, true));
        Err(ProviderError::Transport("connection reset".to_string()))
    }

    async fn embeddings(
        &self,
        _request: &CoreEmbeddingsRequest,
        _context: &ProviderRequestContext,
    ) -> Result<Value, ProviderError> {
        panic!("inference endpoints must not dispatch embeddings")
    }

    async fn images(
        &self,
        _request: &ImagesRequest,
        _context: &ProviderRequestContext,
    ) -> Result<Value, ProviderError> {
        panic!("inference endpoints must not dispatch images")
    }
}

fn native_headers() -> std::collections::BTreeMap<String, String> {
    [
        ("anthropic-future-header".into(), "opaque".into()),
        ("x-should-retry".into(), "false".into()),
    ]
    .into()
}

fn native_message() -> Value {
    json!({"id":"msg_native", "type":"message", "model":"upstream-model", "role":"assistant",
        "content":[
            {"type":"text","text":"Before"},
            {"type":"thinking","thinking":"","signature":"signed"},
            {"type":"tool_use","id":"toolu_exact","name":"lookup","input":{"value":"synthetic"}},
            {"type":"server_tool_use","id":"srvtoolu_exact","name":"web_search","input":{"query":"synthetic"}},
            {"type":"future_block","opaque":true}
        ],
        "stop_reason":"pause_turn", "stop_sequence":null, "future_message":true,
        "usage":{"input_tokens":2,"cache_read_input_tokens":8,"output_tokens":1,"future_usage":true}
    })
}

#[tokio::test]
async fn native_messages_handlers_preserve_protocol_and_account_for_cached_usage() {
    for streaming in [false, true] {
        let (_directory, mut state) = app_state().await;
        seed_stream_cancellation_test(&state.store).await;
        let provider = Arc::new(RecordingProvider {
            native_messages: true,
            ..Default::default()
        });
        state.providers.register(provider.clone());
        let response = Endpoint::Messages
            .call(state.clone(), streaming)
            .await
            .unwrap_or_else(|error| panic!("native Messages failed: {}", error.0));
        assert_eq!(response.headers()["x-request-id"], "inference-test");
        assert_eq!(response.headers()["anthropic-future-header"], "opaque");
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        if streaming {
            let mut parser = gateway_core::SseEventParser::default();
            let events = parser.push_bytes(&body).unwrap();
            let events: Vec<Value> = events
                .into_iter()
                .map(|event| serde_json::from_str(&event.data).unwrap())
                .collect();
            assert_eq!(events[0]["message"]["model"], "fast");
            assert!(events.iter().any(|event| event["type"] == "future_event"));
            assert_eq!(
                events[events.len() - 2]["delta"]["stop_reason"],
                "pause_turn"
            );
            assert_eq!(events.last().unwrap()["type"], "message_stop");
        } else {
            let body: Value = serde_json::from_slice(&body).unwrap();
            let mut expected = native_message();
            expected["model"] = json!("fast");
            assert_eq!(body, expected);
        }
        assert_eq!(
            *provider.calls.lock().unwrap(),
            [(Endpoint::Messages, streaming)]
        );
        let detail = request_detail(&state).await;
        assert_eq!(detail.log.metadata["operation"], "messages");
        assert_eq!(detail.attempts[0].status, RequestAttemptStatus::Success);
        assert_eq!(detail.log.prompt_tokens, Some(10));
        assert_eq!(detail.log.total_tokens, Some(11));
        let scope = format!("service_account:{}", detail.log.service_account_id.unwrap());
        let ledger = state
            .store
            .get_usage_ledger_by_request_and_scope("inference-test", &scope)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(ledger.prompt_tokens, Some(10));
        assert_eq!(ledger.cache_read_tokens, Some(8));
        assert_eq!(ledger.completion_tokens, Some(1));
        assert_eq!(ledger.total_tokens, Some(11));
    }
}

#[tokio::test]
async fn native_messages_truncated_stream_fails_and_accounts_for_observed_usage() {
    let (_directory, mut state) = app_state().await;
    seed_stream_cancellation_test(&state.store).await;
    state.providers.register(Arc::new(RecordingProvider {
        native_messages: true,
        truncate_native_stream: true,
        ..Default::default()
    }));
    let response = Endpoint::Messages
        .call(state.clone(), true)
        .await
        .unwrap_or_else(|error| panic!("native Messages failed: {}", error.0));
    let error = to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("message_stop"));
    let detail = request_detail(&state).await;
    assert_eq!(detail.attempts[0].status, RequestAttemptStatus::StreamError);
    assert_eq!(
        detail.attempts[0].error_code.as_deref(),
        Some("upstream_transport")
    );
    let scope = format!("service_account:{}", detail.log.service_account_id.unwrap());
    let ledger = state
        .store
        .get_usage_ledger_by_request_and_scope("inference-test", &scope)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(ledger.prompt_tokens, Some(10));
    assert_eq!(ledger.cache_read_tokens, Some(8));
}

#[tokio::test]
async fn native_messages_generated_tools_still_pass_through_guardrails() {
    use gateway_guardrails::{
        GuardPhase, GuardrailEngine, ManagedCheckConfig, ManagedCheckKind, ManagedEvaluator,
        ManagedOutcome, ManagedService, PolicyMode, ReasonCode, test_utils::StubManagedEvaluator,
    };
    let (_directory, mut state) = app_state().await;
    seed_stream_cancellation_test(&state.store).await;
    state.providers.register(Arc::new(RecordingProvider {
        native_messages: true,
        ..Default::default()
    }));
    let stub = Arc::new(StubManagedEvaluator::new(
        "deny-tools",
        ManagedService::AmazonBedrock,
        [Ok(ManagedOutcome::Intervention {
            reason_code: ReasonCode::new("test.denied").unwrap(),
            metadata: Default::default(),
        })],
    ));
    state.guardrail_engine = Arc::new(GuardrailEngine::new(
        Vec::new(),
        [("deny-tools".into(), stub as Arc<dyn ManagedEvaluator>)].into(),
    ));
    let config = Arc::make_mut(&mut state.guardrail_config);
    config.default.enabled = true;
    config.default.mode = PolicyMode::Deny;
    config.default.managed_checks = vec!["deny-tools".into()];
    config.managed_checks.insert(
        "deny-tools".into(),
        ManagedCheckConfig {
            kind: ManagedCheckKind::AmazonBedrock,
            phases: [GuardPhase::GeneratedToolCall].into(),
            timeout_ms: 1000,
            failure_disposition: Default::default(),
            max_content_bytes: 1 << 20,
            bedrock: None,
            model_armor: None,
        },
    );
    let error = Endpoint::Messages
        .call(state.clone(), false)
        .await
        .unwrap_err();
    assert_eq!(error.0.error_code(), "guardrail_policy_denied");
    let detail = request_detail(&state).await;
    let scope = format!("service_account:{}", detail.log.service_account_id.unwrap());
    assert!(
        state
            .store
            .get_usage_ledger_by_request_and_scope("inference-test", &scope)
            .await
            .unwrap()
            .is_some(),
        "upstream usage is charged even when a response guardrail denies it"
    );
}

async fn setup() -> (tempfile::TempDir, AppState, Arc<RecordingProvider>) {
    let (directory, mut state) = app_state().await;
    seed_stream_cancellation_test(&state.store).await;
    let provider = Arc::new(RecordingProvider::default());
    state.providers.register(provider.clone());
    (directory, state, provider)
}

async fn request_detail(state: &AppState) -> RequestLogDetail {
    let page = state
        .service
        .list_request_logs(&RequestLogQuery {
            page: 1,
            page_size: 10,
            request_id: Some("inference-test".to_string()),
            ..Default::default()
        })
        .await
        .expect("request log persisted before endpoint returns");
    assert_eq!(page.total, 1);
    state
        .service
        .get_request_log_detail(page.items[0].request_log_id)
        .await
        .unwrap()
}

#[tokio::test]
async fn chat_and_messages_handlers_set_trusted_protocol() {
    for (endpoint, expected) in [
        (
            Endpoint::Chat,
            gateway_core::ChatRequestProtocol::ChatCompletions,
        ),
        (
            Endpoint::Messages,
            gateway_core::ChatRequestProtocol::AnthropicMessages,
        ),
    ] {
        for streaming in [false, true] {
            let (_directory, state, provider) = setup().await;
            let result = endpoint.call(state, streaming).await;
            if streaming {
                assert!(result.is_err(), "mock stream fails after dispatch");
            } else {
                assert_eq!(
                    result
                        .unwrap_or_else(|error| panic!("{}", error.0))
                        .status(),
                    200
                );
            }
            assert_eq!(*provider.chat_protocols.lock().unwrap(), [expected]);
        }
    }
}

#[tokio::test]
async fn inference_endpoints_normalize_models_and_account_for_success() {
    for endpoint in [Endpoint::Chat, Endpoint::Responses] {
        let (_directory, state, provider) = setup().await;
        let response = endpoint
            .call(state.clone(), false)
            .await
            .unwrap_or_else(|error| panic!("{endpoint:?} request failed: {}", error.0));
        assert_eq!(response.status(), 200);
        assert_eq!(response.headers()["x-request-id"], "inference-test");
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["model"], "fast");
        assert_eq!(*provider.calls.lock().unwrap(), [(endpoint, false)]);

        let detail = request_detail(&state).await;
        assert_eq!(detail.log.status_code, Some(200));
        assert_eq!(detail.log.model_key, "fast");
        assert_eq!(detail.log.provider_key, "vertex");
        assert_eq!(detail.log.prompt_tokens, Some(2));
        assert_eq!(detail.log.completion_tokens, Some(1));
        assert_eq!(detail.log.total_tokens, Some(3));
        assert_eq!(detail.attempts.len(), 1);
        assert_eq!(detail.attempts[0].status, RequestAttemptStatus::Success);
        let scope = format!("service_account:{}", detail.log.service_account_id.unwrap());
        let ledger = state
            .store
            .get_usage_ledger_by_request_and_scope("inference-test", &scope)
            .await
            .unwrap()
            .expect("successful request records usage");
        assert_eq!(ledger.prompt_tokens, Some(2));
        assert_eq!(ledger.completion_tokens, Some(1));
        assert_eq!(ledger.total_tokens, Some(3));
        assert_eq!(ledger.upstream_model, "fast-upstream");
        assert_eq!(
            state
                .metrics
                .test_snapshot()
                .request_outcomes
                .get("success"),
            Some(&1)
        );
    }
}

async fn checkpoint_completion(
    state: AppState,
    gate: super::StreamFinalizationTestGate,
) -> Result<Response, AppError> {
    use super::inference::{InferenceRequest, InferenceResponseFormat};

    let auth = state
        .service
        .authenticate(Some("Bearer gwk_streamtest.cancel-secret"))
        .await?;
    let resolved = state.service.resolve_request(&auth, "fast").await?;
    let request: gateway_core::ChatCompletionsRequest = serde_json::from_value(json!({
        "model": "fast", "messages": [{"role": "user", "content": "hello"}],
    }))
    .unwrap();
    let mut core_request = gateway_core::openai_chat_request_to_core(&request);
    let context = state.service.begin_chat_request_log(
        "inference-test",
        "fast",
        "fast",
        &request,
        &Default::default(),
        Default::default(),
    );
    let selected = super::SelectedProviderRoute {
        route: resolved.routes[0].clone(),
        provider: Arc::new(RecordingProvider::default()),
        receipt: None,
        expected_provider_credential_id: None,
    };
    let execution = InferenceRequest {
        state: &state,
        auth: &auth,
        resolved: &resolved,
        rate_limit_team: Default::default(),
        request_id: "inference-test",
        request_started_at: std::time::Instant::now(),
        stream: false,
        endpoint: super::RoutingEndpoint::ChatCompletions,
        requested_service_tier: None,
        request_log_context: context,
    }
    .prepare(Ok(selected), &mut core_request)
    .await?;
    *execution.test_gate.lock().unwrap() = Some(gate);
    execution
        .complete_response(
            json!({
                "id": "chat-test", "model": "fast",
                "choices": [{"message": {"role": "assistant", "content": "hello"}}],
                "usage": {"prompt_tokens": 2, "completion_tokens": 1, "total_tokens": 3},
            }),
            time::OffsetDateTime::now_utc(),
            InferenceResponseFormat::OpenAi,
        )
        .await
}

#[tokio::test]
async fn cutoff_preserves_non_stream_usage_and_logging_at_persistence_checkpoints() {
    use axum::{Router, body::Body, middleware, routing::get};
    use tower::ServiceExt;

    for after_accounting in [false, true] {
        let (_directory, state, _provider) = setup().await;
        let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
        let (resume_tx, resume_rx) = tokio::sync::oneshot::channel();
        let gate = Arc::new(Mutex::new(Some(super::StreamFinalizationTestGate {
            after_accounting,
            entered: entered_tx,
            resume: resume_rx,
        })));
        let handler_state = state.clone();
        let router = Router::new()
            .route(
                "/",
                get(move || {
                    checkpoint_completion(
                        handler_state.clone(),
                        gate.lock().unwrap().take().unwrap(),
                    )
                }),
            )
            .layer(middleware::from_fn_with_state(
                state.shutdown.clone(),
                crate::http::respond_before_cutoff,
            ));
        let pending = tokio::spawn(
            router.oneshot(
                axum::http::Request::builder()
                    .uri("/")
                    .body(Body::empty())
                    .unwrap(),
            ),
        );
        entered_rx
            .await
            .expect("handler reached persistence checkpoint");
        state.shutdown.cut_off();
        assert_eq!(pending.await.unwrap().unwrap().status(), 503);
        assert!(
            !state.shutdown.tasks().is_empty(),
            "unfinished accounting is tracked"
        );
        let finishing = tokio::spawn({
            let shutdown = state.shutdown.clone();
            async move { shutdown.finish_tasks().await }
        });
        resume_tx
            .send(())
            .expect("cutoff did not cancel persistence");
        assert!(finishing.await.unwrap());
        let detail = request_detail(&state).await;
        assert_eq!(detail.log.status_code, Some(200));
        let scope = format!("service_account:{}", detail.log.service_account_id.unwrap());
        let usage = state
            .store
            .get_usage_ledger_by_request_and_scope("inference-test", &scope)
            .await
            .unwrap()
            .expect("usage survived handler cutoff");
        assert_eq!(usage.total_tokens, Some(3));
    }
}

#[tokio::test]
async fn cutoff_accounts_for_usage_buffered_by_stream_guardrails() {
    interrupted_before_release(true).await;
}

#[tokio::test]
async fn disconnect_before_guard_release_keeps_the_confirmed_provider_bill() {
    interrupted_before_release(false).await;
}

async fn interrupted_before_release(cutoff: bool) {
    use futures_util::{StreamExt, stream};
    let (_directory, mut state, provider) = setup().await;
    let policy = &mut Arc::make_mut(&mut state.guardrail_config).default;
    policy.enabled = true;
    policy.mode = gateway_guardrails::PolicyMode::Deny;
    let (buffered_tx, buffered_rx) = tokio::sync::oneshot::channel();
    *provider.chat_stream.lock().unwrap() = Some(Box::pin(stream::iter([Ok(axum::body::Bytes::from_static(
        b"data: {\"choices\":[{\"delta\":{\"content\":\"private\"}}],\"usage\":{\"prompt_tokens\":2,\"completion_tokens\":1,\"total_tokens\":3,\"cost\":0.001}}\n\n",
    ))]).chain(stream::once(async move {
        buffered_tx.send(()).unwrap();
        std::future::pending().await
    }))));
    let work = tokio::spawn(Endpoint::Chat.call(state.clone(), true));
    tokio::time::timeout(std::time::Duration::from_secs(5), buffered_rx)
        .await
        .unwrap()
        .unwrap();
    if cutoff {
        state.shutdown.cut_off();
        let error = work.await.unwrap().unwrap_err();
        assert_eq!(error.0.error_code(), "server_shutdown");
    } else {
        work.abort();
        assert!(matches!(work.await, Err(error) if error.is_cancelled()));
    }
    assert!(state.shutdown.finish_tasks().await);
    let detail = request_detail(&state).await;
    assert_eq!(detail.log.status_code, Some(if cutoff { 503 } else { 499 }));
    assert_eq!(
        detail.log.error_code.as_deref(),
        Some(if cutoff {
            "server_shutdown"
        } else {
            "client_cancelled"
        })
    );
    assert_eq!(detail.attempts.len(), 1);
    assert_eq!(detail.log.total_tokens, Some(3));
    let scope = format!("service_account:{}", detail.log.service_account_id.unwrap());
    let usage = state
        .store
        .get_usage_ledger_by_request_and_scope("inference-test", &scope)
        .await
        .unwrap()
        .expect("confirmed cost survives interruption");
    assert_eq!(usage.total_tokens, Some(3));
    assert_eq!(
        usage.computed_cost_usd,
        gateway_core::Money9::from_nanos(1_000_000)
    );
    assert_eq!(usage.pricing_source.as_deref(), Some("provider_reported"));
}

#[tokio::test]
async fn malformed_complete_stream_records_unparseable_audit_not_disconnect() {
    use gateway_core::{GuardrailDecisionQuery, GuardrailDecisionRepository};
    let (_directory, mut state, provider) = setup().await;
    let policy = &mut Arc::make_mut(&mut state.guardrail_config).default;
    policy.enabled = true;
    policy.mode = gateway_guardrails::PolicyMode::Audit;
    *provider.chat_stream.lock().unwrap() = Some(Box::pin(futures_util::stream::iter([Ok(
        axum::body::Bytes::from_static(b"data: not-json\n\ndata: [DONE]\n\n"),
    )])));
    let response = Endpoint::Chat
        .call(state.clone(), true)
        .await
        .unwrap_or_else(|error| panic!("{}", error.0));
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert!(body.starts_with(b"data: not-json"));
    assert!(state.shutdown.finish_tasks().await);
    assert_eq!(
        request_detail(&state).await.log.error_code.as_deref(),
        Some("stream_parse_error")
    );
    let decisions = state
        .store
        .list_guardrail_decisions(&GuardrailDecisionQuery {
            request_id: Some("inference-test".into()),
            page: 1,
            page_size: 10,
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(
        decisions
            .items
            .iter()
            .any(|row| row.reason_code == "stream.unparseable")
    );
    assert!(
        !decisions
            .items
            .iter()
            .any(|row| row.reason_code == "stream.incomplete")
    );
}

#[tokio::test]
async fn translated_message_placeholders_are_not_provider_usage() {
    use crate::http::test_support::{seed_test_models, test_model};
    for endpoint in [Endpoint::Chat, Endpoint::Messages] {
        let (_directory, mut state) = app_state().await;
        let mut model = test_model("fast", "vertex", "fast-upstream");
        model.routes[0].pricing_override = Some(gateway_core::RoutePricingOverride {
            input_cost_per_million_tokens: Money4::from_scaled(10_000),
            output_cost_per_million_tokens: Money4::from_scaled(20_000),
            cache_read_cost_per_million_tokens: None,
            cache_write_cost_per_million_tokens: None,
            cache_write_1h_cost_per_million_tokens: None,
            image_output_cost_per_million_tokens: None,
            service_tiers: Vec::new(),
        });
        seed_test_models(&state.store, &["vertex"], vec![model]).await;
        let provider = Arc::new(RecordingProvider::default());
        state.providers.register(provider.clone());
        *provider.chat_stream.lock().unwrap() = Some(Box::pin(futures_util::stream::iter([Ok(
            axum::body::Bytes::from_static(b"data: {\"choices\":[{\"delta\":{\"content\":\"eight123\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n"),
        )])));
        let response = endpoint
            .call(state.clone(), true)
            .await
            .unwrap_or_else(|error| panic!("{}", error.0));
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert!(String::from_utf8_lossy(&bytes).contains("eight123"));
        let detail = request_detail(&state).await;
        assert_eq!(detail.log.status_code, Some(200));
        assert_eq!(detail.log.prompt_tokens, None);
        let scope = format!("service_account:{}", detail.log.service_account_id.unwrap());
        let usage = state
            .store
            .get_usage_ledger_by_request_and_scope("inference-test", &scope)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(usage.provider_usage, json!({}));
        assert_eq!(usage.completion_tokens, Some(2));
        assert_eq!(
            usage.pricing_status,
            gateway_core::UsagePricingStatus::LegacyEstimated
        );
        assert_eq!(
            usage.unpriced_reason.as_deref(),
            Some("estimated_usage_missing")
        );
    }
}

#[tokio::test]
async fn inference_endpoints_log_stream_start_failure_without_charging() {
    for endpoint in [Endpoint::Chat, Endpoint::Responses, Endpoint::Messages] {
        let (_directory, state, provider) = setup().await;
        let error = endpoint.call(state.clone(), true).await.unwrap_err();
        assert_eq!(error.0.error_code(), "upstream_transport");
        let upstream_endpoint = if endpoint == Endpoint::Messages {
            Endpoint::Chat
        } else {
            endpoint
        };
        assert_eq!(*provider.calls.lock().unwrap(), [(upstream_endpoint, true)]);
        let detail = request_detail(&state).await;
        assert_eq!(detail.log.error_code.as_deref(), Some("upstream_transport"));
        assert_eq!(detail.attempts.len(), 1);
        assert_eq!(
            detail.attempts[0].status,
            RequestAttemptStatus::StreamStartError
        );
        let scope = format!("service_account:{}", detail.log.service_account_id.unwrap());
        assert!(
            state
                .store
                .get_usage_ledger_by_request_and_scope("inference-test", &scope)
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(state.metrics.test_snapshot().requests, 1);
        assert_eq!(
            state
                .metrics
                .test_snapshot()
                .request_outcomes
                .get(error.0.error_type()),
            Some(&1)
        );
    }
}

#[tokio::test]
async fn inference_endpoints_count_no_compatible_route_failures() {
    for endpoint in [Endpoint::Chat, Endpoint::Responses, Endpoint::Messages] {
        for stream in [false, true] {
            let (_directory, state) = app_state().await;
            seed_stream_cancellation_test(&state.store).await;
            let auth = state
                .service
                .authenticate(Some("Bearer gwk_streamtest.cancel-secret"))
                .await
                .unwrap();
            let scope = format!("service_account:{}", auth.owner_service_account_id.unwrap());
            let error = endpoint.call(state.clone(), stream).await.unwrap_err();
            assert!(matches!(
                error.0,
                gateway_core::GatewayError::InvalidRequest(_)
            ));
            assert!(
                state
                    .store
                    .get_usage_ledger_by_request_and_scope("inference-test", &scope)
                    .await
                    .unwrap()
                    .is_none(),
                "{endpoint:?}, stream={stream}: rejected request charged usage"
            );
            let snapshot = state.metrics.test_snapshot();
            assert_eq!(snapshot.requests, 1, "{endpoint:?}, stream={stream}");
            assert_eq!(
                snapshot.request_outcomes.get(error.0.error_type()),
                Some(&1)
            );
        }
    }
}

#[tokio::test]
async fn inference_endpoints_reject_exhausted_budget_before_dispatch() {
    for (endpoint, stream) in [
        (Endpoint::Chat, false),
        (Endpoint::Chat, true),
        (Endpoint::Responses, false),
        (Endpoint::Responses, true),
        (Endpoint::Messages, false),
        (Endpoint::Messages, true),
        (Endpoint::Embeddings, false),
        (Endpoint::Images, false),
        (Endpoint::Decisions, false),
    ] {
        let (_directory, state, provider) = setup().await;
        let auth = state
            .service
            .authenticate(Some("Bearer gwk_streamtest.cancel-secret"))
            .await
            .unwrap();
        state
            .store
            .upsert_active_budget(
                &BudgetScope::ServiceAccount {
                    service_account_id: auth.owner_service_account_id.unwrap(),
                },
                &BudgetSettings {
                    cadence: BudgetCadence::Daily,
                    amount_usd: Money4::from_scaled(0),
                    hard_limit: true,
                    timezone: "UTC".to_string(),
                },
                gateway_service::offset_now(),
            )
            .await
            .unwrap();
        let error = endpoint.call(state.clone(), stream).await.unwrap_err();
        assert_eq!(
            error.0.error_code(),
            "budget_exceeded",
            "{endpoint:?}: {}",
            error.0
        );
        assert_eq!(error.0.http_status_code(), 422);
        assert!(provider.calls.lock().unwrap().is_empty());
        let metrics = state.metrics.test_snapshot();
        // Decisions, embeddings and images record their own request metric,
        // never the chat one.
        let request_outcomes = match endpoint {
            Endpoint::Decisions => {
                assert_eq!(metrics.requests, 0);
                assert!(metrics.embeddings_requests.is_empty());
                assert!(metrics.images_requests.is_empty());
                metrics
                    .decisions_requests
                    .iter()
                    .map(|(request, count)| {
                        assert_eq!(*count, 1);
                        request.outcome.as_str()
                    })
                    .collect::<Vec<_>>()
            }
            Endpoint::Embeddings => {
                assert_eq!(metrics.requests, 0);
                assert!(metrics.decisions_requests.is_empty());
                assert!(metrics.images_requests.is_empty());
                metrics
                    .embeddings_requests
                    .iter()
                    .map(|(request, count)| {
                        assert_eq!(*count, 1);
                        request.outcome.as_str()
                    })
                    .collect()
            }
            Endpoint::Images => {
                assert_eq!(metrics.requests, 0);
                assert!(metrics.decisions_requests.is_empty());
                assert!(metrics.embeddings_requests.is_empty());
                metrics
                    .images_requests
                    .iter()
                    .map(|(request, count)| {
                        assert_eq!(*count, 1);
                        request.outcome.as_str()
                    })
                    .collect()
            }
            Endpoint::Chat | Endpoint::Responses | Endpoint::Messages => {
                assert_eq!(metrics.requests, 1);
                assert!(metrics.decisions_requests.is_empty());
                assert!(metrics.embeddings_requests.is_empty());
                assert!(metrics.images_requests.is_empty());
                metrics
                    .request_outcomes
                    .keys()
                    .map(String::as_str)
                    .collect()
            }
        };
        assert_eq!(request_outcomes, ["budget_error"], "{endpoint:?}");
        let detail = request_detail(&state).await;
        assert_eq!(
            detail.log.status_code,
            Some(i64::from(error.0.http_status_code())),
            "{endpoint:?} logs the returned status"
        );
        assert_eq!(detail.log.error_code.as_deref(), Some("budget_exceeded"));
        assert_eq!(detail.log.provider_key, "vertex");
        assert_eq!(
            detail.log.metadata["stream"],
            Value::Bool(stream),
            "{endpoint:?} keeps the requested stream flag"
        );
        assert!(
            detail.attempts.is_empty(),
            "{endpoint:?} budget rejection must not record a provider attempt"
        );
    }
}
