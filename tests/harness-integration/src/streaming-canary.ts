import type { IncomingMessage, ServerResponse } from "node:http";

import { z } from "zod";

const PlanSchema = z.object({
  before: z.string(),
  after: z.string(),
  fragmented: z.boolean(),
});
export type StreamPlan = z.infer<typeof PlanSchema>;

interface PendingStream {
  plan: StreamPlan;
  arrived: PromiseWithResolvers<void>;
  release: PromiseWithResolvers<void>;
  released: boolean;
  requests: number;
}

/** A loopback-only HTTP latch: only the test can release the provider's terminal frames. */
export class StreamingCanary {
  readonly #streams = new Map<string, PendingStream>();

  async control(request: IncomingMessage, response: ServerResponse, body: string): Promise<void> {
    const url = new URL(request.url ?? "/", "http://canary.invalid");
    const [, , id, action] = url.pathname.split("/");
    if (!id) throw new Error("Missing canary stream id");
    if (request.method === "POST" && !action) {
      if (this.#streams.has(id)) throw new Error("Duplicate canary stream id");
      this.#streams.set(id, {
        plan: PlanSchema.parse(JSON.parse(body)),
        arrived: Promise.withResolvers<void>(),
        release: Promise.withResolvers<void>(),
        released: false,
        requests: 0,
      });
    }
    const stream = this.#streams.get(id);
    if (!stream) throw new Error("Unknown canary stream id");
    if (request.method === "GET" && action === "arrived") await stream.arrived.promise;
    if ((request.method === "POST" && action === "release") || request.method === "DELETE") {
      stream.released = true;
      stream.release.resolve();
    }
    if (request.method === "DELETE") this.#streams.delete(id);
    response.writeHead(200, { "content-type": "application/json" });
    response.end(JSON.stringify({ released: stream.released, requests: stream.requests }));
  }

  async respond(response: ServerResponse, body: string): Promise<boolean> {
    const id = /<canary-stream>([a-f0-9-]+)<\/canary-stream>/.exec(body)?.[1];
    if (!id) return false;
    const stream = this.#streams.get(id);
    if (!stream) throw new Error("Unregistered canary stream");
    if (++stream.requests !== 1) throw new Error("Canary stream requested more than once");
    response.writeHead(200, { "content-type": "text/event-stream", "cache-control": "no-cache" });
    const closed = Promise.withResolvers<void>();
    response.once("close", closed.resolve);
    try {
      await writeFrames(response, stream.plan.before, stream.plan.fragmented);
      stream.arrived.resolve();
      await Promise.race([stream.release.promise, closed.promise]);
      if (!response.destroyed) {
        await writeFrames(response, stream.plan.after, stream.plan.fragmented);
        response.end();
      }
    } finally {
      response.off("close", closed.resolve);
    }
    return true;
  }

  close(): void {
    for (const stream of this.#streams.values()) {
      stream.arrived.resolve();
      stream.release.resolve();
    }
    this.#streams.clear();
  }
}

async function writeFrames(response: ServerResponse, text: string, fragmented: boolean): Promise<void> {
  const bytes = Buffer.from(text);
  // One-byte writes include split UTF-8 and CRLF. No timer controls delivery, and TCP is free to
  // coalesce them; correctness must not depend on transport read boundaries.
  const size = fragmented ? 1 : bytes.length;
  for (let offset = 0; offset < bytes.length; offset += size) {
    if (response.destroyed) return;
    const written = Promise.withResolvers<void>();
    response.write(bytes.subarray(offset, offset + size), (error) => error ? written.reject(error) : written.resolve());
    await written.promise;
  }
}
