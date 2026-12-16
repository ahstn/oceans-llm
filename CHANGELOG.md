# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/2.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).


## [1.6.2](https://github.com/ahstn/oceans-llm/compare/v1.6.1...v1.6.2) - 2026-12-07

### Changed
- *(deps)* Bump lettre from 0.11.24 to 0.11.25 in the utilities group by @dependabot[bot] in [#765](https://github.com/ahstn/oceans-llm/pull/765)
- *(deps)* Bump http from 1.5.0 to 1.6.0 in the web-api group by @dependabot[bot] in [#764](https://github.com/ahstn/oceans-llm/pull/764)
- *(deps)* Bump openapi-sampler from 1.7.10 to 1.7.11 in /docs in the api-client group across 1 directory by @dependabot[bot] in [#762](https://github.com/ahstn/oceans-llm/pull/762)
- *(deps)* Bump tailwind-merge from 3.7.1 to 3.7.2 in /crates/admin-ui/web in the styling group across 1 directory by @dependabot[bot] in [#761](https://github.com/ahstn/oceans-llm/pull/761)
- *(deps-dev)* Bump @types/react from 19.3.0 to 19.3.3 in /crates/admin-ui/web in the react group across 1 directory by @dependabot[bot] in [#757](https://github.com/ahstn/oceans-llm/pull/757)
- *(deps)* Bump @tanstack/react-virtual from 3.14.28 to 3.14.31 in /crates/admin-ui/web in the tanstack group across 1 directory by @dependabot[bot] in [#758](https://github.com/ahstn/oceans-llm/pull/758)
- *(deps)* Bump the ui-components-and-assets group across 1 directory with 2 updates by @dependabot[bot] in [#759](https://github.com/ahstn/oceans-llm/pull/759)
- *(admin)* Optimize Postgres admin queries, add SWR cache, and add watermarked observability rollups by @ahstn in [#766](https://github.com/ahstn/oceans-llm/pull/766)

## [1.6.1](https://github.com/ahstn/oceans-llm/compare/v1.6.0...v1.6.1) - 2026-12-01

### Changed
- *(deps)* Bump curve25519-dalek from 5.0.0 to 5.1.0 by @ahstn in [#751](https://github.com/ahstn/oceans-llm/pull/751)
- *(deps)* Bump ipnet from 2.12.2 to 2.12.3 by @dependabot[bot] in [#749](https://github.com/ahstn/oceans-llm/pull/749)
- *(deps)* Bump zip from 9.8.2 to 9.9.0 by @dependabot[bot] in [#748](https://github.com/ahstn/oceans-llm/pull/748)
- *(deps)* Bump mime from 0.3.17 to 0.3.18 by @dependabot[bot] in [#724](https://github.com/ahstn/oceans-llm/pull/724)
- *(deps-dev)* Bump the review-agent-tooling group across 1 directory with 5 updates by @dependabot[bot] in [#746](https://github.com/ahstn/oceans-llm/pull/746)
- *(deps)* Bump the pi group across 1 directory with 5 updates by @dependabot[bot] in [#745](https://github.com/ahstn/oceans-llm/pull/745)
- *(deps-dev)* Bump vitest from 5.1.0 to 5.1.2 in /crates/admin-ui/web in the testing group across 1 directory by @dependabot[bot] in [#717](https://github.com/ahstn/oceans-llm/pull/717)
- *(deps-dev)* Bump the code-quality group across 1 directory with 3 updates by @dependabot[bot] in [#728](https://github.com/ahstn/oceans-llm/pull/728)
- *(deps)* Bump the styling group across 2 directories with 3 updates by @dependabot[bot] in [#744](https://github.com/ahstn/oceans-llm/pull/744)
- *(deps)* Bump the ui-components-and-assets group across 1 directory with 3 updates by @dependabot[bot] in [#743](https://github.com/ahstn/oceans-llm/pull/743)
- *(deps)* Bump the tanstack group across 1 directory with 4 updates by @dependabot[bot] in [#729](https://github.com/ahstn/oceans-llm/pull/729)
- *(deps-dev)* Bump the plugin-tooling group across 1 directory with 6 updates by @dependabot[bot] in [#747](https://github.com/ahstn/oceans-llm/pull/747)
- *(deps-dev)* Bump the opencode-runtime group across 1 directory with 4 updates by @dependabot[bot] in [#721](https://github.com/ahstn/oceans-llm/pull/721)
- *(admin-ui)* Show navigation progress, skip repeat loads, open Attribution on 7 days by @ahstn in [#752](https://github.com/ahstn/oceans-llm/pull/752)
- *(admin-ui)* Split route pages out of the client entry by @ahstn in [#754](https://github.com/ahstn/oceans-llm/pull/754)
- *(admin-ui)* Warm sidebar route chunks once the page is idle by @ahstn in [#755](https://github.com/ahstn/oceans-llm/pull/755)
- *(deps)* Bump aws-sdk-s3 from 1.162.0 to 1.163.0 in the aws-sdk group by @dependabot[bot] in [#750](https://github.com/ahstn/oceans-llm/pull/750)
- *(admin-ui)* Reduce cold-load requests and serve precompressed assets by @ahstn in [#756](https://github.com/ahstn/oceans-llm/pull/756)

## [1.6.0](https://github.com/ahstn/oceans-llm/compare/v1.5.0...v1.6.0) - 2026-11-29

### :rocket: New features
- *(admin-ui)* Paginate request logs, filter by cost, and search agent sessions by @ahstn in [#725](https://github.com/ahstn/oceans-llm/pull/725)

### :bug: Bug fixes
- *(admin-ui)* Bring dialogs and sheets in line with DESIGN.md by @ahstn in [#742](https://github.com/ahstn/oceans-llm/pull/742)
- *(admin-ui)* Bring lagging pages in line with DESIGN.md by @ahstn in [#741](https://github.com/ahstn/oceans-llm/pull/741)
- *(opencode)* Align the npm release with OpenCode 2.3.0 by @ahstn in [#735](https://github.com/ahstn/oceans-llm/pull/735)

### Changed
- *(deps)* Bump crc32fast from 1.5.5 to 1.5.6 by @dependabot[bot] in [#734](https://github.com/ahstn/oceans-llm/pull/734)
- *(deps)* Bump hyper from 1.12.0 to 1.13.0 by @dependabot[bot] in [#733](https://github.com/ahstn/oceans-llm/pull/733)
- *(deps)* Bump zip from 9.8.1 to 9.8.2 by @dependabot[bot] in [#727](https://github.com/ahstn/oceans-llm/pull/727)
- *(admin)* Speed up usage, request log and observability pages on large datasets by @ahstn in [#739](https://github.com/ahstn/oceans-llm/pull/739)
- *(deps)* Bump jdx/mise-action from 5.2.7 to 5.2.10 by @dependabot[bot] in [#738](https://github.com/ahstn/oceans-llm/pull/738)
- *(deps)* Bump the utilities group across 1 directory with 2 updates by @dependabot[bot] in [#737](https://github.com/ahstn/oceans-llm/pull/737)
- *(deps)* Bump the aws-sdk group across 1 directory with 3 updates by @dependabot[bot] in [#740](https://github.com/ahstn/oceans-llm/pull/740)

## [1.5.0](https://github.com/ahstn/oceans-llm/compare/v1.4.0...v1.5.0) - 2026-11-23

### :rocket: New features
- *(gateway)* OpenRouter sort/data_collection routing and OpenCode effort variants by @ahstn in [#713](https://github.com/ahstn/oceans-llm/pull/713)

### :bug: Bug fixes
- *(tracing)* Ensure each streaming process has an owner span by @ahstn in [#711](https://github.com/ahstn/oceans-llm/pull/711)

### Changed
- *(landing)* Refresh screenshots and add Git AI attribution section by @ahstn in [#710](https://github.com/ahstn/oceans-llm/pull/710)
- *(agent-sessions)* Atomic session ingestion, fenced analysis jobs, and crate-owned identity by @ahstn in [#709](https://github.com/ahstn/oceans-llm/pull/709)
- *(providers)* Add OpenRouter provider check for DeepSeek V4.1 Flash by @ahstn in [#712](https://github.com/ahstn/oceans-llm/pull/712)

## [1.4.0](https://github.com/ahstn/oceans-llm/compare/v1.3.0...v1.4.0) - 2026-11-22

### :rocket: New features
- *(admin-ui)* Move budget increases into the spend controls Status column by @ahstn in [#703](https://github.com/ahstn/oceans-llm/pull/703)
- *(admin-ui)* Catalog model picker, status filter and clearer skill upload field by @ahstn in [#702](https://github.com/ahstn/oceans-llm/pull/702)

### :bug: Bug fixes
- *(guardrails)* Recognise shell tools by name words and test the live policy by @ahstn in [#708](https://github.com/ahstn/oceans-llm/pull/708)

### Changed
- *(admin)* Load the model catalog for selectors in one cheap request by @ahstn in [#705](https://github.com/ahstn/oceans-llm/pull/705)
- *(gateway)* Cut request-path auth, budget and MCP database load; keep sub-cent charges by @ahstn in [#707](https://github.com/ahstn/oceans-llm/pull/707)

## [1.3.0](https://github.com/ahstn/oceans-llm/compare/v1.2.0...v1.3.0) - 2026-11-22

### :rocket: New features
- *(admin-ui)* Chip filters and column toggle for agent sessions by @ahstn in [#704](https://github.com/ahstn/oceans-llm/pull/704)

### Changed
- *(deps-dev)* Bump the opencode-runtime group across 1 directory with 4 updates by @dependabot[bot] in [#664](https://github.com/ahstn/oceans-llm/pull/664)

## [1.2.0](https://github.com/ahstn/oceans-llm/compare/v1.1.0...v1.2.0) - 2026-11-22

### :rocket: New features
- *(admin-ui)* Redesign teams list as an expandable ledger with tag chips by @ahstn in [#699](https://github.com/ahstn/oceans-llm/pull/699)

### :bug: Bug fixes
- *(security)* Patch gateway auth and vulnerable dependencies by @ahstn in [#695](https://github.com/ahstn/oceans-llm/pull/695)
- *(admin-ui)* Show API key dialog selections and split scopes into a column by @ahstn in [#700](https://github.com/ahstn/oceans-llm/pull/700)

### Changed
- *(deps)* Bump openapi-sampler from 1.7.4 to 1.7.10 in /docs in the api-client group across 1 directory by @dependabot[bot] in [#666](https://github.com/ahstn/oceans-llm/pull/666)
- *(gateway)* Cut budget-check and admin session database load by @ahstn in [#696](https://github.com/ahstn/oceans-llm/pull/696)
- *(deps)* Bump the aws-sdk group across 1 directory with 3 updates by @dependabot[bot] in [#694](https://github.com/ahstn/oceans-llm/pull/694)
- *(deps)* Bump hono from 4.12.30 to 4.13.18 in /tests/harness-integration by @dependabot[bot] in [#652](https://github.com/ahstn/oceans-llm/pull/652)
- *(deps)* Bump google/osv-scanner-action/.github/workflows/osv-scanner-reusable.yml from 2.7.0 to 2.7.1 by @dependabot[bot] in [#690](https://github.com/ahstn/oceans-llm/pull/690)
- *(deps)* Bump google/osv-scanner-action/.github/workflows/osv-scanner-reusable-pr.yml from 2.7.0 to 2.7.1 by @dependabot[bot] in [#691](https://github.com/ahstn/oceans-llm/pull/691)
- *(deps)* Bump jdx/mise-action from 5.2.6 to 5.2.7 by @dependabot[bot] in [#667](https://github.com/ahstn/oceans-llm/pull/667)
- *(deps-dev)* Bump the review-agent-tooling group across 1 directory with 3 updates by @dependabot[bot] in [#663](https://github.com/ahstn/oceans-llm/pull/663)
- *(deps)* Bump bytes from 1.12.1 to 1.12.2 in the async-runtime group across 1 directory by @dependabot[bot] in [#688](https://github.com/ahstn/oceans-llm/pull/688)
- *(deps)* Bump indexmap from 2.14.1 to 2.14.2 by @dependabot[bot] in [#672](https://github.com/ahstn/oceans-llm/pull/672)
- *(deps)* Bump regex from 1.13.1 to 1.13.2 by @dependabot[bot] in [#692](https://github.com/ahstn/oceans-llm/pull/692)
- *(deps)* Bump libc from 0.2.189 to 0.2.191 by @dependabot[bot] in [#671](https://github.com/ahstn/oceans-llm/pull/671)
- *(deps)* Bump the pi group across 1 directory with 4 updates by @dependabot[bot] in [#662](https://github.com/ahstn/oceans-llm/pull/662)
- *(deps)* Bump hyper-util from 0.1.20 to 0.1.21 by @dependabot[bot] in [#678](https://github.com/ahstn/oceans-llm/pull/678)
- *(deps)* Bump tokio-util from 0.7.19 to 0.7.20 by @dependabot[bot] in [#680](https://github.com/ahstn/oceans-llm/pull/680)
- *(deps)* Bump zip from 9.5.1 to 9.8.0 by @dependabot[bot] in [#693](https://github.com/ahstn/oceans-llm/pull/693)
- *(deps)* Bump hyper from 1.11.1 to 1.12.0 by @dependabot[bot] in [#679](https://github.com/ahstn/oceans-llm/pull/679)
- *(deps)* Bump the utilities group across 1 directory with 3 updates by @dependabot[bot] in [#697](https://github.com/ahstn/oceans-llm/pull/697)
- *(deps-dev)* Bump vite from 8.3.7 to 8.3.8 in /crates/admin-ui/web in the build-tools group across 1 directory by @dependabot[bot] in [#650](https://github.com/ahstn/oceans-llm/pull/650)
- *(deps-dev)* Bump playwright from 1.65.0 to 1.65.1 in /crates/admin-ui/web in the testing group across 1 directory by @dependabot[bot] in [#668](https://github.com/ahstn/oceans-llm/pull/668)
- *(deps-dev)* Bump the plugin-tooling group across 1 directory with 4 updates by @dependabot[bot] in [#669](https://github.com/ahstn/oceans-llm/pull/669)
- *(deps-dev)* Bump the styling group across 2 directories with 3 updates by @dependabot[bot] in [#665](https://github.com/ahstn/oceans-llm/pull/665)
- *(deps-dev)* Bump the code-quality group across 1 directory with 3 updates by @dependabot[bot] in [#681](https://github.com/ahstn/oceans-llm/pull/681)

# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/2.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Fixed

- Keep tiny request charges in the usage ledger and add them before rounding spend totals. Request logs now show small costs such as $0.0000028 instead of $0.0000.
- Cache successful API key checks in memory and bound cold Argon2 work off the async executor.
- Update API key last-used times at most once a minute to reduce database row-lock waits.
- Keep active budgets and budget window spend in memory for up to 5 seconds, so requests no longer add up the ledger before and after each provider call.
- Load direct MCP calls for an agent session report in one query instead of two queries per request.

### Security

- Update `lettre` to fix SMTP issues in budget alert delivery.
- Require HTTPS and reject redirects when exchanging Google credentials from a file.
- Update Undici in the GitHub review action.


## [1.1.0](https://github.com/ahstn/oceans-llm/compare/v1.0.0...v1.1.0) - 2026-11-16

### Upgrade note

Migration `v82` requires the new gateway because older versions cannot read pull requests with no merge time. Back up the database and stop older gateway instances before the upgrade. To return to `1.0.0` after this migration, restore the pre-upgrade database backup before rolling back the application.

### :rocket: New features
- Safe Helm upgrades with graceful drain, reader-compatible migrations and a rollout guard by @ahstn in [#673](https://github.com/ahstn/oceans-llm/pull/673)
- *(attribution)* Sync the pull request lifecycle and detect reverts by @ahstn in [#661](https://github.com/ahstn/oceans-llm/pull/661)
- *(attribution)* Tabbed Attribution page with config flags and harness attribution by @ahstn in [#659](https://github.com/ahstn/oceans-llm/pull/659)

### Changed
- Fix Vale errors and add CI prose checks by @ahstn in [#675](https://github.com/ahstn/oceans-llm/pull/675)

## [1.0.0](https://github.com/ahstn/oceans-llm/compare/v0.49.0...v1.0.0) - 2026-11-16

### :rocket: New features
- *(gateway)* Service tiers and fast models by @ahstn in [#634](https://github.com/ahstn/oceans-llm/pull/634)
- *(attribution)* Git-ai attribution through oceans hooks by @ahstn in [#617](https://github.com/ahstn/oceans-llm/pull/617)
- *(opencode)* Distribute plugin through public npm by @ahstn in [#660](https://github.com/ahstn/oceans-llm/pull/660)

### :bug: Bug fixes
- *(gateway)* Enforce reasoning ceiling on mid-conversation effort updates by @ahstn in [#637](https://github.com/ahstn/oceans-llm/pull/637)
- *(security)* Daybreak login, admin proxy fixes and CI trust boundaries by @ahstn in [#642](https://github.com/ahstn/oceans-llm/pull/642)
- *(gateway)* Close provider spend leaks and adapter 400s from audit first wave by @ahstn in [#651](https://github.com/ahstn/oceans-llm/pull/651)
- *(admin-ui)* Match dialog selectors to model config pills by @ahstn in [#653](https://github.com/ahstn/oceans-llm/pull/653)
- *(attribution)* Credit hooked commits to the key owner and trim cost cards by @ahstn in [#654](https://github.com/ahstn/oceans-llm/pull/654)
- *(gateway)* [**breaking**] Align provider config with vendor APIs and verify a harness x model x provider matrix by @ahstn in [#656](https://github.com/ahstn/oceans-llm/pull/656)
- *(client-config)* Refresh Claude Code settings and setup guide by @ahstn in [#657](https://github.com/ahstn/oceans-llm/pull/657)
- *(attribution)* Repair PR sync and request session tracking by @ahstn in [#658](https://github.com/ahstn/oceans-llm/pull/658)

### Changed
- *(deps)* Bump uuid from 1.29.0 to 1.29.2 in the utilities group across 1 directory by @dependabot[bot] in [#631](https://github.com/ahstn/oceans-llm/pull/631)
- *(deps)* Bump crc32fast from 1.5.1 to 1.5.5 by @dependabot[bot] in [#639](https://github.com/ahstn/oceans-llm/pull/639)
- *(deps)* Bump zip from 9.4.1 to 9.5.0 by @dependabot[bot] in [#635](https://github.com/ahstn/oceans-llm/pull/635)
- *(deps-dev)* Bump the styling group across 1 directory with 2 updates by @dependabot[bot] in [#624](https://github.com/ahstn/oceans-llm/pull/624)
- *(deps-dev)* Bump the testing group across 1 directory with 2 updates by @dependabot[bot] in [#626](https://github.com/ahstn/oceans-llm/pull/626)
- *(deps-dev)* Bump the build-tools group across 1 directory with 2 updates by @dependabot[bot] in [#636](https://github.com/ahstn/oceans-llm/pull/636)
- *(deps-dev)* Bump the code-quality group across 1 directory with 4 updates by @dependabot[bot] in [#627](https://github.com/ahstn/oceans-llm/pull/627)
- *(deps)* Bump the tanstack group across 1 directory with 4 updates by @dependabot[bot] in [#623](https://github.com/ahstn/oceans-llm/pull/623)
- *(deps)* Bump the aws-sdk group across 1 directory with 3 updates by @dependabot[bot] in [#640](https://github.com/ahstn/oceans-llm/pull/640)
- *(deps-dev)* Bump the review-agent-tooling group across 1 directory with 3 updates by @dependabot[bot] in [#629](https://github.com/ahstn/oceans-llm/pull/629)
- *(deps)* Bump the pi group across 1 directory with 5 updates by @dependabot[bot] in [#628](https://github.com/ahstn/oceans-llm/pull/628)
- *(deps)* Bump rpassword from 7.5.4 to 7.5.5 by @dependabot[bot] in [#646](https://github.com/ahstn/oceans-llm/pull/646)
- *(deps)* Bump zip from 9.5.0 to 9.5.1 by @dependabot[bot] in [#647](https://github.com/ahstn/oceans-llm/pull/647)
- *(deps)* Bump the aws-sdk group across 1 directory with 2 updates by @dependabot[bot] in [#643](https://github.com/ahstn/oceans-llm/pull/643)
- *(deps)* Bump docker/login-action from 4.7.0 to 4.8.0 in the docker-actions group across 1 directory by @dependabot[bot] in [#644](https://github.com/ahstn/oceans-llm/pull/644)
- *(deps)* Bump jdx/mise-action from 5.2.4 to 5.2.6 by @dependabot[bot] in [#645](https://github.com/ahstn/oceans-llm/pull/645)
- Delete unreferenced pub items across core, providers, guardrails and service by @ahstn in [#648](https://github.com/ahstn/oceans-llm/pull/648)

## [0.49.0](https://github.com/ahstn/oceans-llm/compare/v0.48.0...v0.49.0) - 2026-11-11

### :rocket: New features
- *(catalog)* Merge models.dev, OpenRouter and LiteLLM catalogs with tiered billing and inferred capabilities by @ahstn in [#601](https://github.com/ahstn/oceans-llm/pull/601)
- *(opencode)* Add Oceans discovery plugin and live harness coverage by @ahstn in [#622](https://github.com/ahstn/oceans-llm/pull/622)

### :bug: Bug fixes
- *(deps)* Patch Seroval and Rust TLS advisories by @ahstn in [#602](https://github.com/ahstn/oceans-llm/pull/602)
- *(messages)* Preserve native Claude transports and rolling aliases by @ahstn in [#611](https://github.com/ahstn/oceans-llm/pull/611)

### Changed
- *(deps)* Bump the pi group in /actions/review-agent with 2 updates by @dependabot[bot] in [#605](https://github.com/ahstn/oceans-llm/pull/605)
- *(deps-dev)* Bump the review-agent-tooling group in /actions/review-agent with 3 updates by @dependabot[bot] in [#606](https://github.com/ahstn/oceans-llm/pull/606)
- *(deps)* Bump aws-sdk-s3 from 1.156.0 to 1.157.0 in the aws-sdk group by @dependabot[bot] in [#607](https://github.com/ahstn/oceans-llm/pull/607)
- *(deps)* Bump zip from 9.1.3 to 9.2.2 by @dependabot[bot] in [#610](https://github.com/ahstn/oceans-llm/pull/610)
- *(deps-dev)* Bump @hugeicons/core-free-icons from 4.3.5 to 4.4.0 in /docs in the ui-components-and-assets group across 1 directory by @dependabot[bot] in [#604](https://github.com/ahstn/oceans-llm/pull/604)
- *(deps)* Bump openidconnect from 4.0.1 to 4.1.0 in the auth-and-crypto group by @dependabot[bot] in [#608](https://github.com/ahstn/oceans-llm/pull/608)
- *(deps)* Bump @lobehub/icons-static-svg from 1.101.0 to 1.102.0 in /crates/admin-ui/web in the ui-components-and-assets group across 1 directory by @dependabot[bot] in [#613](https://github.com/ahstn/oceans-llm/pull/613)
- *(deps)* Bump jdx/mise-action from 5.2.2 to 5.2.4 by @dependabot[bot] in [#620](https://github.com/ahstn/oceans-llm/pull/620)
- *(deps)* Bump docker/login-action from 4.6.0 to 4.7.0 in the docker-actions group across 1 directory by @dependabot[bot] in [#619](https://github.com/ahstn/oceans-llm/pull/619)
- *(deps-dev)* Bump @vitejs/plugin-react from 6.1.2 to 6.2.1 in /crates/admin-ui/web in the build-tools group across 1 directory by @dependabot[bot] in [#616](https://github.com/ahstn/oceans-llm/pull/616)
- *(deps-dev)* Bump the styling group across 1 directory with 2 updates by @dependabot[bot] in [#614](https://github.com/ahstn/oceans-llm/pull/614)
- *(deps)* Bump shiki from 4.5.0 to 4.6.0 in /crates/admin-ui/web in the content-and-formatting group across 1 directory by @dependabot[bot] in [#615](https://github.com/ahstn/oceans-llm/pull/615)
- *(deps)* Bump the tanstack group across 1 directory with 3 updates by @dependabot[bot] in [#612](https://github.com/ahstn/oceans-llm/pull/612)
- *(deps)* Bump zip from 9.3.0 to 9.4.1 by @dependabot[bot] in [#621](https://github.com/ahstn/oceans-llm/pull/621)
- *(nimbus)* Trial Nimbus docs site with all user-facing pages by @ahstn in [#618](https://github.com/ahstn/oceans-llm/pull/618)

## [0.48.0](https://github.com/ahstn/oceans-llm/compare/v0.47.0...v0.48.0) - 2026-10-31

### :rocket: New features
- *(client-config)* Generate native OpenCode V2 config by @ahstn in [#588](https://github.com/ahstn/oceans-llm/pull/588)

### Changed
- *(deps)* Bump rustls from 0.23.45 to 0.23.46 by @dependabot[bot] in [#589](https://github.com/ahstn/oceans-llm/pull/589)
- *(deps)* Bump zip from 9.1.2 to 9.1.3 by @dependabot[bot] in [#597](https://github.com/ahstn/oceans-llm/pull/597)
- *(deps)* Bump the aws-sdk group across 1 directory with 3 updates by @dependabot[bot] in [#596](https://github.com/ahstn/oceans-llm/pull/596)
- *(deps)* Bump the tanstack group across 1 directory with 3 updates by @dependabot[bot] in [#590](https://github.com/ahstn/oceans-llm/pull/590)
- *(deps)* Bump @lobehub/icons-static-svg from 1.98.0 to 1.101.0 in /crates/admin-ui/web in the ui-components-and-assets group across 1 directory by @dependabot[bot] in [#592](https://github.com/ahstn/oceans-llm/pull/592)
- *(deps-dev)* Bump the styling group across 1 directory with 2 updates by @dependabot[bot] in [#593](https://github.com/ahstn/oceans-llm/pull/593)
- *(deps-dev)* Bump the code-quality group across 1 directory with 2 updates by @dependabot[bot] in [#594](https://github.com/ahstn/oceans-llm/pull/594)
- *(deps)* Bump pi-subagents from 0.81.0 to 0.82.1 in /actions/review-agent in the pi group by @dependabot[bot] in [#591](https://github.com/ahstn/oceans-llm/pull/591)
- *(deps)* Bump jdx/mise-action from 5.1.2 to 5.2.2 by @dependabot[bot] in [#598](https://github.com/ahstn/oceans-llm/pull/598)
- *(deps)* Bump Swatinem/rust-cache from 2.9.2 to 2.9.3 by @dependabot[bot] in [#599](https://github.com/ahstn/oceans-llm/pull/599)
- *(deps)* Bump Swatinem/rust-cache from 2.9.2 to 2.9.3 in /.github/actions/rust-cache by @dependabot[bot] in [#600](https://github.com/ahstn/oceans-llm/pull/600)

## [0.47.0](https://github.com/ahstn/oceans-llm/compare/v0.46.0...v0.47.0) - 2026-10-27

### :rocket: New features
- *(mcp)* Allow API keys over http to in-cluster Kubernetes services by @ahstn in [#586](https://github.com/ahstn/oceans-llm/pull/586)

### :bug: Bug fixes
- *(deps)* Resolve critical OSV advisories and Cargo highs by @ahstn in [#587](https://github.com/ahstn/oceans-llm/pull/587)

## [0.46.0](https://github.com/ahstn/oceans-llm/compare/v0.45.0...v0.46.0) - 2026-10-27

### :rocket: New features
- *(admin-ui)* Adopt Geist Mono and a lilac checked toggle for Client config by @ahstn in [#585](https://github.com/ahstn/oceans-llm/pull/585)

## [0.45.0](https://github.com/ahstn/oceans-llm/compare/v0.44.0...v0.45.0) - 2026-10-27

### :rocket: New features
- *(gateway)* Add image generation API and image-aware pricing by @ahstn in [#577](https://github.com/ahstn/oceans-llm/pull/577)

### Changed
- *(deps)* Bump uuid from 1.28.0 to 1.29.0 in the utilities group by @dependabot[bot] in [#584](https://github.com/ahstn/oceans-llm/pull/584)
- *(deps)* Bump the aws-sdk group with 2 updates by @dependabot[bot] in [#583](https://github.com/ahstn/oceans-llm/pull/583)
- *(deps)* Bump @vitest/mocker and vitest in /tests/harness-integration by @dependabot[bot] in [#570](https://github.com/ahstn/oceans-llm/pull/570)
- *(deps)* Bump @lobehub/icons-static-svg from 1.95.1 to 1.98.0 in /crates/admin-ui/web in the ui-components-and-assets group across 1 directory by @dependabot[bot] in [#578](https://github.com/ahstn/oceans-llm/pull/578)
- *(deps)* Bump the tanstack group across 1 directory with 3 updates by @dependabot[bot] in [#579](https://github.com/ahstn/oceans-llm/pull/579)
- *(deps-dev)* Bump oxlint-tsgolint from 7.0.2004 to 7.0.2005 in /crates/admin-ui/web in the code-quality group across 1 directory by @dependabot[bot] in [#580](https://github.com/ahstn/oceans-llm/pull/580)
- *(deps)* Bump the pi group in /actions/review-agent with 6 updates by @dependabot[bot] in [#581](https://github.com/ahstn/oceans-llm/pull/581)
- *(deps-dev)* Bump the review-agent-tooling group in /actions/review-agent with 3 updates by @dependabot[bot] in [#582](https://github.com/ahstn/oceans-llm/pull/582)

## [0.44.0](https://github.com/ahstn/oceans-llm/compare/v0.43.2...v0.44.0) - 2026-10-26

### :rocket: New features
- *(gateway)* Serve LiteLLM /model_group/info for omp discovery by @ahstn in [#571](https://github.com/ahstn/oceans-llm/pull/571)

### Changed
- *(deps)* Bump the aws-sdk group across 1 directory with 5 updates by @dependabot[bot] in [#569](https://github.com/ahstn/oceans-llm/pull/569)
- *(deps)* Bump the pi group across 1 directory with 3 updates by @dependabot[bot] in [#563](https://github.com/ahstn/oceans-llm/pull/563)
- *(deps)* Bump shadcn from 4.22.0 to 4.22.1 in /crates/admin-ui/web in the ui-components-and-assets group across 1 directory by @dependabot[bot] in [#560](https://github.com/ahstn/oceans-llm/pull/560)
- *(deps-dev)* Bump postcss from 8.5.30 to 8.5.31 in /crates/admin-ui/web in the styling group across 1 directory by @dependabot[bot] in [#561](https://github.com/ahstn/oceans-llm/pull/561)
- *(deps)* Bump the react group across 1 directory with 2 updates by @dependabot[bot] in [#551](https://github.com/ahstn/oceans-llm/pull/551)
- *(deps-dev)* Bump the code-quality group across 1 directory with 3 updates by @dependabot[bot] in [#562](https://github.com/ahstn/oceans-llm/pull/562)
- *(deps)* Bump the tanstack group across 1 directory with 5 updates by @dependabot[bot] in [#552](https://github.com/ahstn/oceans-llm/pull/552)
- *(deps)* Bump tokio from 1.53.3 to 1.54.1 in the async-runtime group by @dependabot[bot] in [#573](https://github.com/ahstn/oceans-llm/pull/573)

## [0.43.2](https://github.com/ahstn/oceans-llm/compare/v0.43.1...v0.43.2) - 2026-10-21

### :bug: Bug fixes
- *(anthropic)* Preserve Messages thinking controls and gate compatibility by @ahstn in [#564](https://github.com/ahstn/oceans-llm/pull/564)

## [0.43.1](https://github.com/ahstn/oceans-llm/compare/v0.43.0...v0.43.1) - 2026-10-20

### :bug: Bug fixes
- *(providers)* Align Claude 5.x thinking and tool_choice handling with upstream by @ahstn in [#559](https://github.com/ahstn/oceans-llm/pull/559)

### Changed
- *(deps)* Bump unicode-normalization from 0.1.25 to 0.1.26 by @dependabot[bot] in [#557](https://github.com/ahstn/oceans-llm/pull/557)
- *(deps-dev)* Bump the testing group across 1 directory with 2 updates by @dependabot[bot] in [#556](https://github.com/ahstn/oceans-llm/pull/556)
- *(deps-dev)* Bump the review-agent-tooling group in /actions/review-agent with 2 updates by @dependabot[bot] in [#555](https://github.com/ahstn/oceans-llm/pull/555)
- *(deps)* Bump the pi group in /actions/review-agent with 5 updates by @dependabot[bot] in [#554](https://github.com/ahstn/oceans-llm/pull/554)
- *(deps)* Bump shadcn from 4.21.5 to 4.22.0 in /crates/admin-ui/web in the ui-components-and-assets group across 1 directory by @dependabot[bot] in [#553](https://github.com/ahstn/oceans-llm/pull/553)

## [0.43.0](https://github.com/ahstn/oceans-llm/compare/v0.42.0...v0.43.0) - 2026-10-20

### :rocket: New features
- *(mcp)* Make server disable reversible and explain failed discovery once by @ahstn in [#531](https://github.com/ahstn/oceans-llm/pull/531)
- *(admin-ui)* Apply the numbers-and-time rule to admin tables by @ahstn in [#526](https://github.com/ahstn/oceans-llm/pull/526)
- *(admin-ui)* Adopt the Reef, Lilac and Tokyo Night design system by @ahstn in [#515](https://github.com/ahstn/oceans-llm/pull/515)

### :bug: Bug fixes
- *(mcp-oauth)* Tolerate the issuer's trailing slash only at the end of its path by @ahstn in [#550](https://github.com/ahstn/oceans-llm/pull/550)
- *(admin-ui)* Tick chart axes once per UTC day and label tooltips in UTC by @ahstn in [#532](https://github.com/ahstn/oceans-llm/pull/532)

### Changed
- *(admin-ui)* Split TeamsPage into focused components and hooks by @ahstn in [#519](https://github.com/ahstn/oceans-llm/pull/519)
- *(admin-ui)* Split UsersPage into focused components and hooks by @ahstn in [#517](https://github.com/ahstn/oceans-llm/pull/517)
- *(admin-ui)* Share the admin table header and detail-dialog section nav by @ahstn in [#536](https://github.com/ahstn/oceans-llm/pull/536)

## [0.42.0](https://github.com/ahstn/oceans-llm/compare/v0.41.0...v0.42.0) - 2026-10-18

### :rocket: New features
- *(gateway)* Count tool and MCP calls from one parser across every API format by @ahstn in [#544](https://github.com/ahstn/oceans-llm/pull/544)

### :bug: Bug fixes
- *(config)* Use the Bedrock Runtime model ID for the local gpt-oss-120b route by @ahstn in [#543](https://github.com/ahstn/oceans-llm/pull/543)
- *(providers)* Translate Anthropic Messages tools for Copilot chat-completions routes by @ahstn in [#542](https://github.com/ahstn/oceans-llm/pull/542)
- *(providers)* Translate Anthropic tool history for openai_compat Messages routes by @ahstn in [#541](https://github.com/ahstn/oceans-llm/pull/541)
- *(verify)* Never adopt or signal another checkout's stack listeners by @ahstn in [#545](https://github.com/ahstn/oceans-llm/pull/545)
- *(mcp)* Address MCP gateway epic review findings by @ahstn in [#538](https://github.com/ahstn/oceans-llm/pull/538)
- Address pre-release review findings in MCP, OAuth and rate limits by @ahstn in [#549](https://github.com/ahstn/oceans-llm/pull/549)

### Changed
- *(gateway)* Group users by team once when building admin team views by @ahstn in [#540](https://github.com/ahstn/oceans-llm/pull/540)
- *(mcp)* Run every governed MCP call through one pipeline by @ahstn in [#539](https://github.com/ahstn/oceans-llm/pull/539)
- *(overview)* Add MCP gateway features section by @ahstn in [#548](https://github.com/ahstn/oceans-llm/pull/548)

## [0.41.0](https://github.com/ahstn/oceans-llm/compare/v0.40.0...v0.41.0) - 2026-10-18

### :rocket: New features
- *(gateway)* Support MCP-spec OAuth authorization for MCP clients by @ahstn in [#508](https://github.com/ahstn/oceans-llm/pull/508)
- *(gateway)* Let users disconnect authorized MCP clients and clean up unused ones by @ahstn in [#509](https://github.com/ahstn/oceans-llm/pull/509)
- *(gateway)* Scope API keys to capabilities and MCP servers by @ahstn in [#528](https://github.com/ahstn/oceans-llm/pull/528)
- *(gateway)* Add SSRF-safe outbound fetch, Client ID Metadata Documents, and OAuth CORS by @ahstn in [#523](https://github.com/ahstn/oceans-llm/pull/523)
- *(mcp)* Version tool definitions and require approval for changed tools by @ahstn in [#530](https://github.com/ahstn/oceans-llm/pull/530)
- *(mcp)* Add tag-based tool grants and admin annotation overrides by @ahstn in [#529](https://github.com/ahstn/oceans-llm/pull/529)
- *(mcp)* Delegate MCP server ownership to team owners and admins by @ahstn in [#527](https://github.com/ahstn/oceans-llm/pull/527)

### :bug: Bug fixes
- *(admin-ui)* Redirect the bare /admin path to /admin/ in the gateway by @ahstn in [#518](https://github.com/ahstn/oceans-llm/pull/518)
- *(admin-ui)* Keep Tailwind from scanning AGENTS.md for class candidates by @ahstn in [#533](https://github.com/ahstn/oceans-llm/pull/533)
- *(admin-ui)* Clear TypeScript errors and type-check the admin UI in CI by @ahstn in [#535](https://github.com/ahstn/oceans-llm/pull/535)
- *(pricing)* End the vendored pricing catalog snapshot with a newline by @ahstn in [#537](https://github.com/ahstn/oceans-llm/pull/537)

### Changed
- *(deps)* Bump ipnet from 2.12.1 to 2.12.2 by @dependabot[bot] in [#510](https://github.com/ahstn/oceans-llm/pull/510)
- *(deps-dev)* Bump playwright from 1.63.0 to 1.64.0 in /crates/admin-ui/web in the testing group across 1 directory by @dependabot[bot] in [#504](https://github.com/ahstn/oceans-llm/pull/504)
- *(deps)* Bump millionco/react-doctor from 2.2.9 to 2.4.0 by @dependabot[bot] in [#503](https://github.com/ahstn/oceans-llm/pull/503)
- *(deps)* Bump jdx/mise-action from 5.1.1 to 5.1.2 by @dependabot[bot] in [#501](https://github.com/ahstn/oceans-llm/pull/501)
- *(deps-dev)* Bump @types/node from 25.9.7 to 25.9.9 in /crates/admin-ui/web in the build-tools group across 1 directory by @dependabot[bot] in [#502](https://github.com/ahstn/oceans-llm/pull/502)
- *(deps)* Bump serde_json from 1.0.151 to 1.0.154 in the serialization-and-config group across 1 directory by @dependabot[bot] in [#432](https://github.com/ahstn/oceans-llm/pull/432)
- *(deps)* Bump the review-agent-tooling group across 1 directory with 7 updates by @dependabot[bot] in [#474](https://github.com/ahstn/oceans-llm/pull/474)
- *(repo)* Strip agent Co-Authored-By trailers from commit messages by @ahstn in [#522](https://github.com/ahstn/oceans-llm/pull/522)
- *(deps)* Bump the ui-components-and-assets group across 2 directories with 2 updates by @dependabot[bot] in [#525](https://github.com/ahstn/oceans-llm/pull/525)

## [0.40.0] - 2026-10-16
### :rocket: New features
- *(gateway)* Record request metrics for the Decisions API by @ahstn in [#482](https://github.com/ahstn/oceans-llm/pull/482)
- *(gateway)* Add Messages count_tokens and unversioned inference aliases by @ahstn in [#475](https://github.com/ahstn/oceans-llm/pull/475)
- *(store)* Extend audit_logs into the admin audit trail by @ahstn
- *(service)* Add the AdminAudit boundary for control-plane changes by @ahstn
- *(admin)* Audit admin mutations and add the audit log API by @ahstn
- *(admin-ui)* Add the Audit Log page under Observability by @ahstn
- *(gateway)* Record request metrics for embeddings by @ahstn in [#489](https://github.com/ahstn/oceans-llm/pull/489)
- *(mcp)* Support generic upstream OAuth via discovery and dynamic client registration by @ahstn in [#496](https://github.com/ahstn/oceans-llm/pull/496)
- *(audit)* Add a single-entry endpoint and redact credential user agents by @ahstn
- *(gateway)* Enforce rate limits and quotas on inference and MCP traffic by @ahstn in [#506](https://github.com/ahstn/oceans-llm/pull/506)
- *(audit)* Record rate-limit policy changes by @ahstn
- *(admin)* Record audit logs for admin control-plane mutations by @ahstn in [#507](https://github.com/ahstn/oceans-llm/pull/507)

### :bug: Bug fixes
- *(gateway)* Bound debug Decisions metric samples and defer coverage docs by @ahstn
- *(config)* Use a valid Bedrock ID for the claude-sonnet-4.6 seed by @ahstn
- *(gateway)* Guard and sanitize Messages token counts by @ahstn
- *(gateway)* Normalize count max_tokens and return Anthropic errors for bad JSON by @ahstn
- *(gateway)* Bound in-flight Messages token counts per API key by @ahstn
- *(gateway)* Drop all sampling controls and honour budget aliases in counts by @ahstn
- *(bedrock)* Count inference-profile ARNs against their foundation model by @ahstn
- *(gateway)* Drop parallel_tool_calls and response_format from counts by @ahstn
- *(admin-ui)* Label API and MCP target types with their acronyms by @ahstn
- *(audit)* Keep API key display prefixes and label logout entries by @ahstn
- *(pricing)* Fall back to @default ids for Vertex Anthropic catalog lookups by @ahstn in [#490](https://github.com/ahstn/oceans-llm/pull/490)
- *(admin-ui)* Validate the OAuth discovery server function input by @ahstn
- *(audit)* Sign the browser address instead of trusting X-Forwarded-For by @ahstn
- *(audit)* Record partial multi-step identity changes and SSO invite redemption by @ahstn
- *(audit)* Round lower time bounds up, target revoked grants, show acting key by @ahstn
- *(audit)* Reject extreme client-IP timestamps without overflowing by @ahstn
- *(audit)* Keep only settings_json key names in Review Agent summaries by @ahstn
- *(audit)* Redact and cap target labels by @ahstn
- *(audit)* Strip credentials from MCP auth config URLs by @ahstn
- *(audit)* Record partial API key changes and JIT provisioning by @ahstn
- *(audit)* Bound request IDs in audit metadata by @ahstn
- *(audit)* Never sign client IPs with the public development secret by @ahstn
- *(audit)* Redact actor labels, tag values and provider tokens by @ahstn
- *(audit)* Record partial invited SSO activations by @ahstn
- *(admin-ui)* Gate the Audit Log page on the platform-admin role alone by @ahstn
- *(audit)* Record partial pricing and discovery refreshes by @ahstn
- *(audit)* Rename team.member_transferred to user.team_transferred by @ahstn
- *(audit)* Record partial invite regeneration and sanitize binding secret refs by @ahstn
- *(audit)* Judge tag keys without the safe-suffix allowance by @ahstn
- *(audit)* Record partial activation of already-linked invited SSO users by @ahstn
- *(audit)* Redact URL path tokens, embedded auth schemes and token tag keys by @ahstn
- *(audit)* Record nothing for no-op revokes, disables and deletes by @ahstn
- *(admin-ui)* Send page-less platform admins to their profile by @ahstn
- *(audit)* Redact long alphabetic URL path tokens by @ahstn
- *(audit)* Classify credential binding upserts by whether the ID exists by @ahstn
- *(audit)* Decode URL path segments before checking for tokens by @ahstn
- *(audit)* Skip no-op changes and keep outcome on truncated metadata by @ahstn
- *(audit)* Skip entries for no-op invite revokes and repository status by @ahstn
- *(audit)* Redact URL userinfo in free text and numeric path tokens by @ahstn
- *(audit)* Redact secret-named assignments and short encoded auth values by @ahstn
- *(gateway)* Address rate-limit review findings by @ahstn
- *(admin-ui)* Validate rate-limit server function input by @ahstn
- *(gateway)* Charge tokens before responding and count chat 429s by @ahstn
- *(gateway)* Close remaining rate-limit accounting gaps by @ahstn
- *(gateway)* Charge tokens on ledger failure and bound policy counts by @ahstn
- *(gateway)* Keep token charges and MCP 503s through cancellation by @ahstn
- *(gateway)* Harden rate-limit counter keys and policy loading by @ahstn
- *(gateway)* Charge partial usage on failed chat and messages calls by @ahstn
- *(gateway)* Await token charges and scope pending waits per counter by @ahstn
- *(gateway)* Drain counter purges and reject config name collisions by @ahstn
- *(store)* Index enabled rate limit policies by @ahstn
- *(gateway)* Lock absent previous windows and label limit errors by @ahstn
- *(gateway)* Charge detached tokens from the pending snapshot by @ahstn
- *(audit)* Resolve audit IPs through configured trusted proxies by @ahstn
- *(admin-ui)* Resolve trusted proxies before signing the client IP by @ahstn
- *(audit)* Trim spaces before a secret assignment's name by @ahstn
- *(audit)* Record one entry when concurrent logouts revoke a session by @ahstn
- *(audit)* Check percent-decoded text for credentials by @ahstn
- *(audit)* Record PATCH status changes as repository transitions by @ahstn
- *(audit)* Redact quoted secret assignments by @ahstn
- *(audit)* Record the bounded team summary on team creation by @ahstn
- *(audit)* Skip repeated MCP disables and lost member-removal races by @ahstn
- *(audit)* Keep legacy API-key actors when migrating audit_logs by @ahstn
- *(audit)* Decide MCP server disable transitions in the store update by @ahstn
- *(audit)* Take credential binding create or replace from the upsert by @ahstn
- *(audit)* Strip a closing quote before a secret assignment's name by @ahstn
- *(audit)* Decide review agent repository transitions in the store update by @ahstn
- *(audit)* Look through nested percent-encoding for credentials by @ahstn
- *(identity)* Claim a password invitation before redeeming it by @ahstn
- *(audit)* Skip entries for unchanged service-account saves by @ahstn
- *(identity)* Redeem a password invitation in one transaction by @ahstn
- *(audit)* Redact and cap target ids by @ahstn
- *(audit)* Record MCP grants only when the grant is new by @ahstn
- *(audit)* Skip entries for unchanged user, team and budget saves by @ahstn
- *(audit)* Catch camelCase secret names and multiply-encoded path tokens by @ahstn
- *(audit)* Record SSO invite activation only for the request that activates by @ahstn
- *(audit)* Check that each event's action belongs to its target type by @ahstn
- *(audit)* Skip entries for unchanged API key, tool set and repository saves by @ahstn
- *(audit)* Make user reactivation a conditional status transition by @ahstn
- *(audit)* Target the grant the revoke actually changed by @ahstn
- *(audit)* Skip entries for unchanged MCP server and tool set saves by @ahstn
- *(audit)* Decide unchanged budget saves in the store by @ahstn
- *(identity)* Guard user deactivation in the status update by @ahstn
- *(audit)* Redact provider tokens with the guardrail secret rules by @ahstn
- *(audit)* Scrub reserved metadata kept after truncation by @ahstn
- *(audit)* Take the created grant from the upsert's own row by @ahstn
- *(audit)* Return the budget row the save wrote by @ahstn
- *(audit)* Convert legacy audit timestamps to milliseconds by @ahstn
- *(audit)* Return the repository row the status transition wrote by @ahstn
- *(audit)* Return the credential binding the upsert wrote by @ahstn
- *(identity)* Fail a team transfer that a concurrent transfer beat by @ahstn
- *(audit)* Check audit actions against the canonical lists in every build by @ahstn
- *(audit)* Keep legacy non-UUID API key actors readable by @ahstn
- *(audit)* Record the budget settings the deactivation turned off by @ahstn
- *(audit)* Record what a credential binding revoke removed by @ahstn
- *(audit)* Record the rate-limit policy the delete removed by @ahstn
- *(audit)* Show the budget owner in budget.set summaries by @ahstn
- *(audit)* Label API key secret reveal entries by @ahstn
- *(audit)* Record the credential binding a replacement overwrote by @ahstn
- *(audit)* Skip onboarding resets that changed nothing by @ahstn
- *(audit)* Snapshot the OAuth binding a reconnect or disconnect replaced by @ahstn
- *(audit)* Label tool set membership replacements with the tool set key by @ahstn
- *(audit)* Record the role a team member removal actually removed by @ahstn
- *(audit)* Record the budget a manual save actually overwrote by @ahstn
- *(audit)* Decide update no-ops in the store write by @ahstn
- *(audit)* Run audit-path libSQL transactions on their own connection by @ahstn
- *(audit)* Read update results inside the write transaction by @ahstn
- *(audit)* Record the role a team transfer actually moved by @ahstn
- *(audit)* Label service account disables from the disabled row by @ahstn
- *(audit)* Keep the budget owner in deactivation entries by @ahstn
- *(audit)* Write libSQL audit entries on their own connection by @ahstn
- *(audit)* Redact request headers before capping their length by @ahstn
- *(audit)* Return the tool set row the create inserted by @ahstn
- *(audit)* Stop recording repository archival as a reactivation by @ahstn
- *(audit)* Snapshot created resources from the insert by @ahstn
- *(audit)* Return the MCP server row the disable wrote by @ahstn
- *(audit)* Record the repository status a status change replaced by @ahstn
- *(audit)* Record the user status a deactivation replaced by @ahstn
- *(audit)* Mark onboarding reset progress only after a write lands by @ahstn
- *(admin-ui)* Forward the request ID to the gateway by @ahstn
- *(admin-ui)* Label user actors without claiming a session by @ahstn
- *(gateway)* Let audit mode release uninspectable inference streams by @ahstn
- *(gateway)* Persist MCP audit release decisions in the background by @ahstn
- *(gateway)* Guard each terminal tool-call snapshot under its own name by @ahstn
- *(gateway)* Treat a failed MCP result body as an upstream error by @ahstn
- *(gateway)* Rewrite each terminal tool-call snapshot in its own shape by @ahstn
- *(gateway)* Release uninspectable MCP results in audit mode by @ahstn in [#511](https://github.com/ahstn/oceans-llm/pull/511)
- *(store)* Wait for the libsql write lock without blocking a worker by @ahstn
- *(store)* Retry shared-cache lock errors when beginning a transaction by @ahstn
- *(store)* Keep shared-cache readers from locking out transaction writes by @ahstn
- *(store)* Run each libsql transaction on its own connection by @ahstn in [#514](https://github.com/ahstn/oceans-llm/pull/514)
- *(audit)* Redact any auth scheme value in request headers by @ahstn
- *(audit)* Build the API key update result from this update's grants by @ahstn
- *(audit)* Recheck an API key's status under the access lock by @ahstn
- *(audit)* Mark progress inside the team admin and sign-in syncs by @ahstn
- *(audit)* Decide onboarding reset changes from the status write by @ahstn
- *(audit)* Show a revoked credential binding as it was before the revoke by @ahstn
- *(guardrails)* Keep snapshot tool names separate and hash the overflow chunk by @ahstn
- *(guardrails)* Rewrite each stream snapshot in its own argument encoding by @ahstn
- *(guardrails)* Cache stream tool-call evaluations per call by @ahstn
- *(guardrails)* Rewrite added output items that carry the whole call by @ahstn
- *(guardrails)* Share one evaluation cache across a call's id and call_id by @ahstn
- *(guardrails)* Record deny decisions for uninspectable streams by @ahstn
- *(guardrails)* Record deny decisions for uninspectable MCP results by @ahstn
- *(guardrails)* Hash the chunk that overflows an MCP result buffer by @ahstn
- *(guardrails)* Stop false denials on streamed tool calls and in audit mode by @ahstn in [#512](https://github.com/ahstn/oceans-llm/pull/512)

### Changed
- Merge remote-tracking branch 'origin/main' into claude/trusting-visvesvaraya-a7c6d7 by @ahstn
- *(verify)* Keep token counts out of request-log steps by @ahstn
- *(audit)* Record the admin audit log ADR and operator docs by @ahstn
- *(verify)* Match the audit-log recipe to the driven steps by @ahstn
- *(gateway)* Read the embeddings model without converting the payload by @ahstn
- *(pricing)* Resolve Vertex Anthropic @default fallback in one query by @ahstn
- *(verify)* Move live canaries to deepseek-v4.1-flash and Haiku 5.5 by @ahstn in [#492](https://github.com/ahstn/oceans-llm/pull/492)
- *(verify)* Address guardrails recipe review by @ahstn
- *(verify)* Match guardrail decision IDs through the detail sheet by @ahstn
- *(verify)* Describe guardrail filter steps as reloads by @ahstn
- *(verify)* Match the guardrails recipe to the current decision view by @ahstn in [#494](https://github.com/ahstn/oceans-llm/pull/494)
- *(deps)* Bump @tanstack/react-query-devtools in /crates/admin-ui/web by @dependabot[bot]
- *(deps)* Bump @tanstack/react-query-devtools from 5.103.1 to 5.104.2 in /crates/admin-ui/web by @ahstn in [#483](https://github.com/ahstn/oceans-llm/pull/483)
- *(deps)* Bump @tanstack/react-virtual in /crates/admin-ui/web by @dependabot[bot]
- *(deps)* Bump @tanstack/react-virtual from 3.14.13 to 3.14.19 in /crates/admin-ui/web by @ahstn in [#485](https://github.com/ahstn/oceans-llm/pull/485)
- *(deps)* Bump shadcn from 4.21.0 to 4.21.4 in /crates/admin-ui/web by @ahstn in [#487](https://github.com/ahstn/oceans-llm/pull/487)
- *(deps-dev)* Bump oxlint in /crates/admin-ui/web by @dependabot[bot]
- *(deps-dev)* Bump oxlint from 1.83.0 to 1.88.0 in /crates/admin-ui/web by @ahstn in [#486](https://github.com/ahstn/oceans-llm/pull/486)
- *(deps)* Bump uuid by @dependabot[bot]
- *(deps)* Bump uuid from 1.27.0 to 1.28.0 in the utilities group across 1 directory by @ahstn in [#435](https://github.com/ahstn/oceans-llm/pull/435)
- *(deps-dev)* Bump postcss in /crates/admin-ui/web by @dependabot[bot]
- *(deps-dev)* Bump postcss from 8.5.28 to 8.5.30 in /crates/admin-ui/web by @ahstn in [#484](https://github.com/ahstn/oceans-llm/pull/484)
- *(deps)* Bump tokio from 1.53.2 to 1.53.3 in the async-runtime group by @ahstn in [#488](https://github.com/ahstn/oceans-llm/pull/488)
- *(deps)* Group admin UI dependency updates by @ahstn in [#495](https://github.com/ahstn/oceans-llm/pull/495)
- *(mcp)* Document generic upstream OAuth and static credential placement by @ahstn
- Merge origin/main into claude/admin-audit-log by @ahstn
- *(audit)* Describe signed client addresses and partial outcomes by @ahstn
- *(store)* Build the audit list query from the filters in use by @ahstn
- *(audit)* State that load balancers are recorded until trusted proxies land by @ahstn
- *(store)* Index actor-plus-action and target-ID-only audit filters by @ahstn
- *(audit)* Note label redaction and combined-filter indexes by @ahstn
- *(audit)* Document label and tag redaction and the signing-key fallback by @ahstn
- *(store)* Index target-type-only audit filters by @ahstn
- *(audit)* Document the transfer action, type index and page access by @ahstn
- *(audit)* Document the detail endpoint and new redaction rules by @ahstn
- *(audit)* Keep the ADR out of admin docs and scope the local IP proof by @ahstn
- *(audit)* Describe path-token and embedded-scheme redaction by @ahstn
- Merge remote-tracking branch 'origin/main' into claude/gateway-rate-limits by @ahstn
- *(admin-ui)* Build rate-limit key options in one pass by @ahstn
- *(gateway)* Note that aggregate MCP catalog reads are not rate limited by @ahstn
- *(verify)* Route audit event producers to the audit-log proof by @ahstn
- *(client-ip)* Move the client IP contract into its own crate by @ahstn
- *(admin-ui)* Move shared filter and panel primitives out of guardrails by @ahstn
- *(audit)* Look up one tool set for the update's before summary by @ahstn
- *(store)* Backfill legacy audit rows in one pass by @ahstn
- *(audit)* Make audit actions a closed type by @ahstn
- *(audit)* Index an actor's entries by target type by @ahstn
- *(verify)* Route the E2E MCP server seed script as packaging-only by @ahstn
- *(adr)* Record audit-mode semantics as an amendment by @ahstn
- *(adr)* Record that libsql transactions use their own connections by @ahstn
- *(store)* Share libsql connection setup between helpers by @ahstn
- Merge remote-tracking branch 'origin/main' into claude/admin-audit-log by @ahstn
- *(guardrails)* Evaluate each streamed tool call once by @ahstn
- *(guardrails)* Build stream-release decisions in gateway-guardrails by @ahstn
- Merge remote-tracking branch 'origin/main' into claude/oceans-gateway-streaming-bug-b29b64 by @ahstn
- *(guardrails)* Type the reason for uninspected-content decisions by @ahstn




## [0.39.0] - 2026-10-14
### :rocket: New features
- *(mcp)* Keep tool annotations, title and output schema by @ahstn
- *(mcp)* Return a connect URL for missing or expired MCP credentials by @ahstn
- *(mcp)* Govern direct proxy methods, keep tool metadata, and link credential errors to the connect page by @ahstn in [#464](https://github.com/ahstn/oceans-llm/pull/464)
- *(budgets)* [**breaking**] Return 422 instead of 429 when a budget is exhausted by @ahstn in [#473](https://github.com/ahstn/oceans-llm/pull/473)
- *(gateway)* Accept OpenAI Decisions requests and add /v1/systemone by @ahstn in [#476](https://github.com/ahstn/oceans-llm/pull/476)

### :bug: Bug fixes
- *(mise)* Keep smoke logs when the gateway exits and drop the stale rust lock entry by @ahstn
- *(store)* Wait for the smoke gateway to exit before the task returns by @ahstn
- *(verify-skill)* Match renamed Agent Skills heading and sidebar link by @ahstn in [#461](https://github.com/ahstn/oceans-llm/pull/461)
- *(verify-skill)* Launch Skills proof with unregistered RustFS daemon by @ahstn
- *(verify-skill)* Retry Upload skill click until the namespace dialog opens by @ahstn
- *(verify-skill)* Resolve the mise binary instead of its shell function by @ahstn
- *(verify-skill)* Stabilise Skills upload click and stop runaway cleanup by @ahstn in [#463](https://github.com/ahstn/oceans-llm/pull/463)
- *(verify-skill)* Launch Skills proof with an unregistered RustFS daemon by @ahstn in [#466](https://github.com/ahstn/oceans-llm/pull/466)
- *(mcp)* Govern non-tool methods on the per-server proxy by @ahstn
- *(mcp)* Address review findings on governed methods, tool metadata and connect links by @ahstn
- *(mcp)* Forward only the client notifications MCP defines by @ahstn
- *(mcp)* Reject GET and DELETE bodies on the direct proxy by @ahstn
- *(mcp)* Reconnect stale OAuth bindings from connect links and show closed-world tools by @ahstn
- *(mcp)* Negotiate 2025-06-18 for discovery and fall back to annotations.title by @ahstn
- *(mcp)* Stop advertising tasks the direct proxy cannot complete by @ahstn
- *(admin-ui)* Show a Non-destructive badge for explicit destructiveHint false by @ahstn
- *(mcp)* Omit the id when denying an ungranted notification by @ahstn
- *(mcp)* Echo the request id when rejecting an invalid tools/call by @ahstn
- *(gateway)* Address Decisions review findings by @ahstn
- *(decisions)* Tighten upstream answer checks and accept empty input lists by @ahstn
- *(gateway)* Keep the requested stream flag on pre-provider failure rows by @ahstn
- *(verify)* Normalize the expected MCP endpoint like the gateway by @ahstn
- *(verify)* Read MCP aliases from launch, scope driver retries, derive gateway URL by @ahstn in [#480](https://github.com/ahstn/oceans-llm/pull/480)
- *(gateway)* Log hard-budget rejections as request-log summary rows by @ahstn in [#481](https://github.com/ahstn/oceans-llm/pull/481)
- *(decisions)* Reject repeated probability entries and document decisions_api by @ahstn

### Changed
- *(mise)* Move project tasks into monorepo config roots by @ahstn in [#437](https://github.com/ahstn/oceans-llm/pull/437)
- Replace README logo with ocean wave banner by @ahstn in [#460](https://github.com/ahstn/oceans-llm/pull/460)
- Merge remote-tracking branch 'origin/main' into claude/clever-knuth-d98a29 by @ahstn
- Merge remote-tracking branch 'origin/main' into claude/strange-cannon-27543c by @ahstn
- *(verify)* Describe chip-based request log filters by @ahstn in [#465](https://github.com/ahstn/oceans-llm/pull/465)
- *(admin-ui)* Split MCP invocation filters and table out of the page by @ahstn
- *(mcp)* Skip tool metadata on authorization paths and check server grants with EXISTS by @ahstn
- *(budgets)* Address review on budget status ADR and docs by @ahstn
- *(budgets)* Qualify remaining retry claims to the tested SDK defaults by @ahstn
- Merge branch 'main' of github.com:ahstn/oceans-llm into claude/exciting-jepsen-9b6f89 by @ahstn
- Merge remote-tracking branch 'origin/main' into claude/charming-darwin-800190 by @ahstn
- *(skills)* Update shadcn skill by @ahstn
- *(version)* V0.39.0 by @ahstn




## [0.38.0] - 2026-10-13
### :rocket: New features
- *(verify-skill)* Shared proof envelope with verdict-checking evidence and PR report by @ahstn
- *(admin-ui)* Reorder agent extensions and rename skills to agent skills by @ahstn
- *(admin-ui)* Group agent extensions in the sidebar by @ahstn in [#419](https://github.com/ahstn/oceans-llm/pull/419)
- *(verify-skill)* Route main's new pages and add Profile and Agent Plugins recipes by @claude
- *(verify-skill)* Add diff-driven plan command, portability fixes, and refreshed feature map by @ahstn in [#399](https://github.com/ahstn/oceans-llm/pull/399)
- *(admin-ui)* Add guardrails page design candidates by @claude
- *(admin-ui)* Adopt Pulse guardrails layout with a YAML config drafter by @claude
- *(admin-ui)* Add guardrail settings mocks by @claude
- *(admin-ui)* Redesign guardrails page and add settings mocks by @ahstn in [#425](https://github.com/ahstn/oceans-llm/pull/425)
- *(admin-ui)* Promote area cards to a Guardrail Settings page by @claude
- *(guardrails)* Redact secrets from prompts and request logs by @ahstn in [#391](https://github.com/ahstn/oceans-llm/pull/391)
- *(spend-controls)* Add temporary budget increases by @ahstn in [#428](https://github.com/ahstn/oceans-llm/pull/428)

### :bug: Bug fixes
- *(verify-skill)* Check every target when evidence mixes legacy and envelope proofs by @claude
- *(verify-skill)* Address Codex review on the main merge by @claude
- *(verify-skill)* Action #399 proof review findings by @claude
- *(verify-skill)* Plan both sides of renames and correct two recipes by @claude
- *(verify-skill)* Close remaining proof-freshness gaps by @claude
- *(verify-skill)* Plan the live canary for gateway.yaml and keep record manual-only by @claude
- *(verify-skill)* Refuse launch with an external GATEWAY_CONFIG by @claude
- *(verify-skill)* Reject unknown report args and widen two routes by @claude
- *(guardrails)* Tighten secret redaction coverage from review by @ahstn
- *(guardrails)* Scan media-shaped fields unless they hold base64 by @ahstn
- *(guardrails)* Catch escaped tokens and default-tier password assignments by @claude
- *(guardrails)* Address Codex review on escaped tabs and GitHub tokens by @claude
- *(guardrails)* Redact secrets in JSON object keys by @claude
- *(admin-ui)* Clarify guardrail YAML excerpts, page-local metrics and payload storage by @claude
- *(admin-ui)* Quote YAML list values in guardrail config drafts by @claude
- *(admin-ui)* Tighten guardrail drafter output and status labels by @claude
- *(batches)* Persist redacted batch requests before failure paths by @ahstn
- *(admin-ui)* Add an evaluator filter field and drop page-local sorting by @claude
- *(mcp)* Log MCP invocations through the configured payload policy by @claude
- *(guardrails)* Stop secret-assignment matching tokenizer-style names; detect Slack workflow tokens by @claude
- *(guardrails)* Redact Decisions requests and keep explicit overrides by @claude
- *(guardrails)* Show the filterable evaluator id and correct ADR wording by @claude
- *(guardrails)* Redact quoted, JSON-field and Slack rotating secrets by @claude
- *(guardrails)* Close JWT, data-URI, undo and log-metadata gaps by @claude
- *(batches)* Redact requests of batches cancelled while queued by @claude
- *(guardrails)* Retryable batch redaction and narrower placeholders by @claude
- *(guardrails)* Match whole placeholder shapes and speed up queued-batch cancel by @claude
- *(guardrails)* Validate media descriptors, scope EXAMPLE to AWS, redact stale submissions by @claude
- *(guardrails)* JSON unicode escapes, %NAME% shape, keep stream-buffer overrides in YAML by @claude
- *(guardrails)* Anchor placeholder shapes, require a media type for base64 data by @claude
- *(guardrails)* Tighter b64_json skip, closer terminators, private-key spellings, doc fixes by @claude
- *(guardrails)* Anchor own placeholders, defer batch decision writes, accept ) by @claude
- *(admin-ui)* Unpin page-made override fields that match a new default by @claude
- *(guardrails)* Bound assignment names on the left, require image signatures for b64_json by @claude
- *(guardrails)* Resume assignment scans at the secret, keep array field names, store transforms after submit by @claude
- *(guardrails)* Scan data-URI headers, keep field names through nested arrays, match acronym-cased names, write redaction decisions in the background by @claude
- *(guardrails)* Free the redacted batch copy before submitting, match escaped-slash URIs, keep pack order by @claude
- *(admin-ui)* Flatten guardrail page cards and drop effective policies panel by @ahstn
- *(guardrails)* Stop background decision writes after a stall, lock dashboard filters while navigating by @ahstn
- *(guardrails)* Require a provider media envelope, stop writes on store errors, lock text filters by @ahstn
- *(admin-ui)* Pass SSR redirects through the admin UI proxy by @ahstn
- *(verify-skill)* Match models pager and token-based harness icon fill by @ahstn
- *(admin-ui)* Proxy the admin base path with a trailing slash by @ahstn
- *(admin-ui)* Pass SSR redirects through the proxy and update verify drivers by @ahstn in [#429](https://github.com/ahstn/oceans-llm/pull/429)
- *(spend-controls)* Address PR review findings by @ahstn
- *(gateway-store)* Serialize concurrent Postgres budget increase creates by @ahstn
- *(spend-controls)* Make budget increases race-safe and non-retroactive by @ahstn
- *(spend-controls)* Revalidate budget settings under the increase lock by @ahstn
- *(spend-controls)* Include hard_limit in the increase basis check by @ahstn
- *(spend-controls)* Reject out-of-order increases and show increases on the profile meter by @ahstn
- *(review-agent)* Harden advisory status reporting and broker cleanup by @ahstn
- *(review-agent)* Scope advisory check to its PR and keep ADR history by @ahstn

### Changed
- Merge origin/main into claude/verify-skill-portability-map by @claude
- *(verify-skill)* Match sign-in landing and Connections navigation to main by @claude
- *(deps)* Bump jdx/mise-action from 5.0.0 to 5.1.1 by @ahstn in [#420](https://github.com/ahstn/oceans-llm/pull/420)
- *(deps)* Bump uuid by @dependabot[bot]
- *(deps)* Bump uuid from 1.26.1 to 1.27.0 in the utilities group across 1 directory by @ahstn in [#417](https://github.com/ahstn/oceans-llm/pull/417)
- *(deps)* Bump tokio by @dependabot[bot]
- *(deps)* Bump tokio from 1.53.1 to 1.53.2 in the async-runtime group across 1 directory by @ahstn in [#416](https://github.com/ahstn/oceans-llm/pull/416)
- Merge remote-tracking branch 'origin/main' into claude/verify-skill-portability-map by @claude
- *(deps)* Bump rustls from 0.23.43 to 0.23.45 by @ahstn in [#423](https://github.com/ahstn/oceans-llm/pull/423)
- *(deps-dev)* Bump source-map-js from 1.2.1 to 1.2.2 in /docs by @ahstn in [#421](https://github.com/ahstn/oceans-llm/pull/421)
- *(deps)* Bump @vue/server-renderer and vue in /docs by @ahstn in [#422](https://github.com/ahstn/oceans-llm/pull/422)
- *(mcp)* Explain personas and client harnesses with diagram by @ahstn in [#427](https://github.com/ahstn/oceans-llm/pull/427)
- Merge origin/main into codex/ci-cli-release-binaries by @ahstn
- Merge remote-tracking branch 'origin/main' into claude/api-token-redaction-048dfc by @claude
- *(admin-ui)* Address React Doctor findings in guardrails UI by @claude
- *(config)* Enable audit-mode guardrails by default in shipped configs by @ahstn
- *(verify-skill)* Note that /admin/ now redirects to sign-in by @ahstn
- *(spend-controls)* Clarify increase supersession and conflict wording by @ahstn
- *(spend-controls)* Skip increase lookups while spend is under the base budget by @ahstn
- *(admin-ui)* Move formatIncreaseLastDay into lib/format by @ahstn
- *(version)* V0.38.0 by @ahstn





### New Contributors
- @claude made their first contribution
## [0.37.0] - 2026-10-05
### :rocket: New features
- *(cli)* Add self-service Copilot token setup by @ahstn in [#413](https://github.com/ahstn/oceans-llm/pull/413)
- *(admin-ui)* Add cost, cache hits, tool usage and filters to request logs by @ahstn in [#414](https://github.com/ahstn/oceans-llm/pull/414)

### :bug: Bug fixes
- *(config)* Redact invalid UTF-8 environment values by @ahstn in [#412](https://github.com/ahstn/oceans-llm/pull/412)
- *(gateway)* Record payload policy on demo seed history logs by @ahstn
- *(admin-ui)* Merge request-log filter patches into the latest URL search by @ahstn
- *(gateway)* Count distinct tools and skip ambiguous usage on request logs by @ahstn

### Changed
- *(gateway)* Move request log handlers into an observability submodule by @ahstn
- *(version)* V0.37.0 by @ahstn




## [0.36.0] - 2026-10-04
### :rocket: New features
- *(models)* Add sourced benchmark scores by @ahstn
- *(models)* Add Artificial Analysis benchmark scores via OpenRouter snapshot by @ahstn in [#389](https://github.com/ahstn/oceans-llm/pull/389)
- *(skills)* Show upstream attribution metadata by @ahstn
- *(skills)* Simplify details and add curated local imports by @ahstn
- *(skills)* Add catalog search and simplify version details by @ahstn
- *(skills)* Add authenticated skill storage and CLI by @ahstn in [#407](https://github.com/ahstn/oceans-llm/pull/407)
- *(admin-ui)* Show Intelligence Index and balance model columns by @ahstn
- *(routing)* Add shared session affinity and model routing policies by @ahstn in [#411](https://github.com/ahstn/oceans-llm/pull/411)

### :bug: Bug fixes
- *(models)* Address review feedback and add format checks to lint by @ahstn
- *(models)* Expose benchmark match kind as a closed enum in the admin contract by @ahstn
- *(models)* Satisfy React Doctor and address docs and parser review feedback by @ahstn
- *(models)* Keep score timestamps when only model metadata changes by @ahstn
- *(models)* Expose benchmark metric keys as a closed enum in the admin contract by @ahstn
- *(skills)* Preserve reads after upload limits change by @ahstn
- *(skills)* Address upload safety and deployment review findings by @ahstn
- *(routing)* Exclude providers without runtime identities by @ahstn
- *(admin-ui)* Address model table review feedback by @ahstn
- *(routing)* Scope continuation checks to Responses by @ahstn

### Changed
- *(models)* Source benchmark scores from vendored OpenRouter snapshot by @ahstn
- Merge origin/main into feat/model-benchmark-scores by @ahstn
- Merge branch 'main' of github.com:ahstn/oceans-llm into benchmark-openrouter-rework by @ahstn
- *(deps)* Bump jdx/mise-action from 4.3.0 to 5.0.0 by @ahstn in [#403](https://github.com/ahstn/oceans-llm/pull/403)
- *(deps)* Bump the utilities group across 1 directory with 2 updates by @ahstn in [#397](https://github.com/ahstn/oceans-llm/pull/397)
- *(deps)* Bump undici and @earendil-works/pi-coding-agent by @dependabot[bot]
- *(deps)* Bump undici and @earendil-works/pi-coding-agent in /tests/harness-integration by @ahstn in [#401](https://github.com/ahstn/oceans-llm/pull/401)
- *(deps)* Bump aws-sigv4 by @dependabot[bot]
- *(deps)* Bump aws-sigv4 from 1.5.3 to 1.6.0 in the aws-sdk group across 1 directory by @ahstn in [#405](https://github.com/ahstn/oceans-llm/pull/405)
- *(providers)* Note possible Copilot CLI org policy requirement for GitHub App auth by @ahstn in [#410](https://github.com/ahstn/oceans-llm/pull/410)
- *(admin-ui)* Isolate model list empty state by @ahstn
- *(version)* V0.36.0 by @ahstn




## [0.35.0] - 2026-10-03
### :rocket: New features
- *(admin-ui)* Enforce shadcn design tokens with @shadcn/lint by @ahstn in [#402](https://github.com/ahstn/oceans-llm/pull/402)
- *(deploy)* Use OpenRouter latest-alias models in selfhost config by @ahstn
- *(deploy)* Add idempotent selfhost-expose task for tailscale serve by @ahstn
- *(deploy)* Self-host with mise daemons and replace dev pitchfork postgres by @ahstn in [#404](https://github.com/ahstn/oceans-llm/pull/404)
- *(gateway)* Enrich /v1/models with catalog metadata and client hints by @ahstn
- *(gateway)* Advertise supported_endpoint_types on /v1/models for omp proxy discovery by @ahstn
- *(gateway)* Mark decision models with a decisions output modality on /v1/models by @ahstn
- *(gateway)* Enrich /v1/models with model metadata and client hints by @ahstn in [#406](https://github.com/ahstn/oceans-llm/pull/406)

### :bug: Bug fixes
- *(deploy)* Grant selfhost models to the seeded gateway key by @ahstn
- *(deploy)* Deploy fetched remote branch instead of stale local ref by @ahstn
- *(deploy)* Clarify selfhost-expose failure hint by @ahstn
- *(deploy)* Address review findings on selfhost reset, tag selection, docs by @ahstn
- *(gateway)* Align /v1/models capabilities and hints with request enforcement by @ahstn
- *(gateway)* Gate /v1/models Anthropic features on every routable route by @ahstn

### Changed
- *(deploy)* List Postgres build dependencies for self-hosting by @ahstn
- *(deploy)* Drop redundant guards from selfhost tasks by @ahstn
- Merge remote-tracking branch 'origin/main' into claude/models-endpoint-response-f0de50 by @ahstn
- *(version)* V0.35.0 by @ahstn




## [0.34.0] - 2026-09-27
### :rocket: New features
- *(admin-ui)* Add profile landing page with budget, keys and usage by @ahstn in [#398](https://github.com/ahstn/oceans-llm/pull/398)

### :bug: Bug fixes
- *(admin-ui)* Address profile review feedback and react-doctor warnings by @ahstn
- *(admin-ui)* Cap profile avatar size, accept create=true string, add profile evidence target by @ahstn
- *(admin-ui)* Only link profile keys to manage dialogs for key managers by @ahstn
- *(profile)* Flag unpriced usage cost and align charts to the history window by @ahstn
- *(admin-ui)* Keep heatmap weekday rows aligned when history starts mid-week by @ahstn
- *(admin-ui)* Keep boolean deep-link flags through sign-in and drop team budget claim by @ahstn
- *(admin-ui)* Label the profile headline window by @ahstn

### Changed
- *(adr)* Clarify router paths and harness history retention for profile page by @ahstn
- *(gateway)* Batch-load API key model grants when listing keys by @ahstn
- *(gateway)* Serve profile keys from a summary-only query and chunk grant lookups by @ahstn
- *(gateway)* Serve profile keys as a slim view without owner lookups by @ahstn
- *(gateway)* Fold long-tail profile models into a daily other row by @ahstn
- *(version)* V0.34.0 by @ahstn




## [0.33.1] - 2026-09-24
### :bug: Bug fixes
- *(admin-ui)* Run image on bun 1.4.2 and source version from mise by @ahstn in [#396](https://github.com/ahstn/oceans-llm/pull/396)

### Changed
- Pass BUN_VERSION in local SSO commands and document bun 1.4.2 by @ahstn
- *(version)* V0.33.1 by @ahstn




## [0.33.0] - 2026-09-24
### :rocket: New features
- *(typesafe)* Typesafe provider and decisions api shape by @ahstn
- *(gateway)* Add System One Decisions API by @ahstn in [#387](https://github.com/ahstn/oceans-llm/pull/387)
- *(usage-costs)* Add cache efficiency and model mix, fix cache totals by @ahstn
- *(usage-costs)* Refine breakdown rows, hit-rate colours and copy by @ahstn
- *(usage-costs)* Add cache efficiency and model mix, fix cache stats by @ahstn in [#394](https://github.com/ahstn/oceans-llm/pull/394)

### :bug: Bug fixes
- *(vertex)* Reject upstream redirects by @ahstn
- *(vertex)* Constrain batch resource URLs by @ahstn in [#386](https://github.com/ahstn/oceans-llm/pull/386)
- *(gateway)* Validate Decisions provider contracts by @ahstn
- *(gateway)* Update route planner for rand 0.10 by @ahstn
- *(gateway)* Harden Decisions provider validation by @ahstn
- *(gateway)* Constrain Decisions route capabilities by @ahstn
- *(ci)* Resolve large error lint and Docker update paths by @ahstn in [#392](https://github.com/ahstn/oceans-llm/pull/392)
- *(admin-ui)* Layer the form font reset and align usage cost controls by @ahstn
- *(usage-costs)* Drop zero-token series and match cache detail to hit rate by @ahstn

### Changed
- *(typesafe)* Document Decisions API by @ahstn
- *(deps)* Bump aws-smithy-runtime-api from 1.15.0 to 1.16.2 by @dependabot[bot]
- Ignore codex security scans by @ahstn
- *(deps)* Bump clap from 4.6.6 to 4.6.7 by @ahstn in [#375](https://github.com/ahstn/oceans-llm/pull/375)
- *(deps)* Bump jsonwebtoken from 11.0.0 to 11.1.0 by @ahstn in [#376](https://github.com/ahstn/oceans-llm/pull/376)
- *(deps)* Bump docker/setup-buildx-action from 4.3.0 to 4.4.1 by @ahstn in [#379](https://github.com/ahstn/oceans-llm/pull/379)
- *(deps)* Bump docker/build-push-action from 7.3.0 to 7.4.0 by @ahstn in [#382](https://github.com/ahstn/oceans-llm/pull/382)
- *(deps)* Bump docker/setup-qemu-action from 4.3.0 to 4.4.0 by @ahstn in [#381](https://github.com/ahstn/oceans-llm/pull/381)
- *(deps)* Bump reqwest from 0.13.4 to 0.13.5 by @ahstn in [#348](https://github.com/ahstn/oceans-llm/pull/348)
- *(deps)* Update web packages and dependabot groups by @ahstn in [#385](https://github.com/ahstn/oceans-llm/pull/385)
- Merge remote-tracking branch 'origin/main' into feat/typesafe by @ahstn
- *(admin)* Avoid unrelated models complexity gate by @ahstn
- *(deps)* Bump aws-smithy-runtime-api in the aws-sdk group by @dependabot[bot]
- *(deps)* Bump aws-smithy-runtime-api from 1.16.2 to 1.17.0 in the aws-sdk group by @ahstn in [#393](https://github.com/ahstn/oceans-llm/pull/393)
- *(version)* V0.33.0 by @ahstn





### New Contributors
- @dependabot[bot] made their first contribution
## [0.32.0] - 2026-09-10
### :rocket: New features
- *(review-agent)* Run source action with Pi SDK and extensions by @ahstn
- *(review-agent)* Prefer anonymous search providers by @ahstn
- *(review-agent)* Make Oceans reporting optional by @ahstn
- *(review-agent)* Run source action with Pi SDK and search routing by @ahstn in [#339](https://github.com/ahstn/oceans-llm/pull/339)
- *(models)* Expose authenticated cached model metadata by @ahstn in [#340](https://github.com/ahstn/oceans-llm/pull/340)

### :bug: Bug fixes
- *(review-agent)* Report Pi provider errors by @ahstn
- *(review-agent)* Resolve Oceans credential from environment by @ahstn
- *(review-agent)* Isolate reviews and correct runtime metadata by @ahstn
- *(review-agent)* Enable Ubuntu Bubblewrap profile by @ahstn
- *(review-agent)* Supply verified sandbox profile on Noble by @ahstn
- *(review-agent)* Tighten multi-axis review guidance by @ahstn
- *(review-agent)* Address verified review findings by @ahstn
- *(review-agent)* Constrain research and resolve selected model limits by @ahstn
- *(review-agent)* Check publication head and bound degradation labels by @ahstn
- *(models)* Preserve cache upgrades and bound metadata lookups by @ahstn
- *(models)* Cache discovery snapshots and align route eligibility by @ahstn
- *(gateway)* Address inference limits and stream review findings by @ahstn
- *(gateway)* Raise request limits and improve failure diagnostics by @ahstn in [#341](https://github.com/ahstn/oceans-llm/pull/341)

### Changed
- *(review-agent)* Record live validation and workflow trust by @ahstn
- *(review-agent)* Align cancellation description by @ahstn
- *(models)* Separate catalog resolution from route policy by @ahstn
- Merge main into model metadata branch by @ahstn
- *(version)* V0.32.0 by @ahstn




## [0.31.0] - 2026-09-06
### :rocket: New features
- *(admin-ui)* Redesign MCP registry and tool set workbench by @ahstn
- *(mcp)* Add registry and tool set workbench with safer gateway handling by @ahstn in [#338](https://github.com/ahstn/oceans-llm/pull/338)

### :bug: Bug fixes
- *(admin-ui)* Address code block review feedback by @ahstn
- *(admin-ui)* Show code copy failures by @ahstn
- *(providers)* Enforce Responses routing policy and accept tool history by @ahstn
- *(client-config)* Select Responses for compatible routes by @ahstn
- *(providers)* Preserve Anthropic cache blocks and translate Chat controls by @ahstn
- *(providers)* Cache AWS credentials and harden stream handling by @ahstn
- *(providers)* Retain valid credentials after refresh failure by @ahstn
- *(providers)* Correct API compatibility and stream handling by @ahstn in [#333](https://github.com/ahstn/oceans-llm/pull/333)
- *(budgets)* Preserve inheritance and batch budget queries by @ahstn in [#335](https://github.com/ahstn/oceans-llm/pull/335)
- *(admin-ui)* Wrap client harness selector in narrow dialogs by @ahstn
- *(admin-ui)* Improve client config dialog by @ahstn in [#332](https://github.com/ahstn/oceans-llm/pull/332)
- *(gateway)* Redact invalid secret references by @ahstn
- *(config)* Address verified PR review findings by @ahstn
- *(mcp)* Harden transport boundaries and simplify invocation handling by @ahstn
- *(mcp)* Close verification gaps and add live canaries by @ahstn
- *(mcp)* Address verified PR review findings by @ahstn

### Changed
- Merge remote-tracking branch 'origin/main' into fix/claude-config by @ahstn
- Merge branch 'main' into codex/budget-reconciliation-batching by @ahstn
- Merge origin/main into fix/claude-config by @ahstn
- *(rust)* Simplify inference flows and strengthen boundary tests by @ahstn
- *(gateway)* Split configuration module by @ahstn
- *(gateway)* Make config dependencies explicit by @ahstn
- *(config)* Merge modular validation and preserve current behavior by @ahstn in [#291](https://github.com/ahstn/oceans-llm/pull/291)
- *(rust)* Simplify inference and modularize configuration validation by @ahstn in [#337](https://github.com/ahstn/oceans-llm/pull/337)
- Merge origin/main into MCP workbench branch by @ahstn
- *(version)* V0.31.0 by @ahstn




## [0.30.0] - 2026-09-03
### :rocket: New features
- *(providers)* Gemini 3 thinking support and vertex adapter restructure by @ahstn in [#331](https://github.com/ahstn/oceans-llm/pull/331)

### :bug: Bug fixes
- *(codex)* Align reasoning effort wire value by @ahstn
- *(codex)* Omit unknown reasoning effort by @ahstn in [#330](https://github.com/ahstn/oceans-llm/pull/330)
- *(admin-ui)* Improve client config dialog by @ahstn
- *(vertex)* Address PR review findings by @ahstn
- *(vertex)* Follow Gemini 3.7+ API conventions from the official guides by @ahstn
- *(vertex)* Per-model embedding batching, token-weighted budget, refusal finish reason by @ahstn
- *(vertex)* Accept string image_url, Gemini 2.5 minimal, two-pass thinking inference by @ahstn
- *(vertex)* Enforce Gemini 3.6+ sampling rules on the merged generationConfig by @ahstn
- *(vertex)* Pi `off` sends `none` for Gemini; embedding batches bounded by bytes by @ahstn
- *(vertex)* Gemini stream closed before finishReason is a premature EOF by @ahstn
- *(vertex)* Count the repeated embedding title against the batch token budget by @ahstn
- *(client-config)* Mirror GeminiModel generations and rank model aliases first by @ahstn

### Changed
- *(dev)* Configure rust analyzer worktree builds by @ahstn
- Remove pr screenshots by @ahstn
- Merge remote-tracking branch 'origin/main' into feat/gemini-vertex by @ahstn
- *(vertex)* Document the shared 4096 max_tokens default for Anthropic-on-Vertex by @ahstn
- *(version)* V0.30.0 by @ahstn




## [0.29.0] - 2026-09-03
### :rocket: New features
- *(gateway)* Enforce model reasoning effort ceilings by @ahstn
- *(gateway)* Enforce reasoning effort ceilings by @ahstn in [#320](https://github.com/ahstn/oceans-llm/pull/320)
- *(admin-ui)* Surface budget sources and shared amount validation in spend candidates by @ahstn
- *(admin-ui)* Redesign spend controls as a filtered, paged budget ledger by @ahstn in [#327](https://github.com/ahstn/oceans-llm/pull/327)
- *(providers)* Add anthropic_compat adapter and opencode zen support by @ahstn in [#329](https://github.com/ahstn/oceans-llm/pull/329)

### :bug: Bug fixes
- *(gateway)* Close reasoning effort policy bypasses by @ahstn
- *(vertex)* Preserve validated Claude effort by @ahstn
- *(budgets)* Address review findings on stream accounting and amount handling by @ahstn
- *(budgets)* Record incurred spend past hard caps and harden budget seeding by @ahstn in [#322](https://github.com/ahstn/oceans-llm/pull/322)
- *(admin-ui)* Address spend controls review findings by @ahstn
- *(providers)* Address review findings on stream termination, image inputs, and limits by @ahstn

### Changed
- Origin/main into feat/review-budget-controls (renumber budget source migration to V51) by @ahstn
- Merge remote-tracking branch 'origin/main' into feat/budget-ui by @ahstn
- *(admin-ui)* Split spend controls into cohesive modules by @ahstn
- *(pricing)* Updating model catalog by @ahstn
- *(version)* V0.29.0 by @ahstn




## [0.28.0] - 2026-09-02
### :rocket: New features
- *(oxc)* Additional updates by @ahstn
- *(admin)* Add Oh My Pi harness icon by @ahstn
- *(observability)* Track agent harness usage by @ahstn in [#315](https://github.com/ahstn/oceans-llm/pull/315)
- *(guardrails)* Cover destructive command gaps by @ahstn
- *(guardrails)* Expand deterministic tool coverage by @ahstn in [#317](https://github.com/ahstn/oceans-llm/pull/317)
- *(gateway)* Drive listener and admin UI ports from env by @ahstn
- *(admin-ui)* Redesign usage costs as a spend dashboard by @ahstn in [#319](https://github.com/ahstn/oceans-llm/pull/319)

### :bug: Bug fixes
- *(ui)* Address stricter lint findings by @ahstn
- *(ui)* Address review feedback by @ahstn
- *(ui)* Combine entity tag sanitization pass by @ahstn
- *(ui)* Address stricter Oxlint findings by @ahstn in [#314](https://github.com/ahstn/oceans-llm/pull/314)
- *(observability)* Address leaderboard review findings by @ahstn
- *(guardrails)* Detect piped PostgreSQL input by @ahstn
- *(guardrails)* Address review findings by @ahstn
- *(guardrails)* Avoid safe command false positives by @ahstn
- *(guardrails)* Match suffixed truncate sizes by @ahstn
- *(guardrails)* Close parser coverage gaps by @ahstn
- *(budgets)* Record incurred spend past hard caps and harden budget seeding by @ahstn
- *(admin-ui)* Address usage costs review findings by @ahstn
- *(providers)* Preserve Anthropic message continuations by @ahstn
- *(providers)* Preserve mixed Anthropic tool history by @ahstn
- *(providers)* Normalize Anthropic tool result aliases by @ahstn
- *(providers)* Address Anthropic review findings by @ahstn
- *(providers)* Validate Anthropic tool results by @ahstn
- *(providers)* Repair Anthropic message compatibility by @ahstn in [#318](https://github.com/ahstn/oceans-llm/pull/318)
- *(ci)* Resolve usage costs check failures by @ahstn
- *(e2e)* Isolate agent session retries by @ahstn

### Changed
- *(deps)* Prune and update Rust dependencies by @ahstn
- *(ui)* Add type-aware Oxlint backend by @ahstn
- *(deps)* Prune and update workspace dependencies by @ahstn in [#313](https://github.com/ahstn/oceans-llm/pull/313)
- *(ui)* Enforce function length limit by @ahstn
- *(agents)* Remove redundant mise activation by @ahstn
- Make guardrails setup user-facing by @ahstn
- Refresh project and deployment guidance by @ahstn
- *(guardrails)* Split core matchers and tests by @ahstn
- Incorporate expanded guardrail coverage by @ahstn
- Clarify model routing and trace export by @ahstn
- *(admin-ui)* Spend controls redesign candidates (ledger, cards, workbench) by @ahstn
- Improve user-facing gateway guidance by @ahstn in [#316](https://github.com/ahstn/oceans-llm/pull/316)
- Merge branch 'main' into fix/anth-api by @ahstn
- Merge remote-tracking branch 'origin/main' into feat/usage-costs-overhaul by @ahstn
- *(pricing)* Updating model catalog by @ahstn
- *(version)* V0.28.0 by @ahstn




## [0.27.0] - 2026-08-29
### :rocket: New features
- Deliver gateway guardrails by @ahstn
- *(verification)* Add live LLM canaries by @ahstn in [#310](https://github.com/ahstn/oceans-llm/pull/310)
- *(gateway)* Deliver guardrails across inference and tools by @ahstn in [#305](https://github.com/ahstn/oceans-llm/pull/305)
- *(copilot)* Add encrypted per-user authentication by @ahstn in [#311](https://github.com/ahstn/oceans-llm/pull/311)

### :bug: Bug fixes
- *(admin)* Address verification review findings by @ahstn
- *(admin)* Complete verification prerequisites by @ahstn
- *(copilot)* Address authentication review findings by @ahstn
- Address guardrail review findings by @ahstn
- Preserve guarded response and harness safety by @ahstn
- Harden managed transforms and shell confinement by @ahstn
- Close remaining guardrail bypasses by @ahstn
- Guard legacy and conditional shell calls by @ahstn
- Inspect commands passed through eval by @ahstn
- Close guardrail lifecycle gaps by @ahstn
- Preserve independent guarded stream choices by @ahstn
- Inspect env split-string commands by @ahstn
- Support file-backed guardrail credentials by @ahstn
- Parse command wrapper options by @ahstn
- Inspect commands executed through xargs by @ahstn
- Inspect commands executed through timeout by @ahstn
- Reject malformed guarded SSE events by @ahstn
- Isolate guarded stream output items by @ahstn
- Inspect MCP command tools with core packs by @ahstn
- Reject malformed guarded MCP SSE by @ahstn
- Enforce guardrails for batch inference by @ahstn
- Finalize prompt denial telemetry by @ahstn
- Inspect model refusal text by @ahstn
- Isolate Anthropic stream blocks by @ahstn
- Sync guardrail route filters by @ahstn
- Close guardrail enforcement gaps by @ahstn
- Inspect guarded stream edge cases by @ahstn
- Harden destructive command parsing by @ahstn
- *(guardrails)* Close policy bypasses by @ahstn
- *(guardrails)* Bound MCP buffering and stabilise tool deltas
- *(guardrails)* Close remaining enforcement gaps by @ahstn
- *(guardrails)* Expand AWS destructive coverage by @ahstn
- *(copilot)* Isolate token drafts and local keys by @ahstn
- *(copilot)* Close credential lifecycle races by @ahstn
- *(copilot)* Create local credential key atomically by @ahstn

### Changed
- *(admin)* Maintain verification skill by @ahstn in [#309](https://github.com/ahstn/oceans-llm/pull/309)
- *(copilot)* Harden credential boundaries by @ahstn
- *(copilot)* Isolate user credential workflows by @ahstn
- Bring feat/guardrails up to date with main
- Merge main into Copilot user authentication by @ahstn
- *(copilot)* Update copilot docs by @ahstn
- Fix Vale wording findings by @ahstn in [#312](https://github.com/ahstn/oceans-llm/pull/312)
- *(pricing)* Updating model catalog by @ahstn
- *(version)* V0.27.0 by @ahstn





### New Contributors
- @ made their first contribution
## [0.26.0] - 2026-08-28
### :rocket: New features
- *(observability)* Trace HTTP server and provider calls by @ahstn
- *(observability)* Trace LLM request phases by @ahstn
- *(observability)* Trace provider stream lifecycle by @ahstn
- *(observability)* Expand LLM request tracing by @ahstn in [#308](https://github.com/ahstn/oceans-llm/pull/308)

### :bug: Bug fixes
- *(admin-ui)* Restore agent session navigation by @ahstn in [#307](https://github.com/ahstn/oceans-llm/pull/307)
- *(observability)* Correct trace lifecycle gaps by @ahstn
- *(observability)* Finalize terminal streams eagerly by @ahstn
- *(observability)* Preserve trailing stream usage by @ahstn

### Changed
- *(observability)* Harden trace metadata by @ahstn
- *(pricing)* Updating model catalog by @ahstn
- *(version)* V0.26.0 by @ahstn




## [0.25.0] - 2026-08-25
### :rocket: New features
- *(batch)* Add durable asynchronous batch APIs by @ahstn in [#292](https://github.com/ahstn/oceans-llm/pull/292)

### :bug: Bug fixes
- *(batch)* Address review findings by @ahstn
- *(batch)* Preserve cancellation and table access by @ahstn
- *(batch)* Retain partial usage evidence by @ahstn
- *(batch)* Retain terminal results and route headers by @ahstn
- *(batch)* Reject invalid uploads and stale details by @ahstn
- *(batch)* Enforce budgets and item accounting by @ahstn
- *(batch)* Aggregate local pricing before rounding by @ahstn
- *(batch)* Retain spend and recover staging by @ahstn
- *(batch)* Reconcile cancellation races by @ahstn
- *(batch)* Finalize all provider terminal states by @ahstn
- *(batch)* Snapshot pricing and retain aggregate usage by @ahstn
- *(observability)* Preserve agent session analysis data by @ahstn
- *(observability)* Enforce request payload size policy by @ahstn
- *(observability)* Address agent analysis review findings by @ahstn
- *(observability)* Resolve PR review findings by @ahstn
- *(observability)* Preserve switch metric compatibility by @ahstn
- *(observability)* Retain unknown tool inventory notice by @ahstn
- *(observability)* Distinguish unknown tool inventories by @ahstn
- *(observability)* Bound Responses instructions by @ahstn
- *(observability)* Bound function call outputs by @ahstn
- *(observability)* Bound embedding input arrays by @ahstn
- *(observability)* Bound replayed tool arguments by @ahstn
- *(observability)* Preserve agent session analysis diagnostics by @ahstn in [#306](https://github.com/ahstn/oceans-llm/pull/306)

### Changed
- Merge latest origin/main by @ahstn
- *(observability)* Split request logging modules by @ahstn
- *(observability)* Bound embedding array scans by @ahstn
- *(pricing)* Updating model catalog by @ahstn
- *(version)* V0.25.0 by @ahstn




## [0.24.0] - 2026-08-16
### :rocket: New features
- *(auth)* Add configurable API key actions by @ahstn
- *(auth)* Add configurable page permissions by @ahstn in [#263](https://github.com/ahstn/oceans-llm/pull/263)
- *(gateway)* Add durable batch API support by @ahstn
- *(admin)* Add batch request management by @ahstn
- Seed multi-request agent analysis by @ahstn
- Expand agent session observability by @ahstn
- Show session tool and MCP calls by @ahstn
- Complete agent session analysis cutover by @ahstn
- Show harness icons in agent sessions by @ahstn
- *(observability)* Expand agent session diagnostics by @ahstn
- *(analysis)* Add outcome-aware session diagnostics by @ahstn
- *(observability)* Add agent task efficiency analysis by @ahstn in [#256](https://github.com/ahstn/oceans-llm/pull/256)

### :bug: Bug fixes
- *(admin-ui)* Avoid iterator helper dependency by @ahstn
- *(auth)* Address permission review findings by @ahstn
- *(release)* Additional fixes by @ahstn
- *(auth)* Align batch access with request logs by @ahstn
- *(batch)* Harden async batch processing by @ahstn
- *(observability)* Address initial review findings by @ahstn
- Address agent analysis review feedback by @ahstn
- Preserve passive analysis invariants by @ahstn
- Align local demo seed models by @ahstn
- Activate local agent task demo by @ahstn
- Correlate direct MCP session calls by @ahstn
- Compact session date filter by @ahstn
- *(analysis)* Complete diagnostics correctness audit by @ahstn
- *(observability)* Harden agent session analysis by @ahstn
- *(observability)* Correct analysis failure handling by @ahstn
- *(agent-analysis)* Address review findings by @ahstn
- *(ci)* Make agent session demo tests hermetic by @ahstn

### Changed
- *(auth)* Plan configurable page permissions by @ahstn
- *(auth)* Refine permissions plan review by @ahstn
- Update project files by @ahstn
- Clarify agent session calibration by @ahstn
- *(sessions)* Remove gap from nested  content by @ahstn
- *(sessions)* Small tweaks by @ahstn
- Merge authoritative cache accounting by @ahstn
- Merge origin/main by @ahstn
- Merge latest origin/main by @ahstn
- *(agent-analysis)* Simplify session analysis architecture by @ahstn
- *(version)* V0.24.0 by @ahstn




## [0.23.0] - 2026-08-16
### :rocket: New features
- *(gateway-providers)* Add GitHub Copilot provider support by @ahstn in [#285](https://github.com/ahstn/oceans-llm/pull/285)
- *(copilot)* Harden direct provider support by @ahstn in [#290](https://github.com/ahstn/oceans-llm/pull/290)

### :bug: Bug fixes
- *(release)* Partial release fixes by @ahstn
- *(gateway-providers)* Address PR review findings and simplify Copilot provider by @ahstn
- *(gateway-providers)* Improve Copilot routing robustness and error handling by @ahstn
- *(gateway-providers)* Address Copilot review findings by @ahstn
- *(vertex)* Harden media URL handling by @ahstn
- *(vertex)* Address review findings by @ahstn
- *(vertex)* Cover late media review gaps by @ahstn
- *(vertex)* Support remote video URLs by @ahstn in [#289](https://github.com/ahstn/oceans-llm/pull/289)
- *(copilot)* Address provider review findings by @ahstn
- *(copilot)* Bound canary auth and billing windows by @ahstn

### Changed
- Merge remote-tracking branch 'origin/main' into feat/github-provider by @ahstn
- *(vertex)* Split provider into modules by @ahstn
- *(version)* V0.23.0 by @ahstn




## [0.22.0] - 2026-08-15
### :rocket: New features
- *(observability)* Account for prompt cache usage by @ahstn in [#283](https://github.com/ahstn/oceans-llm/pull/283)

### :bug: Bug fixes
- *(release)* Simplify publication flow by @ahstn
- *(release)* Address review findings by @ahstn
- *(release)* Clean generated release notes by @ahstn in [#267](https://github.com/ahstn/oceans-llm/pull/267)
- *(observability)* Address cache accounting review by @ahstn
- *(store)* Separate cache constraint validation by @ahstn
- *(vertex)* Address Gemini tool review findings by @ahstn
- *(vertex)* Complete Gemini tool compatibility by @ahstn
- *(vertex)* Support function tool calling for Google Gemini routes by @ahstn in [#286](https://github.com/ahstn/oceans-llm/pull/286)

### Changed
- *(release)* Move changelog generation into mise by @ahstn
- *(access)* Document shared SSO onboarding by @ahstn
- *(docs)* Remove custom docs validation by @ahstn
- Address onboarding review feedback by @ahstn
- Clarify SSO onboarding and simplify docs CI by @ahstn in [#287](https://github.com/ahstn/oceans-llm/pull/287)
- *(vertex)* Harden tool result name mapping, parallel grouping, and stream completion by @ahstn
- *(housekeeping)* Remove repo bloat and left over files by @ahstn
- *(deps)* Minor mise and bun version updates by @ahstn
- *(pricing)* Updating model catalog by @ahstn
- *(version)* V0.22.0 by @ahstn




## [0.21.0] - 2026-08-07
### :rocket: New features
- *(observability)* Add configurable OTLP trace sampling by @ahstn in [#268](https://github.com/ahstn/oceans-llm/pull/268)

### :bug: Bug fixes
- *(observability)* Preserve remote trace context by @ahstn
- *(admin-ui)* Render harness icon masks by @ahstn in [#269](https://github.com/ahstn/oceans-llm/pull/269)

### Changed
- *(version)* V0.21.0 by @ahstn




## [0.20.1] - 2026-08-05
### :bug: Bug fixes
- *(gateway)* Validate server configuration by @ahstn
- *(helm)* Validate gateway config before migration wait by @ahstn in [#265](https://github.com/ahstn/oceans-llm/pull/265)
- *(admin-ui)* Address page header review feedback by @ahstn

### Changed
- *(deps)* Minor version upgrades by @ahstn
- *(version)* V0.20.1 by @ahstn




## [0.20.0] - 2026-08-05
### :rocket: New features
- *(admin-ui)* Add agent harness icons by @ahstn in [#258](https://github.com/ahstn/oceans-llm/pull/258)
- *(identity)* Add read-only user directories by @ahstn
- *(auth)* Add regular-user self-service access by @ahstn in [#261](https://github.com/ahstn/oceans-llm/pull/261)
- *(mcp)* Add Google Workspace OAuth connections by @ahstn in [#260](https://github.com/ahstn/oceans-llm/pull/260)
- *(admin-ui)* Redesign authentication flows by @ahstn in [#262](https://github.com/ahstn/oceans-llm/pull/262)

### :bug: Bug fixes
- *(admin-ui)* Tighten models table layout by @ahstn
- *(admin-ui)* Polish models table controls by @ahstn
- *(admin-ui)* Compact model allow list by @ahstn in [#257](https://github.com/ahstn/oceans-llm/pull/257)
- *(mcp)* Harden OAuth connection lifecycle by @ahstn
- *(ui)* Satisfy React Doctor checks by @ahstn
- *(mcp)* Address security review findings by @ahstn
- *(mcp)* Address OAuth review feedback by @ahstn
- *(admin)* Harden regular-user access by @ahstn
- *(admin-ui)* Simplify account ready guidance by @ahstn
- *(admin-ui)* Address authentication review findings by @ahstn
- *(admin-ui)* Complete SSO redirect feedback by @ahstn

### Changed
- Update skills by @ahstn
- *(auth)* Link canonical access policy by @ahstn
- Merge auth self-service changes by @ahstn
- *(pricing)* Updating model catalog by @ahstn
- Merge latest origin/main by @ahstn
- *(version)* V0.20.0 by @ahstn




## [0.19.0] - 2026-07-20
### :rocket: New features
- Initial mise.toml by @ahstn
- *(build)* Adding react doctor by @ahstn
- *(build)* Enabling stricter react oxlint rules by @ahstn
- *(build)* Fix oxfmt by @ahstn

### :bug: Bug fixes
- *(harness)* Address integration review findings by @ahstn
- *(harness)* Address security and contract review by @ahstn
- *(harness)* Disable Pi startup network checks by @ahstn
- *(providers)* Address compatibility review by @ahstn
- *(providers)* Resolve automated review findings by @ahstn
- *(bedrock)* Revalidate merged Converse controls by @ahstn
- *(openai-compat)* Normalize empty tool choice by @ahstn
- *(providers)* Harden upstream compatibility by @ahstn in [#252](https://github.com/ahstn/oceans-llm/pull/252)
- *(gateway)* Gate chat file inputs by capability by @ahstn in [#254](https://github.com/ahstn/oceans-llm/pull/254)

### Changed
- *(deps)* Update age-qualified Rust dependencies by @ahstn in [#251](https://github.com/ahstn/oceans-llm/pull/251)
- *(auth)* Address Google SSO review feedback by @ahstn
- *(auth)* Add Google OIDC setup guide by @ahstn in [#253](https://github.com/ahstn/oceans-llm/pull/253)
- *(pricing)* Updating model catalog by @ahstn
- *(version)* V0.19.0 by @ahstn




## [0.18.0] - 2026-07-17
### :rocket: New features
- *(gateway)* Support route metadata overrides by @ahstn in [#244](https://github.com/ahstn/oceans-llm/pull/244)
- *(admin-ui)* Show running Oceans version by @ahstn in [#247](https://github.com/ahstn/oceans-llm/pull/247)

### :bug: Bug fixes
- *(admin-ui)* Bound runtime version lookup by @ahstn
- *(gateway)* Preserve route metadata semantics by @ahstn
- *(gateway)* Gate degraded client configs by @ahstn
- *(gateway)* Retain regional model limits by @ahstn
- *(gateway)* Align metadata pricing eligibility by @ahstn
- *(gateway)* Skip inactive route context validation by @ahstn
- *(ci)* Correct locked Helm download URLs by @ahstn
- *(ci)* Run contract verification with Bash by @ahstn
- *(ci)* Address workflow review findings by @ahstn

### Changed
- *(rust)* Satisfy current clippy by @ahstn
- *(deps)* Update Rust dependencies by @ahstn
- Merge origin/main by @ahstn
- *(version)* V0.18.0 by @ahstn




## [0.17.0] - 2026-07-14
### :rocket: New features
- *(identity)* Seed config tags for identity entities by @ahstn in [#234](https://github.com/ahstn/oceans-llm/pull/234)
- Update catalog pricing by @ahstn

### :bug: Bug fixes
- *(gateway)* Harden pricing refresh sync by @ahstn
- *(gateway)* Refresh model pricing catalog by @ahstn in [#231](https://github.com/ahstn/oceans-llm/pull/231)
- *(identity)* Share tag validation for config tags by @ahstn
- *(identity)* Address config tag review feedback by @ahstn
- Narrow onboarding reset updates by @ahstn
- Address client config review feedback by @ahstn
- Address follow-up PR review comments by @ahstn
- Address onboarding reset review feedback by @ahstn
- Update client config generation and onboarding reset links by @ahstn in [#235](https://github.com/ahstn/oceans-llm/pull/235)
- *(pricing)* Address reconciliation review findings by @ahstn
- *(pricing)* Allocate catalog generations atomically by @ahstn
- *(pricing)* Reject stale catalog insertions by @ahstn
- *(pricing)* Preserve concurrent catalog winner by @ahstn
- *(pricing)* Harden catalog refresh convergence by @ahstn
- *(pricing)* Make catalog reconciliation race-safe by @ahstn in [#240](https://github.com/ahstn/oceans-llm/pull/240)

### Changed
- Refocus pricing catalog guide by @ahstn
- Clarify client harness base URLs by @ahstn
- *(pricing)* Simplify catalog test setup by @ahstn
- *(version)* V0.17.0 by @ahstn




## [0.16.0] - 2026-07-07
### :rocket: New features
- *(models)* Updating model icons by @ahstn
- *(admin-ui)* Improve models table and icons by @ahstn in [#230](https://github.com/ahstn/oceans-llm/pull/230)

### :bug: Bug fixes
- *(admin-ui)* Redirect bare root to admin app by @ahstn in [#229](https://github.com/ahstn/oceans-llm/pull/229)
- *(config)* Preserve demo model access by @ahstn

### Changed
- Add admin root redirect by @ahstn
- Fix gateway root admin redirect by @ahstn
- Improve models table controls by @ahstn
- Widen model info dialog layout by @ahstn
- Refine models table layout by @ahstn
- Reposition model actions column by @ahstn
- Adding deepseek and qwen to dev config by @ahstn
- Updating models screenshot by @ahstn
- *(version)* V0.16.0 by @ahstn




## [0.15.0] - 2026-07-06
### :rocket: New features
- *(gateway)* Add declarative user budget defaults by @ahstn in [#228](https://github.com/ahstn/oceans-llm/pull/228)

### :bug: Bug fixes
- *(gateway)* Harden budget default reconciliation by @ahstn
- *(gateway)* Preserve budget deactivation guards by @ahstn

### Changed
- *(budgets)* Clearer docs with additional content by @ahstn
- Clarify user model budget defaults by @ahstn
- Fix admin muted surface and API key dialog layout by @ahstn
- Add service account API key reveal controls by @ahstn
- *(version)* V0.15.0 by @ahstn




## [0.14.0] - 2026-07-06
### :rocket: New features
- *(codex)* Add Bedrock-safe client config by @ahstn in [#219](https://github.com/ahstn/oceans-llm/pull/219)
- *(dev)* Adding impeccable artifacts by @ahstn
- *(review)* Review agent first pass by @ahstn
- *(ui)* Migrate to blue/ocean focus color palette by @ahstn
- *(ui)* Initial service account draft by @ahstn
- Add gemini embedding 2 support by @ahstn
- *(gateway)* Add native Vertex embeddings by @ahstn in [#225](https://github.com/ahstn/oceans-llm/pull/225)
- *(gateway)* Add model-level allowlists by @ahstn in [#226](https://github.com/ahstn/oceans-llm/pull/226)

### :bug: Bug fixes
- *(bedrock)* Reject forced image generation tools by @ahstn
- *(codex)* Tighten generated config and tool guards by @ahstn
- *(admin-ui)* Address review agent PR feedback by @ahstn
- *(admin-ui)* Refine review agent dialog layout by @ahstn in [#221](https://github.com/ahstn/oceans-llm/pull/221)
- *(admin-ui)* Address static asset review findings by @ahstn
- *(admin-ui)* Serve static assets before auth fallback by @ahstn in [#224](https://github.com/ahstn/oceans-llm/pull/224)
- Address Vertex embeddings review feedback by @ahstn
- Address embedding review comments by @ahstn
- *(gateway)* Address model allowlist review comments by @ahstn

### Changed
- Add GNU Affero General Public License v3 by @ahstn
- Update skills by @ahstn
- *(identity)* Updating service account documentation by @ahstn
- *(version)* V0.14.0 by @ahstn




## [0.13.0] - 2026-07-03
### :rocket: New features
- *(gateway)* Add declarative service account config by @ahstn in [#209](https://github.com/ahstn/oceans-llm/pull/209)
- *(gateway)* Allow api keys to grant all models by @ahstn in [#210](https://github.com/ahstn/oceans-llm/pull/210)
- *(admin)* Add client config setup context by @ahstn in [#212](https://github.com/ahstn/oceans-llm/pull/212)

### :bug: Bug fixes
- *(test)* Repair api key all-model ci coverage by @ahstn in [#211](https://github.com/ahstn/oceans-llm/pull/211)
- *(gateway)* Address api key grant review feedback by @ahstn
- *(admin)* Refresh pricing before releases by @ahstn in [#207](https://github.com/ahstn/oceans-llm/pull/207)
- *(gateway)* Harden service account key handling by @ahstn
- *(e2e)* Seed service account config with new shape by @ahstn

### Changed
- Changes as per pr by @ahstn
- Updating client config docs screenshot by @ahstn
- Merge origin/main into api key all-model branch by @ahstn
- Align docs navigation with admin UI by @ahstn
- Slight rewording of Cloud Run docs by @ahstn
- Moving mcp docs to a common folder by @ahstn
- Refactoring styling by @ahstn
- Updating aws provider guidance by @ahstn
- Updating tagging docs by @ahstn
- Merge remote-tracking branch 'origin/codex/docs-cohesion' into docs/split-docs-navigation by @ahstn
- Clarify docs audience guidance by @ahstn
- Polish docs sidebar layout by @ahstn
- Refine docs getting started index by @ahstn
- Simplify getting started docs index by @ahstn
- Split docs navigation surfaces by @ahstn in [#215](https://github.com/ahstn/oceans-llm/pull/215)
- Updating docs by @ahstn
- Merge 'docs/split-docs-navigation' by @ahstn
- *(version)* V0.13.0 by @ahstn




## [0.12.0] - 2026-07-01
### :rocket: New features
- *(gateway)* Implement OIDC SSO by @ahstn in [#157](https://github.com/ahstn/oceans-llm/pull/157)
- *(auth)* Add direct GitHub OAuth SSO by @ahstn in [#158](https://github.com/ahstn/oceans-llm/pull/158)
- *(gateway)* Include owner tags in FOCUS export by @ahstn
- *(gateway)* Export spend as FOCUS CSV by @ahstn in [#160](https://github.com/ahstn/oceans-llm/pull/160)
- *(gateway)* Add external MCP registry by @ahstn in [#161](https://github.com/ahstn/oceans-llm/pull/161)
- *(gateway)* Add MCP gateway auth and diagnostics by @ahstn in [#162](https://github.com/ahstn/oceans-llm/pull/162)
- *(gateway)* Implement budget principal taxonomy by @ahstn in [#163](https://github.com/ahstn/oceans-llm/pull/163)
- *(gateway)* Add bedrock mantle support by @ahstn in [#164](https://github.com/ahstn/oceans-llm/pull/164)
- *(mcp)* Add grants and token overhead telemetry by @ahstn in [#165](https://github.com/ahstn/oceans-llm/pull/165)
- *(gateway)* Track additional agent harness user agents by @ahstn in [#174](https://github.com/ahstn/oceans-llm/pull/174)
- *(gateway)* Add aggregate MCP discovery endpoint by @ahstn
- *(gateway)* Add MCP credential execution by @ahstn
- *(gateway)* Add aggregate MCP discovery and execution by @ahstn in [#171](https://github.com/ahstn/oceans-llm/pull/171)
- *(admin-ui)* Add Claude Code client config snippets by @ahstn in [#176](https://github.com/ahstn/oceans-llm/pull/176)
- Use central cargo build dirs by @ahstn
- *(admin-ui)* Redesign request log detail as wide inspect drawer by @ahstn
- *(gateway)* Re-anchor local demo seed on every run with richer fixtures by @ahstn
- *(admin-ui)* Surface api key and caller in the request logs table by @ahstn
- *(admin-ui)* Surface api key and caller in request logs table by @ahstn in [#177](https://github.com/ahstn/oceans-llm/pull/177)
- *(gateway)* Support Cloud Run OpenAI-compatible providers by @ahstn in [#181](https://github.com/ahstn/oceans-llm/pull/181)
- *(gateway)* Add OpenRouter routing policy controls by @ahstn in [#180](https://github.com/ahstn/oceans-llm/pull/180)
- *(gateway)* Restrict github oauth email domains by @ahstn in [#183](https://github.com/ahstn/oceans-llm/pull/183)
- *(admin-ui)* Polish MCP management UI by @ahstn in [#184](https://github.com/ahstn/oceans-llm/pull/184)
- *(gateway)* Add Codex client config by @ahstn in [#185](https://github.com/ahstn/oceans-llm/pull/185)
- *(gateway)* Add Anthropic messages for Vertex Claude tools by @ahstn in [#186](https://github.com/ahstn/oceans-llm/pull/186)
- Add multi-model client config generation by @ahstn
- *(gateway)* Add multi-model client configs by @ahstn in [#189](https://github.com/ahstn/oceans-llm/pull/189)
- *(review-agent)* Add GitHub review agent foundation by @ahstn in [#200](https://github.com/ahstn/oceans-llm/pull/200)
- *(client-config)* Add Fable 5 adaptive config by @ahstn in [#202](https://github.com/ahstn/oceans-llm/pull/202)

### :bug: Bug fixes
- *(gateway)* Harden oidc review findings by @ahstn
- *(gateway)* Address oidc review hardening by @ahstn
- *(auth)* Address GitHub OAuth PR feedback by @ahstn
- *(auth)* Make SSO JIT retries recoverable by @ahstn
- *(auth)* Harden OAuth provider updates by @ahstn
- *(gateway)* Address FOCUS export review findings by @ahstn
- *(gateway)* Address FOCUS export review follow-ups by @ahstn
- *(gateway)* Harden MCP registry discovery by @ahstn
- *(gateway)* Address MCP registry review feedback by @ahstn
- *(gateway)* Tighten MCP catalog auth overrides by @ahstn
- *(gateway)* Handle MCP discovery pagination by @ahstn
- *(gateway)* Skip non-response MCP SSE events by @ahstn
- *(ci)* Prebuild gateway for e2e stack by @ahstn
- *(admin-ui)* Prevent pre-hydration auth submits by @ahstn
- *(gateway)* Harden MCP proxy handling by @ahstn
- *(gateway)* Address MCP PR review feedback by @ahstn
- Address budget taxonomy PR feedback by @ahstn
- Resolve budget review edge cases by @ahstn
- Bind libsql budget query parameters conditionally by @ahstn
- *(gateway)* Tighten bedrock responses routing by @ahstn
- *(gateway)* Validate bedrock route capabilities by @ahstn
- *(e2e)* Seed service account in gateway config by @ahstn
- *(gateway)* Harden MCP credential resolution by @ahstn
- *(gateway)* Address MCP PR review findings by @ahstn
- *(client-config)* Correct Claude Code gateway settings by @ahstn
- *(gateway)* Harden OpenRouter policy validation by @ahstn
- *(gateway)* Keep Cloud Run auth inside provider boundary by @ahstn
- Fix cloud run provider review findings by @ahstn
- *(gateway)* Handle oauth review followups by @ahstn
- *(admin-ui)* Address MCP review findings by @ahstn
- *(gateway)* Refine Codex config availability by @ahstn
- *(gateway)* Preserve Anthropic stream errors and usage by @ahstn
- *(client-config)* Use Anthropic APIs for Claude models by @ahstn
- *(gateway)* Address Anthropic messages PR review findings by @ahstn
- *(gateway)* Align Messages errors and config API inference by @ahstn
- *(gateway)* Harden Anthropic stream usage accounting by @ahstn
- *(gateway)* Include usage in Anthropic stream deltas by @ahstn in [#187](https://github.com/ahstn/oceans-llm/pull/187)
- *(auth)* Address github oauth review feedback by @ahstn
- *(auth)* Improve github oauth email verification handling by @ahstn in [#191](https://github.com/ahstn/oceans-llm/pull/191)
- Address client config review findings by @ahstn
- *(review-agent)* Address PR review findings by @ahstn
- *(providers)* Align adaptive Claude policy by @ahstn
- *(providers)* Address adaptive Claude review by @ahstn

### Changed
- Upgrade bun deps by @ahstn
- Adding more screenshots by @ahstn
- Address FOCUS export review notes by @ahstn
- Add hosted MCP recommendations by @ahstn
- Record MCP gateway auth alignment interview by @ahstn
- Updating screenshots by @ahstn
- *(providers)* Share openai stream normalization by @ahstn
- *(bedrock)* Make projects snippet loadable by @ahstn
- Implement MCP grants and token overhead telemetry by @ahstn
- Refresh shadcn skill lock hash by @ahstn
- Merge remote-tracking branch 'origin/main' into codex/openrouter-routing-policy by @ahstn
- *(gateway)* Simplify oauth domain policy helpers by @ahstn
- Polish admin MCP workspace UI by @ahstn
- Refine admin MCP server cards by @ahstn
- Align admin identity and MCP tables by @ahstn
- Polish MCP tools dialog by @ahstn
- Document MCP admin workflows by @ahstn
- *(client-config)* Note mixed API provider split by @ahstn
- *(client-config)* Split client renderers by concern by @ahstn
- *(version)* V0.12.0 by @ahstn




## [0.8.0] - 2026-05-15
### :rocket: New features
- *(deploy)* Add Helm OCI chart by @ahstn in [#120](https://github.com/ahstn/oceans-llm/pull/120)
- *(gateway)* Add request-attempt observability by @ahstn in [#119](https://github.com/ahstn/oceans-llm/pull/119)
- *(gateway)* Add bedrock streaming and claude support by @ahstn
- *(gateway)* Support bedrock aws credential chain by @ahstn
- *(gateway)* Add AWS Bedrock streaming and Claude support by @ahstn in [#130](https://github.com/ahstn/oceans-llm/pull/130)
- *(providers)* Add claude thinking compatibility by @ahstn in [#135](https://github.com/ahstn/oceans-llm/pull/135)
- *(admin)* Add Anthropic client config snippets by @ahstn in [#142](https://github.com/ahstn/oceans-llm/pull/142)
- *(observability)* Add tool cardinality request logs by @ahstn in [#123](https://github.com/ahstn/oceans-llm/pull/123)
- *(admin-ui)* Show request operations in logs by @ahstn in [#150](https://github.com/ahstn/oceans-llm/pull/150)
- *(observability)* Add agent harness usage by @ahstn in [#149](https://github.com/ahstn/oceans-llm/pull/149)
- *(observability)* Add MCP invocation audit logs by @ahstn in [#151](https://github.com/ahstn/oceans-llm/pull/151)
- *(gateway)* Add request log retention purge by @ahstn in [#153](https://github.com/ahstn/oceans-llm/pull/153)
- *(gateway)* Add team service accounts by @ahstn in [#152](https://github.com/ahstn/oceans-llm/pull/152)
- *(gateway)* Add identity entity tags by @ahstn in [#155](https://github.com/ahstn/oceans-llm/pull/155)
- *(admin-ui)* Add expandable team rows by @ahstn
- Updating icons and sidebar nav by @ahstn
- *(admin-ui)* Improve identity management UI by @ahstn in [#156](https://github.com/ahstn/oceans-llm/pull/156)

### :bug: Bug fixes
- *(deploy)* Address Helm review feedback by @ahstn
- *(gateway)* Sanitize request-attempt error details by @ahstn
- *(gateway)* Satisfy vertex stream clippy by @ahstn in [#125](https://github.com/ahstn/oceans-llm/pull/125)
- *(gateway)* Stabilize admin contract checks by @ahstn in [#124](https://github.com/ahstn/oceans-llm/pull/124)
- *(gateway)* Address bedrock review feedback by @ahstn
- *(providers)* Validate native claude effort fields by @ahstn
- *(providers)* Require bedrock converse thinking budgets by @ahstn
- *(providers)* Validate vertex anthropic overrides by @ahstn
- *(providers)* Tighten anthropic thinking validation by @ahstn
- *(observability)* Address tool cardinality review findings by @ahstn
- Correcting helm lint issue by @ahstn
- Correcting helm mise command by @ahstn
- *(admin-ui)* Harden containers and improve error diagnostics by @ahstn in [#143](https://github.com/ahstn/oceans-llm/pull/143)
- *(admin-ui)* Address review feedback by @ahstn
- *(admin-ui)* Polish admin shell by @ahstn in [#144](https://github.com/ahstn/oceans-llm/pull/144)
- *(observability)* Tighten MCP invocation logging by @ahstn
- *(observability)* Address PR review findings by @ahstn
- *(gateway)* Address purge review findings by @ahstn
- *(gateway)* Reconcile request-log purge rebase by @ahstn
- *(gateway)* Address service account review findings by @ahstn
- *(gateway-store)* Address service account review feedback by @ahstn
- *(gateway)* Integrate service accounts with main by @ahstn
- *(gateway)* Reconcile service accounts with latest main by @ahstn
- *(gateway)* Address pricing catalog review feedback by @ahstn
- *(gateway)* Surface models.dev pricing metadata by @ahstn in [#154](https://github.com/ahstn/oceans-llm/pull/154)
- Address identity tag review comments by @ahstn

### Changed
- Various docs updates by @ahstn
- *(deploy)* Split Helm hook jobs by @ahstn
- Adding docs deploy by @ahstn
- Overhauling theme by @ahstn
- Merge remote-tracking branch 'origin/main' into codex/helm-oci-chart by @ahstn
- Merge branch 'main' into issue-chain-17-18-19 by @ahstn
- Add AWS Bedrock provider and Converse chat support by @ahstn
- *(providers)* Split anthropic parity follow-ups by @ahstn
- Improve container runtime hardening and admin errors by @ahstn
- Polish admin UI shell by @ahstn
- Refine admin sidebar navigation by @ahstn
- Restore inset shell border by @ahstn
- Theme native admin scrollbars by @ahstn
- Render OpenAI brand icon inline by @ahstn
- Expand local demo seed data by @ahstn
- Updating favicon and adding images by @ahstn in [#146](https://github.com/ahstn/oceans-llm/pull/146)
- Refresh favicon and hero branding by @ahstn
- Adding reference screenshots page by @ahstn
- Refresh docs branding and screenshots by @ahstn in [#147](https://github.com/ahstn/oceans-llm/pull/147)
- *(gateway)* Split local demo seed fixtures by @ahstn in [#145](https://github.com/ahstn/oceans-llm/pull/145)
- Consolidate mise monorepo tasks by @ahstn
- Address harness usage PR review findings by @ahstn
- *(admin-ui)* Simplify request operation label rendering by @ahstn
- Add request log validation note by @ahstn
- Merge branch 'main' into codex/agent-harness-usage by @ahstn
- Align audience taxonomy wording by @ahstn
- Split tagging guidance into dedicated page by @ahstn
- Polish teams member toggle by @ahstn
- Add generated avatars and user detail dialog by @ahstn
- Polish user details dialog by @ahstn
- *(version)* V0.8.0 by @ahstn




## [0.6.0] - 2026-04-24
### :rocket: New features
- *(docs)* Publish docs site with vitepress by @ahstn in [#75](https://github.com/ahstn/oceans-llm/pull/75)
- *(gateway)* Add declarative config seeding for teams and users by @ahstn in [#79](https://github.com/ahstn/oceans-llm/pull/79)
- *(admin-ui)* Adopt shadcn sidebar preset layout by @ahstn
- *(admin)* Improve provider branding and lookup efficiency by @ahstn
- *(admin-ui)* Add provider and model brand icons by @ahstn in [#81](https://github.com/ahstn/oceans-llm/pull/81)
- *(admin-ui)* Polish preset layout and harden admin models by @ahstn in [#83](https://github.com/ahstn/oceans-llm/pull/83)
- *(gateway)* Seed richer local demo data by @ahstn in [#82](https://github.com/ahstn/oceans-llm/pull/82)
- *(admin)* Add observability usage leaderboard by @ahstn in [#85](https://github.com/ahstn/oceans-llm/pull/85)
- *(models)* Updating models api by @ahstn
- *(admin-ui)* Improve models page table scrolling by @ahstn in [#86](https://github.com/ahstn/oceans-llm/pull/86)
- *(gateway)* Add provider compatibility profiles by @ahstn in [#94](https://github.com/ahstn/oceans-llm/pull/94)
- *(admin)* Add current-session logout by @ahstn in [#104](https://github.com/ahstn/oceans-llm/pull/104)
- *(gateway)* Add OpenAI Responses API support by @ahstn in [#95](https://github.com/ahstn/oceans-llm/pull/95)
- *(gateway)* Harden request log payload policy by @ahstn in [#117](https://github.com/ahstn/oceans-llm/pull/117)

### :bug: Bug fixes
- *(api-keys)* Address rebase fallout and review findings by @ahstn
- *(gateway)* Normalize declarative identity config values by @ahstn
- *(gateway-store)* Guard seeded identity auth mutations by @ahstn
- *(admin)* Paginate models and redact provider cache by @ahstn
- *(gateway)* Keep local demo bootstrap-safe by @ahstn
- *(admin-ui)* Restore upstream model column layout by @ahstn in [#87](https://github.com/ahstn/oceans-llm/pull/87)
- *(ui)* Fixing overscroll on main body content by @ahstn

### Changed
- Implement live admin API key management by @ahstn
- *(api-keys)* Harden admin lifecycle architecture by @ahstn in [#73](https://github.com/ahstn/oceans-llm/pull/73)
- Harden documentation graph and workflows by @ahstn in [#74](https://github.com/ahstn/oceans-llm/pull/74)
- Simplify canonical page metadata by @ahstn
- *(observability)* Codify issue-54 runtime contract by @ahstn in [#76](https://github.com/ahstn/oceans-llm/pull/76)
- Fix declarative seed validation ordering by @ahstn
- *(main)* Resolve conflicts and harden migration reset detection by @ahstn
- *(gateway-store)* Rebaseline pre-v1 migrations by @ahstn in [#77](https://github.com/ahstn/oceans-llm/pull/77)
- Simplify local runtime setup with mise by @ahstn
- Updating gitignore by @ahstn
- Merge remote-tracking branch 'origin/codex/seed-local-demo-data' into codex/ui-preset-polish-sync by @ahstn
- Polish API key management flows by @ahstn
- Normalize generated admin API typings by @ahstn
- Merge branch 'main' into codex/models-page-scroll-refresh by @ahstn
- Fix admin UI localhost SSR auth flow by @ahstn
- Adding images/screenshots by @ahstn
- *(adr)* Record admin logout decision by @ahstn
- Merge origin/main into request log payload policy by @ahstn
- Align payload policy OpenAPI limits by @ahstn




## [0.5.0] - 2026-03-29
### :rocket: New features
- *(ops)* Harden migrations and adopt pitchfork-first local postgres by @ahstn
- *(gateway)* Tighten accounting and request-log contracts by @ahstn in [#55](https://github.com/ahstn/oceans-llm/pull/55)
- *(gateway)* Add budget threshold alerting by @ahstn in [#58](https://github.com/ahstn/oceans-llm/pull/58)
- *(identity)* Harden admin lifecycle and team membership workflows by @ahstn in [#63](https://github.com/ahstn/oceans-llm/pull/63)
- *(gateway)* Add caller tags to request logs by @ahstn in [#62](https://github.com/ahstn/oceans-llm/pull/62)
- *(admin)* Generate live control-plane API contract by @ahstn in [#72](https://github.com/ahstn/oceans-llm/pull/72)

### :bug: Bug fixes
- *(ci)* Skip postgres install in ci by @ahstn
- *(gateway)* Include budget id in alert dedupe by @ahstn
- *(identity)* Address review feedback after rebase by @ahstn
- *(admin)* Stabilize generated admin contract artifacts by @ahstn
- *(gateway)* Expose test metrics in debug builds by @ahstn
- *(observability)* Harden chat metrics and streamed request logging by @ahstn in [#70](https://github.com/ahstn/oceans-llm/pull/70)
- *(gateway)* Drop duplicate stream error parsing by @ahstn
- *(gateway)* Finalize stream collector before success path by @ahstn
- *(store)* Guard postgres metadata cleanup migration by @ahstn
- *(observability)* Remove fallback-era request metadata by @ahstn in [#71](https://github.com/ahstn/oceans-llm/pull/71)

### Changed
- Refactor migration hook exposure and simplify local postgres guidance by @ahstn
- Add contributing guide by @ahstn
- Expand canonical operator references by @ahstn
- Harden documentation graph by @ahstn in [#56](https://github.com/ahstn/oceans-llm/pull/56)
- Merge branch 'main' into codex/post-success-accounting-request-log-contracts by @ahstn
- Merge branch 'main' into codex/issues-3-14-hardening-pitchfork by @ahstn
- *(gateway-store)* Harden migrations and simplify local postgres workflow by @ahstn in [#57](https://github.com/ahstn/oceans-llm/pull/57)
- Implement admin identity lifecycle hardening by @ahstn
- *(adr)* Record identity lifecycle hardening by @ahstn
- *(identity)* Tighten lifecycle boundaries by @ahstn
- Add request caller tags to observability by @ahstn
- *(adr)* Expand request log caller tag decision record by @ahstn
- *(observability)* Tighten request log tag filters by @ahstn
- *(main)* Integrate latest observability changes by @ahstn
- *(main)* Absorb latest observability cleanup by @ahstn
- *(version)* V0.5.0 by @ahstn




## [0.4.0] - 2026-03-17
### :rocket: New features
- *(auth)* Add bootstrap admin login flow by @ahstn
- *(identity)* Add user signup and onboarding flow by @ahstn in [#12](https://github.com/ahstn/oceans-llm/pull/12)
- *(admin-ui)* Add team management flow by @ahstn in [#13](https://github.com/ahstn/oceans-llm/pull/13)
- *(deploy)* Add local and GHCR compose stacks by @ahstn in [#15](https://github.com/ahstn/oceans-llm/pull/15)
- *(gateway)* Add postgres runtime backend by @ahstn
- *(gateway)* Harden store migrations and runtime cli by @ahstn
- *(gateway)* Harden model alias resolution by @ahstn
- *(gateway)* Add durable usage ledger accounting by @ahstn in [#41](https://github.com/ahstn/oceans-llm/pull/41)
- *(admin-ui)* Refresh theme shell and auth surfaces by @ahstn
- *(admin-ui)* Add identity empty states and share flows by @ahstn
- *(admin-ui)* Improve responsive data surfaces by @ahstn
- *(ui)* Updating requests logs page by @ahstn
- *(admin-ui)* Refresh admin control plane surfaces by @ahstn in [#42](https://github.com/ahstn/oceans-llm/pull/42)
- *(gateway)* Enforce capability-aware routing before provider execution by @ahstn
- *(gateway)* Complete provider-neutral core boundary and capability-aware routing by @ahstn in [#43](https://github.com/ahstn/oceans-llm/pull/43)
- *(gateway)* Support model aliases by @ahstn in [#40](https://github.com/ahstn/oceans-llm/pull/40)
- *(gateway)* Close embeddings and openai-compat streaming runtime gaps by @ahstn
- *(gateway)* Simplify v1 runtime routing and streaming by @ahstn in [#47](https://github.com/ahstn/oceans-llm/pull/47)
- *(spend)* Ship spend reporting and team budget controls by @ahstn
- *(spend)* Deliver live spend reporting and team budget controls by @ahstn in [#48](https://github.com/ahstn/oceans-llm/pull/48)
- Complete observability foundations by @ahstn
- *(observability)* Complete runtime metrics and request-log evolution by @ahstn in [#51](https://github.com/ahstn/oceans-llm/pull/51)

### :bug: Bug fixes
- *(gateway)* Restore lint and test green by @ahstn in [#36](https://github.com/ahstn/oceans-llm/pull/36)
- *(e2e)* Resolve mise from environment by @ahstn
- *(gateway)* Default maintenance task config by @ahstn
- *(smoke)* Make test task shell-compatible by @ahstn
- *(postgres)* Correct migration status lookup by @ahstn
- *(smoke)* Check gateway port by @ahstn
- *(gateway)* Address alias edge cases and CI regressions by @ahstn
- *(gateway-store)* Cast Postgres spend sums to bigint by @ahstn
- *(ci)* Provide dummy secondary OpenAI key for smoke runs by @ahstn
- *(providers)* Enforce payload-aware done handling in SSE by @ahstn
- *(gateway)* Satisfy clippy self convention for operation labels by @ahstn
- *(admin-ui)* Align page composition and copy across control plane by @ahstn
- *(spend)* Enforce hard limits before provider calls by @ahstn
- Add owner indexes for request logs by @ahstn
- *(ci)* Satisfy lint and harden request logging by @ahstn
- *(ci)* Restore chat log metadata and migration assertions by @ahstn

### Changed
- Post release tasks by @ahstn
- Removing old semantic release setup by @ahstn
- Implement user signup and onboarding flow by @ahstn
- Fix local admin UI gateway routing by @ahstn
- Merge origin/main into feat/team-creation by @ahstn
- Adding adr by @ahstn
- *(ui)* Request log table padding fixes by @ahstn
- *(gateway)* Decouple provider execution from OpenAI DTOs by @ahstn
- *(adr)* Record capability-aware route gating decision by @ahstn
- Merge origin/main into codex/model-aliases by @ahstn
- Preserve observability response metadata by @ahstn
- Update mise config by @ahstn
- Resolve conflicts by @ahstn
- *(version)* V0.4.0 by @ahstn




## [0.1.0] - 2026-03-08
### :rocket: New features
- Initial commit by @ahstn
- Add admin-ui crate with tanstack start control plane by @ahstn
- Add admin-ui crate with TanStack Start control plane shell by @ahstn in [#1](https://github.com/ahstn/oceans-llm/pull/1)
- *(gateway)* Add foundational API, service, store, and provider crates by @ahstn
- *(gateway)* Implement vertex-first chat provider foundation by @ahstn
- *(gateway)* Add Vertex-first chat execution foundation by @ahstn in [#10](https://github.com/ahstn/oceans-llm/pull/10)

### Changed
- Add pull request template by @ahstn
- Fix admin UI upstream loopback and restore Tailwind styling by @ahstn
- Fix admin UI local proxy reliability and Tailwind rendering by @ahstn in [#2](https://github.com/ahstn/oceans-llm/pull/2)
- Add issue template and gh workflow reminders by @ahstn
- Split issue templates into feature and bug forms by @ahstn
- Add dedicated feature/bug issue templates by @ahstn in [#9](https://github.com/ahstn/oceans-llm/pull/9)
- Implement identity and user management foundation by @ahstn
- Harden budget accounting precision and policy docs by @ahstn
- Identity foundation and budget accounting hardening by @ahstn in [#5](https://github.com/ahstn/oceans-llm/pull/5)
- *(adr)* Add attribution note to vertex foundation ADR by @ahstn
- Implement request logging and Vertex stream guards by @ahstn
- Add hybrid pricing catalog support by @ahstn
- Adding fallback pricing data by @ahstn
- Fix Vertex stream decoding and terminal state by @ahstn
- Updating documentation by @ahstn
- *(version)* V0.1.0 by @ahstn




[0.40.0]: https://github.com/ahstn/oceans-llm/compare/v0.39.0...v0.40.0
[0.39.0]: https://github.com/ahstn/oceans-llm/compare/v0.38.0...v0.39.0
[0.38.0]: https://github.com/ahstn/oceans-llm/compare/v0.37.0...v0.38.0
[0.37.0]: https://github.com/ahstn/oceans-llm/compare/v0.36.0...v0.37.0
[0.36.0]: https://github.com/ahstn/oceans-llm/compare/v0.35.0...v0.36.0
[0.35.0]: https://github.com/ahstn/oceans-llm/compare/v0.34.0...v0.35.0
[0.34.0]: https://github.com/ahstn/oceans-llm/compare/v0.33.1...v0.34.0
[0.33.1]: https://github.com/ahstn/oceans-llm/compare/v0.33.0...v0.33.1
[0.33.0]: https://github.com/ahstn/oceans-llm/compare/v0.32.0...v0.33.0
[0.32.0]: https://github.com/ahstn/oceans-llm/compare/v0.31.0...v0.32.0
[0.31.0]: https://github.com/ahstn/oceans-llm/compare/v0.30.0...v0.31.0
[0.30.0]: https://github.com/ahstn/oceans-llm/compare/v0.29.0...v0.30.0
[0.29.0]: https://github.com/ahstn/oceans-llm/compare/v0.28.0...v0.29.0
[0.28.0]: https://github.com/ahstn/oceans-llm/compare/v0.27.0...v0.28.0
[0.27.0]: https://github.com/ahstn/oceans-llm/compare/v0.26.0...v0.27.0
[0.26.0]: https://github.com/ahstn/oceans-llm/compare/v0.25.0...v0.26.0
[0.25.0]: https://github.com/ahstn/oceans-llm/compare/v0.24.0...v0.25.0
[0.24.0]: https://github.com/ahstn/oceans-llm/compare/v0.23.0...v0.24.0
[0.23.0]: https://github.com/ahstn/oceans-llm/compare/v0.22.0...v0.23.0
[0.22.0]: https://github.com/ahstn/oceans-llm/compare/v0.21.0...v0.22.0
[0.21.0]: https://github.com/ahstn/oceans-llm/compare/v0.20.1...v0.21.0
[0.20.1]: https://github.com/ahstn/oceans-llm/compare/v0.20.0...v0.20.1
[0.20.0]: https://github.com/ahstn/oceans-llm/compare/v0.19.0...v0.20.0
[0.19.0]: https://github.com/ahstn/oceans-llm/compare/v0.18.0...v0.19.0
[0.18.0]: https://github.com/ahstn/oceans-llm/compare/v0.17.0...v0.18.0
[0.17.0]: https://github.com/ahstn/oceans-llm/compare/v0.16.0...v0.17.0
[0.16.0]: https://github.com/ahstn/oceans-llm/compare/v0.15.0...v0.16.0
[0.15.0]: https://github.com/ahstn/oceans-llm/compare/v0.14.0...v0.15.0
[0.14.0]: https://github.com/ahstn/oceans-llm/compare/v0.13.0...v0.14.0
[0.13.0]: https://github.com/ahstn/oceans-llm/compare/v0.12.0...v0.13.0
[0.12.0]: https://github.com/ahstn/oceans-llm/compare/v0.8.0...v0.12.0
[0.8.0]: https://github.com/ahstn/oceans-llm/compare/v0.6.0...v0.8.0
[0.6.0]: https://github.com/ahstn/oceans-llm/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/ahstn/oceans-llm/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/ahstn/oceans-llm/compare/v0.1.0...v0.4.0
[0.1.0]: https://github.com/ahstn/oceans-llm/tree/v0.1.0

<!-- generated by git-cliff -->
