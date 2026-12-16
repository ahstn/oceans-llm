# ADR Observability and Usage Rollups

- Date: 2026-12-07
- Status: Accepted

## Context

On multi-million-row PostgreSQL deployments (8M+ rows in `request_logs` and `usage_cost_events`), admin reporting views (`Usage Costs`, `Agent Harnesses`, `Leaderboard`, and `Profile`) scanned millions of raw rows on every cache miss. That drove repeated 10–15+ second loads, 503 timeouts at the 10-second admin proxy deadline, and writer CPU spikes on Aurora Serverless v2.

We considered three options:

1. **Synchronous triggers or write-path upserts on every inference request.** Rejected because it adds lock contention and write amplification to every inference request log and usage ledger insert.
2. **PostgreSQL materialized views (`REFRESH MATERIALIZED VIEW CONCURRENTLY`).** Rejected because full refreshes re-scan the entire table, cannot stay real-time without a live-tail union, and require large temporary sort/index space on multi-million-row tables.
3. **Watermarked asynchronous rollup tables with live-tail union (Postgres only).** Chosen because normal live inference incurs zero extra database writes, backfills advance in bounded 1-day chunks, and read queries stay real-time with exact numerical and `NULL` parity.

Local and small deployments use libSQL (`gateway.db`), where tables are small enough that reading raw tables directly is already fast and avoids maintaining dual SQLite/Postgres rollup SQL.

## Decision

Add migration `V88__observability_usage_rollups.sql` with five persisted rollup tables and one watermark table (`observability_rollup_watermarks`) on PostgreSQL, while libSQL keeps reading raw tables directly (`refresh_observability_rollups` and `reset_observability_rollups` are no-ops on `LibsqlStore`):

- `harness_usage_hourly_rollups` — powers Agent Harnesses (7d/31d leaders and time buckets).
- `user_harness_daily_rollups` — powers Profile (365d harness usage) and Leaderboard (top harness and tool cardinality averages).
- `usage_hourly_owner_rollups` — powers Usage Costs (daily totals, owner breakdown, owner token series) and Leaderboard (top users and 12h spend buckets).
- `usage_hourly_model_rollups` — powers Usage Costs (model breakdown and model token series).
- `usage_daily_rollups` — powers Profile (365d user spend/models/tokens) and Leaderboard (top models per user).

### Writer Invariants

1. **Single-writer serialization on one connection.** Every mutation to rollup tables or `observability_rollup_watermarks` acquires transaction-scoped `ROLLUP_ADVISORY_LOCK_KEY` (`pg_try_advisory_xact_lock` for background refresh chunks; `pg_advisory_xact_lock` for deletes, retention purges, late writes, and resets). Using a transaction-scoped lock on the chunk's own connection guarantees `database.max_connections = 1` pools never deadlock.
2. **Bounded chunking with watermark re-read.** `refresh_observability_rollups` folds closed UTC hours and days lagged by `SAFETY_LAG_SECS` (1 hour) in 1-day chunks (capped at 120 chunks per tick, with a 60-second `SET LOCAL statement_timeout`). Each chunk re-reads its watermark inside the locked transaction so an intervening reset or rewind can never be overwritten by a stale in-memory cursor.
3. **Zero hot-path overhead with O(1) late-write delta reconciliation.** Normal live inference writes rows with `occurred_at ≈ now`, strictly ahead of the 1-hour lagged watermark, and skips rollup work after an in-memory check (`might_be_behind_watermark`). When a late write arrives behind a persisted watermark (for example, a delayed batch completion in `batch_worker.rs` using the provider's `completed_at`), `insert_usage_ledger_if_absent` and `insert_request_log_with_attempts` acquire `ROLLUP_ADVISORY_LOCK_KEY` inside the write transaction and apply O(1) additive delta upserts (`apply_late_usage_delta_tx` / `apply_late_request_log_delta_tx`) to the affected rollup rows without scanning raw history.
4. **Atomic delete and retention-purge reconciliation.** Out-of-band deletions (`delete_usage_ledger_events_by_request_ids`, `delete_request_logs_by_request_ids`) acquire `ROLLUP_ADVISORY_LOCK_KEY` inside the delete transaction and either surgically refold affected buckets (small deletes) or rewind the watermark from the oldest affected bucket (bulk deletes). Retention purges (`purge_request_logs_older_than`) acquire `ROLLUP_ADVISORY_LOCK_KEY` per 1,000-row delete batch and reconcile emptied buckets plus the single boundary hour/day atomically in the same transaction (`reconcile_purged_request_logs_tx`), so any mid-purge crash or timeout leaves raw tables and rollups consistent.

### Reader Invariants

1. **Single MVCC snapshot.** Every rollup reader (`rollups/{harness,usage,usage_tokens,leaderboard}.rs`) executes inside a `REPEATABLE READ READ ONLY` transaction (`begin_consistent_read`) so watermark lookups and the `UNION ALL` of closed rollup buckets (`< cutoff`) with the live raw tail (`>= cutoff`) observe the exact same snapshot.
2. **Interior complete-day selection and automatic fallback.** When watermarks are absent or cover no complete bucket in the requested window, readers fall back to raw tables directly. For 12-hour noon-aligned leaderboard windows, `aligned_inner_range` reads the opening partial day from raw tables, all complete folded days from daily rollups, and the closing live tail from raw tables.

### Mixed-Version Deployment, Rollback, and Recovery Procedure

`V88` declares `ReaderCompatibility::RequiresReader(88)` in `crates/gateway-store/src/migration_registry.rs`. Once `V88` is applied, a `V87` gateway binary will refuse to start against the database rather than mutating `request_logs` or `usage_cost_events` behind persisted watermarks without reconciling rollups.

1. **Upgrading from `V87` to `V88` (rolling update with `pre-upgrade` migrations).**
   - Because `V87` pods already running before the migration remain live while draining (up to `terminationGracePeriodSeconds`), set `OBSERVABILITY_ROLLUP_REFRESH_ENABLED=false` on the `V88` deployment during the mixed-version rollout so `V88` does not publish watermarks while `V87` pods can still write delayed batch charges or run purges.
   - Wait until all `V87` pods have drained and terminated, then remove `OBSERVABILITY_ROLLUP_REFRESH_ENABLED=false` (or set it to `true`) so `V88` pods begin folding rollups.
   - If `V88` rolled out with background refresh enabled during the `V87` overlap, wait until all `V87` pods have drained and run `gateway rebuild-observability-rollups` before relying on rollup-backed reports.
2. **Rollback to `V87`.**
   - Because `V88` requires reader version 88, rolling back to `V87` requires restoring the pre-upgrade database backup (matching `docs/adr/2026-11-15-safe-helm-upgrades-and-rollback.md`).
   - If a non-reconciling writer or manual SQL ever mutates `request_logs` or `usage_cost_events` behind a persisted watermark, drain all non-reconciling writers and run `gateway rebuild-observability-rollups` (which atomically executes `reset_observability_rollups` under `ROLLUP_ADVISORY_LOCK_KEY` followed by `refresh_observability_rollups`) before `V88` resumes serving rollup-backed reports.

## Why

- Separating live-path writes from asynchronous hourly/daily folding cuts multi-million-row reporting queries from 5–15+ seconds (GBs of buffer reads) to tens of milliseconds while adding zero queries to live inference.
- Applying O(1) additive deltas on late writes keeps delayed batch accounting well inside the default 30-second connection statement timeout even on busy multi-million-row days.
- Declaring `RequiresReader(88)` makes the writer-reconciliation invariant fail-closed across rollbacks, paired with `OBSERVABILITY_ROLLUP_REFRESH_ENABLED` and `gateway rebuild-observability-rollups` for deterministic mixed-version upgrades and recovery.

## Trade-offs

- Any direct out-of-band SQL `UPDATE` or `DELETE` against `request_logs` or `usage_cost_events` outside repository methods requires running `gateway rebuild-observability-rollups` to re-sync closed buckets.
- Declaring `RequiresReader(88)` trades zero-restore `helm rollback` to `V87` for guaranteed protection against silent rollup drift from non-reconciling `V87` writers.
- `gateway rebuild-observability-rollups` processes up to `MAX_CHUNKS_PER_ROLLUP` (120 days) synchronously; histories longer than 120 days finish catching up on subsequent 60-second background ticks while readers serve the unfed tail from raw tables.

## Follow-ups

- Add an optional loop flag to `gateway rebuild-observability-rollups` if deployments retain more than 120 days of raw history and want a single synchronous backfill pass.
- Consider persisting a lightweight dirty-bucket table if future features introduce bulk historical backfills that should defer reconciliation to the background worker instead of applying per-row deltas.
