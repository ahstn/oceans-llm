# ADR Admin UI production asset delivery

- Date: 2026-12-01
- Status: Accepted

## Context

Splitting admin pages into route modules reduced the amount of JavaScript a browser needs on first load. It also split code that every page needs into many small files. The cost depended on the transport. Through the local gateway, PR #754 made the first Usage Costs chart appear later on HTTP/1.1 and earlier on HTTP/2. The direct Bun server sent static files without compression. A measurement on its port could therefore give a different result from the gateway.

## Decision

- Let Rolldown group the client entry's static dependencies using its `$initial` tag. The groups follow the import graph as pages change. Route components and chart code still load on demand.
- Import the global CSS in the root route. During SSR, TanStack Start reads the stylesheet URL from the client asset manifest and emits a blocking link in the document head. An explicit `globals.css?url` import could embed a different hash in the server build. That URL returned 404 and the document used browser defaults until hydration loaded the client stylesheet.
- Precompress built JavaScript and CSS into Brotli and gzip files at build time. Bun selects a representation using the request's `Accept-Encoding` header. All representations share the original URL, MIME type, and immutable cache policy. The `Vary` header lets caches distinguish them. Keep the gateway's asset compression as a fallback for an upstream that sends plain files.
- Include the free icon package in the production SSR build so the bundler can discard unused exports. This removes the need for each fresh Bun process to import the whole catalog on its first page request.
- Keep the gateway version in the request's QueryClient during SSR and hydrate that value into the browser. Page loaders can start while the root loader reads version metadata. The session check still runs before protected page loaders.
- Load batch owner options when their filter controls need them. Poll, refresh, and cancellation invalidate batch matches. Other page loaders keep their own cache lifetime.

## Verification

Use two seeded local gateway stacks with production UI builds. Serve one revision per gateway. For HTTP/2, terminate TLS on a local proxy in front of each gateway and check that Chromium reports `h2`. Keep the same browser, seed, and network profile across revisions.

```sh
mise run //ui:measure-loading -- http://127.0.0.1:38090 http://127.0.0.1:38091
```

The task signs in to each stack as the demo administrator. It takes three samples per origin, alternating their order at each round. Each sample starts with a fresh browser cache. The cold case opens Usage Costs directly. The navigation case opens Models and measures from the sidebar click until the first chart SVG has a visible width. Each sample records the transport, elapsed time, and JS transfer size. The cold case counts completed requests at the load event. The navigation case counts them when the first chart appears.

These local medians compare PR #754 with the navigation changes from #752 against the same source with the decisions above. Chromium used 150 ms latency and a 10 Mbit/s download profile. The gateway compressed assets on both builds.

| Measure | HTTP/1.1 baseline | HTTP/1.1 updated | HTTP/2 baseline | HTTP/2 updated |
| --- | ---: | ---: | ---: | ---: |
| Cold load event | 1,263 ms | 517 ms | 561 ms | 526 ms |
| Cold first chart | 2,132 ms | 1,213 ms | 1,128 ms | 1,096 ms |
| JS requests completed by load | 38 | 9 | 49 | 13 |
| JS transferred by load | 233 KiB | 218 KiB | 256 KiB | 229 KiB |
| Models to first Usage Costs chart | 883 ms | 875 ms | 750 ms | 757 ms |

The main benefit was the cold HTTP/1.1 visit. The HTTP/2 cold visit also improved. The Models-to-chart difference was under 10 ms on each transport. These samples do not establish a speedup for sidebar navigation.

The table predates the stylesheet fix. A snapshot at 1.55 seconds showed the updated page with its theme, but an earlier frame still showed unstyled content. In three cold HTTP/1.1 runs of that build, the theme appeared about 0.50 seconds after first contentful paint. With the manifest link, Chromium fetched one stylesheet and applied the theme before first contentful paint in all three runs. Delaying the stylesheet by another 2.5 seconds delayed the first paint, which still used the correct theme. The production browser test also verifies that sign-in renders with the theme when JavaScript is disabled.

## Trade-offs

The shared startup file changes when one of its inputs changes, so a returning browser may download more code after a release. Precompression adds build time and disk space for the two encoded representations. Bundling selected icons increased the SSR artifact by about 119 kB in an isolated build. A cold Bun process served sign-in in 105 ms and Profile in 204 ms, down from 303 ms and 452 ms respectively. These are median times to first byte across five fresh processes per route. Warm requests showed no improvement.

The gateway still buffers the upstream body so it can return an error if the upstream fails halfway through a response. Changing this would affect the timeout and error contract for SSR and server functions. It requires a separate decision.

## References

- [Navigation loading and feedback](./2026-12-01-admin-ui-navigation-loading.md)
- [Rolldown on request count and import depth](https://rolldown.rs/in-depth/why-bundlers)
- [Vite async chunk loading](https://vite.dev/guide/features#async-chunk-loading-optimization)
- [TanStack Start CSS styling](https://tanstack.com/start/latest/docs/framework/react/guide/css-styling)
- [Bun file responses](https://bun.com/guides/http/stream-file)
- [HTTP content negotiation](https://www.rfc-editor.org/rfc/rfc9110.html#section-12.5.3)
