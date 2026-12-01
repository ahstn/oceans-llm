# ADR Admin UI navigation loading and feedback

- Date: 2026-12-01
- Status: Accepted

[Admin UI production asset delivery](./2026-12-01-admin-ui-production-assets.md) records the implemented route splitting and server cold-start work from follow-ups 1 and 9. It also measures the first visible chart through the compressed gateway.

## Context

Users reported that admin pages load slowly and that the UI freezes between navigations. After a sidebar click, the sidebar and breadcrumb moved to the new page, but the old page stayed on screen, with no sign of progress, until every loader for the new page had finished.

We measured `main` (`07e24894`) before changing anything:

- **No pending UI.** `src/router.tsx` set no `pendingComponent`, and nothing read the router's status. TanStack Router keeps the old page during a navigation (matches update inside `startTransition`), and without a pending component it shows nothing in its place.
- **One extra round trip before every page.** The root `beforeLoad` awaited `getAuthSession` on every client navigation and every hover preload. TanStack runs every `beforeLoad` before any loader starts, so each navigation paid for a session read, then its loader. Revisits waited on the session read too, even when the page's data was cached.
- **Loaders re-ran on every visit.** `defaultStaleTime` is 0, so a page opened again a few seconds later fetched its data again in the background.
- **Route code splitting did nothing for most pages.** TanStack Start always turns on `autoCodeSplitting`, but the splitter leaves a route's `component` in the eager route module when the route file also exports it (`router-plugin` `compilers.js`, `shouldSplit = !isExported`). Twenty-six route files export their page component so tests can import it. So almost every page ships in the client entry chunk, and the server `router` chunk is 1.28 MB.
- **Charts loaded after render.** Recharts (150 KB gzip) is lazy. The profile, usage, leaderboard and harness pages started downloading it only once the page rendered its charts, after the loader had finished.

## Decision

1. **Pending UI that uses the router's own state** (`src/components/layout/navigation-progress.tsx`, `src/components/layout/route-pending.tsx`, `src/router.tsx`):
   - `NavigationProgress` is a 2px lilac bar on the bottom edge of the app header. It reads `useRouterState({ select: (s) => s.status === 'pending' })`, so it re-renders only when that value flips. Hover preloads and background reloads don't change the status, so they never show the bar. The bar fades in after 150ms, so quick navigations don't flash it. It has `role="progressbar"` and no value, which marks it indeterminate. Under reduced motion it holds still at full width.
   - `defaultPendingComponent: RoutePendingSkeleton` replaces the page slot with a page header and table card made of `Skeleton` blocks when a load passes `defaultPendingMs` (1s). It stays for at least `defaultPendingMinMs` (500ms), so it doesn't flash. Both values are the router's defaults, written out so the timing is visible. The app shell is never replaced: the root match is retained, so only the child route's Suspense boundary shows the skeleton.
   - `/login` and `/invite/$token` render outside the shell, so they use `AuthLayoutPending`, a centred spinner.
   - Search-only navigations, such as Attribution's filters, reuse the visible route boundary. They keep their existing in-page pending states and also show the bar.
2. **Reuse the signed-in session read for 30s on the client** (`src/routes/-session-reuse.ts`, `src/routes/__root.tsx`). Only a read that found a session is reused. A read with no session, or a failed read, is dropped, so signing in or recovering from an error takes effect on the next navigation. Server rendering still reads the session on every request. Signing out reloads the page, which drops the cache, and tells the browser's other admin tabs through a `BroadcastChannel` (`src/lib/session-broadcast.ts`). They reload too, and their server-rendered session check sends them to sign-in.
3. **Keep loader data fresh for 15s** (`defaultStaleTime: 15_000`). A page revisited within 15s renders its cached data and fetches nothing. Mutations already call `router.invalidate()`, which reloads every cached match however fresh.
4. **Start the chart download from the loader** (`src/lib/chart-kit.ts`). `preloadChartKit()` runs from the profile, usage costs, leaderboard and agent harness loaders on the client, so the charts download alongside the data.
5. **Open Attribution on 7 days.** `DEFAULT_ATTRIBUTION_WINDOW` is now 7, the gateway's own default, and the concepts redirect uses it.
6. **Leave route code splitting to its own change** (follow-up 1). Removing the page exports trips React Doctor's blocking `no-multi-component-file` rule: the rule accepts a file with several components only when it exports a main one. That gave 74 new warnings across 12 route files. The fix is to move each page and its helper components into a sibling module that reads the route through `getRouteApi`. That is a 26-route restructure, which deserves its own review.

## Measurements

Page timings come from Playwright against production builds (`bun run server.ts`) of `main` and this branch, behind the same local gateway and seeded demo data. Chrome's network emulation added 150ms latency at 10 Mbit/s. Each figure is the median of 3 runs. The navigation figures sum 8 sidebar clicks (Usage Costs, Leaderboard, API Keys, Models, Request Logs, Users, Audit Log, Profile), each timed from the click until the router is idle.

| | Before | After |
| --- | --- | --- |
| 8 navigations, first visit | 3,189 ms | 2,090 ms |
| The same 8 pages again within 15s | 1,678 ms | 434 ms |
| Server-function calls per first visit | 2–3 | 1 (2 for the first after a page load) |
| Server-function calls per revisit | 1–3 | 0 |
| Cold load of Usage Costs, `load` event | 1,813 ms | 1,818 ms |
| Eager JS, gzip | 451.7 KiB | 453.1 KiB |

The first navigation after a full page load still reads the session, because server rendering doesn't fill the browser's cache (follow-up 3).

With every server-function call slowed by 2s, the old UI showed nothing for the whole navigation. The bar now appears at 150ms. The skeleton appears at 1s, or as soon as the session read returns if that takes longer: during `beforeLoad`, the router has no child match to put a skeleton in.

The code-splitting experiment (follow-up 1) built the same branch with the page exports removed:

| | Before | Split |
| --- | --- | --- |
| Client entry chunk, gzip | 372.7 KiB | 138.8 KiB |
| Eager JS (entry plus static imports), gzip | 451.7 KiB | 232.6 KiB |
| Eager JS, raw | 1,596.7 KiB | 719.2 KiB |
| Server `router` chunk | 1,278 KB | 161 KB |
| Cold load, `load` event, same emulation | 1,877 ms | 1,582 ms |
| Cold load, JS transferred (uncompressed) | 1,601 KB | 748 KB |

Splitting adds one route-chunk fetch to each first visit. In that run, first visits took 2,959 ms against 2,090 ms without splitting, because report pages with `preload: false` fetch their code on click (follow-up 4).

## Why

- TanStack's pending options and router status are the supported way to show this state. They need no timers or subscriptions of our own, and they already skip preloads and background reloads.
- The gateway authorises every server-function call with the forwarded cookie. A reused session read changes only what the browser assumes about navigation, and never what it may fetch.
- A short stale time removes refetches when moving between pages, and `router.invalidate()` already covers this app's own writes.

## Trade-offs

- **Session changes the browser isn't told about arrive up to 30s late.** This covers a role or page-permission change, a session the gateway revokes or expires, and a sign-out in another browser. A sign-out in another tab of the same browser is not late: that tab tells this one. Within the window:
  - Pages this tab already loaded can show again from the router's cache without a gateway request. The router always shows a cached page at once and reloads it in the background, and it did so before this change too. What is new is that the session check, which used to redirect to sign-in first, can be skipped. So the tab re-shows data it already held. It can't fetch anything new.
  - Pages it hasn't loaded fail at the gateway, and the error page offers a reload. An expired session shows that error page instead of redirecting to sign-in (follow-up 2).
- **Data changed elsewhere arrives up to 15s late.** This covers changes by other users, other tabs, or local state that skips `router.invalidate()`. For example, MCP tool reviews update dialog state only. Refresh controls and a reload still fetch at once.

## Follow-ups

These are ranked by expected user impact. None is implemented here.

1. **Split the route pages.** Move each page component and its helpers out of the route file into a sibling module that reads the route through `getRouteApi`, and keep only the route options in the route file. Tests then import the page module. This halves the JS every first load downloads (see above). UI only.
   - **Done in [#754](https://github.com/ahstn/oceans-llm/pull/754).** Every exported page moved to a route-ignored `-` page module, and search helpers both sides need moved to a third module. First-load JS fell from 454.6 to 233.5 KiB gzip, and the server `router` chunk fell from 1.28 MB to 164 KB. First client-side visits got about 105 ms slower per page on a 150 ms link: 3,015 ms against 2,162 ms for eight pages (see follow-up 4).
2. **Map an expired session to sign-in.** Server functions throw a plain `Error` on a gateway 401. Turning that into a redirect to `/login` would remove the expiry trade-off above. UI only.
3. **Seed the session reuse from the server-rendered session.** That saves the first navigation's session read after each full page load. UI only.
4. **Preload route chunks, but not data, for `preload: false` pages.** Once pages are split, call `router.loadRouteChunk` on hover, so report pages keep skipping data preloads without waiting for code on click. UI only.
   - **Done differently in [#755](https://github.com/ahstn/oceans-llm/pull/755).** The app shell warms the chunks of every sidebar page the user can open once the first page is idle, not on hover, and never runs loaders. With it, first visits match the unsplit build: 2,160 ms against 2,162 ms for eight pages at 150 ms latency.
5. **Run serial calls in parallel.** The login page reads OIDC, then OAuth providers. Skill detail reads the detail, then the version. Both can use `Promise.all`. UI only.
6. **Add a recent-runs endpoint for Review Agent.** It makes one call per repository after two parallel ones (`admin-data.functions.ts`). Needs a gateway endpoint.
7. **Add an MCP workspace endpoint.** `/mcp` makes 7 server-function calls per load, which queues behind the browser's 6-connection limit on HTTP/1.1. An aggregate endpoint, or one aggregate server function, would cut that to one. The endpoint needs gateway changes.
8. **Trim the rate-limits loader.** It loads the full API key list only to fill dropdowns. A slim options endpoint would cut its payload. Needs gateway changes.
9. **Cut the server cold start.** The first SSR request imports the whole `@hugeicons/core-free-icons` package, which takes about 240 ms of a 250–350 ms first import under Bun. Bundling it (`ssr.noExternal`) or warming the server at boot would remove that cost. It happens once per process, not per request.
