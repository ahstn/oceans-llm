# ADR: Gateway Guardrails Domain And Composition

Date: 2026-08-22

## Status

Accepted

> **Supersession note (2026-10-15):** Audit mode never stops an operation. The failure handling below applies only in `deny` mode. In `audit` mode, every failure is recorded as a `fail_open` audit decision and the operation continues. That covers `fail_closed` managed checks and deterministic evaluator failures such as `tool_call.malformed_arguments`. A guarded stream that cannot be inspected, because it exceeds the buffer or is not parseable SSE, is released unchanged in `audit` mode and rejected in `deny` mode. See [Gateway Guardrails](https://oceans-llm.com/operations/gateway-guardrails/) and [PR #512](https://github.com/ahstn/oceans-llm/pull/512). The original decision remains below as history.

## Decision

Oceans uses `crates/gateway-guardrails` as the primary domain boundary for guardrails. The crate owns protocol-neutral policy types, effective-policy resolution, guard phases, decisions, deterministic pack evaluation, structured MCP selectors, managed evaluator interfaces, managed-service adapters, and ordered composition.

The crate does not own Axum routes, HTTP authentication, YAML file loading, MCP transport, persistence, admin handlers, UI code, or harness process execution. Those components adapt their wire or storage types to the narrow types exported by `gateway-guardrails`.

Configuration is authoritative. One global policy supplies defaults. A model route or MCP server can replace individual global policy fields. The first release has no team, user, API-key, or caller-controlled policy scopes. Model-route keys use `{model}/{provider}/{upstream_model}`. MCP overrides use the registered server key. Startup validates all references after configured data and the MCP registry are available.

Each operation follows one order:

1. Resolve one effective policy.
2. Run deterministic evaluators first.
3. Stop on a deterministic deny.
4. Run enabled managed checks once in configured order.
5. Pass each allowed transformed value to the next check.
6. Stop on any managed deny.
7. Return the final original or transformed value with the ordered decision chain.

`audit` records a matching decision and permits the operation. `deny` records and stops it. Managed failures have a per-check disposition. The default is `fail_open`, which permits the operation and emits an audit decision. `fail_closed` converts the failure to a deny. Timeouts and content-size failures use the same disposition.

Decision records retain only privacy-safe metadata by default: decision ID, phase, effective scope, evaluator or managed service, pack and rule identity, action, stable reason code, latency, failure disposition, transformation flag, and SHA-256 content hash. Raw prompts, commands, tool arguments, and results follow the existing explicit payload-capture and redaction policy. Managed-service assessment metadata must not add raw content to default records.

## Implementation

`gateway-guardrails` exposes typed `EvaluationInput` values for prompts, model responses, generated tool calls, MCP calls, MCP results, and harness pre-tool checks. `GuardrailEngine` composes synchronous deterministic evaluators with asynchronous managed evaluators. Managed cloud response types are normalized before they enter this engine.

Built-in packs have stable IDs and semantic versions. Shell evaluation uses a command lexer and invocation model so quoted command text used as data does not become an executable match. MCP evaluation uses parsed JSON values, typed JSON paths, server and tool identities, aliases, and operation predicates. It does not apply a regular expression to serialized JSON.

The built-in patterns and fixtures are clean-room work derived from the confirmed product contract and public command or provider documentation. No Destructive Command Guard source code or rule definition was copied.

Gateway HTTP paths own canonical protocol adaptation and enforcement. Guarded streams must be buffered at the HTTP boundary before any bytes are released. Persistence repositories store decision metadata after evaluation. Harness adapters call the authenticated gateway endpoint immediately before process creation.

## Rationale

One domain crate prevents direct MCP, aggregate MCP, inference, and harness paths from defining different action precedence or reason codes. Protocol-neutral inputs keep AWS, Google, OpenAI, Anthropic, MCP, and Axum types out of policy code. A strict deterministic-first order avoids managed-service cost and latency after a local deny. Default fail-open behavior preserves availability while producing evidence that operators can use before selecting fail-closed behavior.

## Trade-Offs

Guarded streams add latency because the gateway cannot release partial output before it reconstructs and checks all generated tool calls. Configured byte and time limits bound this cost. Unguarded streams retain their current behavior.

Hash-only default records reduce forensic detail. Operators who need payloads must enable the existing capture policy and accept its redaction and retention controls.

Built-in packs cannot cover provider-specific tool names without aliases. Structured selectors therefore support documented aliases while retaining stable generic rule identities.

## Amendment: audit mode never stops an operation

On 2026-10-15, audit mode became strictly non-blocking. Rejecting an operation is now reserved for `deny` mode:

- A managed check's `fail_closed` disposition converts a failure to a deny only in `deny` mode.
- A deterministic evaluator failure, such as generated tool arguments that are not a JSON object (`tool_call.malformed_arguments`), fails closed in `deny` mode.
- In `audit` mode, every evaluator failure is recorded as a `fail_open` audit decision, and the operation continues.

Guarded streams are still buffered at the HTTP boundary before any bytes are released. The change covers streams that cannot be inspected: a provider stream or direct MCP result that exceeds `stream_buffer_bytes`, an MCP result still open after `stream_buffer_timeout_ms`, or content that is not parseable. `deny` mode rejects these as before. `audit` mode releases them unchanged, including bytes already buffered, and records one `stream_buffer` audit decision with `failure_disposition: fail_open`. A result body that fails mid-read is an upstream failure in both modes, not an uninspectable result.

Audit mode is the rollout step before `deny`. It exists to show what `deny` would stop, so letting it block on an inspection failure made audit rollouts unsafe without adding evidence. The [gateway guardrails operations guide](https://oceans-llm.com/operations/gateway-guardrails/) holds the current status codes and reason codes.

## Supersession note: live observational model streams (2026-12-13)

This supersedes the requirement above to buffer every guarded model stream. Disabled policies stream live. An enabled `audit` policy also streams live when it has no active managed check in `model_response` or `generated_tool_call`. Built-in packs, prompt redaction and prompt-only managed checks do not require holding output. Prompt checks still run as configured before the provider call. `deny` and managed output or tool checks remain buffered, since managed checks can transform output even in audit mode. The effective route policy selects the behaviour; no new streaming setting is added.

Live audit checks observe a bounded copy at finalisation and cannot change or retract released bytes. Overflow records one failure and drops the copy without stopping delivery. Cancellation, shutdown or stream failure leaves an incomplete audit. Buffered audit retains its fail-open behaviour on inspection failure, so it cannot guarantee masking in that case. Direct MCP behaviour and redaction opt-in defaults are unchanged.

A pre-release deny releases no rejected prefix. Rejected output is excluded from request-log transcripts and session analysis, while provider usage remains available for accounting. See [Gateway guardrails](https://oceans-llm.com/operations/gateway-guardrails/#model-streams) for the current contract. The earlier decisions remain above as history.

### Capacity and completion

Live inspection runs in a task that shutdown waits for. It releases its slot before saving decisions. Slow decision writes must not hold a live stream's last frame or crowd out other inspections. The gateway still waits for accounting, routing and request logs at completion.

Separate pools limit live audit copies and pre-release buffers to 32 each per process. This bounds concurrent captures, not total memory. A full audit pool records an incomplete inspection and keeps streaming. A full pre-release pool returns 503 before provider dispatch. This trades peak concurrency for a fixed limit without bypassing an output check.
