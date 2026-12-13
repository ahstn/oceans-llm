import { randomBytes, randomUUID } from "node:crypto";

import { OpenCode } from "@opencode/client";
import { beforeAll, describe, expect, inject, test } from "vitest";
import { z } from "zod";

import { createIsolatedPaths } from "./adapters/isolation.js";
import { fetchGeneratedOpenCodeConfig, openCodeEnvironment, withPrivateServer } from "./adapters/opencode.js";
import { fetchCanaryCaptures } from "./canary-provider.js";
import { assertSuccessful, GatewayAdminClient } from "./gateway-client.js";
import { withWorkspace } from "./run-checks.js";
import type { StreamPlan } from "./streaming-canary.js";
import { BLOCKED_COMMAND, STREAM_ERROR, STREAM_USAGE, streamPlan, type StreamProtocol } from "./streaming-fixtures.js";

const runtime = inject("gateway");
const canary = runtime.streamingCanary;
const admin = new GatewayAdminClient(runtime);
const FIRST = "CANARY_FIRST_é";
const LAST = "_CANARY_LAST";
const DEADLOCK_MS = 20_000;

interface ProtocolCase {
  name: string;
  path: string;
  providerProtocol: StreamProtocol;
  publicProtocol: StreamProtocol;
  native: boolean;
  includeUsage?: boolean;
}

const CHAT: ProtocolCase = { name: "Chat", path: "/v1/chat/completions", providerProtocol: "chat", publicProtocol: "chat", native: false };
const PROTOCOLS: ProtocolCase[] = [
  { ...CHAT, includeUsage: true },
  { name: "Responses", path: "/v1/responses", providerProtocol: "responses", publicProtocol: "responses", native: false },
  { name: "native Messages", path: "/v1/messages", providerProtocol: "messages", publicProtocol: "messages", native: true },
  { name: "translated Messages", path: "/v1/messages", providerProtocol: "chat", publicProtocol: "messages", native: false },
];

const LIVE_CASES: ProtocolCase[] = [
  ...PROTOCOLS,
  { ...CHAT, name: "Chat, include_usage absent" },
  { ...CHAT, name: "Chat, include_usage false", includeUsage: false },
];

// External deployments cannot expose this test-only latch. They are not streaming proof.
describe.skipIf(!canary)("streaming (managed gateway, local provider)", () => {
  beforeAll(() => admin.login());

  for (const mode of ["audit", "disabled"] as const) {
    for (const fragmented of [false, true]) {
      test.each(LIVE_CASES)(`$name ${mode}, ${fragmented ? "fragmented" : "coalesced"}: text arrives before terminal and late usage survives`, async (protocol) => {
        const model = modelFor(protocol, mode);
        await withStream(streamPlan(protocol.providerProtocol, FIRST, LAST, "success", fragmented), async (latch) => {
          const response = await infer(protocol, model, latch);
          expect(response.status).toBe(200);
          const events = readSse(response);
          const prefix = await readPrefix(events, FIRST);
          expect(prefix.text).toBe(FIRST);
          expect(await latch.state()).toEqual({ released: false, requests: 1 });
          await latch.release();
          const tail = await collect(events);
          expect(prefix.text + tail.text).toBe(FIRST + LAST);
          expectUsage([...prefix.events, ...tail.events]);
          if (protocol.publicProtocol === "chat") {
            expect(tail.events.filter(({ data }) => data?.usage).map(({ data }) => data?.choices)).toEqual([[]]);
          }
          const log = await admin.waitForSuccessfulModelLog(latch.id, model);
          expect(log).toMatchObject({ prompt_tokens: STREAM_USAGE.input, completion_tokens: STREAM_USAGE.output, error_code: null });
          const captures = await fetchCanaryCaptures(runtime.guardrailCanary!.capturesUrl, latch.id);
          expect(captures.map((capture) => capture.path)).toEqual([providerPath(protocol)]);
        });
      });
    }
  }

  test.each(PROTOCOLS)("$name deny: no prefix escapes and rejected output is absent from storage, without losing usage", async (protocol) => {
    const model = modelFor(protocol, "deny");
    const marker = `WITHHELD_${randomUUID()}`;
    await withStream(streamPlan(protocol.providerProtocol, marker, LAST, "deny"), async (latch) => {
      let headersReceived = false;
      const pending = infer(protocol, model, latch).then((response) => {
        headersReceived = true;
        return response;
      });
      void pending.catch(() => undefined);
      // Observe provider arrival, not a sleep or a predicted token interval. The final 403 and
      // complete body assertion below are the decisive proof that no prefix was released.
      await latch.arrived();
      expect(headersReceived).toBe(false);
      await latch.release();
      const response = await pending;
      const body = await response.text();
      expect(response.status, body).toBe(403);
      expect(body).toContain("guardrail_policy_denied");
      expect(body).not.toContain(marker);
      expect(body).not.toContain(BLOCKED_COMMAND);
      const [log, ...duplicates] = await admin.waitForRequestLogs(latch.id, 1);
      expect(duplicates).toEqual([]);
      expect(log).toMatchObject({ status_code: 403, prompt_tokens: STREAM_USAGE.input, completion_tokens: STREAM_USAGE.output });
      const detail = await admin.getRequestLogDetail(log!.request_log_id);
      expect(detail.payload).toBeNull();
      const saved = JSON.stringify(detail);
      expect(saved).not.toContain(marker);
      expect(saved).not.toContain(BLOCKED_COMMAND);
      expect(saved).not.toContain(LAST);
    });
  });

  test.each(PROTOCOLS)("$name audit: masks the prompt upstream and split output only in stored payloads", async (protocol) => {
    // Generated shapes only; neither value authenticates anywhere. The output credential is
    // registered over the canary control API, so it is never present in the inference prompt.
    const promptKey = `gwk_${randomBytes(16).toString("hex")}.${randomBytes(32).toString("hex")}`;
    const outputKey = `sk-or-v1-${randomBytes(32).toString("hex")}`;
    const cut = Math.floor(outputKey.length / 2);
    const firstHalf = outputKey.slice(0, cut);
    const lastHalf = outputKey.slice(cut);
    await withStream(streamPlan(protocol.providerProtocol, `PUBLIC ${firstHalf}`, `${lastHalf} END`), async (latch) => {
      const response = await infer(protocol, modelFor(protocol, "audit"), latch, `Bare fixture: ${promptKey}`);
      expect(response.status).toBe(200);
      const events = readSse(response);
      const prefix = await readPrefix(events, `PUBLIC ${firstHalf}`);
      expect((await latch.state()).released).toBe(false);
      const captures = await fetchCanaryCaptures(runtime.guardrailCanary!.capturesUrl, latch.id);
      expect(captures).toHaveLength(1);
      expect(captures[0]?.body).not.toContain(promptKey);
      expect(captures[0]?.body).toContain("[REDACTED:");
      await latch.release();
      const tail = await collect(events);
      expect(prefix.text + tail.text).toBe(`PUBLIC ${outputKey} END`);
      const log = await admin.waitForSuccessfulModelLog(latch.id, modelFor(protocol, "audit"));
      const detail = await admin.getRequestLogDetail(log.request_log_id);
      expect(detail.payload).not.toBeNull();
      const saved = JSON.stringify(detail.payload);
      for (const secret of [promptKey, outputKey, firstHalf, lastHalf]) expect(saved).not.toContain(secret);
      expect(JSON.stringify(detail.payload?.response_json)).toContain("REDACTED");
      expect(log).toMatchObject({ prompt_tokens: STREAM_USAGE.input, completion_tokens: STREAM_USAGE.output });
    });
  });

  test.each(PROTOCOLS)("$name audit: an error after public text reaches the caller and is logged as failure", async (protocol) => {
    await withStream(streamPlan(protocol.providerProtocol, FIRST, "", "error"), async (latch) => {
      const response = await infer(protocol, modelFor(protocol, "audit"), latch);
      expect(response.status).toBe(200); // Headers have committed; only the operation can fail now.
      const events = readSse(response);
      const prefix = await readPrefix(events, FIRST);
      expect(prefix.text).toBe(FIRST);
      await latch.release();
      const tail = await collect(events);
      expect(tail.events.some((event) => event.data?.type === "error" || record(event.data?.error).message === STREAM_ERROR)).toBe(true);
      expect(JSON.stringify(tail.events)).toContain(STREAM_ERROR);
      const [log, ...duplicates] = await admin.waitForRequestLogs(latch.id, 1);
      expect(duplicates).toEqual([]);
      expect(log?.status_code).toBe(502);
      expect(log?.error_code).toBeTruthy();
    });
  });

  test("real OpenCode emits a text delta before the provider releases terminal frames", () => withWorkspace("streaming-opencode", async (workspace) => {
    const model = canary!.models.audit;
    const config = await fetchGeneratedOpenCodeConfig(runtime, model);
    const [providerID, modelID] = config.model.split("/");
    if (!providerID || !modelID) throw new Error("Generated OpenCode model must name provider/model");
    const provider = config.providers[providerID];
    if (!provider) throw new Error("Generated OpenCode provider is absent");
    const protocol: StreamProtocol = provider.package.endsWith("/responses") ? "responses" : "chat";
    await withStream(streamPlan(protocol, FIRST, LAST), async (latch) => {
      const isolated = await createIsolatedPaths(workspace, "streaming-opencode");
      const providers = Object.fromEntries(Object.entries(config.providers).map(([id, value]) => [id, {
        ...value, headers: { ...value.headers, "x-oceans-tags": `harness_run=${latch.id}` },
      }]));
      const keys = Object.fromEntries(Object.values(config.providers).flatMap((value) => value.env.map((name) => [name, runtime.apiKey])));
      const environment = openCodeEnvironment(isolated, {
        ...keys,
        OPENCODE_CONFIG_CONTENT: JSON.stringify({
          ...config, providers,
          agents: { build: { steps: 2 } },
          permissions: [{ action: "*", effect: "deny", resource: "*" }],
        }),
      });
      await withPrivateServer(workspace, environment, async (server) => {
        const password = server.env.OPENCODE_PASSWORD;
        if (!password) throw new Error("Private OpenCode server has no password");
        const client = OpenCode.make({ baseUrl: server.url, headers: {
          authorization: `Basic ${Buffer.from(`opencode:${password}`).toString("base64")}`,
        } });
        const session = await client.session.create({ title: "Local streaming regression", location: { directory: workspace }, model: { providerID, id: modelID } });
        const subscription = new AbortController();
        const connected = Promise.withResolvers<void>();
        const firstText = Promise.withResolvers<string>();
        let text = "";
        let ended = false;
        const watching = (async () => {
          for await (const event of client.event.subscribe({ types: ["session.text.delta", "session.text.ended"], signal: AbortSignal.any([subscription.signal, latch.signal]) })) {
            if (event.type === "server.connected") connected.resolve();
            else if (event.data.sessionID === session.id) {
              if (event.type === "session.text.ended") ended = true;
              else {
                text += event.data.delta;
                if (text.includes(FIRST)) firstText.resolve(text);
              }
            }
          }
          if (!subscription.signal.aborted) throw new Error("OpenCode event stream ended before cleanup");
        })().catch((error: unknown) => {
          connected.reject(error);
          firstText.reject(error);
          if (!subscription.signal.aborted) throw error;
        });
        // Attach rejection handlers immediately; cleanup still awaits the watcher below.
        void watching.catch(() => undefined);
        void firstText.promise.catch(() => undefined);
        try {
          await connected.promise;
          await client.session.prompt({ sessionID: session.id, text: `${latch.prompt} Reply with the fixture text. Do not call tools.` });
          expect(await firstText.promise).toBe(FIRST);
          expect(ended).toBe(false);
          expect(await latch.state()).toEqual({ released: false, requests: 1 });
          await latch.release();
          await client.session.wait({ sessionID: session.id }, { signal: latch.signal });
          const messages = (await client.message.list({ sessionID: session.id })).data;
          const assistant = messages.find((message) => message.type === "assistant");
          if (!assistant || assistant.type !== "assistant") throw new Error("OpenCode produced no assistant message");
          expect(assistant.error).toBeUndefined();
          expect(assistant.content.filter((part) => part.type === "text").map((part) => part.text).join("")).toBe(FIRST + LAST);
          expect(assistant.tokens?.input).toBe(STREAM_USAGE.input);
          expect(assistant.tokens?.output).toBe(STREAM_USAGE.output);
          const log = await admin.waitForSuccessfulModelLog(latch.id, model);
          expect(log).toMatchObject({ prompt_tokens: STREAM_USAGE.input, completion_tokens: STREAM_USAGE.output });
        } finally {
          subscription.abort();
          await watching;
          await client.session.remove({ sessionID: session.id });
        }
      });
    }, 60_000);
  }), 90_000);
});

function modelFor(protocol: ProtocolCase, mode: "audit" | "deny" | "disabled"): string {
  if (!canary) throw new Error("Streaming tests require the managed gateway");
  if (!protocol.native) return canary.models[mode];
  return canary.models[mode === "audit" ? "nativeAudit" : mode === "deny" ? "nativeDeny" : "nativeDisabled"];
}

function providerPath(protocol: ProtocolCase): string {
  return protocol.providerProtocol === "chat" ? "/v1/chat/completions" : `/v1/${protocol.providerProtocol}`;
}

interface Latch {
  id: string;
  prompt: string;
  signal: AbortSignal;
  arrived(): Promise<unknown>;
  release(): Promise<unknown>;
  state(): Promise<{ released: boolean; requests: number }>;
}

async function withStream<T>(plan: StreamPlan, use: (latch: Latch) => Promise<T>, timeoutMs = DEADLOCK_MS): Promise<T> {
  if (!canary) throw new Error("Streaming tests require the managed gateway");
  const id = randomUUID();
  const url = `${canary.controlUrl}/${id}`;
  const controller = new AbortController();
  const signal = AbortSignal.any([controller.signal, AbortSignal.timeout(timeoutMs)]);
  const control = async (suffix: string, method = "GET", body?: StreamPlan) => {
    const response = await fetch(url + suffix, {
      method, headers: { "content-type": "application/json" },
      ...(body ? { body: JSON.stringify(body) } : {}), signal: AbortSignal.timeout(DEADLOCK_MS),
    });
    await assertSuccessful(response, "streaming canary control");
    return z.object({ released: z.boolean(), requests: z.number() }).parse(await response.json());
  };
  await control("", "POST", plan);
  try {
    return await use({ id, prompt: `<canary-stream>${id}</canary-stream>`, signal,
      arrived: () => control("/arrived"), release: () => control("/release", "POST"), state: () => control("") });
  } finally {
    controller.abort();
    await control("", "DELETE");
  }
}

function infer(protocol: ProtocolCase, model: string, latch: Latch, extra = ""): Promise<Response> {
  const text = `${latch.prompt} ${extra}`;
  const parameters = { type: "object", properties: { command: { type: "string" } }, required: ["command"] };
  const body = protocol.publicProtocol === "responses"
    ? { input: [{ role: "user", content: text }], max_output_tokens: 128, tools: [{ type: "function", name: "bash", parameters }] }
    : protocol.publicProtocol === "messages"
      ? { messages: [{ role: "user", content: text }], max_tokens: 128, tools: [{ name: "bash", description: "Canary shell tool, never executed", input_schema: parameters }] }
      : { messages: [{ role: "user", content: text }], max_tokens: 128,
          stream_options: protocol.includeUsage === undefined ? undefined : { include_usage: protocol.includeUsage },
          tools: [{ type: "function", function: { name: "bash", parameters } }] };
  return fetch(`${runtime.baseUrl}${protocol.path}`, {
    method: "POST", signal: latch.signal,
    headers: { authorization: `Bearer ${runtime.apiKey}`, "content-type": "application/json", "anthropic-version": "2023-06-01", "x-oceans-tags": `harness_run=${latch.id}` },
    body: JSON.stringify({ model, stream: true, ...body }),
  });
}

interface ParsedEvent {
  data: Record<string, unknown> | null;
  done: boolean;
}

/** Parses events, not TCP reads. A partial UTF-8 character or CRLF cannot count as output. */
async function* readSse(response: Response): AsyncGenerator<ParsedEvent> {
  if (!response.body) throw new Error("Gateway returned no stream body");
  expect(response.headers.get("content-type")).toContain("text/event-stream");
  expect(response.headers.get("x-accel-buffering")).toBe("no");
  const reader = response.body.getReader();
  const decoder = new TextDecoder();
  let pending = "";
  try {
    while (true) {
      const { done, value } = await reader.read();
      pending += decoder.decode(value, { stream: !done });
      // SSE permits CR, LF and CRLF. A terminal blank line can end at CR:
      // the gateway need not poll again for an optional LF after message_stop.
      // Never backtrack and count a single CRLF as two line endings.
      let boundary: RegExpExecArray | null;
      while ((boundary = /(?:\r\n|\n|\r(?!\n))(?:\r\n|[\r\n])/.exec(pending))) {
        const frame = pending.slice(0, boundary.index);
        pending = pending.slice(boundary.index + boundary[0].length);
        const data = frame.split(/\r\n|[\r\n]/).filter((line) => line.startsWith("data:")).map((line) => line.slice(5).replace(/^ /, "")).join("\n");
        if (!data) continue;
        yield data === "[DONE]" ? { data: null, done: true } : { data: z.record(z.string(), z.unknown()).parse(JSON.parse(data)), done: false };
      }
      if (done) break;
    }
    expect(pending.trim()).toBe("");
  } finally {
    await reader.cancel();
    reader.releaseLock();
  }
}

async function readPrefix(events: AsyncGenerator<ParsedEvent>, expected: string) {
  const seen: ParsedEvent[] = [];
  let text = "";
  while (!text.includes(expected)) {
    const next = await events.next();
    if (next.done) throw new Error("Gateway ended before the latched text reached the client");
    seen.push(next.value);
    expect(next.value.done).toBe(false);
    expect(["response.completed", "message_stop"]).not.toContain(next.value.data?.type);
    text += textDelta(next.value);
  }
  return { text, events: seen };
}

async function collect(events: AsyncGenerator<ParsedEvent>) {
  const seen: ParsedEvent[] = [];
  let text = "";
  for await (const event of events) {
    seen.push(event);
    text += textDelta(event);
  }
  return { text, events: seen };
}

function record(value: unknown): Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value) ? value as Record<string, unknown> : {};
}

function textDelta(event: ParsedEvent): string {
  const data = event.data;
  if (!data) return "";
  if (data.type === "response.output_text.delta") return typeof data.delta === "string" ? data.delta : "";
  if (data.type === "content_block_delta") {
    const delta = record(data.delta);
    return delta.type === "text_delta" && typeof delta.text === "string" ? delta.text : "";
  }
  const choice = record(Array.isArray(data.choices) ? data.choices[0] : undefined);
  const content = record(choice.delta).content;
  return typeof content === "string" ? content : "";
}

function expectUsage(events: ParsedEvent[]): void {
  let input: number | undefined;
  let output: number | undefined;
  for (const { data } of events) {
    const usage = record(data?.usage ?? record(data?.response).usage ?? record(data?.message).usage);
    const prompt = usage.prompt_tokens ?? usage.input_tokens;
    const completion = usage.completion_tokens ?? usage.output_tokens;
    if (typeof prompt === "number") input = Math.max(input ?? 0, prompt);
    if (typeof completion === "number") output = Math.max(output ?? 0, completion);
  }
  expect({ input, output }).toEqual(STREAM_USAGE);
}
