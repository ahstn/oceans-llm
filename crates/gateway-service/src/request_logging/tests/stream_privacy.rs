use std::{collections::BTreeMap, sync::Arc};

use gateway_core::RequestTags;
use serde_json::{Value, json};

use crate::redaction::{
    PayloadSecretRedactor, RequestLogPayloadCaptureMode, RequestLogPayloadPolicy,
    redact_stream_events,
};

use super::super::{
    RequestLogging, StreamFailureSummary, StreamLogResultInput, StreamResponseCollector,
};
use super::{
    InMemoryRepo, policy, sample_icon_metadata, sample_request, sample_service_account_auth,
};

const SECRET: &str = "fixture-secret-value";

fn fixture_redactor(value: &mut Value) {
    match value {
        Value::String(text) => *text = text.replace(SECRET, "[REDACTED]"),
        Value::Array(values) => values.iter_mut().for_each(fixture_redactor),
        Value::Object(values) => values.values_mut().for_each(fixture_redactor),
        _ => {}
    }
}

fn collector() -> StreamResponseCollector {
    StreamResponseCollector::with_payload_policy(
        RequestLogPayloadPolicy::default()
            .with_secret_redactor(PayloadSecretRedactor::new(fixture_redactor)),
    )
}

fn observe(collector: &mut StreamResponseCollector, value: Value) {
    collector.observe_chunk(format!("data: {value}\n\n").as_bytes());
}

fn capture(events: Vec<Value>) -> Value {
    let mut collector = collector();
    for event in events {
        observe(&mut collector, event);
    }
    collector.observe_chunk(b"data: [DONE]\n\n");
    collector.finish();
    collector.into_payload(None).0
}

/// The analysis and stored views of a capture that must be complete.
fn views(mut collector: StreamResponseCollector, events: Vec<Value>, done: bool) -> [Value; 2] {
    for event in events {
        observe(&mut collector, event);
    }
    if done {
        collector.observe_chunk(b"data: [DONE]\n\n");
    }
    collector.finish();
    let analysis = collector
        .analysis_payload()
        .expect("a complete capture is analyzed");
    let (stored, truncated) = collector.into_payload(None);
    assert!(!truncated, "{stored}");
    assert_eq!(stored["incomplete"], false, "{stored}");
    [analysis, stored]
}

#[test]
fn split_text_reasoning_and_tool_json_are_masked_in_each_protocol() {
    let cases = [
        vec![
            json!({"choices":[{"index":0,"delta":{"content":"fixture-secret-","reasoning_content":"fixture-secret-"}}]}),
            json!({"choices":[{"index":0,"delta":{"content":"value","reasoning_content":"value"}}]}),
        ],
        vec![
            json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","function":{"name":"read","arguments":"{\"value\":\"fixture-secret-"}}]}}]}),
            json!({"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"value\"}"}}]}}]}),
        ],
        vec![
            json!({"type":"content_block_start","index":2,"content_block":{"type":"text","text":"fixture-secret-"}}),
            json!({"type":"content_block_delta","index":2,"delta":{"type":"text_delta","text":"value"}}),
        ],
        vec![
            json!({"type":"content_block_delta","index":1,"delta":{"type":"thinking_delta","thinking":"fixture-secret-"}}),
            json!({"type":"content_block_delta","index":1,"delta":{"type":"thinking_delta","thinking":"value"}}),
        ],
        vec![
            json!({"type":"content_block_delta","index":3,"delta":{"type":"input_json_delta","partial_json":"{\"value\":\"fixture-secret-"}}),
            json!({"type":"content_block_delta","index":3,"delta":{"type":"input_json_delta","partial_json":"value\"}"}}),
        ],
        vec![
            json!({"type":"response.output_text.delta","item_id":"msg_1","content_index":0,"delta":"fixture-secret-"}),
            json!({"type":"response.output_text.delta","item_id":"msg_1","output_index":2,"content_index":0,"delta":"value"}),
        ],
        vec![
            json!({"type":"response.output_text.delta","output_index":0,"delta":"fixture-secret-"}),
            json!({"type":"response.output_text.delta","output_index":0,"content_index":0,"delta":"value"}),
        ],
        vec![
            json!({"type":"response.reasoning_summary_text.delta","output_index":0,"summary_index":0,"delta":"fixture-secret-"}),
            json!({"type":"response.reasoning_summary_text.delta","output_index":0,"summary_index":0,"delta":"value"}),
        ],
        vec![
            json!({"type":"response.function_call_arguments.delta","item_id":"fc_1","delta":"{\"value\":\"fixture-secret-"}),
            json!({"type":"response.function_call_arguments.delta","item_id":"fc_1","delta":"value\"}"}),
        ],
    ];
    for events in cases {
        let payload = capture(events);
        let stored = payload.to_string();
        assert!(!stored.contains("fixture-secret-"), "{stored}");
        assert!(!stored.contains("value\\\"}"), "{stored}");
        assert!(stored.contains("[REDACTED]"), "{stored}");
    }
}

#[test]
fn channel_identity_keeps_choices_blocks_and_tool_calls_separate() {
    let payload = capture(vec![
        json!({"choices":[{"index":0,"delta":{"content":"fixture-secret-"}},{"index":1,"delta":{"content":"value"}}]}),
        json!({"choices":[{"index":1,"delta":{"content":" harmless"}},{"index":0,"delta":{"content":"safe"}}]}),
        json!({"type":"content_block_delta","index":0,"delta":{"text":"fixture-secret-"}}),
        json!({"type":"content_block_delta","index":1,"delta":{"thinking":"value"}}),
        json!({"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"value\":\"fixture-secret-"}},{"index":1,"function":{"arguments":"{\"value\":\"value"}}]}}]}),
        json!({"choices":[{"delta":{"tool_calls":[{"index":1,"function":{"arguments":" safe\"}"}},{"index":0,"function":{"arguments":"safe\"}"}}]}}]}),
    ]);
    assert_eq!(
        payload["events"][0]["choices"][0]["delta"]["content"],
        "fixture-secret-"
    );
    assert_eq!(payload["events"][2]["delta"]["text"], "fixture-secret-");
    assert_eq!(
        payload["events"][4]["choices"][0]["delta"]["tool_calls"][0]["function"]["arguments"],
        "{\"value\":\"fixture-secret-"
    );
}

#[test]
fn secrets_split_across_answer_parts_mask_only_the_parts_they_span() {
    let text = |index: u64, text: &str| json!({"type":"content_block_delta","index":index,"delta":{"type":"text_delta","text":text}});
    let output = |output_index: u64, content_index: u64, delta: &str| json!({"type":"response.output_text.delta","output_index":output_index,"content_index":content_index,"delta":delta});
    let message = |parts: &[&str]| {
        let parts: Vec<_> = parts
            .iter()
            .map(|text| json!({"type":"output_text","text":text}))
            .collect();
        json!({"type":"message","content":parts})
    };
    let cases = [
        // Native text blocks around a tool call form one answer; thinking is apart.
        (
            vec![
                text(0, "safe "),
                text(1, "fixture-secret-"),
                json!({"type":"content_block_delta","index":2,"delta":{"type":"thinking_delta","thinking":"value"}}),
                json!({"type":"content_block_start","index":3,"content_block":{"type":"tool_use","id":"toolu_1","name":"read","input":{}}}),
                json!({"type":"content_block_delta","index":3,"delta":{"type":"input_json_delta","partial_json":"{\"q\":\"safe\"}"}}),
                text(4, "value"),
                text(5, " safe"),
            ],
            vec!["/events/1/delta/text", "/events/5/delta/text"],
            vec![
                ("/events/0/delta/text", "safe "),
                ("/events/2/delta/thinking", "value"),
                ("/events/4/delta/partial_json", "{\"q\":\"safe\"}"),
                ("/events/6/delta/text", " safe"),
            ],
        ),
        // One item's content parts form one answer in deltas and snapshots alike;
        // another item's text is a separate answer.
        (
            vec![
                output(0, 0, "fixture-secret-"),
                output(0, 1, "value"),
                output(1, 0, "safe"),
                json!({"type":"response.output_item.done","output_index":0,"item":message(&["fixture-secret-", "value"])}),
                json!({"type":"response.completed","response":{"output":[message(&["fixture-secret-", "value"]), message(&["safe"])]}}),
            ],
            vec![
                "/events/0/delta",
                "/events/1/delta",
                "/events/3/item/content/0/text",
                "/events/3/item/content/1/text",
                "/events/4/response/output/0/content/0/text",
                "/events/4/response/output/0/content/1/text",
            ],
            vec![
                ("/events/2/delta", "safe"),
                ("/events/4/response/output/1/content/0/text", "safe"),
            ],
        ),
        // Reasoning summary parts, and parts sent only in a final snapshot.
        (
            vec![
                json!({"type":"response.reasoning_summary_text.delta","output_index":0,"summary_index":0,"delta":"fixture-secret-"}),
                json!({"type":"response.reasoning_summary_text.delta","output_index":0,"summary_index":1,"delta":"value"}),
                json!({"type":"response.completed","response":{"output":[{"type":"reasoning","summary":[]}, message(&["safe ", "fixture-secret-", "value"])]}}),
            ],
            vec![
                "/events/0/delta",
                "/events/1/delta",
                "/events/2/response/output/1/content/1/text",
                "/events/2/response/output/1/content/2/text",
            ],
            vec![("/events/2/response/output/1/content/0/text", "safe ")],
        ),
    ];
    for (events, masked, kept) in cases {
        for payload in views(collector(), events, true) {
            for pointer in &masked {
                assert_eq!(payload.pointer(pointer).unwrap(), "[REDACTED]", "{payload}");
            }
            for (pointer, text) in &kept {
                assert_eq!(payload.pointer(pointer).unwrap(), text, "{payload}");
            }
        }
    }
    // Blocks named only by the SSE event line join the same way.
    let mut collector = collector();
    for (index, text) in [(0, "fixture-secret-"), (1, "value")] {
        let data = json!({"index":index,"delta":{"type":"text_delta","text":text}});
        collector.observe_chunk(format!("event: content_block_delta\ndata: {data}\n\n").as_bytes());
    }
    collector.observe_chunk(b"event: message_stop\ndata: {}\n\n");
    collector.finish();
    let stored = collector.into_payload(None).0;
    for index in 0..2 {
        assert_eq!(
            stored["events"][index]["delta"]["text"], "[REDACTED]",
            "{stored}"
        );
    }
}

#[test]
fn indexed_and_positional_choices_are_redacted_separately() {
    for snapshot in [false, true] {
        // Indexed choice 1 splits a secret around a fragment of positional choice 1.
        let mut events = vec![
            json!({"choices":[{"index":1,"delta":{"content":"fixture-secret-"}}]}),
            json!({"choices":[{"index":0,"delta":{"content":"zero"}},{"delta":{"content":" SAFE "}}]}),
            json!({"choices":[{"index":1,"delta":{"content":"value"}}]}),
        ];
        if snapshot {
            events.push(json!({"choices":[{"index":1,"message":{"content":SECRET}},{"message":{"content":"positional"}}]}));
        }
        for payload in views(collector(), events, true) {
            for event in [0, 2] {
                assert_eq!(
                    payload["events"][event]["choices"][0]["delta"]["content"], "[REDACTED]",
                    "{payload}"
                );
            }
            let choices = &payload["events"][1]["choices"];
            assert_eq!(choices[0]["delta"]["content"], "zero", "{payload}");
            assert_eq!(choices[1]["delta"]["content"], " SAFE ", "{payload}");
            if snapshot {
                let choices = &payload["events"][3]["choices"];
                assert_eq!(choices[0]["message"]["content"], "[REDACTED]", "{payload}");
                assert_eq!(choices[1]["message"]["content"], "positional", "{payload}");
            }
        }
    }
}

#[test]
fn structural_tool_secrets_and_json_escapes_are_masked() {
    for arguments in [
        "{\"password\":\"not-a-scanner-match\"}",
        "{\"value\":\"fixture-secret-\\u0076alue\"}",
    ] {
        let split = arguments.len() / 2;
        let payload = capture(vec![
            json!({"choices":[{"delta":{"function_call":{"arguments":&arguments[..split]}}}]}),
            json!({"choices":[{"delta":{"function_call":{"arguments":&arguments[split..]}}}]}),
        ]);
        assert_eq!(
            payload["events"][0]["choices"][0]["delta"]["function_call"]["arguments"],
            "[REDACTED]"
        );
        assert_eq!(
            payload["events"][1]["choices"][0]["delta"]["function_call"]["arguments"],
            "[REDACTED]"
        );
    }
}

#[test]
fn mcp_argument_deltas_use_structural_redaction_without_a_scanner() {
    for arguments in [
        "{\"password\":\"private-value\"}",
        "{\"pass\\u0077ord\":\"private-value\"}",
    ] {
        let split = arguments.len() / 2;
        let mut events = vec![
            json!({"type":"response.mcp_call_arguments.delta","output_index":0,"delta":&arguments[..split]}),
            json!({"type":"response.mcp_call_arguments.delta","output_index":0,"delta":&arguments[split..]}),
            json!({"type":"response.mcp_call_arguments.delta","output_index":1,"delta":"{\"query\":\"safe\"}"}),
        ];
        assert!(redact_stream_events(
            &mut events,
            &RequestLogPayloadPolicy::default(),
            true,
        ));
        assert_eq!(events[0]["delta"], "[REDACTED]");
        assert_eq!(events[1]["delta"], "[REDACTED]");
        assert_eq!(events[2]["delta"], "{\"query\":\"safe\"}");
    }
}

#[test]
fn mcp_argument_snapshots_and_deltas_share_an_owner() {
    for (delta, arguments) in [
        ("{}", "{\"password\":\"private-value\"}"),
        ("{\"password\":\"private-value\"}", "{}"),
    ] {
        for snapshot in [
            json!({"type":"response.mcp_call_arguments.done","item_id":"mcp_1","output_index":0,"arguments":arguments}),
            json!({"type":"response.output_item.done","output_index":0,"item":{"id":"mcp_1","type":"mcp_call","arguments":arguments}}),
            json!({"type":"response.completed","response":{"output":[{"id":"mcp_1","type":"mcp_call","arguments":arguments}]}}),
        ] {
            let snapshot_pointer = match snapshot["type"].as_str().unwrap() {
                "response.mcp_call_arguments.done" => "/arguments",
                "response.output_item.done" => "/item/arguments",
                _ => "/response/output/0/arguments",
            };
            let mut events = vec![
                json!({"type":"response.mcp_call_arguments.delta","item_id":"mcp_1","delta":delta}),
                snapshot,
                json!({"type":"response.mcp_call_arguments.delta","output_index":1,"delta":"{\"query\":\"safe\"}"}),
            ];
            assert!(redact_stream_events(
                &mut events,
                &RequestLogPayloadPolicy::default(),
                true,
            ));
            assert_eq!(events[0]["delta"], "[REDACTED]");
            assert_eq!(events[1].pointer(snapshot_pointer).unwrap(), "[REDACTED]");
            assert_eq!(events[2]["delta"], "{\"query\":\"safe\"}");
        }
    }
}

#[test]
fn escaped_message_extension_keys_are_masked_without_channel_collisions() {
    let payload = capture(vec![
        json!({"type":"content_block_start","index":0,"content_block":{"type":"text","extension/~":"fixture-secret-","extension":{"~":"fixture-secret-"}}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","extension/~":"value","extension":{"~":"safe"}}}),
    ]);
    assert_eq!(
        payload["events"][0]["content_block"]["extension/~"],
        "[REDACTED]"
    );
    assert_eq!(payload["events"][1]["delta"]["extension/~"], "[REDACTED]");
    // Different extension paths must not be joined into a fictitious secret.
    let payload = capture(vec![
        json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","extension/~":"fixture-secret-"}}),
        json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","extension":{"~":"value"}}}),
    ]);
    assert_eq!(
        payload["events"][0]["delta"]["extension/~"],
        "fixture-secret-"
    );
    assert_eq!(payload["events"][1]["delta"]["extension"]["~"], "value");
}

#[test]
fn token_bytes_and_opaque_duplicates_are_absent_from_storage_and_analysis() {
    let mut collector = collector();
    for part in ["fixture-secret-", "value"] {
        let bytes = part.as_bytes();
        observe(
            &mut collector,
            json!({
                "choices":[{
                    "index":0,
                    "delta":{
                        "content":part,
                        "audio":{"data":"Zml4dHVyZS1zZWNyZXQtdmFsdWU="},
                        "provider_metadata":{"vendor":{"unknown_copy":bytes}},
                        "metadata":{"unknown_copy":bytes},
                        "token_ids":[120,121]
                    },
                    "logprobs":{"content":[{
                        "token":part,
                        "bytes":bytes,
                        "top_logprobs":[{"token":part,"bytes":bytes}]
                    }]}
                }]
            }),
        );
    }
    observe(
        &mut collector,
        json!({"type":"response.output_text.done","output_index":0,"text":SECRET,"logprobs":[{"token":SECRET,"bytes":SECRET.as_bytes()}]}),
    );
    collector.observe_chunk(b"data: [DONE]\n\n");
    collector.finish();
    let analysis = collector.analysis_payload().unwrap();
    let stored = collector.into_payload(None).0;
    for payload in [analysis, stored] {
        for event in &payload["events"].as_array().unwrap()[..2] {
            assert_eq!(event["choices"][0]["delta"]["content"], "[REDACTED]");
            assert!(event["choices"][0].get("logprobs").is_none());
            for field in ["audio", "provider_metadata", "metadata", "token_ids"] {
                assert!(event["choices"][0]["delta"].get(field).is_none());
            }
        }
        assert_eq!(payload["events"][2]["text"], "[REDACTED]");
        assert!(payload["events"][2].get("logprobs").is_none());
    }
}

#[test]
fn incomplete_streams_without_a_scanner_keep_text_reasoning_and_opaque_fields() {
    let original = vec![
        json!({
            "choices":[{
                "index":0,
                "delta":{
                    "content":"fixture-secret-",
                    "reasoning_content":"thinking",
                    "tool_calls":[{"index":0,"function":{"name":"read","arguments":"{\"q\":\"safe\"}"}}],
                    "audio":{"data":"Zml4dHVyZQ==","transcript":"spoken"},
                    "provider_metadata":{"vendor":{"native_event":{"text":"fixture-secret-"},"thought_signature":"opaque"}}
                },
                "logprobs":{"content":[{"bytes":SECRET.as_bytes()}]},
                "finish_reason":"length"
            }],
            "metadata":{"trace":"kept"},
            "tokens":[102,105]
        }),
        json!({"type":"content_block_start","index":1,"content_block":{"type":"redacted_thinking","data":"opaque"}}),
        json!({"type":"response.output_text.delta","output_index":2,"delta":"partial","logprobs":[{"bytes":[112]}]}),
    ];
    let mut events = original.clone();
    assert!(redact_stream_events(
        &mut events,
        &RequestLogPayloadPolicy::default(),
        false,
    ));
    assert_eq!(events, original);
}

#[test]
fn masked_tool_arguments_without_a_scanner_also_drop_replay_and_token_copies() {
    for (arguments, complete) in [
        ("{\"path\":\"/tmp/", false),
        ("{\"password\":\"private-value\"}", true),
    ] {
        let split = arguments.len() / 2;
        let event = |part: &str| {
            json!({
                "choices":[{
                    "index":0,
                    "delta":{
                        "content":"kept",
                        "tool_calls":[{"index":0,"function":{"arguments":part}}],
                        "provider_metadata":{"vendor":{"native_event":{"partial_json":part},"trace":"kept"}}
                    },
                    "logprobs":{"content":[{"bytes":part.as_bytes()}]}
                }],
                "token_ids":[1,2]
            })
        };
        let mut events = vec![event(&arguments[..split]), event(&arguments[split..])];
        assert!(redact_stream_events(
            &mut events,
            &RequestLogPayloadPolicy::default(),
            complete,
        ));
        for event in &events {
            let choice = &event["choices"][0];
            assert_eq!(
                choice["delta"]["tool_calls"][0]["function"]["arguments"],
                "[REDACTED]"
            );
            assert_eq!(choice["delta"]["content"], "kept");
            assert_eq!(
                choice["delta"]["provider_metadata"],
                json!({"vendor":{"trace":"kept"}})
            );
            assert!(choice.get("logprobs").is_none());
            assert!(event.get("token_ids").is_none());
        }
    }
}

#[test]
fn object_tool_arguments_without_a_scanner_are_checked_like_argument_strings() {
    let copies = json!({
        "provider_metadata":{"vendor":{"native_event":{"note":"copy"},"trace":"kept"}},
        "logprobs":[{"token":"copy","bytes":[99]}],
        "token_ids":[1,2]
    });
    for (arguments, masked) in [
        (json!({"password":"private-value"}), true),
        (json!({"auth":{"token":12345},"path":"/tmp/x"}), true),
        (json!({"path":"/tmp/x"}), false),
    ] {
        for (mut event, pointer) in [
            (
                json!({"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_1","name":"login","input":arguments}}),
                "/content_block/input",
            ),
            (
                json!({"choices":[{"index":0,"delta":{"tool_calls":[{"index":0,"function":{"name":"login","arguments":arguments}}]}}]}),
                "/choices/0/delta/tool_calls/0/function/arguments",
            ),
        ] {
            event
                .as_object_mut()
                .unwrap()
                .extend(copies.as_object().unwrap().clone());
            let original = vec![event];
            let mut events = original.clone();
            assert!(redact_stream_events(
                &mut events,
                &RequestLogPayloadPolicy::default(),
                true,
            ));
            if !masked {
                assert_eq!(events, original);
                continue;
            }
            let event = &events[0];
            assert_eq!(event.pointer(pointer).unwrap(), "[REDACTED]", "{event}");
            assert_eq!(
                event["provider_metadata"],
                json!({"vendor":{"trace":"kept"}})
            );
            assert!(event.get("logprobs").is_none(), "{event}");
            assert!(event.get("token_ids").is_none(), "{event}");
        }
    }
}

#[test]
fn length_limits_without_a_scanner_keep_text_for_storage_and_analysis() {
    let partial = "{\"path\":\"/tmp/";
    let cases = [
        (
            vec![
                json!({"choices":[{"index":0,"delta":{"content":"partial ","reasoning_content":"thinking","tool_calls":[{"index":0,"id":"call_1","function":{"name":"read","arguments":"{\"q\":\"safe\"}"}}]}}]}),
                json!({"choices":[{"index":0,"delta":{"content":"answer","tool_calls":[{"index":1,"id":"call_2","function":{"name":"write","arguments":partial}}]},"finish_reason":"length"}]}),
            ],
            true,
            vec![
                ("/events/0/choices/0/delta/content", "partial "),
                ("/events/0/choices/0/delta/reasoning_content", "thinking"),
                (
                    "/events/0/choices/0/delta/tool_calls/0/function/arguments",
                    "{\"q\":\"safe\"}",
                ),
                ("/events/1/choices/0/delta/content", "answer"),
            ],
            vec!["/events/1/choices/0/delta/tool_calls/0/function/arguments"],
        ),
        (
            vec![
                json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"partial"}}),
                json!({"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_1","name":"write","input":{}}}),
                json!({"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":partial}}),
                json!({"type":"message_delta","delta":{"stop_reason":"max_tokens"},"usage":{"output_tokens":5}}),
                json!({"type":"message_stop"}),
            ],
            false,
            vec![("/events/0/delta/text", "partial")],
            vec!["/events/2/delta/partial_json"],
        ),
        (
            vec![
                json!({"type":"response.output_text.delta","item_id":"msg_1","output_index":0,"content_index":0,"delta":"partial"}),
                json!({"type":"response.function_call_arguments.delta","item_id":"fc_1","output_index":1,"delta":partial}),
                json!({"type":"response.incomplete","response":{"id":"resp_1","status":"incomplete","incomplete_details":{"reason":"max_output_tokens"},"output":[
                    {"id":"msg_1","type":"message","content":[{"type":"output_text","text":"partial"}]},
                    {"id":"fc_1","type":"function_call","name":"write","arguments":partial}
                ]}}),
            ],
            false,
            vec![
                ("/events/0/delta", "partial"),
                ("/events/2/response/output/0/content/0/text", "partial"),
            ],
            vec!["/events/1/delta", "/events/2/response/output/1/arguments"],
        ),
    ];
    for (events, done, kept, masked) in cases {
        for payload in views(StreamResponseCollector::default(), events, done) {
            for (pointer, text) in &kept {
                assert_eq!(payload.pointer(pointer).unwrap(), text, "{payload}");
            }
            for pointer in &masked {
                assert_eq!(payload.pointer(pointer).unwrap(), "[REDACTED]", "{payload}");
            }
        }
    }
}

#[test]
fn reasoning_aliases_copied_by_the_normalizer_share_an_owner() {
    // The provider normalizer keeps each alias and copies it into `reasoning`.
    let deltas = [
        ("reasoning_text", "fixture-"),
        ("reasoning_content", "secret-"),
        ("reasoning_text", "value"),
    ];
    let events = deltas
        .iter()
        .map(|(alias, part)| json!({"choices":[{"delta":{*alias:part,"reasoning":part}}]}))
        .chain([json!({"choices":[{"delta":{"content":"safe"},"finish_reason":"stop"}]})])
        .collect();
    for payload in views(collector(), events, true) {
        for (position, (alias, _)) in deltas.iter().enumerate() {
            let delta = &payload["events"][position]["choices"][0]["delta"];
            assert_eq!(delta[*alias], "[REDACTED]", "{payload}");
            assert_eq!(delta["reasoning"], "[REDACTED]", "{payload}");
        }
        assert_eq!(
            payload["events"][3]["choices"][0]["delta"]["content"],
            "safe"
        );
    }
}

#[test]
fn reasoning_item_snapshots_share_an_owner_with_reasoning_deltas() {
    let item = |text: &str| json!({"id":"rs_1","type":"reasoning","content":[{"type":"reasoning_text","text":text}]});
    let message = json!({"type":"response.output_text.delta","output_index":1,"delta":"safe"});
    // An opening snapshot holds a prefix that a delta completes.
    let opening = vec![
        json!({"type":"response.output_item.added","output_index":0,"item":item("fixture-secret-")}),
        json!({"type":"response.reasoning_text.delta","item_id":"rs_1","output_index":0,"content_index":0,"delta":SECRET}),
        message.clone(),
    ];
    for payload in views(collector(), opening, true) {
        assert_eq!(
            payload["events"][0]["item"]["content"][0]["text"], "[REDACTED]",
            "{payload}"
        );
        assert_eq!(payload["events"][2]["delta"], "safe");
    }
    // Deltas hold a prefix that a closing snapshot completes.
    for snapshot in [
        json!({"type":"response.content_part.done","item_id":"rs_1","output_index":0,"content_index":0,"part":{"type":"reasoning_text","text":SECRET}}),
        json!({"type":"response.output_item.done","output_index":0,"item":item(SECRET)}),
        json!({"type":"response.completed","response":{"output":[
            item(SECRET),
            {"id":"msg_1","type":"message","content":[{"type":"output_text","text":"safe"}]}
        ]}}),
    ] {
        let events = vec![
            json!({"type":"response.reasoning_text.delta","item_id":"rs_1","output_index":0,"content_index":0,"delta":"fixture-secret-"}),
            message.clone(),
            snapshot,
        ];
        for payload in views(collector(), events, true) {
            assert_eq!(payload["events"][0]["delta"], "[REDACTED]", "{payload}");
            assert_eq!(payload["events"][1]["delta"], "safe", "{payload}");
        }
    }
}

#[tokio::test]
async fn final_size_omission_marks_the_stream_capture_incomplete() {
    let event = r#"{"choices":[{"delta":{"content":"answer"},"finish_reason":"stop"}]}"#;
    // The event fits the capture limit, but the stored envelope around it does not.
    let repo = Arc::new(InMemoryRepo::default());
    let logging = RequestLogging::new_with_payload_policy(
        repo.clone(),
        policy(
            RequestLogPayloadCaptureMode::RedactedPayloads,
            4096,
            event.len() + 16,
            16,
        ),
    );
    let context = logging.begin_chat_request(
        "req_1",
        "fast",
        "fast",
        &sample_request(true),
        &BTreeMap::new(),
        RequestTags::default(),
    );
    let mut collector = logging.new_stream_response_collector();
    collector.observe_chunk(format!("data: {event}\n\ndata: [DONE]\n\n").as_bytes());
    let logged = logging
        .log_stream_result(
            &sample_service_account_auth(),
            &context,
            StreamLogResultInput {
                provider_key: "openai-prod".to_string(),
                icon_metadata: sample_icon_metadata(),
                latency_ms: 120,
                collector,
                failure: None,
                attempts: Vec::new(),
            },
        )
        .await
        .expect("stream log");
    assert!(logged.analysis_response.is_none());
    let logs = repo.logs.lock().expect("logs lock");
    assert!(logs[0].response_payload_truncated);
    assert_eq!(logs[0].metadata["stream_capture_incomplete"], true);
    assert_eq!(
        repo.payloads.lock().expect("payloads lock")[0].response_json,
        json!({"stream":true,"incomplete":true,"truncated":true})
    );
}

#[test]
fn snapshots_are_scanned_separately_and_opaque_replay_is_omitted() {
    let payload = capture(vec![
        json!({"choices":[{"delta":{"content":"fixture-secret-","provider_metadata":{"vendor":{"native_event":{"text":"fixture-secret-"},"trace":"retained"}}}}]}),
        json!({"choices":[{"delta":{"content":"value","provider_metadata":{"vendor":{"native_content":[{"text":SECRET}],"reasoning":{"text":SECRET}}},"thought_signature":SECRET}}]}),
        json!({"type":"response.output_item.done","item":{"type":"function_call","arguments":format!("{{\"value\":\"{SECRET}\"}}")}}),
        json!({"type":"response.completed","response":{"output":[{"type":"message","content":[{"type":"output_text","text":SECRET}]},{"type":"reasoning","encrypted_content":SECRET}]}}),
    ]);
    let text = payload.to_string();
    assert!(!text.contains("fixture-secret-"));
    assert!(!text.contains("native_event"));
    assert!(!text.contains("native_content"));
    assert!(!text.contains("thought_signature"));
    assert!(!text.contains("encrypted_content"));
    assert!(
        payload["events"][0]["choices"][0]["delta"]
            .get("provider_metadata")
            .is_none()
    );
}

#[test]
fn secret_snapshots_also_mask_partial_deltas_but_not_other_choices() {
    let payload = capture(vec![
        json!({"choices":[{"index":0,"delta":{"content":"fixture-secret-"}},{"index":1,"delta":{"content":"safe"}}]}),
        json!({"choices":[{"index":0,"message":{"content":SECRET}},{"index":1,"message":{"content":"safe"}}]}),
        json!({"type":"response.function_call_arguments.delta","output_index":3,"delta":"{\"value\":\"fixture-secret-"}),
        json!({"type":"response.output_item.done","output_index":3,"item":{"type":"function_call","arguments":format!("{{\"value\":\"{SECRET}\"}}")}}),
    ]);
    assert_eq!(
        payload["events"][0]["choices"][0]["delta"]["content"],
        "[REDACTED]"
    );
    assert_eq!(
        payload["events"][0]["choices"][1]["delta"]["content"],
        "safe"
    );
    assert_eq!(payload["events"][2]["delta"], "[REDACTED]");
    assert!(!payload.to_string().contains("fixture-secret-"));
}

#[test]
fn incomplete_and_malformed_argument_fragments_never_reach_analysis() {
    let mut collector = collector();
    observe(
        &mut collector,
        json!({"choices":[{"delta":{"content":"fixture-secret-"}}]}),
    );
    collector.finish();
    assert!(collector.analysis_payload().is_none());
    let (payload, truncated) = collector.into_payload(None);
    assert!(truncated);
    assert_eq!(payload["incomplete"], true);
    assert_eq!(
        payload["events"][0]["choices"][0]["delta"]["content"],
        "[REDACTED]"
    );

    let payload = capture(vec![
        json!({"choices":[{"delta":{"tool_calls":[{"function":{"arguments":"{\"value\":\"fixture-secret-"}}]}}]}),
    ]);
    assert!(!payload.to_string().contains("fixture-secret-"));
}

#[test]
fn capture_overflow_discards_prefix_but_keeps_provider_usage() {
    for (max_bytes, max_events) in [(1024, 1), (64, 20)] {
        let mut collector =
            StreamResponseCollector::with_payload_policy(RequestLogPayloadPolicy::new(
                RequestLogPayloadCaptureMode::RedactedPayloads,
                1024,
                max_bytes,
                max_events,
                Vec::new(),
            ));
        observe(
            &mut collector,
            json!({"choices":[{"delta":{"content":"fixture-secret-"},"finish_reason":"stop"}]}),
        );
        observe(
            &mut collector,
            json!({"choices":[],"usage":{"prompt_tokens":3,"completion_tokens":7}}),
        );
        collector.observe_chunk(b"data: [DONE]\n\n");
        collector.finish();
        assert_eq!(collector.usage().unwrap()["completion_tokens"], 7);
        assert!(collector.has_final_usage());
        assert!(collector.analysis_payload().is_none());
        let (payload, truncated) = collector.into_payload(None);
        assert!(truncated);
        assert!(!payload.to_string().contains("fixture-secret-"));
        assert!(payload.get("preview").is_none());
    }
}

#[test]
fn redaction_budget_rejects_long_paths_many_leaves_and_excessive_depth() {
    let long_key = "/~".repeat(16 * 1024);
    let mut nested = json!(vec![""; 128]);
    for _ in 0..8 {
        nested = json!({ "x".repeat(1024): nested });
    }
    let mut deep = json!("fixture-secret-");
    for _ in 0..65 {
        deep = json!({"x":deep});
    }
    for extension in [
        json!({long_key:vec![""; 10_000]}),
        json!(vec![""; 10_000]),
        nested,
        deep,
    ] {
        let mut events = vec![json!({"choices":[{"delta":{"extension":extension}}]})];
        assert!(serde_json::to_vec(&events).unwrap().len() < 64 * 1024);
        assert!(!redact_stream_events(
            &mut events,
            &RequestLogPayloadPolicy::default(),
            true,
        ));
    }
}

#[test]
fn bookkeeping_overflow_discards_capture_but_preserves_usage() {
    let mut collector = collector();
    observe(
        &mut collector,
        json!({"choices":[{"delta":{"content":"fixture-secret-","extension":{"x".repeat(32 * 1024):vec![""; 10_000]}},"finish_reason":"stop"}]}),
    );
    observe(
        &mut collector,
        json!({"choices":[],"usage":{"prompt_tokens":3,"completion_tokens":7}}),
    );
    collector.observe_chunk(b"data: [DONE]\n\n");
    collector.finish();
    assert_eq!(collector.usage().unwrap()["completion_tokens"], 7);
    assert!(collector.has_final_usage());
    assert!(collector.analysis_payload().is_none());
    let (payload, truncated) = collector.into_payload(None);
    assert!(truncated);
    assert!(!payload.to_string().contains("fixture-secret-"));
    assert_eq!(payload["events"], json!([]));
}

#[test]
fn summary_only_and_metering_never_retain_events() {
    for mode in [
        RequestLogPayloadCaptureMode::Disabled,
        RequestLogPayloadCaptureMode::SummaryOnly,
    ] {
        let mut collector = StreamResponseCollector::with_payload_policy(
            RequestLogPayloadPolicy::new(mode, 4096, 4096, 128, Vec::new()),
        );
        observe(
            &mut collector,
            json!({"choices":[{"delta":{"content":SECRET}}]}),
        );
        collector.observe_chunk(b"data: [DONE]\n\n");
        collector.finish();
        assert_eq!(collector.output_text_bytes(), SECRET.len() as u64);
        assert!(collector.analysis_payload().is_none());
        let (payload, _) = collector.into_payload(None);
        assert!(!payload.to_string().contains(SECRET));
    }
}

#[test]
fn provider_facts_replace_synthetic_usage_without_importing_provider_payload() {
    let mut public = collector();
    observe(
        &mut public,
        json!({"type":"message_start","message":{"usage":{"input_tokens":0,"output_tokens":0}}}),
    );
    observe(
        &mut public,
        json!({"type":"content_block_delta","delta":{"text":"public text"}}),
    );
    observe(&mut public, json!({"type":"message_stop"}));
    let mut provider = StreamResponseCollector::metering();
    observe(
        &mut provider,
        json!({"choices":[{"delta":{"content":"private raw"}}],"service_tier":"flex"}),
    );
    public.use_provider_facts(provider);
    assert!(public.usage().is_none());
    assert_eq!(public.output_text_bytes(), "private raw".len() as u64);
    assert_eq!(
        public.served_service_tier(),
        Some(gateway_core::ServiceTier::Flex)
    );
    public.finish();
    let payload = public.analysis_payload().unwrap().to_string();
    assert!(payload.contains("public text"));
    assert!(!payload.contains("private raw"));
}

#[test]
fn provider_facts_preserve_public_failure_and_authoritative_tool_counts() {
    let mut public = collector();
    observe(&mut public, json!({"type":"error","code":"public_failure"}));
    let mut provider = StreamResponseCollector::metering();
    observe(
        &mut provider,
        json!({"choices":[{"delta":{"tool_calls":[{"id":"call_1","function":{"name":"lookup"}}]},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":2,"completion_tokens":3}}),
    );
    observe(
        &mut provider,
        json!({"type":"error","code":"provider_failure"}),
    );
    public.use_provider_facts(provider);
    assert_eq!(public.failure().unwrap().error_code, "public_failure");
    assert_eq!(public.invoked_tool_count(), 1);
    assert_eq!(public.invoked_distinct_tool_count(), 1);
    assert!(public.has_final_usage());
    assert_eq!(public.usage().unwrap()["completion_tokens"], 3);
}

#[test]
fn final_usage_requires_output_counts_at_a_final_protocol_boundary() {
    let cases = [
        (
            json!({"type":"message_start","message":{"usage":{"input_tokens":2,"output_tokens":0}}}),
            false,
        ),
        (
            json!({"type":"message_delta","delta":{},"usage":{"output_tokens":3}}),
            false,
        ),
        (
            json!({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":3}}),
            true,
        ),
        (
            json!({"type":"response.completed","response":{"usage":{"input_tokens":2,"output_tokens":3}}}),
            true,
        ),
        (
            json!({"type":"response.incomplete","response":{"usage":{"input_tokens":2,"output_tokens":3}}}),
            true,
        ),
        (json!({"choices":[],"usage":{"prompt_tokens":2}}), false),
        (
            json!({"choices":[],"usage":{"prompt_tokens":2,"completion_tokens":3}}),
            false,
        ),
        (
            json!({"type":"response.failed","response":{"usage":{"input_tokens":2,"output_tokens":3}}}),
            true,
        ),
        (
            json!({"choices":[{"delta":{"content":"text"}}],"usage":{"prompt_tokens":2,"completion_tokens":3}}),
            false,
        ),
        (
            json!({"choices":[{"finish_reason":"stop"}],"usage":{"prompt_tokens":2,"completion_tokens":3}}),
            true,
        ),
    ];
    for (event, expected) in cases {
        let mut collector = StreamResponseCollector::metering();
        observe(&mut collector, event.clone());
        assert_eq!(collector.has_final_usage(), expected, "{event}");
    }
    let mut collector = StreamResponseCollector::metering();
    observe(
        &mut collector,
        json!({"choices":[{"finish_reason":"stop"}]}),
    );
    observe(
        &mut collector,
        json!({"usage":{"prompt_tokens":2,"completion_tokens":4}}),
    );
    assert!(collector.has_final_usage());
}

#[test]
fn flat_named_and_non_object_errors_are_failures() {
    for frame in [
        "data: {\"type\":\"error\",\"code\":\"limit\"}\n\n",
        "event: error\ndata: {\"code\":\"limit\"}\n\n",
        "data: {\"error\":\"failure\",\"code\":\"limit\"}\n\n",
        "data: {\"response\":{\"error\":false},\"code\":\"limit\"}\n\n",
    ] {
        let mut collector = StreamResponseCollector::metering();
        let observation = collector.observe_chunk(frame.as_bytes());
        assert!(observation.ends_stream);
        assert!(observation.has_terminal_event);
        assert_eq!(
            collector.failure(),
            Some(&StreamFailureSummary {
                status_code: 502,
                error_code: "limit".to_string()
            })
        );
    }
}

#[test]
fn reasoning_and_tools_are_semantic_output_but_not_visible_text() {
    for event in [
        json!({"choices":[{"delta":{"reasoning_content":"reason"}}]}),
        json!({"choices":[{"delta":{"reasoning":"reason"}}]}),
        json!({"type":"content_block_delta","delta":{"thinking":"reason"}}),
        json!({"type":"response.reasoning_summary_text.delta","delta":"reason"}),
        json!({"type":"response.output_item.added","item":{"type":"function_call","id":"call_1","name":"lookup","arguments":""}}),
        json!({"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":"reason"}}),
        json!({"choices":[{"delta":{"tool_calls":[{"function":{"arguments":"{}"}}]}}]}),
    ] {
        let mut collector = StreamResponseCollector::metering();
        let observation = collector.observe_chunk(format!("data: {event}\n\n").as_bytes());
        assert!(observation.has_output, "{event}");
        assert!(!observation.has_text, "{event}");
    }
    for text in ["", "visible"] {
        let mut collector = StreamResponseCollector::metering();
        let event = json!({"choices":[{"delta":{"content":text}}]});
        let observation = collector.observe_chunk(format!("data: {event}\n\n").as_bytes());
        assert_eq!(observation.has_text, !text.is_empty());
    }
}

#[test]
fn split_utf8_and_transport_boundaries_do_not_change_redaction() {
    let frame = format!(
        "data: {}\r\n\r\ndata: {}\r\n\r\ndata: [DONE]\r\n\r\n",
        json!({"choices":[{"delta":{"content":"café fixture-secret-"}}]}),
        json!({"choices":[{"delta":{"content":"value"}}]})
    );
    for split in 0..=frame.len() {
        let mut collector = collector();
        collector.observe_chunk(&frame.as_bytes()[..split]);
        collector.observe_chunk(&frame.as_bytes()[split..]);
        collector.finish();
        let payload = collector.into_payload(None).0;
        assert_eq!(
            payload["events"][0]["choices"][0]["delta"]["content"], "[REDACTED]",
            "split {split}"
        );
    }
}
