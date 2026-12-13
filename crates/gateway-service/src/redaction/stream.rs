use std::collections::{BTreeMap, BTreeSet};

use agent_session_analysis::identity::REDACTED_VALUE;
use serde_json::Value;

use super::{RequestLogPayloadPolicy, redact_json_value_with_policy};

// Charge repeated path/group copies, container overhead and text copies before
// allocating any channels. The raw capture limit alone cannot bound those copies.
const MAX_REDACTION_WORK: usize = 4 * 1024 * 1024;
const MAX_REDACTION_DEPTH: usize = 64;

#[derive(Default)]
struct Channel {
    text: String,
    locations: Vec<(usize, String)>,
    json: bool,
}

/// Redact logical fields, not individual SSE fragments. Mask the entire channel
/// when a scanner changes it: distributing replacement bytes back into fragments
/// could split a replacement or leave part of a secret behind.
///
/// Returns false when bookkeeping would exceed its budget; the caller must
/// discard the entire capture rather than retain a partially redacted prefix.
#[must_use]
pub(crate) fn redact_stream_events(
    events: &mut [Value],
    policy: &RequestLogPayloadPolicy,
    complete: bool,
) -> bool {
    if !within_redaction_budget(events) {
        return false;
    }
    let items = response_item_indices(events);
    let mut channels = BTreeMap::<String, Channel>::new();
    for (event_index, event) in events.iter_mut().enumerate() {
        omit_unscannable_output(event);
        collect_event_channels(event, event_index, &items, &mut channels);
    }
    let delta_locations: BTreeSet<_> = channels
        .values()
        .flat_map(|channel| channel.locations.iter().cloned())
        .collect();
    for (event_index, event) in events.iter().enumerate() {
        collect_snapshot_strings(event, event_index, "", &delta_locations, &mut channels);
    }
    // A final snapshot may complete a field whose deltas contain only its prefix.
    // If either representation is unsafe, omit both within that logical owner.
    let mut masked_owners = BTreeSet::new();
    for channel in channels.values() {
        if !complete || channel_needs_masking(channel, policy) {
            let (index, pointer) = &channel.locations[0];
            masked_owners.insert(channel_owner(&events[*index], *index, pointer, &items));
        }
    }
    for channel in channels.into_values() {
        let (index, pointer) = &channel.locations[0];
        if masked_owners.contains(&channel_owner(&events[*index], *index, pointer, &items)) {
            for (event_index, pointer) in channel.locations {
                if let Some(value) = events[event_index].pointer_mut(&pointer) {
                    *value = Value::String(REDACTED_VALUE.to_string());
                }
            }
        }
    }
    true
}

fn within_redaction_budget(events: &[Value]) -> bool {
    let mut remaining = MAX_REDACTION_WORK;
    events.iter().all(|event| {
        // Response channel names also include an event's kind and item identity.
        let identity_bytes = [
            event.get("type"),
            event.get("item_id"),
            event.pointer("/item/id"),
        ]
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .fold(0usize, |total, text| total.saturating_add(text.len()));
        charge_redaction_value(event, 0, identity_bytes, 0, &mut remaining)
    })
}

fn charge_redaction_value(
    value: &Value,
    pointer_bytes: usize,
    identity_bytes: usize,
    depth: usize,
    remaining: &mut usize,
) -> bool {
    if depth > MAX_REDACTION_DEPTH {
        return false;
    }
    let copied_bytes = pointer_bytes
        .saturating_add(identity_bytes)
        .saturating_add(value.as_str().map_or(0, str::len));
    let charge = 512usize.saturating_add(copied_bytes.saturating_mul(16));
    if charge > *remaining {
        return false;
    }
    *remaining -= charge;
    match value {
        Value::Object(fields) => fields.iter().all(|(key, child)| {
            let escaped_bytes = key.len().saturating_add(
                key.bytes()
                    .filter(|byte| matches!(byte, b'~' | b'/'))
                    .count(),
            );
            charge_redaction_value(
                child,
                pointer_bytes
                    .saturating_add(1)
                    .saturating_add(escaped_bytes),
                identity_bytes,
                depth + 1,
                remaining,
            )
        }),
        Value::Array(values) => values.iter().all(|child| {
            // A slash and the longest possible u64 array index.
            charge_redaction_value(
                child,
                pointer_bytes.saturating_add(21),
                identity_bytes,
                depth + 1,
                remaining,
            )
        }),
        _ => true,
    }
}

fn is_response_arguments_event(kind: &str) -> bool {
    matches!(
        kind,
        "response.function_call_arguments.delta"
            | "response.function_call_arguments.done"
            | "response.mcp_call_arguments.delta"
            | "response.mcp_call_arguments.done"
    )
}

fn channel_owner(
    event: &Value,
    event_index: usize,
    pointer: &str,
    items: &BTreeMap<String, u64>,
) -> String {
    let segments: Vec<_> = pointer.split('/').skip(1).collect();
    let kind = event
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let field = if segments
        .iter()
        .any(|key| matches!(*key, "arguments" | "partial_json" | "input"))
        || is_response_arguments_event(kind)
    {
        "arguments"
    } else if segments.iter().any(|key| {
        matches!(
            *key,
            "reasoning" | "reasoning_content" | "reasoning_details" | "thinking" | "summary"
        )
    }) || kind.contains("reasoning")
    {
        "reasoning"
    } else {
        "text"
    };
    let nested_index = |key| {
        segments
            .windows(2)
            .find(|pair| pair[0] == key)
            .and_then(|pair| pair[1].parse::<u64>().ok())
    };
    if segments.first() == Some(&"choices")
        && let Some(position) = nested_index("choices")
        && let Some(choice) = event
            .get("choices")
            .and_then(|choices| choices.get(position as usize))
    {
        let index = choice
            .get("index")
            .and_then(Value::as_u64)
            .unwrap_or(position);
        if let Some(position) = nested_index("tool_calls") {
            let tool = choice
                .get("delta")
                .or_else(|| choice.get("message"))
                .and_then(|message| message.get("tool_calls"))
                .and_then(|calls| calls.get(position as usize));
            let tool_index = tool
                .and_then(|tool| tool.get("index"))
                .and_then(Value::as_u64)
                .unwrap_or(position);
            return format!("choice:{index}:tool:{tool_index}:{field}");
        }
        if segments.contains(&"function_call") {
            return format!("choice:{index}:legacy-tool:{field}");
        }
        return format!(
            "choice:{index}:{field}:{}",
            nested_index("content").unwrap_or(0)
        );
    }
    let item_id = event
        .get("item_id")
        .or_else(|| event.pointer("/item/id"))
        .and_then(Value::as_str);
    let output_index = event
        .get("output_index")
        .and_then(Value::as_u64)
        .or_else(|| item_id.and_then(|id| items.get(id).copied()))
        .or_else(|| nested_index("output"));
    if output_index.is_some() || item_id.is_some() {
        let owner = output_index
            .map(|index| format!("output:{index}"))
            .unwrap_or_else(|| format!("item:{item_id:?}"));
        let part = event
            .get("content_index")
            .or_else(|| event.get("summary_index"))
            .and_then(Value::as_u64)
            .or_else(|| nested_index("content"))
            .or_else(|| nested_index("summary"))
            .unwrap_or(0);
        return format!("{owner}:{field}:{part}");
    }
    if let Some(index) = event
        .get("index")
        .and_then(Value::as_u64)
        .or_else(|| nested_index("content"))
    {
        return format!("block:{index}:{field}");
    }
    format!("event:{event_index}:{pointer}")
}

fn channel_needs_masking(channel: &Channel, policy: &RequestLogPayloadPolicy) -> bool {
    let text = Value::String(channel.text.clone());
    if redact_json_value_with_policy(&text, policy) != text {
        return true;
    }
    if channel.json {
        // A tool's JSON can encode a secret with escapes or sensitive field names.
        // Never retain partial/malformed arguments, even on a terminal event.
        let Ok(arguments) = serde_json::from_str::<Value>(&channel.text) else {
            return !channel.text.is_empty();
        };
        return redact_json_value_with_policy(&arguments, policy) != arguments;
    }
    false
}

fn collect_event_channels(
    event: &Value,
    event_index: usize,
    items: &BTreeMap<String, u64>,
    channels: &mut BTreeMap<String, Channel>,
) {
    if let Some(choices) = event.get("choices").and_then(Value::as_array) {
        for (position, choice) in choices.iter().enumerate() {
            let index = choice
                .get("index")
                .and_then(Value::as_u64)
                .unwrap_or(position as u64);
            for field in ["delta", "text"] {
                if let Some(value) = choice.get(field) {
                    collect_strings(
                        value,
                        event_index,
                        &format!("/choices/{position}/{field}"),
                        &format!("choice:{index}:{field}"),
                        false,
                        channels,
                    );
                }
            }
        }
    }
    let kind = event
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if matches!(kind, "content_block_start" | "content_block_delta") {
        let index = event.get("index").and_then(Value::as_u64).unwrap_or(0);
        let field = if kind == "content_block_start" {
            "content_block"
        } else {
            "delta"
        };
        if let Some(block) = event.get(field).and_then(Value::as_object) {
            for (key, value) in block {
                if matches!(key.as_str(), "type" | "id" | "name") {
                    continue;
                }
                let channel_key = if key == "partial_json" {
                    "input"
                } else {
                    key.as_str()
                };
                // The opening empty input object is not an argument fragment.
                if key == "input" && !value.is_string() {
                    continue;
                }
                collect_strings(
                    value,
                    event_index,
                    &format!("/{field}/{}", escape_pointer(key)),
                    &format!("block:{index}:{}", escape_pointer(channel_key)),
                    key == "partial_json" || key == "input",
                    channels,
                );
            }
        }
    } else if let Some(delta) = event.get("delta") {
        // Resolve aliases before joining: providers may name an item by its ID,
        // its output index, or both on different events.
        let item_id = event.get("item_id").and_then(Value::as_str);
        let index = event
            .get("output_index")
            .and_then(Value::as_u64)
            .or_else(|| item_id.and_then(|id| items.get(id).copied()));
        let item = index
            .map(|index| format!("output:{index}"))
            .unwrap_or_else(|| format!("item:{item_id:?}"));
        let part = event
            .get("content_index")
            .or_else(|| event.get("summary_index"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        collect_strings(
            delta,
            event_index,
            "/delta",
            &format!("response:{item}:{part}:{kind}"),
            is_response_arguments_event(kind),
            channels,
        );
    }
}

fn response_item_indices(events: &[Value]) -> BTreeMap<String, u64> {
    let mut items = BTreeMap::new();
    for event in events {
        if let Some(index) = event.get("output_index").and_then(Value::as_u64)
            && let Some(id) = event
                .get("item_id")
                .or_else(|| event.pointer("/item/id"))
                .and_then(Value::as_str)
        {
            items.insert(id.to_string(), index);
        }
        if let Some(output) = event
            .pointer("/response/output")
            .or_else(|| event.get("output"))
            .and_then(Value::as_array)
        {
            for (index, item) in output.iter().enumerate() {
                if let Some(id) = item.get("id").and_then(Value::as_str) {
                    items.insert(id.to_string(), index as u64);
                }
            }
        }
    }
    items
}

fn collect_strings(
    value: &Value,
    event_index: usize,
    pointer: &str,
    group: &str,
    json: bool,
    channels: &mut BTreeMap<String, Channel>,
) {
    match value {
        Value::String(text) => {
            let channel = channels.entry(group.to_string()).or_default();
            channel.text.push_str(text);
            channel.locations.push((event_index, pointer.to_string()));
            channel.json |= json;
        }
        Value::Array(values) => {
            for (position, value) in values.iter().enumerate() {
                let index = value
                    .get("index")
                    .and_then(Value::as_u64)
                    .unwrap_or(position as u64);
                collect_strings(
                    value,
                    event_index,
                    &format!("{pointer}/{position}"),
                    &format!("{group}/{index}"),
                    json,
                    channels,
                );
            }
        }
        Value::Object(values) => {
            for (key, value) in values {
                if matches!(key.as_str(), "id" | "type" | "role") {
                    continue;
                }
                collect_strings(
                    value,
                    event_index,
                    &format!("{pointer}/{}", escape_pointer(key)),
                    &format!("{group}/{}", escape_pointer(key)),
                    json || (value.is_string()
                        && matches!(key.as_str(), "arguments" | "partial_json")),
                    channels,
                );
            }
        }
        _ => {}
    }
}

fn collect_snapshot_strings(
    value: &Value,
    event_index: usize,
    pointer: &str,
    delta_locations: &BTreeSet<(usize, String)>,
    channels: &mut BTreeMap<String, Channel>,
) {
    match value {
        Value::Object(values) => {
            for (key, value) in values {
                let pointer = format!("{pointer}/{}", escape_pointer(key));
                if delta_locations.contains(&(event_index, pointer.clone())) {
                    continue;
                }
                if matches!(
                    key.as_str(),
                    "content"
                        | "text"
                        | "refusal"
                        | "reasoning"
                        | "reasoning_content"
                        | "thinking"
                        | "arguments"
                        | "partial_json"
                        | "input"
                ) && value.is_string()
                {
                    collect_strings(
                        value,
                        event_index,
                        &pointer,
                        &format!("snapshot:{event_index}:{pointer}"),
                        matches!(key.as_str(), "arguments" | "partial_json"),
                        channels,
                    );
                } else if key == "input" && value.is_object() {
                    collect_strings(
                        value,
                        event_index,
                        &pointer,
                        &format!("snapshot:{event_index}:{pointer}"),
                        false,
                        channels,
                    );
                } else {
                    collect_snapshot_strings(
                        value,
                        event_index,
                        &pointer,
                        delta_locations,
                        channels,
                    );
                }
            }
        }
        Value::Array(values) => {
            for (index, value) in values.iter().enumerate() {
                collect_snapshot_strings(
                    value,
                    event_index,
                    &format!("{pointer}/{index}"),
                    delta_locations,
                    channels,
                );
            }
        }
        _ => {}
    }
}

fn escape_pointer(value: &str) -> String {
    value.replace('~', "~0").replace('/', "~1")
}

fn omit_unscannable_output(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            if matches!(
                fields.get("type").and_then(Value::as_str),
                Some("reasoning.encrypted" | "redacted_thinking")
            ) {
                fields.remove("data");
            }
            // Numeric token bytes/IDs and encoded audio can reconstruct masked
            // output without exposing a string to scan. Metadata and native replay
            // have no reliable fragment identity or encoding; do not retain them.
            for key in [
                "native_content",
                "native_event",
                "thought_signature",
                "signature",
                "encrypted_content",
                "logprobs",
                "top_logprobs",
                "bytes",
                "token_ids",
                "tokens",
                "audio",
                "provider_metadata",
                "metadata",
            ] {
                fields.remove(key);
            }
            for value in fields.values_mut() {
                omit_unscannable_output(value);
            }
        }
        Value::Array(values) => values.iter_mut().for_each(omit_unscannable_output),
        _ => {}
    }
}
