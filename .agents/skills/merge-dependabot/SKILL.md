---
name: merge-dependabot
description: Explicitly invoke to review and merge this repository's open Dependabot PRs one at a time.
---

# Merge Dependabot PRs

Invocation: `$merge-dependabot`. Invoking this skill authorizes sequential merges of the selected Dependabot PRs.

1. List open Dependabot PRs, for example: `mise exec -- gh pr list --repo ahstn/oceans-llm --state open --app dependabot --limit 100`. Inspect diffs, actual resolved versions, review feedback, mergeability, and existing CI; do not trust titles alone. Record the starting `origin/main` SHA so post-merge verification covers the full batch.
2. Order by dependency relationships first. Otherwise group by ecosystem and shared lockfile, handle smaller independent updates before broader runtime/authentication changes, and leave blocked PRs until repaired. Explain the chosen order briefly.
3. Read the repository's allowed merge methods. Process and merge PRs sequentially one at a time without waiting for per-PR CI between merges (unless branch protection requires passing checks on each PR). After each preceding merge, refresh the next PR's head SHA, resolve conflicts or dependency failures in an isolated worktree while preserving unrelated local changes, keep lockfiles consistent with manifests (`bun install --frozen-lockfile` / `cargo` lockfile check), and run targeted local checks on any repaired PR before pushing. Stop work on a PR when a substantive failure cannot be resolved within the dependency update, report the blocker, and continue independent PRs. Never bypass required checks, branch protections, or reviews.
4. Merge each ready PR with `gh pr merge <number> --repo ahstn/oceans-llm --merge --match-head-commit <verified-sha>` when merge commits are allowed. Confirm `state: MERGED` before advancing; never queue all PRs for auto-merge.
5. Once the selected batch is landed on `main`, run full local checks (`mise run lint` and applicable tests/builds), run `.agents/skills/verify-oceans-admin/scripts/control-oceans-admin plan <pre-batch-sha>`, follow `verify-oceans-admin` for runtime surfaces (and include its report in any created PR), and verify CI passes on `main`.
6. Re-list open Dependabot PRs and report merged PRs in order, fixes, verification, and anything remaining. Do not silently expand the batch to newly created PRs.
