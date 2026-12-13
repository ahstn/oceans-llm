import { spawn, type ChildProcess } from "node:child_process";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import type { TestProject } from "vitest/node";
import { z } from "zod";

import { startCanaryProvider, type CanaryProvider } from "./canary-provider.js";
import {
  assertSuccessful,
  fetchWithTimeout,
  parseCredentialUrl,
  readEnvelope,
} from "./gateway-client.js";
import { delay, runCommand } from "./process.js";
import type { GatewayRuntime } from "./types.js";

const ALLOWLISTED_GATEWAY_MODEL = "harness-openrouter-user-allowlist";
const ALLOWLISTED_USER_EMAIL = "allowlisted.harness@example.com";
// Vertex AI model keys. The managed gateway adds them only when Vertex credentials are present.
const VERTEX_MODELS = { google: "gemini-4-hydrogen-vertex" } as const;
// Bedrock model keys. The managed gateway adds them only when OCEANS_HARNESS_BEDROCK is set.
const BEDROCK_MODELS = {
  openai: "gpt-6-luna-bedrock",
  anthropic: "claude-haiku-5.5-bedrock",
} as const;
const PLUGIN_MODELS: GatewayRuntime["pluginModels"] = {
  openai: "gpt-6-luna",
  anthropic: "claude-haiku-5.5",
  google: "gemini-4-hydrogen",
  textOnly: "harness-plugin-text-only",
  hidden: "harness-plugin-hidden",
};
// Models on the local canary provider, for the guardrail tests. The audit model's route overrides
// the default policy's `deny` mode.
const GUARDRAIL_MODELS = {
  deny: "harness-guardrail-canary",
  audit: "harness-guardrail-audit",
} as const;
const STREAMING_MODELS = {
  ...GUARDRAIL_MODELS,
  disabled: "harness-stream-disabled",
  nativeAudit: "harness-stream-native-audit",
  nativeDeny: "harness-stream-native-deny",
  nativeDisabled: "harness-stream-native-disabled",
} as const;
const MANAGED_API_KEY = "gwk_harness.integration-secret";
const MANAGED_ADMIN_EMAIL = "harness-admin@local";
const MANAGED_ADMIN_PASSWORD = "harness-admin-password";
const ROOT_DIR = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");

const McpServerSchema = z.object({
  server: z.object({ id: z.string() }),
});
const DiscoverySchema = z.object({
  status: z.string(),
  tools: z.array(z.object({ id: z.string() })),
});
const ServiceAccountsSchema = z.object({
  service_accounts: z.array(z.object({ id: z.string(), key: z.string() })),
});
const IdentityUsersSchema = z.object({
  users: z.array(z.object({ email: z.string(), id: z.string() })),
});
const CreatedApiKeySchema = z.object({
  raw_key: z.string(),
});
const PasswordInviteSchema = z.object({
  invite_url: z.string(),
});
const PasswordActivationSchema = z.object({
  status: z.literal("password_set"),
});

interface ManagedGateway {
  canary: CanaryProvider;
  process: ChildProcess;
  runtimeDir: string;
}

export default async function setup(context: TestProject): Promise<() => Promise<void>> {
  const externalBaseUrl = process.env.GATEWAY_BASE_URL
    ? normalizeExternalBaseUrl(process.env.GATEWAY_BASE_URL)
    : undefined;
  if (externalBaseUrl) {
    const runtime = externalRuntime(externalBaseUrl);
    await assertGatewayReady(runtime.baseUrl);
    context.provide("gateway", runtime);
    return async () => undefined;
  }

  const openRouterApiKey = requiredEnvironment("OPENROUTER_API_KEY");
  const gatewayBinary = await buildGateway();
  const runtimeDir = await mkdtemp(join(tmpdir(), "oceans-harness-integration-"));
  let canary: CanaryProvider | undefined;
  let managed: ManagedGateway | undefined;
  try {
    canary = await startCanaryProvider();
    const port = await availablePort();
    const baseUrl = `http://127.0.0.1:${port}`;
    const configPath = join(runtimeDir, "gateway.harness.yaml");
    const databasePath = join(runtimeDir, "gateway.harness.db");
    const vertexProject = managedVertexProject();
    const bedrockRegion = managedBedrockRegion();
    await writeFile(
      configPath,
      gatewayConfig(port, databasePath, canary.baseUrl, vertexProject, bedrockRegion),
      "utf8",
    );

    const runningGateway = startGateway(
      gatewayBinary,
      configPath,
      runtimeDir,
      openRouterApiKey,
      baseUrl,
      canary,
    );
    managed = runningGateway;
    const runtime: GatewayRuntime = {
      adminEmail: MANAGED_ADMIN_EMAIL,
      adminPassword: MANAGED_ADMIN_PASSWORD,
      apiKey: MANAGED_API_KEY,
      baseUrl,
      guardrailCanary: {
        auditModel: GUARDRAIL_MODELS.audit,
        capturesUrl: canary.capturesUrl,
        denyModel: GUARDRAIL_MODELS.deny,
      },
      streamingCanary: {
        controlUrl: new URL("/streams", canary.baseUrl).href,
        models: STREAMING_MODELS,
      },
      pluginModels: PLUGIN_MODELS,
      providerModels: {
        ...(vertexProject ? { vertex: VERTEX_MODELS } : {}),
        ...(bedrockRegion ? { bedrock: BEDROCK_MODELS } : {}),
      },
    };
    await assertGatewayReady(baseUrl, runningGateway.process);
    runtime.allowlistedUser = {
      apiKey: await configureManagedGateway(runtime),
      model: ALLOWLISTED_GATEWAY_MODEL,
    };

    context.provide("gateway", runtime);
    return async () => stopManagedGateway(runningGateway);
  } catch (error) {
    if (managed) {
      await stopManagedGateway(managed);
    } else {
      await releaseRuntime(canary, runtimeDir).catch(() => undefined);
    }
    throw error;
  }
}

function externalRuntime(baseUrl: string): GatewayRuntime {
  const allowlistedUser = externalAllowlistedUser(
    process.env.OCEANS_ALLOWLISTED_USER_API_KEY,
    process.env.OCEANS_ALLOWLISTED_TEST_MODEL,
  );
  return {
    adminEmail: requiredEnvironment("GATEWAY_ADMIN_EMAIL"),
    adminPassword: requiredEnvironment("GATEWAY_ADMIN_PASSWORD"),
    apiKey: requiredEnvironment("OCEANS_API_KEY"),
    baseUrl,
    pluginModels: {
      openai: process.env.OCEANS_PLUGIN_OPENAI_MODEL ?? PLUGIN_MODELS.openai,
      anthropic: process.env.OCEANS_PLUGIN_ANTHROPIC_MODEL ?? PLUGIN_MODELS.anthropic,
      google: process.env.OCEANS_PLUGIN_GOOGLE_MODEL ?? PLUGIN_MODELS.google,
      textOnly: process.env.OCEANS_PLUGIN_TEXT_ONLY_MODEL ?? PLUGIN_MODELS.textOnly,
      hidden: process.env.OCEANS_PLUGIN_HIDDEN_MODEL ?? PLUGIN_MODELS.hidden,
    },
    providerModels: process.env.OCEANS_VERTEX_GOOGLE_MODEL
      ? { vertex: { google: process.env.OCEANS_VERTEX_GOOGLE_MODEL } }
      : {},
    ...(allowlistedUser ? { allowlistedUser } : {}),
  };
}

export function normalizeExternalBaseUrl(value: string): string {
  const url = parseCredentialUrl(value, "GATEWAY_BASE_URL");
  if (url.search || url.hash) {
    throw new Error("GATEWAY_BASE_URL must not include a query string or fragment");
  }
  url.pathname = url.pathname.replace(/\/+$/, "");
  return url.href.replace(/\/$/, "");
}

export function externalAllowlistedUser(
  apiKey: string | undefined,
  model: string | undefined,
): GatewayRuntime["allowlistedUser"] {
  if (Boolean(apiKey) !== Boolean(model)) {
    throw new Error(
      "OCEANS_ALLOWLISTED_USER_API_KEY and OCEANS_ALLOWLISTED_TEST_MODEL must be configured together",
    );
  }
  return apiKey && model ? { apiKey, model } : undefined;
}

function requiredEnvironment(name: string): string {
  const value = process.env[name];
  if (!value) {
    throw new Error(`${name} is required for the harness integration suite`);
  }
  return value;
}

async function buildGateway(): Promise<string> {
  const mise = process.env.MISE_BIN ?? "mise";
  await runCommand(mise, ["exec", "--", "cargo", "build", "-p", "gateway", "--bin", "gateway"], {
    cwd: ROOT_DIR,
    timeoutMs: 600_000,
  });
  const metadata = await runCommand(
    mise,
    ["exec", "--", "cargo", "metadata", "--format-version", "1", "--no-deps"],
    { cwd: ROOT_DIR, timeoutMs: 60_000 },
  );
  const parsed: unknown = JSON.parse(metadata.stdout);
  const targetDirectory = z.object({ target_directory: z.string() }).parse(parsed).target_directory;
  return join(targetDirectory, "debug", "gateway");
}

function startGateway(
  gatewayBinary: string,
  configPath: string,
  runtimeDir: string,
  openRouterApiKey: string,
  baseUrl: string,
  canary: CanaryProvider,
): ManagedGateway {
  const gatewayProcess = spawn(gatewayBinary, [], {
    cwd: ROOT_DIR,
    env: {
      ...process.env,
      // Generated client configs (the OpenCode harness config) must point at this gateway.
      GATEWAY_CLIENT_CONFIG_BASE_URL: baseUrl,
      GATEWAY_CONFIG: configPath,
      // The managed admin in gateway.yaml is seeded only when serve opts in.
      GATEWAY_BOOTSTRAP_ADMIN: "true",
      GATEWAY_IDENTITY_TOKEN_SECRET: "harness-integration-identity-secret",
      HARNESS_OCEANS_API_KEY: MANAGED_API_KEY,
      OCEANS_API_KEY_SECRET_ENCRYPTION_KEY: "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
      OPENROUTER_API_KEY: openRouterApiKey,
    },
    stdio: ["ignore", "pipe", "pipe"],
  });
  gatewayProcess.stdout?.pipe(process.stdout);
  gatewayProcess.stderr?.pipe(process.stderr);
  return { canary, process: gatewayProcess, runtimeDir };
}

async function assertGatewayReady(baseUrl: string, gatewayProcess?: ChildProcess): Promise<void> {
  const deadline = Date.now() + 60_000;
  do {
    if (gatewayProcess?.signalCode) {
      throw new Error(`Managed Oceans gateway exited from signal ${gatewayProcess.signalCode}`);
    }
    if (gatewayProcess?.exitCode !== null && gatewayProcess?.exitCode !== undefined) {
      throw new Error(`Managed Oceans gateway exited with code ${gatewayProcess.exitCode}`);
    }
    try {
      const response = await fetchWithTimeout(
        `${baseUrl}/readyz`,
        {},
        Math.min(1_000, Math.max(1, deadline - Date.now())),
      );
      if (response.ok) {
        return;
      }
    } catch {
      // The gateway has not bound its socket yet.
    }
    await delay(250);
  } while (Date.now() < deadline);
  throw new Error(`Oceans gateway did not become ready at ${baseUrl}`);
}

async function configureManagedGateway(runtime: GatewayRuntime): Promise<string> {
  const login = await fetchWithTimeout(`${runtime.baseUrl}/api/v1/auth/login/password`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ email: runtime.adminEmail, password: runtime.adminPassword }),
  });
  await assertSuccessful(login, "managed gateway admin login");
  const cookie = login.headers.get("set-cookie")?.split(";", 1)[0];
  if (!cookie) {
    throw new Error("Managed gateway admin login did not return a session cookie");
  }

  const server = await adminRequest(
    runtime.baseUrl,
    cookie,
    "/api/v1/admin/mcp/servers",
    {
      auth_config: {},
      auth_mode: "none",
      description: "Context7 for native coding-harness integration tests",
      display_name: "Context7",
      recommended_catalog_key: null,
      server_key: "context7",
      server_url: "https://mcp.context7.com/mcp",
      timeout_ms: 30_000,
      transport: "streamable_http",
    },
    McpServerSchema,
  );
  const discovery = await adminRequest(
    runtime.baseUrl,
    cookie,
    `/api/v1/admin/mcp/servers/${server.server.id}/discovery-refresh`,
    undefined,
    DiscoverySchema,
  );
  if (discovery.status !== "success" || discovery.tools.length === 0) {
    throw new Error(`Context7 discovery failed: ${discovery.status}`);
  }

  const accountsResponse = await fetchWithTimeout(
    `${runtime.baseUrl}/api/v1/admin/identity/service-accounts`,
    { headers: { cookie } },
  );
  const accounts = await readEnvelope(
    accountsResponse,
    "service-account query",
    ServiceAccountsSchema,
  );
  const serviceAccount = accounts.service_accounts.find((account) => account.key === "harness");
  if (!serviceAccount) {
    throw new Error("Managed gateway did not seed the harness service account");
  }

  for (const tool of discovery.tools) {
    await adminRequest(
      runtime.baseUrl,
      cookie,
      "/api/v1/admin/mcp/grants",
      {
        subject_id: serviceAccount.id,
        subject_kind: "service_account",
        target_id: tool.id,
        target_kind: "tool",
      },
      z.unknown(),
      "PUT",
    );
  }

  const identity = await adminRequest(
    runtime.baseUrl,
    cookie,
    "/api/v1/admin/identity/users",
    undefined,
    IdentityUsersSchema,
    "GET",
  );
  const allowlistedUser = identity.users.find(
    (user) => user.email.toLowerCase() === ALLOWLISTED_USER_EMAIL,
  );
  if (!allowlistedUser) {
    throw new Error("Managed gateway did not seed the allowlisted human user");
  }
  const invitation = await adminRequest(
    runtime.baseUrl,
    cookie,
    `/api/v1/admin/identity/users/${allowlistedUser.id}/password-invite`,
    undefined,
    PasswordInviteSchema,
  );
  const invitationToken = new URL(invitation.invite_url, runtime.baseUrl).pathname
    .split("/")
    .filter(Boolean)
    .pop();
  if (!invitationToken) {
    throw new Error("Managed gateway returned an invalid password invitation URL");
  }
  await adminRequest(
    runtime.baseUrl,
    cookie,
    `/api/v1/auth/invitations/${encodeURIComponent(invitationToken)}/password`,
    { password: "harness-allowlisted-user-password" },
    PasswordActivationSchema,
  );
  const createdKey = await adminRequest(
    runtime.baseUrl,
    cookie,
    "/api/v1/admin/api-keys",
    {
      model_grant_mode: "all",
      model_keys: [],
      name: "Harness Allowlisted User Key",
      owner_kind: "user",
      owner_service_account_id: null,
      owner_team_id: null,
      owner_user_id: allowlistedUser.id,
    },
    CreatedApiKeySchema,
  );
  return createdKey.raw_key;
}

async function adminRequest<T>(
  baseUrl: string,
  cookie: string,
  path: string,
  body: unknown,
  schema: z.ZodType<T>,
  method = "POST",
): Promise<T> {
  const request: RequestInit = {
    method,
    headers: { "content-type": "application/json", cookie },
  };
  if (body !== undefined) {
    request.body = JSON.stringify(body);
  }
  const response = await fetchWithTimeout(`${baseUrl}${path}`, request);
  return readEnvelope(response, path, schema);
}

async function availablePort(): Promise<number> {
  const server = createServer();
  const { promise, resolve: listening, reject } = Promise.withResolvers<void>();
  server.once("error", reject);
  server.listen(0, "127.0.0.1", listening);
  await promise;
  const address = server.address();
  if (!address || typeof address === "string") {
    server.close();
    throw new Error("Failed to allocate a local gateway port");
  }
  const { promise: closed, resolve, reject: rejectClose } = Promise.withResolvers<void>();
  server.close((error) => {
    if (error) {
      rejectClose(error);
    } else {
      resolve();
    }
  });
  await closed;
  return address.port;
}

/** Stops the gateway, then always closes the canary and removes the runtime directory. */
async function stopManagedGateway(managed: ManagedGateway): Promise<void> {
  // The directory holds the gateway's database, so it is removed only after the gateway stops.
  const [stopped] = await Promise.allSettled([stopGatewayProcess(managed.process)]);
  const [released] = await Promise.allSettled([releaseRuntime(managed.canary, managed.runtimeDir)]);
  // A gateway that would not stop is the error to report, ahead of a cleanup failure.
  for (const result of [stopped, released]) {
    if (result.status === "rejected") {
      throw result.reason;
    }
  }
}

async function stopGatewayProcess(process: ChildProcess): Promise<void> {
  if (hasProcessExited(process)) {
    return;
  }
  process.kill("SIGTERM");
  if (await waitForProcessExit(process, 5_000)) {
    return;
  }
  process.kill("SIGKILL");
  if (!(await waitForProcessExit(process, 5_000))) {
    throw new Error("Managed gateway did not exit after SIGKILL");
  }
}

/** Closes the canary and removes the runtime directory. A failure of one does not skip the other. */
async function releaseRuntime(
  canary: CanaryProvider | undefined,
  runtimeDir: string,
): Promise<void> {
  const results = await Promise.allSettled([
    canary?.close(),
    rm(runtimeDir, { force: true, recursive: true }),
  ]);
  for (const result of results) {
    if (result.status === "rejected") {
      throw result.reason;
    }
  }
}

function hasProcessExited(process: ChildProcess): boolean {
  return process.exitCode !== null || process.signalCode !== null;
}

function waitForProcessExit(process: ChildProcess, timeoutMs: number): Promise<boolean> {
  if (hasProcessExited(process)) {
    return Promise.resolve(true);
  }
  return new Promise((resolve) => {
    let timer: NodeJS.Timeout | undefined;
    let settled = false;
    const finish = (exited: boolean) => {
      if (settled) {
        return;
      }
      settled = true;
      clearTimeout(timer);
      process.off("exit", onExit);
      resolve(exited);
    };
    const onExit = () => finish(true);
    process.once("exit", onExit);
    if (hasProcessExited(process)) {
      finish(true);
      return;
    }
    timer = setTimeout(() => finish(false), timeoutMs);
  });
}

/**
 * The Vertex AI project for the managed gateway, or `undefined` when Vertex is not configured. The
 * gateway authenticates with Application Default Credentials from GOOGLE_APPLICATION_CREDENTIALS.
 */
function managedVertexProject(): string | undefined {
  const project = process.env.OCEANS_HARNESS_VERTEX_PROJECT;
  return project && process.env.GOOGLE_APPLICATION_CREDENTIALS ? project : undefined;
}

/**
 * The AWS region for the managed Bedrock provider, or `undefined` unless OCEANS_HARNESS_BEDROCK
 * opts in. The gateway signs with credentials from the AWS default chain; harnesses never get them.
 */
function managedBedrockRegion(): string | undefined {
  if (!process.env.OCEANS_HARNESS_BEDROCK) return undefined;
  return process.env.OCEANS_HARNESS_BEDROCK_REGION ?? process.env.AWS_REGION;
}

function gatewayConfig(
  port: number,
  databasePath: string,
  canaryBaseUrl: string,
  vertexProject?: string,
  bedrockRegion?: string,
): string {
  const bedrockProvider = bedrockRegion
    ? `
  - id: bedrock
    type: aws_bedrock
    region: ${JSON.stringify(bedrockRegion)}
    endpoint_kind: bedrock_runtime
    auth:
      mode: default_chain
`
    : "";
  const bedrockModels = bedrockRegion
    ? `
  - id: ${BEDROCK_MODELS.openai}
    description: OpenAI matrix model on Bedrock
    routes:
      - provider: bedrock
        upstream_model: us.openai.gpt-6-luna

  - id: ${BEDROCK_MODELS.anthropic}
    description: Anthropic matrix model on Bedrock
    routes:
      - provider: bedrock
        upstream_model: us.anthropic.claude-haiku-5-5
`
    : "";
  const vertexProvider = vertexProject
    ? `
  - id: vertex
    type: gcp_vertex
    project_id: ${JSON.stringify(vertexProject)}
    location: global
    auth:
      mode: adc
`
    : "";
  const vertexModels = vertexProject
    ? `
  - id: ${VERTEX_MODELS.google}
    description: Google matrix model on Vertex AI
    routes:
      - provider: vertex
        upstream_model: google/gemini-4-hydrogen
`
    : "";
  const upstream = {
    openai: JSON.stringify(process.env.OPENROUTER_PLUGIN_OPENAI_MODEL ?? "openai/gpt-6-luna"),
    anthropic: JSON.stringify(
      process.env.OPENROUTER_PLUGIN_ANTHROPIC_MODEL ?? "anthropic/claude-haiku-5.5",
    ),
    google: JSON.stringify(
      process.env.OPENROUTER_PLUGIN_GOOGLE_MODEL ?? "google/gemini-4-hydrogen",
    ),
  };
  return `server:
  bind: "127.0.0.1:${port}"
  log_format: "pretty"

database:
  path: ${JSON.stringify(databasePath)}

auth:
  bootstrap_admin:
    enabled: true
    email: ${MANAGED_ADMIN_EMAIL}
    password: literal.${MANAGED_ADMIN_PASSWORD}
    require_password_change: false

request_logging:
  payloads:
    capture_mode: redacted_payloads
    request_max_bytes: 65536
    response_max_bytes: 65536
    stream_max_events: 128
    redaction_paths: []

# Deny mode with redaction, so the shell hooks of every harness run get a real decision and no
# prompt leaves the gateway with a secret that a rule detects. The audit route releases a
# destructive tool call, which lets a test reach the harness's own hook.
guardrails:
  default:
    enabled: true
    mode: deny
    packs:
      - core.shell
      - core.git
      - core.filesystem
      - database.postgresql
      - secrets.aws_secrets
      - secrets.onepassword
      - secret_disclosure
      - cloud.aws
      - cloud.gcp
      - kubernetes.kubectl
      - kubernetes.helm
    secret_redaction:
      enabled: true
      tiers: [provider_tokens, credentials]
  model_routes:
    ${JSON.stringify(`${GUARDRAIL_MODELS.audit}/canary/${JSON.parse(upstream.openai)}`)}:
      mode: audit
    ${JSON.stringify(`${STREAMING_MODELS.disabled}/canary/${JSON.parse(upstream.openai)}`)}:
      enabled: false
    ${JSON.stringify(`${STREAMING_MODELS.nativeAudit}/canary-messages/${JSON.parse(upstream.anthropic)}`)}:
      mode: audit
    ${JSON.stringify(`${STREAMING_MODELS.nativeDisabled}/canary-messages/${JSON.parse(upstream.anthropic)}`)}:
      enabled: false

teams:
  - id: harness
    name: Harness Integration

users:
  - name: Allowlisted Harness User
    email: ${ALLOWLISTED_USER_EMAIL}
    auth_mode: password

service_accounts:
  - id: harness
    name: Harness Integration
    team: harness
    budget:
      cadence: daily
      amount_usd: "10.0000"
      hard_limit: true
      timezone: UTC
    keys:
      - id: integration
        name: Harness Integration Key
        value: env.HARNESS_OCEANS_API_KEY
        allowed_models: [${PLUGIN_MODELS.openai}, ${PLUGIN_MODELS.anthropic}, ${PLUGIN_MODELS.google}, ${PLUGIN_MODELS.textOnly}, ${Object.values(STREAMING_MODELS).join(", ")}${vertexProject ? `, ${VERTEX_MODELS.google}` : ""}${bedrockRegion ? `, ${BEDROCK_MODELS.openai}, ${BEDROCK_MODELS.anthropic}` : ""}]

providers:
  - id: openrouter
    type: openai_compat
    base_url: https://openrouter.ai/api/v1
    pricing_provider_id: openrouter
    auth:
      kind: bearer
      token: env.OPENROUTER_API_KEY

  - id: canary
    type: openai_compat
    base_url: ${JSON.stringify(canaryBaseUrl)}
    pricing_provider_id: openrouter
    auth:
      kind: bearer
      token: literal.canary-provider-token

  - id: canary-messages
    type: anthropic_compat
    base_url: ${JSON.stringify(canaryBaseUrl)}
    pricing_provider_id: openrouter
    auth:
      kind: x_api_key
      token: literal.canary-provider-token
${vertexProvider}${bedrockProvider}
models:
  - id: ${ALLOWLISTED_GATEWAY_MODEL}
    description: Mixed-case human-user allowlist through OpenRouter
    allowlist:
      users:
        - Allowlisted.Harness@Example.com
    routes:
      - provider: openrouter
        upstream_model: ${upstream.openai}

  # The canary routes name a real upstream model, so that generated client configs get its
  # context and output limits. Pi rejects a models.json whose limits are 0.
  - id: ${GUARDRAIL_MODELS.deny}
    description: Guardrail tests on the local canary provider, default deny policy
    routes:
      - provider: canary
        upstream_model: ${upstream.openai}

  - id: ${GUARDRAIL_MODELS.audit}
    description: Guardrail tests on the local canary provider, audit override
    routes:
      - provider: canary
        upstream_model: ${upstream.openai}

  - id: ${STREAMING_MODELS.disabled}
    description: Local streaming canary with guardrails disabled
    routes:
      - provider: canary
        upstream_model: ${upstream.openai}

${(["nativeAudit", "nativeDeny", "nativeDisabled"] as const).map((key) => `  - id: ${STREAMING_MODELS[key]}
    description: Local native Messages streaming canary
    routes:
      - provider: canary-messages
        upstream_model: ${upstream.anthropic}
`).join("\n")}
  - id: ${PLUGIN_MODELS.openai}
    description: OpenAI matrix model and Responses plugin canary
    routes:
      - provider: openrouter
        upstream_model: ${upstream.openai}

  - id: ${PLUGIN_MODELS.anthropic}
    description: Anthropic matrix model and Messages plugin canary
    max_reasoning_effort: high
    routes:
      - provider: openrouter
        upstream_model: ${upstream.anthropic}

  - id: ${PLUGIN_MODELS.google}
    description: Google matrix model on Chat Completions
    routes:
      - provider: openrouter
        upstream_model: ${upstream.google}

  - id: ${PLUGIN_MODELS.textOnly}
    description: Restricted capability and effort discovery negative control
    max_reasoning_effort: medium
    routes:
      - provider: openrouter
        upstream_model: ${upstream.anthropic}
        capabilities:
          vision: false
          tools: false

  - id: ${PLUGIN_MODELS.hidden}
    description: Model excluded from the harness API key
    routes:
      - provider: openrouter
        upstream_model: ${upstream.anthropic}
${vertexModels}${bedrockModels}`;
}
