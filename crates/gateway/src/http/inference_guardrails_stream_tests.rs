use std::sync::Arc;

use gateway_core::{
    GuardrailDecisionEventRecord, GuardrailDecisionQuery, GuardrailDecisionRepository,
};
use gateway_guardrails::{ManagedCheckConfig, ManagedCheckKind, PolicyMode, PolicyOverride};
use serde_json::json;

use super::{
    tests::{stream_guard_context, stream_state},
    *,
};

fn managed_check(phase: GuardPhase) -> ManagedCheckConfig {
    ManagedCheckConfig {
        kind: ManagedCheckKind::GoogleModelArmor,
        phases: [phase].into(),
        timeout_ms: 1_000,
        failure_disposition: Default::default(),
        max_content_bytes: 1 << 20,
        bedrock: None,
        model_armor: None,
    }
}

fn audit_for(state: &AppState, context: &InferenceGuardContext) -> StreamAudit {
    let StreamGuard::Audit(audit) = stream_guard(state, context).unwrap() else {
        panic!("expected observational stream guard");
    };
    *audit
}

pub(super) async fn decisions(
    state: &AppState,
    request_id: &str,
) -> Vec<GuardrailDecisionEventRecord> {
    state
        .store
        .list_guardrail_decisions(&GuardrailDecisionQuery {
            page: 1,
            page_size: 100,
            request_id: Some(request_id.into()),
            ..Default::default()
        })
        .await
        .expect("persisted decisions")
        .items
}

#[tokio::test]
async fn disabled_policy_has_no_output_guard_even_with_managed_output_checks() {
    let (_directory, mut state) = stream_state(PolicyMode::Deny).await;
    let config = Arc::make_mut(&mut state.guardrail_config);
    config.default.enabled = false;
    config.default.managed_checks = vec!["output".into()];
    config
        .managed_checks
        .insert("output".into(), managed_check(GuardPhase::ModelResponse));
    let mut context = stream_guard_context(1 << 20);
    assert!(matches!(
        stream_guard(&state, &context).unwrap(),
        StreamGuard::Live
    ));

    Arc::make_mut(&mut state.guardrail_config).default.enabled = true;
    context.enabled = false;
    assert!(matches!(
        stream_guard(&state, &context).unwrap(),
        StreamGuard::Live
    ));
}

#[tokio::test]
async fn audit_prompt_protection_and_inactive_output_checks_remain_live() {
    let (_directory, mut state) = stream_state(PolicyMode::Audit).await;
    let context = stream_guard_context(1 << 20);
    let config = Arc::make_mut(&mut state.guardrail_config);
    config.default.secret_redaction.enabled = true;
    config.default.packs = vec![gateway_guardrails::PackId::new("core.shell").unwrap()];
    config.default.managed_checks = vec!["prompt".into()];
    config
        .managed_checks
        .insert("prompt".into(), managed_check(GuardPhase::Prompt));
    config
        .managed_checks
        .insert("output".into(), managed_check(GuardPhase::ModelResponse));
    assert!(matches!(
        stream_guard(&state, &context).unwrap(),
        StreamGuard::Audit(_)
    ));
}

#[tokio::test]
async fn effective_output_checks_and_deny_mode_stay_buffered() {
    let (_directory, mut state) = stream_state(PolicyMode::Audit).await;
    let context = stream_guard_context(1 << 20);
    for phase in [GuardPhase::ModelResponse, GuardPhase::GeneratedToolCall] {
        let config = Arc::make_mut(&mut state.guardrail_config);
        config.default.managed_checks = vec!["output".into()];
        config
            .managed_checks
            .insert("output".into(), managed_check(phase));
        config.model_routes.clear();
        assert!(matches!(
            stream_guard(&state, &context).unwrap(),
            StreamGuard::Buffered(_)
        ));

        Arc::make_mut(&mut state.guardrail_config)
            .model_routes
            .insert(
                context.route_key.clone(),
                PolicyOverride {
                    managed_checks: Some(Vec::new()),
                    ..Default::default()
                },
            );
        assert!(matches!(
            stream_guard(&state, &context).unwrap(),
            StreamGuard::Audit(_)
        ));
    }
    Arc::make_mut(&mut state.guardrail_config).default.mode = PolicyMode::Deny;
    assert!(matches!(
        stream_guard(&state, &context).unwrap(),
        StreamGuard::Buffered(_)
    ));
    Arc::make_mut(&mut state.guardrail_config)
        .model_routes
        .insert(
            context.route_key.clone(),
            PolicyOverride {
                enabled: Some(false),
                ..Default::default()
            },
        );
    assert!(matches!(
        stream_guard(&state, &context).unwrap(),
        StreamGuard::Live
    ));
}

#[tokio::test]
async fn live_audit_reconstructs_text_and_parallel_calls_without_recounting_snapshots() {
    let (_directory, state) = stream_state(PolicyMode::Audit).await;
    let arguments = json!({"query": "café"}).to_string();
    let item = |id: &str, call_id: &str, arguments: &str| {
        json!({
            "type": "function_call", "id": id, "call_id": call_id,
            "name": "wiki_search", "arguments": arguments,
        })
    };
    let events = [
        json!({"type": "response.output_item.added", "item": item("fc_1", "call_1", "")}),
        json!({"type": "response.output_item.added", "item": item("fc_2", "call_2", "")}),
        json!({"type": "response.function_call_arguments.delta", "item_id": "fc_1", "delta": "{\"query\":"}),
        json!({"type": "response.function_call_arguments.delta", "item_id": "fc_2", "delta": "{\"query\":"}),
        json!({"type": "response.function_call_arguments.delta", "item_id": "fc_1", "delta": "\"café\"}"}),
        json!({"type": "response.function_call_arguments.delta", "item_id": "fc_2", "delta": "\"café\"}"}),
        json!({"type": "response.output_item.done", "item": item("fc_1", "call_1", &arguments)}),
        json!({"type": "response.output_item.done", "item": item("fc_2", "call_2", &arguments)}),
        json!({"type": "response.output_text.delta", "output_index": 0, "delta": "ca"}),
        json!({"type": "response.output_text.delta", "output_index": 0, "delta": "fé"}),
        json!({"type": "response.output_text.done", "output_index": 0, "text": "café"}),
        json!({"type": "response.completed", "response": {"output": [
            item("fc_1", "call_1", &arguments), item("fc_2", "call_2", &arguments),
        ]}}),
    ];
    let payload = events
        .iter()
        .map(|event| format!(": keepalive\r\ndata: {event}\r\n\r\n"))
        .collect::<String>();
    for chunk_size in [1, 7, payload.len()] {
        let mut context = stream_guard_context(1 << 20);
        context.request_id = format!("audit-chunks-{chunk_size}");
        let mut audit = audit_for(&state, &context);
        for chunk in payload.as_bytes().chunks(chunk_size) {
            audit.observe(chunk);
        }
        assert!(
            decisions(&state, &context.request_id).await.is_empty(),
            "observation performs no per-delta persistence"
        );
        audit.finish(true).await;
        let rows = decisions(&state, &context.request_id).await;
        assert_eq!(
            rows.len(),
            3,
            "two independent calls and one reconstructed text field"
        );
        assert!(
            rows.iter()
                .all(|row| row.action == "allow" && row.evaluator == "built_in")
        );
        let tools = rows
            .iter()
            .filter(|row| row.phase == "generated_tool_call")
            .collect::<Vec<_>>();
        assert_eq!(tools.len(), 2);
        assert_eq!(
            tools[0].content_hash, tools[1].content_hash,
            "identical arguments must not merge different calls"
        );
        assert_eq!(
            rows.iter()
                .filter(|row| row.phase == "model_response")
                .count(),
            1
        );
    }
}

#[tokio::test]
async fn incomplete_audit_is_not_mistaken_for_a_completed_malformed_call() {
    let (_directory, state) = stream_state(PolicyMode::Audit).await;
    let event = json!({"choices": [{"delta": {"tool_calls": [{
        "index": 0, "function": {"name": "wiki_search", "arguments": "{\"query\":"},
    }]}}]});
    let payload = format!("data: {event}\n\n");
    for complete in [false, true] {
        let mut context = stream_guard_context(1 << 20);
        context.request_id = format!("audit-complete-{complete}");
        let mut audit = audit_for(&state, &context);
        audit.observe(payload.as_bytes());
        audit.finish(complete).await;
        let rows = decisions(&state, &context.request_id).await;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].action, "audit");
        assert_eq!(
            rows[0].reason_code,
            if complete {
                "tool_call.malformed_arguments"
            } else {
                "stream.incomplete"
            }
        );
        assert_eq!(
            rows[0].evaluator,
            if complete {
                "built_in"
            } else {
                "stream_buffer"
            }
        );
    }
}

#[tokio::test]
async fn audit_overflow_hashes_crossing_chunk_once_and_retains_incomplete_status() {
    let (_directory, state) = stream_state(PolicyMode::Audit).await;
    for complete in [false, true] {
        let mut context = stream_guard_context(3);
        context.request_id = format!("audit-overflow-{complete}");
        let mut audit = audit_for(&state, &context);
        audit.observe(b"ab");
        audit.observe(b"c");
        assert!(
            matches!(&audit.capture, AuditCapture::Buffered(bytes) if bytes == b"abc" && bytes.capacity() <= 3)
        );
        audit.observe(b"def");
        let expected_hash = uninspected_content_hash(&[b"abcdef"]);
        assert!(matches!(&audit.capture, AuditCapture::Overflowed(hash) if hash == &expected_hash));
        audit.observe(b"not included after overflow");
        audit.finish(complete).await;
        let rows = decisions(&state, &context.request_id).await;
        assert_eq!(
            rows.iter()
                .filter(|row| row.reason_code == "stream.buffer_exceeded")
                .count(),
            1
        );
        assert_eq!(
            rows.iter()
                .filter(|row| row.reason_code == "stream.incomplete")
                .count(),
            usize::from(!complete)
        );
        assert_eq!(rows.len(), if complete { 1 } else { 2 });
        assert!(
            rows.iter()
                .all(|row| row.action == "audit" && row.content_hash == expected_hash)
        );
    }
}

#[tokio::test]
async fn exhausted_audit_capacity_skips_capture_and_records_incomplete_without_waiting() {
    // Private to this test, so concurrent tests cannot consume its capacity.
    static SLOTS: Semaphore = Semaphore::const_new(1);
    let (_directory, state) = stream_state(PolicyMode::Audit).await;
    let context = stream_guard_context(3);
    let mut first = StreamAudit::new(&state, &context, &SLOTS);
    let mut skipped_context = context.clone();
    skipped_context.request_id = "audit-at-capacity".into();
    let mut skipped = StreamAudit::new(&state, &skipped_context, &SLOTS);
    skipped.observe(b"content that must not be captured");
    assert!(matches!(skipped.capture, AuditCapture::Unavailable));
    skipped.finish(true).await;
    let rows = decisions(&state, &skipped_context.request_id).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].reason_code, "stream.incomplete");
    assert_eq!(rows[0].content_hash, uninspected_content_hash(&[]));

    first.observe(b"overflow");
    let mut next_context = context.clone();
    next_context.request_id = "audit-slot-reused".into();
    let next = StreamAudit::new(&state, &next_context, &SLOTS);
    assert!(
        matches!(next.capture, AuditCapture::Buffered(_)),
        "overflow frees its slot immediately"
    );
    first.finish(true).await;
    next.finish(false).await;
    assert!(
        SLOTS.try_acquire().is_ok(),
        "finalization releases its slot"
    );
}

#[tokio::test]
async fn malformed_completed_audit_is_persisted_before_finish_returns() {
    let (_directory, state) = stream_state(PolicyMode::Audit).await;
    for (index, payload) in [b"data: not-json\n\n".as_slice(), b"data: \xff\n\n"]
        .into_iter()
        .enumerate()
    {
        let mut context = stream_guard_context(1 << 20);
        context.request_id = format!("audit-unparseable-{index}");
        let mut audit = audit_for(&state, &context);
        audit.observe(payload);
        audit.finish(true).await;
        let rows = decisions(&state, &context.request_id).await;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].action, "audit");
        assert_eq!(rows[0].reason_code, "stream.unparseable");
        assert_eq!(rows[0].content_hash, uninspected_content_hash(&[payload]));
    }
}

#[tokio::test]
async fn busy_enforcement_capacity_rejects_before_release_and_never_bypasses_policy() {
    static SLOTS: Semaphore = Semaphore::const_new(1);
    let (_directory, mut state) = stream_state(PolicyMode::Deny).await;
    let context = stream_guard_context(1 << 20);
    let held = reserve_guard(&state, &context, &SLOTS).unwrap();
    let Err(error) = reserve_guard(&state, &context, &SLOTS) else {
        panic!("must not bypass output checks")
    };
    assert_eq!(error.http_status_code(), 503);
    assert_eq!(error.error_code(), "stream_buffer_busy");
    Arc::make_mut(&mut state.guardrail_config).default.mode = PolicyMode::Audit;
    assert!(matches!(
        reserve_guard(&state, &context, &SLOTS),
        Ok(StreamGuard::Audit(_))
    ));
    drop(held);
    Arc::make_mut(&mut state.guardrail_config).default.mode = PolicyMode::Deny;
    assert!(matches!(
        reserve_guard(&state, &context, &SLOTS),
        Ok(StreamGuard::Buffered(_))
    ));
}

#[tokio::test]
async fn audit_slot_is_free_while_persistence_is_still_blocked() {
    static SLOTS: Semaphore = Semaphore::const_new(1);
    let (_dir, state) = stream_state(PolicyMode::Audit).await;
    for complete in [false, true] {
        let mut audit = StreamAudit::new(&state, &stream_guard_context(4096), &SLOTS);
        audit.observe(b"data: bad-json\n\n");
        let (entered, waiting) = tokio::sync::oneshot::channel();
        let (resume, blocked) = tokio::sync::oneshot::channel();
        audit.persistence_gate = Some((entered, blocked));
        let task = tokio::spawn(audit.finish(complete));
        waiting.await.unwrap();
        assert!(SLOTS.try_acquire().is_ok());
        resume.send(()).unwrap();
        task.await.unwrap();
    }
}
