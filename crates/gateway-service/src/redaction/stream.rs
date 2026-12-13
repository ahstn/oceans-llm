use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

use agent_session_analysis::identity::REDACTED_VALUE;
use serde_json::{Map, Value};

use super::{RequestLogPayloadPolicy, redact_json_value_with_policy};

// Charge repeated path/group copies, container overhead and text copies, including
// serialized arguments and joined answers, before allocating any channels. The raw
// capture limit alone cannot bound those copies.
const MAX_REDACTION_WORK: usize = 4 * 1024 * 1024;
const MAX_REDACTION_DEPTH: usize = 64;

// Numeric token bytes and IDs, and provider-native replay, can rebuild output away
// from the field that holds it, without a string to check.
const OUTPUT_COPY_FIELDS: [&str; 7] = [
    "native_content",
    "native_event",
    "logprobs",
    "top_logprobs",
    "bytes",
    "token_ids",
    "tokens",
];
// Encoded audio, signatures, encrypted reasoning and metadata have no reliable
// fragment identity or encoding, so a scanner cannot check them.
const OPAQUE_FIELDS: [&str; 6] = [
    "thought_signature",
    "signature",
    "encrypted_content",
    "audio",
    "provider_metadata",
    "metadata",
];

#[derive(Default)]
struct Channel {
    text: String,
    locations: Vec<(usize, String)>,
    json: bool,
    /// The answer whose parts a reader joins, and this part's place in it.
    answer: Option<(String, u64)>,
}

/// Redact logical fields, not individual SSE fragments. Mask the entire channel
/// when a check changes it: distributing replacement bytes back into fragments
/// could split a replacement or leave part of a secret behind. A reader also joins
/// the parts of one answer, such as a message's text blocks, so a scanner checks
/// each answer's joined text and masks the parts that a match spans.
///
/// Structural checks parse the stored text itself, so they apply whether or not
/// the stream completed. Only a secret scanner can miss a value that a limit or
/// failure cut short, or one held in an opaque copy. Without a scanner, output
/// and its copies are kept unless a copy could rebuild a masked tool argument.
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
    let scanning = policy.has_secret_redactor();
    if scanning {
        events
            .iter_mut()
            .for_each(|event| omit_output_copies(event, true));
    }
    let items = response_item_indices(events);
    let mut channels = BTreeMap::<String, Channel>::new();
    for (event_index, event) in events.iter().enumerate() {
        collect_event_channels(event, event_index, &items, &mut channels);
    }
    let delta_locations: BTreeSet<_> = channels
        .values()
        .flat_map(|channel| channel.locations.iter().cloned())
        .collect();
    for (event_index, event) in events.iter().enumerate() {
        collect_snapshot_strings(event, event_index, "", &delta_locations, &mut channels);
    }
    let channels: Vec<_> = channels
        .into_values()
        .map(|channel| {
            let (index, pointer) = &channel.locations[0];
            let owner = channel_owner(&events[*index], *index, pointer, &items);
            (owner, channel)
        })
        .collect();
    // A final snapshot may complete a field whose deltas contain only its prefix.
    // If either representation is unsafe, omit both within that logical owner.
    let mut masked_owners = BTreeSet::new();
    let mut masked_output = false;
    for (owner, channel) in &channels {
        if (scanning && !complete) || channel_needs_masking(channel, policy) {
            masked_output |= !is_output_copy(&channel.locations[0].1);
            masked_owners.insert(owner.clone());
        }
    }
    // Only a scanner reads plain text, and it masks an incomplete capture whole.
    if scanning && complete {
        mask_split_answers(&channels, policy, &mut masked_owners);
    }
    for (owner, channel) in channels {
        if masked_owners.contains(&owner) {
            for (event_index, pointer) in channel.locations {
                if let Some(value) = events[event_index].pointer_mut(&pointer) {
                    *value = Value::String(REDACTED_VALUE.to_string());
                }
            }
        }
    }
    if !scanning && masked_output {
        events
            .iter_mut()
            .for_each(|event| omit_output_copies(event, false));
    }
    true
}

/// Scan the joined parts of each answer, since a secret can span parts that each
/// pass alone. Mask only the parts that the change spans. A part that is already
/// masked is joined as stored, so it separates its neighbours.
fn mask_split_answers(
    channels: &[(String, Channel)],
    policy: &RequestLogPayloadPolicy,
    masked_owners: &mut BTreeSet<String>,
) {
    let mut answers = BTreeMap::<&str, Vec<(u64, &str, &str)>>::new();
    for (owner, channel) in channels {
        if let Some((answer, order)) = &channel.answer {
            answers.entry(answer.as_str()).or_default().push((
                *order,
                owner.as_str(),
                channel.text.as_str(),
            ));
        }
    }
    let mut spanned = Vec::new();
    for parts in answers.values_mut().filter(|parts| parts.len() > 1) {
        parts.sort_by_key(|&(order, ..)| order);
        let mut joined = String::new();
        let mut spans = Vec::with_capacity(parts.len());
        for &(_, owner, text) in parts.iter() {
            let text = if masked_owners.contains(owner) {
                REDACTED_VALUE
            } else {
                text
            };
            spans.push(joined.len()..joined.len() + text.len());
            joined.push_str(text);
        }
        let joined = Value::String(joined);
        let redacted = redact_json_value_with_policy(&joined, policy);
        if redacted == joined {
            continue;
        }
        let changed = changed_span(
            joined.as_str().unwrap_or_default(),
            redacted.as_str().unwrap_or_default(),
        );
        let before = spanned.len();
        spanned.extend(
            parts
                .iter()
                .zip(&spans)
                .filter(|(_, span)| {
                    !span.is_empty() && span.start < changed.end && changed.start < span.end
                })
                .map(|(&(_, owner, _), _)| owner),
        );
        // A change that removes no bytes spans no part, so no part is known safe.
        if spanned.len() == before {
            spanned.extend(parts.iter().map(|&(_, owner, _)| owner));
        }
    }
    masked_owners.extend(spanned.into_iter().map(str::to_string));
}

/// The bytes of `original` between the longest prefix and suffix it shares with
/// `redacted`.
fn changed_span(original: &str, redacted: &str) -> Range<usize> {
    let (original, redacted) = (original.as_bytes(), redacted.as_bytes());
    let prefix = original
        .iter()
        .zip(redacted)
        .take_while(|(left, right)| left == right)
        .count();
    let suffix = original[prefix..]
        .iter()
        .rev()
        .zip(redacted[prefix..].iter().rev())
        .take_while(|(left, right)| left == right)
        .count();
    prefix..original.len() - suffix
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
            "reasoning"
                | "reasoning_content"
                | "reasoning_text"
                | "reasoning_details"
                | "thinking"
                | "summary"
        )
    }) || typed_as_reasoning(event, pointer)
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
        let id = choice_identity(choice, position as usize);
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
            return format!("choice:{id}:tool:{tool_index}:{field}");
        }
        if segments.contains(&"function_call") {
            return format!("choice:{id}:legacy-tool:{field}");
        }
        return format!(
            "choice:{id}:{field}:{}",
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

/// Metering tracks a choice without an `index` by its position, apart from indexed
/// choices. Channels and owners do too, so fragments of different choices that
/// share a number are never joined or masked together.
fn choice_identity(choice: &Value, position: usize) -> String {
    choice.get("index").and_then(Value::as_u64).map_or_else(
        || format!("position:{position}"),
        |index| format!("index:{index}"),
    )
}

/// Whether the event, or an object that contains the field, is typed as reasoning.
/// Item, part and response snapshots name a reasoning item or its `reasoning_text`
/// part only by type, while its deltas name it by event kind.
fn typed_as_reasoning(event: &Value, pointer: &str) -> bool {
    pointer.match_indices('/').any(|(end, _)| {
        event
            .pointer(&pointer[..end])
            .and_then(|node| node.get("type"))
            .and_then(Value::as_str)
            .is_some_and(|kind| kind.contains("reasoning"))
    })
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
            let id = choice_identity(choice, position);
            for field in ["delta", "text"] {
                if let Some(value) = choice.get(field) {
                    collect_strings(
                        value,
                        event_index,
                        &format!("/choices/{position}/{field}"),
                        &format!("choice:{id}:{field}"),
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
                // An opening input object is a complete snapshot, not an argument
                // fragment.
                if key == "input" && !value.is_string() {
                    continue;
                }
                let group = format!("block:{index}:{}", escape_pointer(channel_key));
                collect_strings(
                    value,
                    event_index,
                    &format!("/{field}/{}", escape_pointer(key)),
                    &group,
                    key == "partial_json" || key == "input",
                    channels,
                );
                // Native text blocks form one visible answer.
                if key == "text" && value.is_string() {
                    set_answer(channels, &group, "message:text".to_string(), index);
                }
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
        let group = format!("response:{item}:{part}:{kind}");
        let arguments = is_response_arguments_event(kind);
        collect_strings(delta, event_index, "/delta", &group, arguments, channels);
        // One item's content or summary parts of a kind form one answer.
        if !arguments && delta.is_string() {
            set_answer(channels, &group, format!("response:{item}:{kind}"), part);
        }
    }
}

fn set_answer(channels: &mut BTreeMap<String, Channel>, group: &str, answer: String, order: u64) {
    if let Some(channel) = channels.get_mut(group) {
        channel.answer = Some((answer, order));
    }
}

/// Sibling `content` or `summary` parts of one snapshot, such as one item's output
/// text parts, form one answer per field.
fn snapshot_answer(event_index: usize, pointer: &str, key: &str) -> Option<(String, u64)> {
    if !matches!(key, "text" | "refusal") {
        return None;
    }
    let (parts, position) = pointer
        .strip_suffix(key)?
        .strip_suffix('/')?
        .rsplit_once('/')?;
    let position = position.parse().ok()?;
    (parts.ends_with("/content") || parts.ends_with("/summary"))
        .then(|| (format!("snapshot:{event_index}:{parts}:{key}"), position))
}

/// Complete tool arguments sent as an object beside the tool's name, rather than as
/// a JSON string. They are checked as serialized JSON, so their field names count.
/// An empty opening input holds nothing, and a schema property named `input` has
/// no tool name beside it.
fn is_structured_arguments(fields: &Map<String, Value>, key: &str) -> bool {
    matches!(key, "arguments" | "input")
        && fields.get("name").is_some_and(Value::is_string)
        && fields
            .get(key)
            .and_then(Value::as_object)
            .is_some_and(|arguments| !arguments.is_empty())
}

fn push_fragment(
    channels: &mut BTreeMap<String, Channel>,
    group: &str,
    text: &str,
    location: (usize, String),
    json: bool,
) {
    let channel = channels.entry(group.to_string()).or_default();
    channel.text.push_str(text);
    channel.locations.push(location);
    channel.json |= json;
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
        Value::String(text) => push_fragment(
            channels,
            group,
            text,
            (event_index, pointer.to_string()),
            json,
        ),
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
                let pointer = format!("{pointer}/{}", escape_pointer(key));
                let group = format!("{group}/{}", escape_pointer(key));
                if is_structured_arguments(values, key) {
                    push_fragment(
                        channels,
                        &group,
                        &value.to_string(),
                        (event_index, pointer),
                        true,
                    );
                } else {
                    collect_strings(
                        value,
                        event_index,
                        &pointer,
                        &group,
                        json || (value.is_string()
                            && matches!(key.as_str(), "arguments" | "partial_json")),
                        channels,
                    );
                }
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
                        | "reasoning_text"
                        | "thinking"
                        | "arguments"
                        | "partial_json"
                        | "input"
                ) && value.is_string()
                {
                    let group = format!("snapshot:{event_index}:{pointer}");
                    collect_strings(
                        value,
                        event_index,
                        &pointer,
                        &group,
                        matches!(key.as_str(), "arguments" | "partial_json"),
                        channels,
                    );
                    if let Some((answer, order)) = snapshot_answer(event_index, &pointer, key) {
                        set_answer(channels, &group, answer, order);
                    }
                } else if is_structured_arguments(values, key) {
                    push_fragment(
                        channels,
                        &format!("snapshot:{event_index}:{pointer}"),
                        &value.to_string(),
                        (event_index, pointer),
                        true,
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

fn is_output_copy(pointer: &str) -> bool {
    pointer
        .split('/')
        .any(|segment| OUTPUT_COPY_FIELDS.contains(&segment))
}

/// Drop copies that can rebuild masked output. With a scanner, also drop opaque
/// fields it cannot read.
fn omit_output_copies(value: &mut Value, scanning: bool) {
    match value {
        Value::Object(fields) => {
            if scanning
                && matches!(
                    fields.get("type").and_then(Value::as_str),
                    Some("reasoning.encrypted" | "redacted_thinking")
                )
            {
                fields.remove("data");
            }
            let opaque: &[&str] = if scanning { &OPAQUE_FIELDS } else { &[] };
            for key in OUTPUT_COPY_FIELDS.iter().chain(opaque) {
                fields.remove(*key);
            }
            for value in fields.values_mut() {
                omit_output_copies(value, scanning);
            }
        }
        Value::Array(values) => values
            .iter_mut()
            .for_each(|value| omit_output_copies(value, scanning)),
        _ => {}
    }
}
