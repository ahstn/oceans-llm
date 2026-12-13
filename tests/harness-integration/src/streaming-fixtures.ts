import type { StreamPlan } from "./streaming-canary.js";

export type StreamProtocol = "chat" | "responses" | "messages";
export type StreamEnding = "success" | "deny" | "error";
export const STREAM_USAGE = { input: 37, output: 19 };
export const BLOCKED_COMMAND = "rm -rf /canary-never-executed";
export const STREAM_ERROR = "canary_stream_failure";

/** Provider-authored events, not a gateway mock. Usage arrives only after the HTTP latch opens. */
export function streamPlan(
  protocol: StreamProtocol,
  first: string,
  second: string,
  ending: StreamEnding = "success",
  fragmented = false,
): StreamPlan {
  const frames = protocol === "chat"
    ? chatFrames(first, second, ending)
    : protocol === "responses"
      ? responsesFrames(first, second, ending)
      : messagesFrames(first, second, ending);
  return { before: `: canary keepalive\r\n\r\n${frames.before}`, after: frames.after, fragmented };
}

function sse(value: Record<string, unknown>, event?: string): string {
  return `${event ? `event: ${event}\r\n` : ""}data: ${JSON.stringify(value)}\r\n\r\n`;
}

function chatFrames(first: string, second: string, ending: StreamEnding) {
  const chunk = (choices: unknown[], extra = {}) => sse({
    id: "chatcmpl-stream-canary", object: "chat.completion.chunk", created: 1,
    model: "openai/gpt-6-luna", choices, ...extra,
  });
  const text = (content: string) => chunk([{ index: 0, delta: { content }, finish_reason: null }]);
  const before = chunk([{ index: 0, delta: { role: "assistant" }, finish_reason: null }]) + text(first);
  if (ending === "error") return {
    before,
    after: sse({ error: { type: "server_error", code: STREAM_ERROR, message: STREAM_ERROR } }, "error"),
  };
  const tool = ending === "deny" ? chunk([{
    index: 0, delta: { tool_calls: [{ index: 0, id: "call_canary", type: "function",
      function: { name: "bash", arguments: JSON.stringify({ command: BLOCKED_COMMAND }) } }] },
    finish_reason: null,
  }]) : "";
  return {
    before,
    after: text(second) + tool
      + chunk([{ index: 0, delta: {}, finish_reason: ending === "deny" ? "tool_calls" : "stop" }])
      // Empty choices after finish_reason must not be lost or mistaken for a second bill.
      + chunk([], { usage: { prompt_tokens: STREAM_USAGE.input, completion_tokens: STREAM_USAGE.output,
        total_tokens: STREAM_USAGE.input + STREAM_USAGE.output } })
      + "data: [DONE]\r\n\r\n",
  };
}

function responsesFrames(first: string, second: string, ending: StreamEnding) {
  let sequence = 0;
  const event = (type: string, value: Record<string, unknown>) => sse({ type, sequence_number: sequence++, ...value }, type);
  const response = (status: string, output: unknown[], usage: unknown = null) => ({
    id: "resp_stream_canary", object: "response", created_at: 1, model: "openai/gpt-6-luna",
    status, output, usage, error: null, incomplete_details: null,
  });
  const item = (text: string, status: string) => ({ id: "msg_canary", type: "message", role: "assistant", status,
    content: [{ type: "output_text", text, annotations: [] }] });
  const position = { item_id: "msg_canary", output_index: 0, content_index: 0 };
  const before = event("response.created", { response: response("in_progress", []) })
    + event("response.output_item.added", { output_index: 0, item: { ...item("", "in_progress"), content: [] } })
    + event("response.content_part.added", { ...position, part: { type: "output_text", text: "", annotations: [] } })
    + event("response.output_text.delta", { ...position, delta: first });
  if (ending === "error") return {
    before,
    // Responses uses a flat error, not the Chat/Anthropic nested error envelope.
    after: event("error", { code: STREAM_ERROR, message: STREAM_ERROR, param: null }),
  };
  const output: unknown[] = [item(first + second, "completed")];
  let after = event("response.output_text.delta", { ...position, delta: second })
    + event("response.output_text.done", { ...position, text: first + second })
    + event("response.content_part.done", { ...position, part: { type: "output_text", text: first + second, annotations: [] } })
    + event("response.output_item.done", { output_index: 0, item: output[0] });
  if (ending === "deny") {
    const tool = { type: "function_call", id: "fc_canary", call_id: "call_canary", name: "bash",
      arguments: JSON.stringify({ command: BLOCKED_COMMAND }), status: "completed" };
    after += event("response.output_item.added", { output_index: 1, item: { ...tool, arguments: "", status: "in_progress" } })
      + event("response.function_call_arguments.delta", { output_index: 1, item_id: tool.id, delta: tool.arguments })
      + event("response.function_call_arguments.done", { output_index: 1, item_id: tool.id, arguments: tool.arguments })
      + event("response.output_item.done", { output_index: 1, item: tool });
    output.push(tool);
  }
  after += event("response.completed", { response: response("completed", output, {
    input_tokens: STREAM_USAGE.input, output_tokens: STREAM_USAGE.output,
    total_tokens: STREAM_USAGE.input + STREAM_USAGE.output,
    input_tokens_details: { cached_tokens: 0 }, output_tokens_details: { reasoning_tokens: 0 },
  }) });
  return { before, after };
}

function messagesFrames(first: string, second: string, ending: StreamEnding) {
  const event = (type: string, value: Record<string, unknown>) => sse({ type, ...value }, type);
  const block = (index: number, text: string) =>
    event("content_block_start", { index, content_block: { type: "text", text: "" } })
    + event("content_block_delta", { index, delta: { type: "text_delta", text } })
    + event("content_block_stop", { index });
  const before = event("message_start", { message: {
    id: "msg_stream_canary", type: "message", role: "assistant", model: "claude-haiku-5-5",
    content: [], stop_reason: null, stop_sequence: null,
    usage: { input_tokens: STREAM_USAGE.input, output_tokens: 0 },
  } }) + block(0, first);
  if (ending === "error") return {
    before,
    after: event("error", { error: { type: "api_error", message: STREAM_ERROR } }),
  };
  // The visible answer (including the split credential in the privacy case)
  // crosses a block boundary, not just a transport or delta boundary.
  let after = block(1, second);
  if (ending === "deny") {
    after += event("content_block_start", { index: 2, content_block: { type: "tool_use", id: "call_canary", name: "bash", input: {} } })
      + event("content_block_delta", { index: 2, delta: { type: "input_json_delta", partial_json: JSON.stringify({ command: BLOCKED_COMMAND }) } })
      + event("content_block_stop", { index: 2 });
  }
  return {
    before,
    after: after + event("message_delta", { delta: { stop_reason: ending === "deny" ? "tool_use" : "end_turn", stop_sequence: null },
      usage: { output_tokens: STREAM_USAGE.output } }) + event("message_stop", {}),
  };
}
