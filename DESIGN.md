---
name: Oceans Gateway Admin
description: Same-origin operations console for the Oceans LLM Gateway.
colors:
  frame: "#040c15"
  content-panel: "#07111c"
  card: "#0c1a29"
  floating-layer: "#0e2133"
  secondary-fill: "#102336"
  muted-layer: "#0c1f31"
  hover-wash: "#0d2841"
  table-header: "#0c1e2f"
  ink: "#e8edf3"
  soft-text: "#94a7bb"
  nav-text: "#cad2db"
  hairline: "rgb(236 240 247 / 0.08)"
  input-line: "rgb(236 240 247 / 0.12)"
  lilac: "#bb9af7"
  on-lilac: "#040c15"
  logo-ocean-blue: "#016f9f"
  logo-mist: "#b5dde5"
  wave-foam: "#d6f7f9"
  wave-deep: "#01294b"
  success-green: "#73daca"
  warning: "#eaa518"
  destructive-rose: "#fb7185"
  chart-blue: "#7aa2f7"
  chart-green: "#9ece6a"
  chart-teal: "#41a6b5"
  chart-cyan: "#7dcfff"
  chart-purple: "#9d7cd8"
  chart-other: "#737aa2"
  heatmap-empty: "#172432"
  heatmap-1: "#4d68a7"
  heatmap-2: "#6183d1"
  heatmap-3: "#7aa2f7"
  heatmap-4: "#89ddff"
typography:
  display:
    fontFamily: "Geist Variable, ui-sans-serif, sans-serif"
    fontSize: "clamp(2.25rem, 2vw + 1.5rem, 3rem)"
    fontWeight: 500
    lineHeight: 1.1
    letterSpacing: "0"
  headline:
    fontFamily: "Geist Variable, ui-sans-serif, sans-serif"
    fontSize: "1rem"
    fontWeight: 500
    lineHeight: 1.375
  body:
    fontFamily: "Geist Variable, ui-sans-serif, sans-serif"
    fontSize: "clamp(15px, 0.28vw + 14px, 16px)"
    fontWeight: 400
    lineHeight: 1.5
  label:
    fontFamily: "Geist Variable, ui-sans-serif, sans-serif"
    fontSize: "0.875rem"
    fontWeight: 500
    lineHeight: 1.25
  caption:
    fontFamily: "Geist Variable, ui-sans-serif, sans-serif"
    fontSize: "0.75rem"
    fontWeight: 500
    lineHeight: 1.333
  mono:
    fontFamily: "Geist Mono Variable, ui-monospace, monospace"
    fontSize: "0.875rem"
    fontWeight: 400
rounded:
  sm: "calc(var(--radius) * 0.6)"
  md: "calc(var(--radius) * 0.8)"
  lg: "var(--radius)"
  xl: "calc(var(--radius) * 1.4)"
  pill: "9999px"
spacing:
  xs: "0.25rem"
  sm: "0.5rem"
  md: "1rem"
  lg: "1.5rem"
  xl: "2rem"
components:
  button-primary:
    backgroundColor: "{colors.lilac}"
    textColor: "{colors.on-lilac}"
    rounded: "{rounded.lg}"
    height: "2rem"
    padding: "0 0.625rem"
  button-secondary:
    backgroundColor: "{colors.secondary-fill}"
    textColor: "{colors.ink}"
    rounded: "{rounded.lg}"
    height: "2rem"
    padding: "0 0.625rem"
  card:
    backgroundColor: "{colors.card}"
    textColor: "{colors.ink}"
    rounded: "{rounded.xl}"
    padding: "1rem"
  input:
    backgroundColor: "transparent"
    textColor: "{colors.ink}"
    rounded: "{rounded.lg}"
    height: "2rem"
    padding: "0.25rem 0.625rem"
---

# Design System: Oceans Gateway Admin

## 1. Overview

**Creative North Star: "The Gateway Console"**

Oceans Gateway Admin is a focused, technical operations console that should feel native to the gateway runtime. Its visual language is dark, layered and state-forward: a near-black frame around a floating content panel, low-chroma navy cards, crisp hairlines, compact controls, one action colour and a separate set of data colours.

Three sources make up the palette, each with one job:

- **Reef surfaces** come from the account-ready auth screen (`docs/public/images/auth-flow/account-ready.png`), darkened and desaturated. Its saturated navy card read as too bright behind dense data, so the surfaces keep its hue at about half the chroma.
- **Lilac** (`#bb9af7`, Tokyo Night's keyword colour) marks everything you can act on: buttons, links, checked controls, focus and the active nav icon.
- **Tokyo Night's data colours** mark everything you read as data: chart series, the activity heatmap and ranked meters.

The logo's ocean blue survives in the brand tile, the auth illustration and the glow behind the content panel.

The living reference is `/admin/design-system` (`crates/admin-ui/web/src/routes/design-system/`). From the live theme it renders every token, every installed component and every part of one that the app uses. It measures contrast in the browser and pins hover, focus, active and disabled states side by side. This file is the written source; the page is how you check it.

This system rejects decorative SaaS dashboards, glossy vanity-metric cards and consumer-friendly simplification that hides operational detail. The interface earns trust by showing real state clearly and keeping mutations scoped, legible and reversible where possible.

**Key Characteristics:**

- A floating content panel inside a darker frame, with cards one step above it.
- One action colour (lilac) and a separate set of data colours (Tokyo Night). Neither stands in for the other.
- Compact, familiar controls for experienced admins.
- Precise labels, visible state and quiet hierarchy.
- Restrained motion: one entrance per page, fades on state changes, fills that glide.

### Dark Only

The admin UI is dark only, on purpose. `<html>` always carries `.dark` so shadcn's `dark:` variants apply, every token lives on `:root` with `color-scheme: dark`, and there is no theme toggle or light palette. The shadcn design-system checklist expects a working theme toggle; this is a deliberate exception. Deriving a light theme is future work, not a gap to fill piecemeal. [ADR: Admin UI Design System, Dark Only](docs/adr/2026-10-16-admin-ui-design-system-dark-only.md) records the decision and its trade-offs.

## 2. Colors

Every value below is a token in `crates/admin-ui/web/src/styles/globals.css`. Contrast figures are measured on the design-system page.

### Surfaces, Darkest First

- **Frame** (`#040c15`, `--sidebar`): the sidebar and the margin around the content panel.
- **Content Panel** (`#07111c`, `--background`): the page itself, floating inside the frame.
- **Card** (`#0c1a29`, `--card`): cards and tables, one step above the panel.
- **Floating Layer** (`#0e2133`, `--popover`): popovers, menus, dialogs and sheets.
- **Secondary Fill** (`#102336`, `--secondary`) and **Muted Layer** (`#0c1f31`, `--muted`, `--sidebar-accent`): secondary controls, the active nav row and inactive tonal surfaces.
- **Hover Wash** (`#0d2841`, `--accent`): hover fills in menus and lists.
- **Table Header** (`#0c1e2f`, `--surface-muted`): table header rows.

### Text and Lines

- **Ink** (`#e8edf3`, `--foreground`): primary text. 16.1:1 on the panel, 14.9:1 on cards.
- **Soft Text** (`#94a7bb`, `--muted-foreground`): secondary labels and descriptions. 7.1:1 on cards. Do not push it lower for elegance.
- **Nav Text** (`#cad2db`, `--sidebar-foreground`): sidebar labels. 12.9:1 on the frame.
- **Hairline** (`rgb(236 240 247 / 0.08)`, `--border`; `/ 0.12` for `--input`): structure lines for cards, headers, tables and inputs.

### Actions

- **Lilac** (`#bb9af7`, `--primary`, `--ring`): primary buttons, links, checked controls, progress bars, focus rings and the active nav icon.
- **On Lilac** (`#040c15`, `--primary-foreground`): text on lilac fills. 8.5:1. White fails on lilac (2.3:1); never use it.
- Lilac as text on a card is 7.6:1, so `text-primary` and the `link` button variant are fine at body size.

### Brand Illustration

- **Logo Ocean Blue** (`#016f9f`, `--sidebar-primary`): the brand tile in the sidebar and the glow behind the content panel (`--panel-glow`).
- **Logo Mist** (`#b5dde5`, `--mist`), **Wave Foam** (`#d6f7f9`, `--wave-foam`) and **Wave Deep** (`#01294b`, `--wave-deep`): the auth hero illustration only. Never actions, never text.

### Status

- **Success Green** (`#73daca`, `--success`): success, active and healthy states. Tokyo Night's green1. 10.6:1 on cards and 5.9:1 as badge text on its own tint.
- **Warning** (`#eaa518`, `--warning`): warning state only. One token: `--color-warning` and the `text-warning` utility both resolve to it.
- **Destructive Rose** (`#fb7185`, `--destructive`): destructive state only. Rose-400 rather than red keeps it apart from every action colour. 6.5:1 on cards, 6.1:1 on popovers and 4.9:1 as text on its own tint.
- Success green is lighter than destructive rose, so "Active" and "Revoked" stay distinct for colour-blind readers, not just by hue.

### Data (Tokyo Night)

Charts read colours from tokens, never from the action colour.

- **Series** (`--chart-1` to `--chart-5`), always in this order: blue `#7aa2f7`, green `#9ece6a`, teal `#41a6b5`, cyan `#7dcfff`, purple `#9d7cd8`. Every series is at least 5.2:1 on cards.
- **Other** (`#737aa2`, `--chart-other`): the grouped series after the top five.
- **Hero** (`#7aa2f7`, `--chart-hero`): single-series charts (spend trend) and ranked meters (spend by model, spend by owner).
- **Heatmap** (`--heatmap-0` to `--heatmap-4`): `#172432` (empty), `#4d68a7`, `#6183d1`, `#7aa2f7`, `#89ddff`, from empty to busiest. Every active level is at least 3:1 on cards (3.2, 4.8, 7.0 and 11.6), so a day with a little activity never reads as empty; the empty level stays close to the card on purpose.

Two pairs sit close together, and both are accepted:

- Success green (`#73daca`) sits near the cyan and green series. Request logs show green `200` badges near charts, so keep status badges in tables and series in charts, and never use a chart colour for status.
- Blue and purple are close for colour-blind readers. Charts with crossing lines (leaderboard, agent harnesses) keep their legends and tooltips, so a series is never identified by colour alone.

### Named Rules

**The Action/Data Rule.** Lilac marks what you can act on; Tokyo Night colours mark data. Don't fill a button with a chart colour, and don't draw a series in lilac.

**The Accent Scarcity Rule.** Lilac identifies action, active state or focus. It is not decoration and should stay below roughly 10% of a screen.

**The Status Rule.** Green, amber and rose describe state. Never use them for selection, categories or decoration. Status badges always take a status variant: `success` for active and healthy, `warning` for pending, `destructive` for failed, and `secondary` for inactive. They never use the default (lilac) variant, which reads as an action.

**The Illustration-Only Rule.** Foam, mist, deep wave and the auth hero image belong to auth and error surfaces. Routine admin pages use surfaces, ink, lilac and data colours.

## 3. Typography

**Display Font:** Geist Variable, with `ui-sans-serif, sans-serif` fallback.
**Body Font:** Geist Variable, with `ui-sans-serif, sans-serif` fallback.
**Label Font:** Geist Variable.
**Mono Font:** Geist Mono Variable, with `ui-monospace, monospace` fallback, through the `--font-mono` token (`font-mono`). Use it only for identifiers, request IDs, keys, code and snippets.

**Character:** One technical sans family carries the full UI. The type should read as precise and operational, not branded for its own sake.

### Hierarchy

Each level is a Tailwind `@utility` in `globals.css`, so a role is one class: `type-display`, `type-headline`, `type-title`, `type-body`, `type-label`, `type-caption`. Page titles stay on `PageHeader`'s `text-2xl font-semibold tracking-tight`.

- **Display** (`type-display`, 500, `clamp(2.25rem, 2vw + 1.5rem, 3rem)`, `1.1`): reserved for auth and error surfaces, never routine card grids.
- **Headline** (`type-headline`, 500, `1rem`, `1.375` line-height): card titles and page-local section headings.
- **Title** (`type-title`, 500, `0.875rem`): table headers, dialog titles and compact panel headings.
- **Body** (`type-body`, 400, `clamp(15px, 0.28vw + 14px, 16px)`, `1.5` line-height): primary reading text and form descriptions.
- **Label** (`type-label`, 500, `0.875rem`): button text, field labels and nav items.
- **Caption** (`type-caption`, 500, `0.75rem`): badges, metadata and chart axes.

Letter spacing is 0 by default. Uppercase labels are tracked, and new ones take `tracking-label` (0.08em). The error page's eyebrow takes `tracking-eyebrow` (0.18em).

### Named Rules

**The One-Family Rule.** Do not introduce display fonts or decorative pairings in the admin UI. Geist Mono is Geist's own monospace, so it is part of the family, not a pairing; reach it through `font-mono` rather than a per-component `font-family`. Product trust comes from consistency, not typographic novelty.

**The Identifier Rule.** Use monospace only when the string is machine-like: request IDs, keys, JSON, config snippets or code. Do not make the whole console terminal-themed.

## 4. Elevation

Five layers, darkest at the back. Depth comes from tonal steps first; shadows belong to the content panel and floating UI.

| Layer | Surface | Treatment | Token |
| --- | --- | --- | --- |
| Frame | `--sidebar` | Flat | – |
| Content panel | `--background` | Hairline ring, panel shadow, ocean glow at the top | `shadow-panel`, `--panel-glow` |
| Card | `--card` | Hairline ring, faint top highlight | `inset-shadow-highlight` |
| Popover | `--popover` | Hairline ring, popover shadow | `shadow-popover` |
| Dialog | `--popover` | Hairline ring, dialog shadow | `shadow-dialog` |

The values live in an `@theme` block in `globals.css`, so each is a Tailwind utility:

- `--shadow-panel`: `0 8px 24px -12px rgb(0 0 0 / 0.6)`
- `--inset-shadow-highlight`: `inset 0 1px 0 rgb(255 255 255 / 0.05)`
- `--shadow-popover`: `0 12px 28px -8px rgb(0 0 0 / 0.55)`
- `--shadow-dialog`: `0 24px 64px -16px rgb(0 0 0 / 0.7)`

### Named Rules

**The Border-First Rule.** If a surface can be understood with a tonal step and a hairline, do not add a shadow. Cards never cast one.

**The Floating-Only Rule.** Shadows mean "this floats": the content panel, menus, popovers, selects, dialogs and sheets. Nothing else.

## 5. Motion

Motion confirms what happened; it never decorates. Tokens live in `globals.css`.

| Token | Duration | Easing | Use |
| --- | --- | --- | --- |
| `--duration-fast` | 120ms | `ease-standard` | Hover and press colour changes, nav rows |
| `--duration-base` | 200ms | `ease-emphasized` | Page entrance, dialogs and overlays |
| `--duration-slow` | 320ms | `ease-emphasized` | Sheets, progress fills |
| `--duration-chart` | 600ms | ease-out | Chart series draw-in |

The easings are Tailwind utilities from `@theme`:

- `ease-standard`: `cubic-bezier(0.2, 0, 0, 1)`
- `ease-emphasized`: `cubic-bezier(0.22, 1, 0.36, 1)`
- `ease-exit`: `cubic-bezier(0.4, 0, 1, 1)`

Where motion appears:

- **Page entrance** (`animate-page-in`): the page content fades up 4px once when the route changes, and once on the auth screens.
- **Overlays:** menus and popovers fade and scale in at 100ms. Dialogs fade and scale in at `--duration-base`; sheets slide in at `--duration-slow`.
- **Navigation:** sidebar rows fade their colour changes.
- **Page loads:** while a navigation loads, a 2px lilac bar (`NavigationProgress`) sweeps along the bottom edge of the app header. It fades in after 150ms, so quick navigations never show it. A load still running after 1s swaps the page for `RoutePendingSkeleton`, a page header and table card in `Skeleton` blocks, held for at least 500ms. Under reduced motion the bar stays still at full width.
- **Progress bars** glide to their new value.
- **Charts** draw in over 600ms, set once in `src/lib/chart-motion.ts`.

### Named Rules

**The One-Entrance Rule.** One entrance per view. No staggered table rows, no looping or ambient motion other than loading indicators.

**The Reduced-Motion Rule.** Everything stops under `prefers-reduced-motion`: a global rule in `globals.css` collapses CSS animations and transitions, and Recharts skips its draw-in on its own (`isAnimationActive` defaults to `'auto'`).

## 6. Components

### Buttons

- **Shape:** compact rounded rectangle (`rounded-lg`, derived from `--radius: 0.45rem`).
- **Primary:** lilac `bg-primary` with dark `text-primary-foreground`, height `2rem`, horizontal padding `0.625rem`, medium `0.875rem` text.
- **Hover / Focus:** hover dims the fill; focus uses a visible `ring-3` in lilac, not glow decoration.
- **Secondary / Outline / Ghost:** secondary uses the tonal fill, outline uses a border plus a dim fill, ghost uses the hover fill only.
- **Destructive:** a rose-tinted fill until confirmed.
- **Active:** non-menu buttons can translate down by `1px`; keep this tactile and subtle.

### Toggles

- **On cards:** `ToggleGroup` with the `outline` variant. Hover and pressed take `bg-muted`, one step lighter than the card.
- **On popovers and dialogs:** the `checked` variant. `bg-muted` is darker than `--popover`, so hover takes a neutral ink wash with a stronger hairline, and the checked item takes a lilac ring and tint with ink text. A leading icon turns lilac with `group-data-[state=on]/toggle:text-primary`. The Client config harness picker on Models is the reference.
- **Mode switches in dialogs:** a two- or three-way choice in a form dialog is a `checked` pill group (`size="sm"`, `spacing={1}`), not a `Select` and never the default variant, whose `bg-muted` on state disappears on `--popover`. Every mode switch in the API key dialogs (Owner type, Model grant mode, Capabilities, MCP servers) is the second reference.

### Chips

- **Style:** badges are compact pills (`h-5`, `rounded-4xl`, `0.75rem` text) with variants for success, warning, destructive, outline and secondary.
- **State:** badge colour communicates state, not decoration. Status badges take a status variant, never the default lilac, and must stay readable at table density.
- **Tags:** an entity's `key:value` tags render with `EntityTagChips` (`src/routes/identity/-entity-tags.tsx`). Each tag is one mono pill, with the key muted on a faint wash and the value in ink. Rows show two, then a `+N` pill whose popover lists every tag, so a row stays one line however many tags it carries. A chip that filters by its tag is a button and takes the lilac action hover; an inert chip has none. Chips shrink and truncate rather than overflow, and the full pair stays in the title and accessible name. Teams is the reference.
- **Defaults stay quiet:** a table row pills only what an operator scans for. A setting that is usually the default, or the provenance of a value (hard enforcement, `Config (user)`), moves to the value's tooltip and accessible name, which must be keyboard-reachable. Only the exception shows, folded into an existing pill (`Weekly · soft`). Spend Controls' Budget column is the reference.
- **One status pill per cell:** a temporary state that explains the status replaces the status pill rather than sitting beside it, and keeps its own tone. The replaced status stays in the pill's accessible name and tooltip. The amber `+$X until <date>` increase pill in Spend Controls' Status column is the reference.

### Cards / Containers

- **Corner Style:** moderate rounded corners (`rounded-xl`), not oversized capsules.
- **Background:** `bg-card` with `text-card-foreground`, one step above the content panel.
- **Edges:** a `ring-1` hairline plus `inset-shadow-highlight`. No drop shadow.
- **Internal Padding:** default cards use `1rem`; small cards use `0.75rem`.

### Inputs / Fields

- **Style:** compact `h-8` controls with a transparent or dim background, a 1px input line and `rounded-lg` corners.
- **Focus:** `focus-visible:border-ring` and `focus-visible:ring-3` in lilac are required; focus must stay visible in dense forms.
- **Error / Disabled:** invalid fields shift to the destructive border and ring; disabled fields dim and block pointer events.
- **Files:** never show the native file control, which reads as one box with its own "No file chosen" text. Keep the `<input type="file">` as `sr-only` so the field label still names it, open it from an outline `sm` button, and put a status line beside the button: `No file selected`, then the file name and size. Only the name truncates. The skill upload dialog is the reference.

### Dialogs

- **Width:** `DialogContent` caps at `sm:max-w-sm` (384px). A form dialog widens with a `max-w-*` token; an arbitrary `w-[…]` loses to the cap without warning.
- **Two columns:** a form dialog with a second concern splits from `lg` up, at `lg:max-w-5xl`: the record's own fields on the left, the second concern on the right behind a `border-l`. Below `lg` the columns stack in that order. Create and Manage API key are the reference, with owner and model access on the left and scopes on the right.
- **Footer:** the body scrolls and `DialogFooter` stays below it, with secondary Cancel then the primary action.
- **Secrets:** a stored secret shows masked in one row beside outline `sm` Reveal and Copy. Copy waits for the reveal, and Reveal turns into Hide. A revealed secret wraps in full (`break-all`); only the masked form truncates. The Manage API key credential secret is the reference.
- **Lifecycle actions:** one row at the end of the body, spanning both columns: a title and a one-line consequence on the left, a `destructive` `sm` button on the right. "Revoke this key" in Manage API key is the reference.

### Navigation

- **Shell:** the `inset` sidebar variant. The sidebar is the frame; the content panel floats inside it with a hairline, `shadow-panel` and the ocean glow.
- **Rows:** compact nav rows with Hugeicons at 16–18px. The active row takes `--sidebar-accent` and a lilac icon; colour changes fade over `--duration-fast`.
- **Brand tile:** the sidebar header tile keeps the logo's ocean blue (`--sidebar-primary`).
- **Typography:** nav labels are small, medium-weight and sentence case. Avoid tiny uppercase section eyebrows.

### Data Surfaces

Tables, virtualised lists, filters, sheets and detail panes are signature surfaces. Preserve density, make selected and detail state obvious, and keep filters close to the data they affect. Tables keep thin row lines; dense tables such as request logs and API keys need them to stay scannable. Empty states should teach the next operational step, not merely say that nothing exists.

Admin tables draw their header row with `AdminTableHeader`, and detail dialogs with several sections navigate them with `SectionNavSidebar` and `SectionNavTabs`. Both live in `src/components/shared/` and render on the design-system page.

**Numbers and time.** Each kind of value has one format, so a column compares at a glance:

- Numbers in tables are right-aligned and use `tabular-nums`.
- Counts group their digits (`9,812`). From 100,000 up they go compact (`34.4M`), with the exact count in a tooltip.
- Durations carry a unit and scale with size: `810 ms`, `3.96 s`, `1 h 6 min`. Never a bare `3964980ms`.
- Money keeps one precision per column: two decimals for totals, budgets and spend (`$34.40`, `formatUsd10000`), four for a single request's cost (`$0.0457`). A non-zero total too small for two decimals reads `<$0.01` (`-<$0.01` for a credit), never `$0.00` (`formatUsdTotal`).
- Timestamps read `16 Oct 2026, 02:04 UTC`: 24-hour, always with the zone, and `whitespace-nowrap` so they never wrap. Add seconds only where order within a minute matters, as in request logs.
- A missing value is an em dash (`—`), never `n/a`.

The helpers live in `src/lib/format.ts` (`formatCount`, `formatDuration`, `formatTimestamp`, `formatUsd10000`, `formatUsd10000Precise`, `EMPTY_VALUE`), and `CompactCount` renders a compact count with its tooltip. Use them rather than a local formatter.

**Wide tables.** A table never hides its last column without a cue. When a table can be wider than its card, pin its action column to the right edge with `sticky right-0`, the card's background and `shadow-sticky-edge-end`, the mirror of the `shadow-sticky-edge` that a column pinned left uses (as on the models table). If the action is the only one on the row, making the whole row open it works too. A table with no action column is sized to fit its card at 1440 px.

**Column toggles.** A table with optional or secondary columns puts a `Columns` button beside its other toolbar buttons. It opens a `Table columns` popover with one checkbox per column (`ColumnVisibilityPopover` in `src/components/data/`). The column that identifies a row, such as Started, never hides. The button shows from `md` up, because narrow screens show cards instead of the table. Models and Agent Sessions are the references.

**Pagination.** A server-paged table ends with `TablePagination` (`src/components/data/`), after ReUI's `c-pagination-15`: the `first–last of total` range on the left, then Previous, numbered pages with an ellipsis for each hidden stretch, Next, and `Rows per page`. The first and last page stay one click away and the page row keeps one width as you page. `page` and `page_size` live in the URL, and any filter or search change returns to page 1. Request logs and Agent Sessions are the references.

**Expandable rows.** When a row holds more than fits on one line, it expands in place rather than opening a dialog. The merged pull requests table on Attribution and the Teams list are the references.

- Clicking anywhere on the row toggles it, and a chevron button carries `aria-expanded`. Controls inside the row (chips, links, the actions menu) stop the click, so using them never toggles the row.
- Row actions go in a `⋯` menu in the pinned action column, not as buttons repeated on every row.
- The detail opens in a full-width cell on `bg-muted/40`. A table nested inside it follows the same table rules, including its own pinned action column.
- Summaries stay compact in the collapsed row: an avatar stack with a `+N` count rather than a list of names.

**Filters.** Filters sit in a toolbar directly above the data they narrow:

- Search in an `InputGroup`, a `Filter` dropdown of checkbox items, and a status `ToggleGroup` (outline, since it sits on a card).
- Each applied filter shows as a removable `field is value ×` chip, with a Clear button once any filter applies. Long values truncate, and the remove button never shrinks.
- A field whose values the gateway already knows, such as models or status codes, picks from a searchable list (`Popover` with `Command`) instead of free text, and applies as soon as a value is picked. It still accepts a typed value that older data may hold, such as a retired model key or an unlisted status code. The request log Model and Status filters are the reference.
- Filters on the same key match any of their values; filters on different keys must all match.
- When nothing matches, the empty state says so and offers to clear the filters. A footer counts what is shown (`Showing 3 of 9 teams`).
- A long list of filters groups its fields in the `Filter by` menu under short labels (Session, Score, Owner, Source, Start date), and only applied or newly added filters show as chips. Agent Sessions is the reference.
- A day picks from recent days (`Today`, `7 days ago`) or takes a typed `YYYY-MM-DD`, and reads `16 Oct 2026` in its chip. Never show a native date input. A closed set, such as a session state, takes only its listed values.
- A page whose API has no free-text search leaves the search box out rather than searching only the loaded page.

**Narrow screens.** Below `md`, a table becomes a list of cards with the same filters, menus and detail.

- A card expands from a full-width `Show N members`-style button at its foot, not from a tap anywhere on the card. Cards are mostly chips, menus and links, so a whole-card target would collide with them and with scrolling on touch.

- Both layouts stay in the DOM and switch with `md:` classes, so the server-rendered markup never depends on the viewport. Anything that mounts on a click, such as an expanded roster, renders only in the visible layout (`useIsMobile`).
- Card grids take `grid-cols-1`, a `minmax(0, 1fr)` track, so long content truncates instead of widening the page. Every flex or grid child that holds text takes `min-w-0`.
- Check new data surfaces at 375 px, and cover the containment classes with a route test, as `crates/admin-ui/web/AGENTS.md` asks.

### Charts

- Series take `--chart-1` to `--chart-5` in order, then `--chart-other` for everything grouped.
- Single-series charts and ranked meters take `--chart-hero`.
- The activity heatmap takes `--heatmap-0` to `--heatmap-4`.
- Keep legends and tooltips on multi-series charts, so no series depends on colour alone.
- In a stack, neighbouring bands differ in lightness as well as hue. A stack whose series have fixed meanings alternates light and dark: Profile token volume runs Output `--chart-2`, Input `--chart-5`, Cached input `--chart-4`, bottom to top.
- Series and active heatmap levels are graphics, so they need 3:1 against the card (WCAG 1.4.11). The design-system page grades them, and `src/test/design-contrast.test.ts` fails the build when they, or a text pair under 4.5:1, slip.

### Attribution Data

The Attribution page (`/observability/attribution`) is a row of tabs, like MCP's section nav: Impact, Delivery, Pull requests, Repositories, Durability and My work, each turned on or off by `attribution.pages` in the gateway config (Repositories is off by default). Its header carries the window, repository and refresh controls, then a `Setup` link to the setup guide with the external-link icon. The MCP Servers page uses the same layout: one page header (section label, title, a description and actions for the current tab), then the section nav, then the tab. Tab names carry no numbers. The Agent Harnesses page adds the harness tiles and the harness × model table above its request chart. The building blocks live in `src/components/attribution/` (`InsightCard`, `TrendKpi`, `AiShareBar`, `CounterweightPair`, `FlowChart`, `Quadrant`, `MatrixHeatmap`, `ContributionCalendar`, `PunchCard`), shared with the concept mockups at `/observability/attribution/concepts` (off unless `attribution.pages.concepts` is on).

Attribution charts give a few series fixed meanings, so they read the same on every chart:

- **AI lines** take `--chart-1` (blue) and **human lines** `--chart-2` (green). The green is lighter, so a stack of the two reads without hue. **Unattested lines** take `--chart-other`: they are unknown, never human, and stay out of every AI share.
- **Spend that shipped** (reached a commit on the default branch) takes `--chart-4`; **spend that did not** takes `--chart-other`. Waste is drawn muted, not in rose: it is data, not a failure state.
- **Deltas stay neutral.** A KPI's change against the previous window is ink with an arrow, never green or rose, because whether up is good depends on the metric.
- **Pair throughput with its counterweight.** A volume figure (AI share, merged PRs, lines per dollar) sits beside the measure that would expose gaming it (durability, reverts, lead time). Never show AI line counts as a score on their own.
- **No individual rankings.** Team, repository, harness and model views compare against each other; a person's view compares only against their own previous period.
- **Shapes:** a column Sankey (`FlowChart`) for session outcomes, sized by sessions or spend, with drop-offs muted below the main stack; a quadrant for readiness (AI share against autonomy today, durability once collected; bubble area by spend; dividers at the average); the contribution calendar and weekday-by-hour punch card on the heatmap levels; per-PR commit strips (one bar per commit, AI over human). Each grid cell and SVG mark carries its value in a tooltip or `<title>`.
- **Gaps stay visible.** A section or column that needs data Oceans does not collect keeps its slot, shows `—` and carries a warning-variant **Data** pill with the warning icon (`ReadinessBadge level="new"`; screen readers hear "Needs new Data") whose tooltip names the missing data. An approximation carries an outline **Proxy** pill that says what it stands in for, such as merges for deploys. On a KPI tile, a proxy is a `≈` icon on the heading line instead (`ReadinessBadge compact`), with the same tooltip. Data Oceans already has carries no pill. The pills are a standing reminder of the gaps listed in `docs/internal/2026-11-15-attribution-data-gaps.md`; remove one only when its data arrives.

## 7. Packaging and Reuse

The theme ships beyond the admin UI from the same tokens:

- **shadcn registry.** The root `registry.json` holds one `registry:theme` item, `oceans-theme`, generated from `globals.css` by `scripts/build-shadcn-theme.mjs`. Install it with `npx shadcn@latest add ahstn/oceans-llm/oceans-theme`, or from the built item at `https://oceans-llm.com/r/oceans-theme.json`. It writes the colour tokens to `.dark` and radius and motion to `:root`. It mirrors the app's `@theme inline` block (colour mappings, the radius scale, the type and tracking extras, shadows and easings) and adds the `--color-*` aliases that components read with `var()`. It also adds the keyframes behind the `animate-*` tokens, the `type-*` utilities and the reduced-motion rule. Run `mise run shadcn-theme` after changing tokens; `mise run lint` fails while `registry.json`, `docs/public/r` or the docs site's dark theme is out of date.
- **Docs site.** `docs/src/styles/globals.css` maps the same roles onto the Nimbus `--nb-*` tokens: Reef surfaces and lilac links in dark mode (the default), Tokyo Night Day equivalents in light mode, and Shiki's `tokyo-night` theme for dark code blocks (set in `docs/astro.config.ts`). The `[data-mode="dark"]` values that repeat an admin token are checked by `mise run shadcn-theme-check`.
- **Claude Design.** The "Oceans Gateway Admin" design system in Claude Design mirrors these tokens for mockups and decks. The repo stays the source of truth; re-sync it when tokens change.

## 8. Do's and Don'ts

### Do:

- **Do** use the existing token system in `src/styles/globals.css` before adding new values, and check new work against `/admin/design-system`.
- **Do** keep routine admin surfaces compact, legible and state-rich.
- **Do** use tonal layers and hairlines to organise dense data before reaching for shadows.
- **Do** reserve lilac for primary actions, links, active navigation, checked controls and focus.
- **Do** draw data in the Tokyo Night series, in order, with legends.
- **Do** keep focus states visible and test dense forms with keyboard navigation.
- **Do** check motion with `prefers-reduced-motion` turned on.

### Don't:

- **Don't** make decorative SaaS dashboards: no glossy cards, vanity metrics, busy gradients or ornamental chart chrome.
- **Don't** simplify away operational detail around permissions, budgets, request behaviour, lifecycle state or destructive actions.
- **Don't** use gradient text, side-stripe card accents, decorative grid backgrounds or glassmorphism as default styling.
- **Don't** introduce display fonts, oversized radii or theatrical page-load motion into the product UI.
- **Don't** put white text on lilac, use a chart colour for an action, or use lilac for data.
- **Don't** use green, amber or rose for anything but state.
