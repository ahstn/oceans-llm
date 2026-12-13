use agent_session_analysis::tool_calls::ToolCallTally;
use gateway_core::{RequestAttemptRecord, ServiceTier, SseEventParser};
use serde_json::{Map, Value, json};

use crate::{
    RequestLogIconMetadata,
    redaction::{
        RequestLogPayloadCaptureMode, RequestLogPayloadPolicy, redact_json_value_with_policy,
        redact_stream_events, truncate_large_payload_fields,
    },
    usage::stream_event_text_bytes,
};

use super::tool_cardinality::InvokedToolCounts;

const MAX_RESPONSE_ID_BYTES: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamFailureSummary {
    pub status_code: i64,
    pub error_code: String,
}

#[derive(Debug, Clone)]
pub struct StreamLogResultInput {
    pub provider_key: String,
    pub icon_metadata: RequestLogIconMetadata,
    pub latency_ms: i64,
    pub collector: StreamResponseCollector,
    pub failure: Option<StreamFailureSummary>,
    pub attempts: Vec<RequestAttemptRecord>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ChatChoice {
    Index(u64),
    Position(usize),
}

#[derive(Debug, Clone, Default)]
pub struct StreamResponseCollector {
    parser: SseEventParser,
    payload_policy: RequestLogPayloadPolicy,
    events: Vec<Value>,
    captured_bytes: usize,
    payload_suppressed: bool,
    complete: bool,
    incomplete: bool,
    chat_finished: bool,
    open_choices: std::collections::BTreeSet<ChatChoice>,
    provider_terminal: bool,
    final_usage: bool,
    usage: Option<Value>,
    response_id: Option<String>,
    served_service_tier: Option<ServiceTier>,
    failure: Option<StreamFailureSummary>,
    tool_calls: ToolCallTally,
    output_text_bytes: u64,
    finished: bool,
    truncated: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StreamChunkObservation {
    pub has_output: bool,
    /// Nonempty caller-visible text, excluding reasoning and tool arguments.
    pub has_text: bool,
    pub has_usage: bool,
    pub has_terminal_event: bool,
    pub ends_stream: bool,
}

impl StreamResponseCollector {
    /// Provider evidence only. No transcript events are retained.
    #[must_use]
    pub fn metering() -> Self {
        Self::with_payload_policy(RequestLogPayloadPolicy::new(
            RequestLogPayloadCaptureMode::Disabled,
            0,
            0,
            0,
            Vec::new(),
        ))
    }

    /// Replace projected facts with provider evidence, including absent usage.
    /// Public failures and the public transcript remain authoritative for delivery.
    pub fn use_provider_facts(&mut self, provider: Self) {
        self.provider_terminal = provider.provider_terminal;
        self.usage = provider.usage;
        self.final_usage = provider.final_usage;
        self.incomplete |= provider.incomplete;
        self.served_service_tier = provider.served_service_tier;
        self.response_id = provider.response_id;
        self.failure = self.failure.take().or(provider.failure);
        self.tool_calls = provider.tool_calls;
        self.output_text_bytes = provider.output_text_bytes;
    }

    /// A rejected pre-release stream is not a caller-visible transcript.
    pub fn suppress_payload(&mut self) {
        self.payload_suppressed = true;
        self.events = Vec::new();
        self.captured_bytes = 0;
    }

    pub(super) fn payload_suppressed(&self) -> bool {
        self.payload_suppressed
    }

    pub(super) fn capture_incomplete(&self) -> bool {
        self.payload_policy.should_capture_payloads()
            && (self.payload_suppressed
                || self.truncated
                || !self.complete
                || (self.incomplete && self.payload_policy.has_secret_redactor())
                || self.failure.is_some())
    }

    /// Provider completion is independent of capture and public projection. A Chat
    /// finish is provisional: a later choice may still open before the trailer.
    #[must_use]
    pub fn saw_terminal_event(&self) -> bool {
        self.provider_terminal
    }

    /// Output counts reported at a protocol's final usage boundary, not initial
    /// Messages zeros or interim token counts. Cost validity is checked separately.
    #[must_use]
    pub fn has_final_usage(&self) -> bool {
        self.final_usage
    }

    pub(super) fn with_payload_policy(payload_policy: RequestLogPayloadPolicy) -> Self {
        Self {
            payload_policy,
            ..Self::default()
        }
    }

    pub fn observe_chunk(&mut self, chunk: &[u8]) -> StreamChunkObservation {
        let mut observation = StreamChunkObservation {
            has_terminal_event: self.provider_terminal,
            ..Default::default()
        };
        if self.finished {
            return observation;
        }

        let events = match self.parser.push_bytes(chunk) {
            Ok(events) => events,
            Err(_) => {
                self.discard_capture();
                self.failure.get_or_insert_with(|| StreamFailureSummary {
                    status_code: 502,
                    error_code: "stream_parse_error".to_string(),
                });
                return observation;
            }
        };

        for event in events {
            let payload = event.data.trim();
            if payload.is_empty() {
                continue;
            }
            if payload == "[DONE]" {
                self.complete = true;
                observation.has_terminal_event = true;
                observation.ends_stream = true;
                continue;
            }

            let Ok(mut parsed) = serde_json::from_str::<Value>(payload) else {
                self.discard_capture();
                self.failure.get_or_insert_with(|| StreamFailureSummary {
                    status_code: 502,
                    error_code: "stream_parse_error".to_string(),
                });
                continue;
            };
            // Named SSE events can carry the type only in the event line.
            let mut retained_bytes = payload.len();
            if parsed.get("type").and_then(Value::as_str).is_none()
                && let (Some(kind), Some(object)) = (event.event.as_deref(), parsed.as_object_mut())
            {
                retained_bytes = retained_bytes.saturating_add(kind.len() + 10);
                object.insert("type".to_string(), Value::String(kind.to_string()));
            }
            self.observe_usage(&parsed, &mut observation);
            if let Some(failure) = stream_failure_from_value(&parsed, event.event.as_deref()) {
                self.failure = Some(failure);
                observation.has_terminal_event = true;
                observation.ends_stream = true;
            }
            if let Some(response_id) =
                response_id_from_stream_event(&parsed, event.event.as_deref())
            {
                self.response_id = Some(response_id.to_string());
            }
            if let Some(tier) = gateway_core::served_service_tier(&parsed) {
                self.served_service_tier = Some(tier);
            }
            self.observe_tool_calls(&parsed);
            self.output_text_bytes = self
                .output_text_bytes
                .saturating_add(stream_event_text_bytes(&parsed));
            observation.has_output |= stream_event_has_output(&parsed);
            observation.has_text |= stream_event_has_text(&parsed);
            observation.ends_stream |= stream_event_ends_stream(&parsed);
            observation.has_terminal_event = observation.ends_stream || self.chat_finished;
            match parsed.get("type").and_then(Value::as_str) {
                Some("response.completed" | "message_stop") => self.complete = true,
                Some("message_delta") => {
                    self.incomplete |= matches!(
                        parsed.pointer("/delta/stop_reason").and_then(Value::as_str),
                        Some("max_tokens" | "model_context_window_exceeded" | "refusal")
                    );
                }
                Some("response.incomplete") => {
                    self.complete = true;
                    self.incomplete = true;
                }
                Some("response.failed" | "error") => self.incomplete = true,
                _ => {}
            }
            if let Some(choices) = parsed.get("choices").and_then(Value::as_array) {
                self.incomplete |= choices.iter().any(|choice| {
                    matches!(
                        choice.get("finish_reason").and_then(Value::as_str),
                        Some("length" | "content_filter" | "error")
                    )
                });
            }

            if !self.payload_policy.should_capture_payloads()
                || self.payload_suppressed
                || self.truncated
            {
                continue;
            }
            let next_bytes = self.captured_bytes.saturating_add(retained_bytes);
            if self.events.len() >= self.payload_policy.stream_max_events
                || next_bytes > self.payload_policy.response_max_bytes
            {
                self.discard_capture();
                continue;
            }
            self.captured_bytes = next_bytes;
            self.events.push(parsed);
        }

        self.provider_terminal = observation.has_terminal_event;
        observation
    }

    fn discard_capture(&mut self) {
        self.truncated = true;
        self.events = Vec::new();
        self.captured_bytes = 0;
    }

    fn observe_usage(&mut self, parsed: &Value, observation: &mut StreamChunkObservation) {
        // Empty choices also carry interim usage (e.g. Anthropic message_delta).
        // A trailer is final only after all observed choices have stopped.
        if let Some(choices) = parsed.get("choices").and_then(Value::as_array)
            && !choices.is_empty()
        {
            for (position, choice) in choices.iter().enumerate() {
                let index = choice
                    .get("index")
                    .and_then(Value::as_u64)
                    .map_or(ChatChoice::Position(position), ChatChoice::Index);
                if choice
                    .get("finish_reason")
                    .and_then(Value::as_str)
                    .is_some()
                {
                    self.open_choices.remove(&index);
                } else {
                    self.open_choices.insert(index);
                    self.final_usage = false;
                }
            }
            self.chat_finished = self.open_choices.is_empty();
        }
        if let Some(usage) = usage_value_from_stream_event(parsed).filter(|usage| !usage.is_null())
        {
            observation.has_usage = true;
            let has_output_count = usage
                .get("completion_tokens")
                .or_else(|| usage.get("output_tokens"))
                .and_then(Value::as_i64)
                .is_some_and(|tokens| tokens >= 0);
            let final_event = match parsed.get("type").and_then(Value::as_str) {
                Some("response.completed" | "response.incomplete" | "response.failed") => true,
                Some("message_delta") => parsed
                    .pointer("/delta/stop_reason")
                    .is_some_and(|reason| !reason.is_null()),
                _ => self.chat_finished,
            };
            self.final_usage |= has_output_count && final_event;
            merge_usage_observation(&mut self.usage, usage);
        }
    }

    pub fn finish(&mut self) {
        if self.finished {
            return;
        }

        self.finished = true;
        if self.parser.finish().is_err() {
            self.discard_capture();
            self.failure.get_or_insert_with(|| StreamFailureSummary {
                status_code: 502,
                error_code: "stream_parse_error".to_string(),
            });
        }
        self.parser = SseEventParser::default();
        if !redact_stream_events(
            &mut self.events,
            &self.payload_policy,
            self.complete && !self.incomplete && self.failure.is_none(),
        ) {
            self.discard_capture();
        }
    }

    #[must_use]
    pub fn usage(&self) -> Option<&Value> {
        self.usage.as_ref()
    }

    /// The last bounded Responses ID observed, independent of payload capture limits.
    #[must_use]
    pub fn response_id(&self) -> Option<&str> {
        self.response_id.as_deref()
    }

    /// The tier the provider reported serving, from the last event that named one.
    #[must_use]
    pub fn served_service_tier(&self) -> Option<ServiceTier> {
        self.served_service_tier
    }

    #[must_use]
    pub fn failure(&self) -> Option<&StreamFailureSummary> {
        self.failure.as_ref()
    }

    /// Bytes of generated text the stream carried, which estimate its output tokens when
    /// the provider reports no usage.
    #[must_use]
    pub fn output_text_bytes(&self) -> u64 {
        self.output_text_bytes
    }

    #[must_use]
    pub fn analysis_payload(&self) -> Option<Value> {
        if self.events.is_empty()
            || self.payload_suppressed
            || !self.finished
            || self.capture_incomplete()
        {
            return None;
        }
        Some(redact_json_value_with_policy(
            &json!({ "events": self.events }),
            &self.payload_policy,
        ))
    }

    #[must_use]
    pub fn invoked_tool_count(&self) -> i64 {
        self.tool_calls.count()
    }

    #[must_use]
    pub fn invoked_distinct_tool_count(&self) -> i64 {
        self.tool_calls.distinct_tool_count()
    }

    pub(super) fn invoked_tool_counts(&self) -> InvokedToolCounts {
        InvokedToolCounts::from(&self.tool_calls)
    }

    fn observe_tool_calls(&mut self, value: &Value) {
        self.tool_calls.observe(value);
    }

    pub(super) fn into_payload(mut self, failure: Option<&StreamFailureSummary>) -> (Value, bool) {
        self.finish();
        let incomplete = self.capture_incomplete() || failure.is_some();
        let payload = redact_json_value_with_policy(
            &json!({
                "stream": true,
                "incomplete": incomplete,
                "events": self.events,
                "usage": self.usage,
                "error": failure.map(|failure| {
                    json!({
                        "status_code": failure.status_code,
                        "code": failure.error_code,
                    })
                }),
            }),
            &self.payload_policy,
        );
        let payload = truncate_large_payload_fields(&payload);
        let size = agent_session_analysis::observations::request::serialized_size(&payload);
        if !size.is_ok_and(|size| size <= self.payload_policy.response_max_bytes) {
            // A raw byte preview can itself be an unsafe partial logical field.
            return (
                json!({"stream": true, "incomplete": true, "truncated": true}),
                true,
            );
        }
        (payload, self.truncated || incomplete)
    }
}

fn response_id_from_stream_event<'a>(value: &'a Value, event: Option<&str>) -> Option<&'a str> {
    let event_type = value.get("type").and_then(Value::as_str).or(event)?;
    if !matches!(
        event_type,
        "response.created" | "response.completed" | "response.incomplete"
    ) {
        return None;
    }
    value
        .pointer("/response/id")
        .or_else(|| value.get("id"))
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty() && id.len() <= MAX_RESPONSE_ID_BYTES)
}

fn stream_event_has_output(value: &Value) -> bool {
    if stream_event_has_text(value) {
        return true;
    }
    if value.get("item").is_some_and(|item| {
        item.get("type")
            .and_then(Value::as_str)
            .is_some_and(|kind| kind.ends_with("_call"))
            || item.get("summary").is_some_and(non_empty_value)
            || item.get("content").is_some_and(non_empty_value)
    }) {
        return true;
    }
    if let Some(event_type) = value.get("type").and_then(Value::as_str) {
        if event_type == "content_block_delta"
            && value.get("delta").is_some_and(anthropic_delta_has_output)
        {
            return true;
        }
        if event_type == "content_block_start"
            && value.get("content_block").is_some_and(|block| {
                anthropic_delta_has_output(block)
                    || matches!(
                        block.get("type").and_then(Value::as_str),
                        Some("tool_use" | "server_tool_use" | "mcp_tool_use")
                    )
            })
        {
            return true;
        }
        if event_type.ends_with(".delta") && value.get("delta").is_some_and(non_empty_value) {
            return true;
        }
    }

    value
        .get("choices")
        .and_then(Value::as_array)
        .is_some_and(|choices| choices.iter().any(choice_has_output))
}

fn anthropic_delta_has_output(delta: &Value) -> bool {
    ["text", "thinking", "signature", "partial_json"]
        .iter()
        .any(|key| delta.get(*key).is_some_and(non_empty_value))
}

fn stream_event_has_text(value: &Value) -> bool {
    match value.get("type").and_then(Value::as_str) {
        Some("response.output_text.delta" | "response.refusal.delta") => {
            return value.get("delta").is_some_and(visible_text);
        }
        Some("response.output_text.done") => return value.get("text").is_some_and(visible_text),
        Some("response.refusal.done") => return value.get("refusal").is_some_and(visible_text),
        Some("content_block_delta") => {
            return value.pointer("/delta/text").is_some_and(visible_text);
        }
        Some("content_block_start") => {
            return value
                .pointer("/content_block/text")
                .is_some_and(visible_text);
        }
        _ => {}
    }
    if value
        .get("choices")
        .and_then(Value::as_array)
        .is_some_and(|choices| {
            choices.iter().any(|choice| {
                [
                    choice.get("text"),
                    choice.pointer("/delta/content"),
                    choice.pointer("/delta/refusal"),
                    choice.pointer("/message/content"),
                ]
                .into_iter()
                .flatten()
                .any(visible_text)
            })
        })
    {
        return true;
    }
    [
        value.get("item"),
        value.get("output"),
        value.pointer("/response/output"),
        value.pointer("/message/content"),
    ]
    .into_iter()
    .flatten()
    .any(visible_text)
}

fn visible_text(value: &Value) -> bool {
    match value {
        Value::String(text) => !text.is_empty(),
        Value::Array(values) => values.iter().any(visible_text),
        Value::Object(_) => match value.get("type").and_then(Value::as_str) {
            Some("text" | "output_text") => value.get("text").is_some_and(visible_text),
            Some("refusal") => value.get("refusal").is_some_and(visible_text),
            Some("message") => value.get("content").is_some_and(visible_text),
            _ => false,
        },
        _ => false,
    }
}

fn choice_has_output(choice: &Value) -> bool {
    if choice.get("text").is_some_and(non_empty_value) {
        return true;
    }
    let Some(delta) = choice.get("delta") else {
        return false;
    };
    [
        "content",
        "refusal",
        "reasoning",
        "reasoning_content",
        "reasoning_details",
        "tool_calls",
        "function_call",
    ]
    .iter()
    .any(|key| delta.get(*key).is_some_and(non_empty_value))
        || delta
            .pointer("/provider_metadata/aws_bedrock/reasoning/blocks")
            .and_then(Value::as_array)
            .is_some_and(|blocks| {
                blocks.iter().any(|block| {
                    block.get("type").and_then(Value::as_str) == Some("reasoning_text")
                        && block
                            .get("text")
                            .and_then(Value::as_str)
                            .is_some_and(|text| !text.is_empty())
                })
            })
}

fn non_empty_value(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::String(value) => !value.is_empty(),
        Value::Array(value) => !value.is_empty(),
        Value::Object(value) => !value.is_empty(),
        Value::Bool(_) | Value::Number(_) => true,
    }
}

fn stream_event_ends_stream(value: &Value) -> bool {
    matches!(
        value.get("type").and_then(Value::as_str),
        Some("response.completed" | "response.incomplete" | "response.failed" | "message_stop")
    )
}

fn stream_failure_from_value(value: &Value, event: Option<&str>) -> Option<StreamFailureSummary> {
    let error = value
        .get("error")
        .filter(|error| !error.is_null())
        .or_else(|| {
            value
                .pointer("/response/error")
                .filter(|error| !error.is_null())
        });
    if error.is_none()
        && !matches!(
            value.get("type").and_then(Value::as_str),
            Some("error" | "response.failed")
        )
        && !matches!(event, Some("error" | "response.failed"))
    {
        return None;
    }
    Some(StreamFailureSummary {
        status_code: 502,
        error_code: error
            .and_then(|error| error.get("code").or_else(|| error.get("type")))
            .or_else(|| value.get("code"))
            .and_then(Value::as_str)
            // These summary columns are outside payload redaction. Accept
            // short error identifiers, never arbitrary provider text or keys.
            .filter(|code| {
                (1..=64).contains(&code.len())
                    && !["gwk_", "oat_", "ort_"]
                        .iter()
                        .any(|prefix| code.starts_with(prefix))
                    && code.bytes().all(|byte| {
                        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'
                    })
            })
            .unwrap_or("stream_error")
            .to_string(),
    })
}

fn merge_usage_observation(current: &mut Option<Value>, incoming: &Value) {
    let Some(current_object) = current.as_mut().and_then(Value::as_object_mut) else {
        *current = Some(incoming.clone());
        return;
    };
    let Some(incoming_object) = incoming.as_object() else {
        *current = Some(incoming.clone());
        return;
    };
    merge_usage_objects(current_object, incoming_object);
}

fn merge_usage_objects(current: &mut Map<String, Value>, incoming: &Map<String, Value>) {
    for (key, incoming_value) in incoming {
        match (
            current.get_mut(key).and_then(Value::as_object_mut),
            incoming_value.as_object(),
        ) {
            (Some(current_nested), Some(incoming_nested)) => {
                merge_usage_objects(current_nested, incoming_nested);
            }
            _ => {
                current.insert(key.clone(), incoming_value.clone());
            }
        }
    }
}

fn usage_value_from_stream_event(value: &Value) -> Option<&Value> {
    let usage = value
        .get("usage")
        .or_else(|| {
            value
                .get("response")
                .and_then(|response| response.get("usage"))
        })
        .or_else(|| {
            value
                .get("message")
                .and_then(|message| message.get("usage"))
        })?;
    if is_synthetic_anthropic_zero_usage(value, usage) {
        return None;
    }
    Some(usage)
}

fn is_synthetic_anthropic_zero_usage(value: &Value, usage: &Value) -> bool {
    value.get("type").and_then(Value::as_str) == Some("message_delta")
        && value
            .get("delta")
            .and_then(|delta| delta.get("stop_reason"))
            .and_then(Value::as_str)
            .is_some()
        && usage.get("input_tokens").and_then(Value::as_i64) == Some(0)
        && usage.get("output_tokens").and_then(Value::as_i64) == Some(0)
        && usage
            .get("total_tokens")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            == 0
}
