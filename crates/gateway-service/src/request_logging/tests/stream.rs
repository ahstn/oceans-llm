use serde_json::json;

use gateway_core::ServiceTier;

use crate::redaction::{RequestLogPayloadCaptureMode, RequestLogPayloadPolicy};

use super::super::{
    StreamFailureSummary, StreamResponseCollector, UsageSummary, usage_summary_from_value,
};

#[test]
fn collector_reassembles_split_frames_and_keeps_latest_usage() {
    let mut collector = StreamResponseCollector::default();

    collector.observe_chunk("data: {\"usage\":{\"prompt_tokens\":1".as_bytes());
    collector.observe_chunk(
        ",\"completion_tokens\":2,\"total_tokens\":3}}\n\ndata:{\"usage\":{\"prompt_tokens\":4,\"completion_tokens\":5,\"total_tokens\":9}}\n\n"
            .as_bytes(),
    );
    collector.finish();
    assert_eq!(
        collector.usage(),
        Some(&json!({
            "prompt_tokens": 4,
            "completion_tokens": 5,
            "total_tokens": 9
        }))
    );
}

#[test]
fn collector_explicit_null_total_clears_stale_total_and_preserves_overflow_evidence() {
    let mut collector = StreamResponseCollector::default();
    let start = json!({"usage":{
        "prompt_tokens":i64::MAX,"completion_tokens":0,"total_tokens":i64::MAX,
        "provider_usage":{"input_tokens":i64::MAX,"output_tokens":0}
    }});
    let late = json!({"usage":{
        "completion_tokens":1,"total_tokens":null,"provider_usage":{"output_tokens":1}
    }});
    collector.observe_chunk(format!("data: {start}\n\n").as_bytes());
    assert_eq!(collector.usage().unwrap()["total_tokens"], i64::MAX);
    collector.observe_chunk(format!("data: {late}\n\n").as_bytes());
    collector.finish();

    let usage = collector.usage().unwrap();
    assert_eq!(usage.get("total_tokens"), Some(&serde_json::Value::Null));
    assert_eq!(
        usage["provider_usage"],
        json!({"input_tokens":i64::MAX,"output_tokens":1})
    );
    let summary = usage_summary_from_value(Some(usage));
    assert_eq!(summary.prompt_tokens, Some(i64::MAX));
    assert_eq!(summary.completion_tokens, Some(1));
    assert_eq!(summary.total_tokens, None);
    assert!(
        crate::usage::usage_summary_from_value(Some(usage)).is_err(),
        "billing must reject overflow, not accept a stale explicit total"
    );
}

#[test]
fn collector_preserves_totals_for_unchanged_metadata_and_explicit_totals() {
    let mut collector = StreamResponseCollector::default();
    collector.observe_chunk(
        b"data: {\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":1,\"total_tokens\":8,\"provider_usage\":{\"input_tokens\":3,\"output_tokens\":1,\"cache_read_input_tokens\":2,\"cache_creation_input_tokens\":2}}}\n\n",
    );
    for incoming in [
        json!({"usage_source":"late","provider_usage":{"future_usage":{"opaque":true}}}),
        json!({"prompt_tokens":3,"completion_tokens":1,"provider_usage":{
            "input_tokens":3,"output_tokens":1,"cache_read_input_tokens":2,
            "cache_creation_input_tokens":2}}),
    ] {
        let event = json!({"usage":incoming});
        collector.observe_chunk(format!("data: {event}\n\n").as_bytes());
        assert_eq!(collector.usage().unwrap()["total_tokens"], 8);
    }
    collector.observe_chunk(
        b"data: {\"usage\":{\"completion_tokens\":2,\"total_tokens\":99,\"provider_usage\":{\"output_tokens\":2}}}\n\n",
    );
    collector.finish();
    assert_eq!(collector.usage().unwrap()["total_tokens"], 99);
    assert_eq!(
        usage_summary_from_value(collector.usage()).total_tokens,
        Some(99)
    );
}

#[test]
fn collector_cache_overflow_keeps_explicit_total_unknown_in_log_and_billing_summaries() {
    for cache_counter in ["cache_read_input_tokens", "cache_creation_input_tokens"] {
        let mut collector = StreamResponseCollector::default();
        let start = json!({"usage":{
            "prompt_tokens":1,"completion_tokens":1,"total_tokens":2,
            "provider_usage":{"input_tokens":1,"output_tokens":1,cache_counter:0}
        }});
        let late = json!({"usage":{
            "total_tokens":null,"provider_usage":{cache_counter:i64::MAX}
        }});
        collector.observe_chunk(format!("data: {start}\n\n").as_bytes());
        collector.observe_chunk(format!("data: {late}\n\n").as_bytes());
        collector.finish();

        let usage = collector.usage().unwrap();
        assert_eq!(usage.get("total_tokens"), Some(&serde_json::Value::Null));
        assert_eq!(
            usage["provider_usage"],
            json!({"input_tokens":1,"output_tokens":1,cache_counter:i64::MAX})
        );
        let log_summary = usage_summary_from_value(Some(usage));
        assert_eq!(log_summary.prompt_tokens, Some(1));
        assert_eq!(log_summary.completion_tokens, Some(1));
        assert_eq!(log_summary.total_tokens, None);
        let billing_summary = crate::usage::usage_summary_from_value(Some(usage)).unwrap();
        assert_eq!(billing_summary.total_tokens, None);
        assert!(matches!(
            &billing_summary.cache_usage,
            crate::usage::CacheUsageNormalization::Invalid(_)
        ));
        assert_eq!(
            billing_summary.cache_usage.reason().as_deref(),
            Some("invalid_cache_token_usage:cache token total overflow")
        );
    }
}

#[test]
fn collector_summaries_distinguish_explicit_unknown_from_missing_total() {
    for (initial, expected) in [
        (json!({"prompt_tokens":3,"completion_tokens":2}), 5),
        (
            json!({"input_tokens":3,"output_tokens":2,"cache_read_input_tokens":1}),
            6,
        ),
    ] {
        for unknown in [false, true] {
            let mut usage = initial.clone();
            if unknown {
                usage["total_tokens"] = serde_json::Value::Null;
            }
            let event = json!({"usage":usage});
            let mut collector = StreamResponseCollector::default();
            collector.observe_chunk(format!("data: {event}\n\n").as_bytes());
            collector.finish();
            let expected = (!unknown).then_some(expected);
            assert_eq!(
                usage_summary_from_value(collector.usage()).total_tokens,
                expected
            );
            assert_eq!(
                crate::usage::usage_summary_from_value(collector.usage())
                    .unwrap()
                    .total_tokens,
                expected
            );
        }
    }
}

#[test]
fn collector_merges_anthropic_usage_observed_before_stream_failure() {
    let mut collector = StreamResponseCollector::default();
    collector.observe_chunk(
        br#"event: message_start
data: {"type":"message_start","message":{"usage":{"input_tokens":30,"cache_read_input_tokens":20,"cache_creation_input_tokens":10}}}

event: message_delta
data: {"type":"message_delta","delta":{},"usage":{"output_tokens":7}}

event: error
data: {"type":"error","error":{"code":"upstream_failed"}}

"#,
    );
    collector.finish();

    assert_eq!(
        collector.usage(),
        Some(&json!({
            "input_tokens": 30,
            "cache_read_input_tokens": 20,
            "cache_creation_input_tokens": 10,
            "output_tokens": 7
        }))
    );
    assert_eq!(
        collector.failure(),
        Some(&StreamFailureSummary {
            status_code: 502,
            error_code: "upstream_failed".to_string(),
        })
    );
    assert_eq!(
        usage_summary_from_value(collector.usage()),
        UsageSummary {
            // Anthropic reports 30 uncached + 20 cache reads + 10 cache writes.
            // Logs and billing use the same inclusive prompt total, retaining raw usage above.
            prompt_tokens: Some(60),
            completion_tokens: Some(7),
            total_tokens: Some(67),
        }
    );
}

#[test]
fn interim_usage_is_not_an_invoice_until_all_chat_choices_finish() {
    let mut collector = StreamResponseCollector::metering();
    collector.observe_chunk(b"data: {\"choices\":[{\"index\":0,\"finish_reason\":\"stop\"},{\"index\":1,\"delta\":{\"content\":\"A\"}}]}\n\n");
    let trailer =
        b"data: {\"choices\":[],\"usage\":{\"prompt_tokens\":30,\"completion_tokens\":3}}\n\n";
    collector.observe_chunk(trailer);
    assert!(!collector.has_final_usage());
    collector.observe_chunk(b"data: {\"choices\":[{\"index\":1,\"finish_reason\":\"stop\"}]}\n\n");
    assert!(!collector.has_final_usage());
    collector.observe_chunk(trailer);
    assert!(collector.has_final_usage());
}

#[test]
fn indexed_and_positional_choices_must_each_finish_before_final_usage() {
    let mut collector = StreamResponseCollector::metering();
    collector.observe_chunk(b"data: {\"choices\":[{\"index\":1,\"delta\":{\"content\":\"A\"}},{\"delta\":{\"content\":\"B\"}}]}\n\n");
    collector.observe_chunk(b"data: {\"choices\":[{\"index\":1,\"finish_reason\":\"stop\"}]}\n\n");
    let trailer =
        b"data: {\"choices\":[],\"usage\":{\"prompt_tokens\":30,\"completion_tokens\":3}}\n\n";
    collector.observe_chunk(trailer);
    assert!(!collector.has_final_usage());
    assert!(!collector.saw_terminal_event());
    collector.observe_chunk(b"data: {\"choices\":[{\"index\":1,\"finish_reason\":\"stop\"},{\"finish_reason\":\"stop\"}]}\n\n");
    collector.observe_chunk(trailer);
    assert!(collector.has_final_usage());
    assert!(collector.saw_terminal_event());
}

#[test]
fn length_limited_messages_keep_text_without_a_scanner_even_after_projection() {
    for projected in [false, true] {
        let mut collector = StreamResponseCollector::default();
        collector.observe_chunk(b"data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"text\":\"partial-key\"}}\n\n");
        if projected {
            let mut provider = StreamResponseCollector::metering();
            provider.observe_chunk(b"data: {\"choices\":[{\"finish_reason\":\"length\"}]}\n\n");
            collector.use_provider_facts(provider);
        } else {
            collector.observe_chunk(b"data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"max_tokens\"}}\n\n");
        }
        collector.observe_chunk(b"data: {\"type\":\"message_stop\"}\n\n");
        collector.finish();
        assert_eq!(
            collector.analysis_payload().unwrap()["events"][0]["delta"]["text"],
            "partial-key"
        );
        let (stored, truncated) = collector.into_payload(None);
        assert!(!truncated);
        assert_eq!(stored["events"][0]["delta"]["text"], "partial-key");
    }
}

#[test]
fn summary_codes_do_not_copy_provider_credentials_or_messages() {
    for code in [
        format!("gwk_{}.{}", "a".repeat(32), "b".repeat(64)),
        format!("oat_{}", "a".repeat(43)),
        format!("ort_{}", "b".repeat(43)),
        "private text".into(),
        "x".repeat(65),
    ] {
        let mut collector = StreamResponseCollector::metering();
        collector
            .observe_chunk(format!("event: error\ndata: {}\n\n", json!({"code":code})).as_bytes());
        assert_eq!(collector.failure().unwrap().error_code, "stream_error");
    }
}

#[test]
fn synthesized_event_names_count_towards_capture_but_not_metering() {
    let mut collector = StreamResponseCollector::with_payload_policy(RequestLogPayloadPolicy::new(
        RequestLogPayloadCaptureMode::RedactedPayloads,
        1024,
        128,
        20,
        Vec::new(),
    ));
    collector.observe_chunk(
        format!(
            "event: {}\ndata: {{\"usage\":{{\"completion_tokens\":7}}}}\n\ndata: [DONE]\n\n",
            "z".repeat(256)
        )
        .as_bytes(),
    );
    collector.finish();
    assert_eq!(collector.usage().unwrap()["completion_tokens"], 7);
    assert!(collector.analysis_payload().is_none());
    assert!(collector.into_payload(None).1);
}

#[test]
fn collector_reads_nested_responses_failure() {
    let mut collector = StreamResponseCollector::default();

    let observation = collector.observe_chunk(
        br#"event: response.failed
data: {"type":"response.failed","response":{"status":"failed","error":{"code":"server_error","message":"boom"}}}

"#,
    );

    assert!(observation.has_terminal_event);
    assert!(observation.ends_stream);
    assert_eq!(
        collector.failure(),
        Some(&StreamFailureSummary {
            status_code: 502,
            error_code: "server_error".to_string(),
        })
    );
}

#[test]
fn collector_defaults_responses_failure_without_error_details() {
    let mut collector = StreamResponseCollector::default();

    let observation = collector.observe_chunk(
        br#"data: {"type":"response.failed","response":{"status":"failed"}}

"#,
    );

    assert!(observation.ends_stream);
    assert_eq!(
        collector.failure(),
        Some(&StreamFailureSummary {
            status_code: 502,
            error_code: "stream_error".to_string(),
        })
    );
}

#[test]
fn collector_ends_responses_at_protocol_terminal_event() {
    for event_type in [
        "response.completed",
        "response.incomplete",
        "response.failed",
    ] {
        let mut collector = StreamResponseCollector::default();
        let chunk = format!(
            "event: {event_type}\ndata: {{\"type\":\"{event_type}\",\"response\":{{\"usage\":{{\"input_tokens\":2,\"output_tokens\":1,\"total_tokens\":3}}}}}}\n\n"
        );
        let terminal = collector.observe_chunk(chunk.as_bytes());
        assert!(terminal.has_terminal_event, "{event_type}");
        assert!(terminal.ends_stream, "{event_type}");
        assert!(terminal.has_usage, "{event_type}");
        assert_eq!(collector.usage().unwrap()["total_tokens"], 3);
    }
}

#[test]
fn collector_keeps_chat_open_after_finish_reason_for_trailing_usage() {
    let mut collector = StreamResponseCollector::default();
    let finish = collector
        .observe_chunk(b"data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n");
    assert!(finish.has_terminal_event);
    assert!(!finish.ends_stream);
    let usage = collector.observe_chunk(
        b"data: {\"choices\":[],\"usage\":{\"prompt_tokens\":2,\"completion_tokens\":1,\"total_tokens\":3}}\n\n",
    );
    assert!(usage.has_usage);
    assert!(!usage.ends_stream);
    assert_eq!(collector.usage().unwrap()["total_tokens"], 3);
    assert!(collector.observe_chunk(b"data: [DONE]\n\n").ends_stream);
}

#[test]
fn collector_retains_response_id_before_terminal_delivery_with_capture_disabled() {
    let policy =
        RequestLogPayloadPolicy::new(RequestLogPayloadCaptureMode::Disabled, 0, 0, 0, Vec::new());
    let mut collector = StreamResponseCollector::with_payload_policy(policy);
    let first = collector.observe_chunk(
        b"event: response.created\ndata: {\"type\":\"response.created\",\"response\":{\"id\":\"resp_",
    );
    assert!(!first.has_terminal_event);
    assert_eq!(collector.response_id(), None);

    collector.observe_chunk(b"created\"}}\n\n");
    assert_eq!(collector.response_id(), Some("resp_created"));

    let terminal = collector.observe_chunk(
        b"data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_completed\"}}\n\n",
    );
    assert!(terminal.has_terminal_event);
    assert_eq!(collector.response_id(), Some("resp_completed"));
    assert_eq!(collector.analysis_payload(), None);
    collector.finish();
    assert_eq!(collector.response_id(), Some("resp_completed"));
}

#[test]
fn collector_recognizes_root_response_id_from_sse_event_name() {
    let mut collector = StreamResponseCollector::default();
    collector.observe_chunk(b"event: response.created\ndata: {\"id\":\"resp_root\"}\n\n");
    assert_eq!(collector.response_id(), Some("resp_root"));
}

#[test]
fn named_terminal_with_non_string_type_still_finishes_and_reports_usage() {
    let mut collector = StreamResponseCollector::default();
    let observed = collector.observe_chunk(b"event: response.completed\ndata: {\"type\":null,\"response\":{\"id\":\"resp_named\",\"usage\":{\"output_tokens\":3}}}\n\n");
    assert!(observed.ends_stream);
    assert_eq!(collector.response_id(), Some("resp_named"));
    assert_eq!(collector.usage().unwrap()["output_tokens"], 3);
}

#[test]
fn collector_retains_id_from_terminal_only_incomplete_response() {
    let mut collector = StreamResponseCollector::default();
    let terminal = collector.observe_chunk(
        b"data: {\"type\":\"response.incomplete\",\"response\":{\"id\":\"resp_incomplete\",\"status\":\"incomplete\"}}\n\n",
    );
    assert!(terminal.has_terminal_event);
    assert_eq!(collector.failure(), None);
    assert_eq!(collector.response_id(), Some("resp_incomplete"));
}

#[test]
fn collector_ignores_other_event_ids() {
    let mut collector = StreamResponseCollector::default();
    collector.observe_chunk(
        b"data: {\"id\":\"chatcmpl_a\",\"choices\":[]}\n\ndata: {\"type\":\"response.output_item.added\",\"id\":\"item_a\"}\n\n",
    );
    assert_eq!(collector.response_id(), None);
}

#[test]
fn collector_bounds_response_identifiers_without_truncation() {
    let mut collector = StreamResponseCollector::default();
    for id in [json!(null), json!(42), json!(""), json!("a".repeat(257))] {
        let event = json!({"type": "response.completed", "response": {"id": id}});
        collector.observe_chunk(format!("data: {event}\n\n").as_bytes());
        assert_eq!(collector.response_id(), None);
    }
    let id = "a".repeat(256);
    let event = json!({"type": "response.completed", "response": {"id": id}});
    collector.observe_chunk(format!("data: {event}\n\n").as_bytes());
    assert_eq!(collector.response_id(), Some(id.as_str()));
}

#[test]
fn request_summary_uses_provider_totals_without_cache_accounting() {
    assert_eq!(
        usage_summary_from_value(Some(&json!({
            "prompt_tokens": 100,
            "completion_tokens": 20,
            "total_tokens": 120,
            "prompt_tokens_details": {"cached_tokens": 40}
        }))),
        UsageSummary {
            prompt_tokens: Some(100),
            completion_tokens: Some(20),
            total_tokens: Some(120),
        }
    );
}

#[test]
fn collector_ignores_synthetic_anthropic_zero_usage_fallback() {
    let mut collector = StreamResponseCollector::default();

    let observation = collector.observe_chunk(
        br#"event: message_delta
data: {"type":"message_delta","delta":{"stop_reason":"end_turn","stop_sequence":null},"usage":{"input_tokens":0,"output_tokens":0}}

event: message_stop
data: {"type":"message_stop"}

"#,
    );
    assert!(observation.ends_stream);
    collector.finish();

    assert_eq!(collector.usage(), None);
}

#[test]
fn collector_reassembles_split_utf8_and_error_frames() {
    let mut collector = StreamResponseCollector::default();

    collector.observe_chunk(b"data: {\"delta\":\"");
    collector.observe_chunk(&[0xF0, 0x9F]);
    collector.observe_chunk(&[
        0x99, 0x82, b'"', b'}', b'\n', b'\n', b'd', b'a', b't', b'a', b':', b'{', b'"', b'e', b'r',
        b'r', b'o', b'r', b'"', b':', b'{', b'"', b'c', b'o', b'd', b'e', b'"', b':', b'"', b'u',
        b'p', b's', b't', b'r', b'e', b'a', b'm', b'_', b'b', b'a', b'd', b'"', b'}', b'}',
    ]);
    collector.observe_chunk(b"\n\n");
    collector.finish();

    assert_eq!(
        collector.failure(),
        Some(&StreamFailureSummary {
            status_code: 502,
            error_code: "upstream_bad".to_string(),
        })
    );
}

#[test]
fn collector_accepts_data_prefix_without_space() {
    let mut collector = StreamResponseCollector::default();

    collector.observe_chunk(b"data:{\"value\":1}\n\ndata: [DONE]\n\n");
    collector.finish();

    let (payload, truncated) = collector.into_payload(None);
    assert!(!truncated);
    assert_eq!(payload["events"][0]["value"], 1);
}

#[test]
fn collector_reports_first_output_usage_and_terminal_events() {
    let mut collector = StreamResponseCollector::default();

    let role = collector.observe_chunk(
        br#"data: {"choices":[{"delta":{"role":"assistant"},"finish_reason":null}]}

"#,
    );
    assert!(!role.has_output);

    let output = collector.observe_chunk(
        br#"data: {"choices":[{"delta":{"content":"hello"},"finish_reason":null}],"usage":{"prompt_tokens":2}}

"#,
    );
    assert!(output.has_output);
    assert!(output.has_usage);
    assert!(!output.has_terminal_event);

    let finish_reason = collector.observe_chunk(
        br#"data: {"choices":[{"delta":{},"finish_reason":"stop"}]}

"#,
    );
    assert!(finish_reason.has_terminal_event);
    assert!(!finish_reason.ends_stream);

    let done = collector.observe_chunk(b"data: [DONE]\n\n");
    assert!(done.has_terminal_event);
    assert!(done.ends_stream);
}

#[test]
fn bedrock_reasoning_is_semantic_output_but_not_public_text() {
    let mut collector = StreamResponseCollector::default();
    let frame = |blocks| {
        let value = json!({"choices":[{"delta":{"provider_metadata":{"aws_bedrock":{
            "reasoning":{"source":"bedrock_converse_stream","blocks":blocks}
        }}}}]});
        format!("data: {value}\n\n")
    };
    let metadata = frame(json!([
        {"type":"reasoning_signature","signature":"signature"},
        {"type":"reasoning_text","text":""}
    ]));
    let observation = collector.observe_chunk(metadata.as_bytes());
    assert!(!observation.has_output);
    assert!(!observation.has_text);

    let reasoning = frame(json!([{"type":"reasoning_text","text":"thought"}]));
    let observation = collector.observe_chunk(reasoning.as_bytes());
    assert!(observation.has_output);
    assert!(!observation.has_text);

    let text =
        collector.observe_chunk(b"data: {\"choices\":[{\"delta\":{\"content\":\"answer\"}}]}\n\n");
    assert!(text.has_text);
}

#[test]
fn collector_reports_responses_and_anthropic_output_deltas() {
    let mut collector = StreamResponseCollector::default();

    let responses = collector.observe_chunk(
        br#"data: {"type":"response.output_text.delta","delta":"hello"}

"#,
    );
    assert!(responses.has_output);

    let anthropic = collector.observe_chunk(
        br#"event: content_block_delta
data: {"type":"content_block_delta","delta":{"type":"text_delta","text":"world"}}

"#,
    );
    assert!(anthropic.has_output);
}

#[test]
fn collector_ignores_empty_anthropic_delta_metadata() {
    let mut collector = StreamResponseCollector::default();

    let empty_thinking = collector.observe_chunk(
        br#"event: content_block_delta
data: {"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":""}}

"#,
    );
    assert!(!empty_thinking.has_output);

    let unknown_metadata = collector.observe_chunk(
        br#"event: content_block_delta
data: {"type":"content_block_delta","delta":{"type":"metadata_delta","sequence":1}}

"#,
    );
    assert!(!unknown_metadata.has_output);

    let thinking = collector.observe_chunk(
        br#"event: content_block_delta
data: {"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"reason"}}

"#,
    );
    assert!(thinking.has_output);

    let tool_input = collector.observe_chunk(
        br#"event: content_block_delta
data: {"type":"content_block_delta","delta":{"type":"input_json_delta","partial_json":"{}"}}

"#,
    );
    assert!(tool_input.has_output);
}

#[test]
fn stream_collector_counts_invoked_tools_from_sse_events() {
    let mut collector = StreamResponseCollector::default();

    collector.observe_chunk(
        br#"data: {"choices":[{"delta":{"tool_calls":[{"id":"call_1","type":"function"}]}}]}

data: {"choices":[{"delta":{"tool_calls":[{"id":"call_1","type":"function"}]}}]}

data: {"output":[{"id":"call_2","type":"function_call"}]}

"#,
    );
    collector.finish();

    assert_eq!(collector.invoked_tool_count(), 2);
}

#[test]
fn stream_collector_ignores_chat_tool_call_delta_fragments_without_ids() {
    let mut collector = StreamResponseCollector::default();

    collector.observe_chunk(
        br#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","type":"function"}]}}]}

data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"city\""}}]}}]}

data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":":\"London\"}"}}]}}]}

"#,
    );
    collector.finish();

    assert_eq!(collector.invoked_tool_count(), 1);
}

#[test]
fn stream_collector_counts_distinct_tool_names_from_opening_deltas() {
    let mut collector = StreamResponseCollector::default();

    collector.observe_chunk(
        br#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","type":"function","function":{"name":"search","arguments":""}}]}}]}

data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{}"}}]}}]}

data: {"choices":[{"delta":{"tool_calls":[{"index":1,"id":"call_2","type":"function","function":{"name":"search","arguments":""}}]}}]}

data: {"choices":[{"delta":{"tool_calls":[{"index":2,"id":"call_3","type":"function","function":{"name":"fetch","arguments":""}}]}}]}

"#,
    );
    collector.finish();

    assert_eq!(collector.invoked_tool_count(), 3);
    assert_eq!(collector.invoked_distinct_tool_count(), 2);
}

#[test]
fn stream_collector_counts_anthropic_messages_tool_use_starts() {
    let mut collector = StreamResponseCollector::default();

    collector.observe_chunk(
        br#"event: content_block_start
data: {"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"toolu_1","name":"lookup","input":{}}}

event: content_block_delta
data: {"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{}"}}

event: content_block_start
data: {"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_1","name":"lookup","input":{}}}

"#,
    );
    collector.finish();

    assert_eq!(collector.invoked_tool_count(), 1);
}

#[test]
fn stream_collector_counts_responses_mcp_and_hosted_tool_calls() {
    let mut collector = StreamResponseCollector::default();

    collector.observe_chunk(
        br#"event: response.output_item.added
data: {"type":"response.output_item.added","item":{"type":"mcp_call","id":"mcp_1","server_label":"github","name":"create_issue"}}

event: response.output_item.added
data: {"type":"response.output_item.added","item":{"type":"web_search_call","id":"ws_1","status":"in_progress"}}

event: response.completed
data: {"type":"response.completed","response":{"output":[{"type":"mcp_call","id":"mcp_1","server_label":"github","name":"create_issue"},{"type":"web_search_call","id":"ws_1","status":"completed"}]}}

"#,
    );
    collector.finish();

    assert_eq!(collector.invoked_tool_count(), 2);
    assert_eq!(collector.invoked_distinct_tool_count(), 2);
    assert_eq!(collector.invoked_tool_counts().mcp_calls, 1);
}

#[test]
fn collector_reports_the_served_service_tier_of_each_protocol() {
    let cases: [(&[u8], Option<ServiceTier>); 4] = [
        // Chat repeats the tier on every chunk, including the final usage chunk.
        (
            br#"data: {"choices":[{"delta":{"content":"ok"}}],"service_tier":"priority"}

data: {"choices":[],"usage":{"prompt_tokens":3,"completion_tokens":1},"service_tier":"priority"}

data: [DONE]

"#,
            Some(ServiceTier::Priority),
        ),
        // Responses echoes the requested `auto` first; completion names the served tier.
        (
            br#"event: response.created
data: {"type":"response.created","response":{"id":"resp_1","service_tier":"auto"}}

event: response.completed
data: {"type":"response.completed","response":{"id":"resp_1","service_tier":"flex"}}

"#,
            Some(ServiceTier::Flex),
        ),
        // Anthropic reports the speed it served in the message usage.
        (
            br#"event: message_start
data: {"type":"message_start","message":{"usage":{"input_tokens":3,"speed":"standard"}}}

"#,
            Some(ServiceTier::Default),
        ),
        (
            b"data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\n",
            None,
        ),
    ];
    for (stream, expected) in cases {
        let mut collector = StreamResponseCollector::default();
        collector.observe_chunk(stream);
        assert_eq!(
            collector.served_service_tier(),
            expected,
            "{}",
            String::from_utf8_lossy(stream)
        );
    }
}
