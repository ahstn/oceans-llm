//! Watermarked pre-aggregated rollups for observability and profile views.
//!
//! A background task periodically folds closed UTC hours and days from `request_logs` and
//! `usage_cost_events` into compact rollup tables (zero write amplification on the normal live
//! inference hot path). Read queries run inside a `REPEATABLE READ READ ONLY` transaction so
//! watermark lookups and closed-bucket + live-tail unions share a single MVCC snapshot. Late
//! writes behind a persisted watermark, out-of-band deletions, and retention purges serialize
//! on the same advisory lock as the refresh worker so rollups never drift from raw tables.

mod fold;
mod harness;
mod leaderboard;
mod usage;
mod usage_tokens;

use std::collections::{BTreeSet, HashMap};

pub(in crate::postgres_store) use harness::{
    list_harness_usage_bucket_aggregates, list_harness_usage_leaders, list_user_harness_daily_usage,
};
pub(in crate::postgres_store) use leaderboard::{
    list_usage_user_bucket_aggregates, list_usage_user_leaderboard,
};
pub(in crate::postgres_store) use usage::{
    list_usage_daily_aggregates, list_usage_model_aggregates, list_usage_owner_aggregates,
};
pub(in crate::postgres_store) use usage_tokens::{
    list_usage_model_token_daily_aggregates, list_usage_owner_token_daily_aggregates,
};

use super::*;
use fold::{
    fold_chunk, refold_single_bucket, upsert_late_request_log_delta, upsert_late_usage_delta,
};

const ROLLUP_HARNESS_HOURLY: &str = "harness_usage_hourly";
const ROLLUP_USAGE_HOURLY_OWNER: &str = "usage_hourly_owner";
const ROLLUP_USAGE_HOURLY_MODEL: &str = "usage_hourly_model";
const ROLLUP_USAGE_DAILY: &str = "usage_daily";
const ROLLUP_USER_HARNESS_DAILY: &str = "user_harness_daily";

/// Arbitrary fixed key ("oceansrl") for transaction-scoped advisory locks so multi-replica
/// refresh workers, deletes, purges, and late-event reconcilers serialize cleanly on a single
/// connection without deadlocking `database.max_connections = 1` pools.
const ROLLUP_ADVISORY_LOCK_KEY: i64 = 0x6f63_6561_6e73_726c;

const HOUR_SECS: i64 = 3_600;
const DAY_SECS: i64 = 86_400;
/// Lag closed-hour rollups by 1 hour so late/in-flight request writes settle before folding.
const SAFETY_LAG_SECS: i64 = HOUR_SECS;
/// Trigger a watermark check on writes older than 30 minutes (half the safety lag) so normal
/// live inference never queries the watermark table while delayed batches always reconcile.
const LATE_WRITE_CHECK_LAG_SECS: i64 = HOUR_SECS / 2;
/// Process at most 1 UTC day per chunk transaction so backfills stay fast and yield the pool.
const CHUNK_SECS: i64 = DAY_SECS;
/// Bound chunks per refresh invocation so a single tick always finishes promptly.
const MAX_CHUNKS_PER_ROLLUP: usize = 120;
/// Targeted single-bucket refold thresholds before falling back to rewinding from the oldest
/// affected bucket (keeps single/small deletes surgical and bulk re-seeds fast).
const MAX_TARGETED_HOURLY_REFOLDS: usize = 8;
const MAX_TARGETED_DAILY_REFOLDS: usize = 2;

const USAGE_ROLLUP_KINDS: &[RollupKind] = &[
    RollupKind::UsageHourlyOwner,
    RollupKind::UsageHourlyModel,
    RollupKind::UsageDaily,
];
const HARNESS_ROLLUP_KINDS: &[RollupKind] =
    &[RollupKind::HarnessHourly, RollupKind::UserHarnessDaily];

#[derive(Clone, Copy)]
pub(super) enum RollupKind {
    HarnessHourly,
    UserHarnessDaily,
    UsageHourlyOwner,
    UsageHourlyModel,
    UsageDaily,
}

impl RollupKind {
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::HarnessHourly => ROLLUP_HARNESS_HOURLY,
            Self::UserHarnessDaily => ROLLUP_USER_HARNESS_DAILY,
            Self::UsageHourlyOwner => ROLLUP_USAGE_HOURLY_OWNER,
            Self::UsageHourlyModel => ROLLUP_USAGE_HOURLY_MODEL,
            Self::UsageDaily => ROLLUP_USAGE_DAILY,
        }
    }

    pub(super) const fn source_table(self) -> &'static str {
        match self {
            Self::HarnessHourly | Self::UserHarnessDaily => "request_logs",
            Self::UsageHourlyOwner | Self::UsageHourlyModel | Self::UsageDaily => {
                "usage_cost_events"
            }
        }
    }

    pub(super) const fn rollup_table(self) -> &'static str {
        match self {
            Self::HarnessHourly => "harness_usage_hourly_rollups",
            Self::UserHarnessDaily => "user_harness_daily_rollups",
            Self::UsageHourlyOwner => "usage_hourly_owner_rollups",
            Self::UsageHourlyModel => "usage_hourly_model_rollups",
            Self::UsageDaily => "usage_daily_rollups",
        }
    }

    pub(super) const fn bucket_column(self) -> &'static str {
        match self {
            Self::HarnessHourly | Self::UsageHourlyOwner | Self::UsageHourlyModel => "bucket_start",
            Self::UserHarnessDaily | Self::UsageDaily => "day_start",
        }
    }

    pub(super) const fn granularity(self) -> i64 {
        match self {
            Self::HarnessHourly | Self::UsageHourlyOwner | Self::UsageHourlyModel => HOUR_SECS,
            Self::UserHarnessDaily | Self::UsageDaily => DAY_SECS,
        }
    }

    const fn max_targeted_refolds(self) -> usize {
        match self {
            Self::HarnessHourly | Self::UsageHourlyOwner | Self::UsageHourlyModel => {
                MAX_TARGETED_HOURLY_REFOLDS
            }
            Self::UserHarnessDaily | Self::UsageDaily => MAX_TARGETED_DAILY_REFOLDS,
        }
    }
}

impl PostgresStore {
    /// Advances all observability rollup watermarks up to the latest settled hour/day.
    /// Each chunk acquires a transaction-scoped advisory lock on its own single connection so
    /// single-connection pools (`database.max_connections = 1`) never deadlock and concurrent
    /// resets/deletes cannot be overwritten by a stale in-memory cursor.
    pub async fn refresh_observability_rollups(
        &self,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let now_s = now.unix_timestamp();
        let hourly_target = (now_s - SAFETY_LAG_SECS).div_euclid(HOUR_SECS) * HOUR_SECS;
        let daily_target = (now_s - SAFETY_LAG_SECS).div_euclid(DAY_SECS) * DAY_SECS;

        let schedule = [
            (RollupKind::HarnessHourly, hourly_target),
            (RollupKind::UserHarnessDaily, daily_target),
            (RollupKind::UsageHourlyOwner, hourly_target),
            (RollupKind::UsageHourlyModel, hourly_target),
            (RollupKind::UsageDaily, daily_target),
        ];

        for (kind, target) in schedule {
            let acquired = advance_rollup(
                &self.pool,
                &self.max_rollup_watermark_s,
                kind,
                target,
                now_s,
            )
            .await?;
            if !acquired {
                return Ok(());
            }
        }

        Ok(())
    }

    /// Clears all observability rollup tables and watermarks atomically under the rollup writer
    /// lock so a post-upgrade or operator-triggered rebuild starts from a clean slate.
    pub async fn reset_observability_rollups(&self) -> Result<(), StoreError> {
        let mut tx = self.pool.begin().await.map_err(to_write_error)?;
        lock_rollup_writer(&mut tx).await?;
        for kind in [
            RollupKind::HarnessHourly,
            RollupKind::UserHarnessDaily,
            RollupKind::UsageHourlyOwner,
            RollupKind::UsageHourlyModel,
            RollupKind::UsageDaily,
        ] {
            let delete_sql = format!("DELETE FROM {}", kind.rollup_table());
            sqlx::query(&delete_sql)
                .execute(&mut *tx)
                .await
                .map_err(to_write_error)?;
        }
        sqlx::query("DELETE FROM observability_rollup_watermarks")
            .execute(&mut *tx)
            .await
            .map_err(to_write_error)?;
        tx.commit().await.map_err(to_write_error)?;
        self.max_rollup_watermark_s.store(0, Ordering::Relaxed);
        Ok(())
    }
}

/// Fast in-memory check for whether a newly inserted row could fall behind an already-folded
/// rollup watermark. Normal live inference hits neither condition and incurs zero DB overhead.
pub(super) fn might_be_behind_watermark(
    occurred_s: i64,
    max_known_watermark_s: &AtomicI64,
) -> bool {
    let safety_threshold = OffsetDateTime::now_utc().unix_timestamp() - LATE_WRITE_CHECK_LAG_SECS;
    occurred_s < safety_threshold || occurred_s < max_known_watermark_s.load(Ordering::Relaxed)
}

/// Acquires the blocking transaction-scoped rollup writer lock inside `tx`.
pub(super) async fn lock_rollup_writer(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
) -> Result<(), StoreError> {
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(ROLLUP_ADVISORY_LOCK_KEY)
        .execute(&mut **tx)
        .await
        .map_err(to_write_error)?;
    Ok(())
}

/// Reconciles usage rollups after an out-of-band delete within the caller's locked transaction.
pub(super) async fn reconcile_deleted_usage_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    occurred_timestamps: &[i64],
) -> Result<(), StoreError> {
    reconcile_rollups_for_timestamps_tx(tx, USAGE_ROLLUP_KINDS, occurred_timestamps).await
}

/// Reconciles harness rollups after an out-of-band delete within the caller's locked transaction.
pub(super) async fn reconcile_deleted_request_logs_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    occurred_timestamps: &[i64],
) -> Result<(), StoreError> {
    reconcile_rollups_for_timestamps_tx(tx, HARNESS_ROLLUP_KINDS, occurred_timestamps).await
}

/// Applies a single late-arriving usage ledger row (e.g. a delayed batch completion whose
/// provider `completed_at` precedes a persisted watermark) as O(1) additive delta upserts inside
/// the insert transaction so late charges never trigger full-day raw scans on the write path.
pub(super) async fn apply_late_usage_delta_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    event: &UsageLedgerRecord,
) -> Result<(), StoreError> {
    lock_rollup_writer(tx).await?;
    let watermarks = read_watermarks_tx(
        tx,
        &[
            ROLLUP_USAGE_HOURLY_OWNER,
            ROLLUP_USAGE_HOURLY_MODEL,
            ROLLUP_USAGE_DAILY,
        ],
    )
    .await?;
    let occurred_s = event.occurred_at.unix_timestamp();
    let hour_bucket = occurred_s.div_euclid(HOUR_SECS) * HOUR_SECS;
    let day_bucket = occurred_s.div_euclid(DAY_SECS) * DAY_SECS;
    let apply_hourly_owner = watermarks
        .get(ROLLUP_USAGE_HOURLY_OWNER)
        .is_some_and(|&wm| wm > hour_bucket);
    let apply_hourly_model = watermarks
        .get(ROLLUP_USAGE_HOURLY_MODEL)
        .is_some_and(|&wm| wm > hour_bucket);
    let apply_daily = watermarks
        .get(ROLLUP_USAGE_DAILY)
        .is_some_and(|&wm| wm > day_bucket);
    if apply_hourly_owner || apply_hourly_model || apply_daily {
        upsert_late_usage_delta(
            tx,
            event,
            apply_hourly_owner,
            apply_hourly_model,
            apply_daily,
        )
        .await?;
    }
    Ok(())
}

/// Applies a single late-arriving request log as O(1) additive delta upserts inside the insert
/// transaction whenever a harness rollup watermark already covers the row's bucket.
pub(super) async fn apply_late_request_log_delta_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    log: &RequestLogRecord,
) -> Result<(), StoreError> {
    lock_rollup_writer(tx).await?;
    let watermarks =
        read_watermarks_tx(tx, &[ROLLUP_HARNESS_HOURLY, ROLLUP_USER_HARNESS_DAILY]).await?;
    let occurred_s = log.occurred_at.unix_timestamp();
    let hour_bucket = occurred_s.div_euclid(HOUR_SECS) * HOUR_SECS;
    let day_bucket = occurred_s.div_euclid(DAY_SECS) * DAY_SECS;
    let apply_harness_hourly = watermarks
        .get(ROLLUP_HARNESS_HOURLY)
        .is_some_and(|&wm| wm > hour_bucket);
    let apply_user_harness_daily = log.user_id.is_some()
        && watermarks
            .get(ROLLUP_USER_HARNESS_DAILY)
            .is_some_and(|&wm| wm > day_bucket);
    if apply_harness_hourly || apply_user_harness_daily {
        upsert_late_request_log_delta(tx, log, apply_harness_hourly, apply_user_harness_daily)
            .await?;
    }
    Ok(())
}

/// Reconciles harness rollups inside a retention-purge batch transaction after deleting the
/// oldest batch (`ORDER BY occurred_at, request_log_id LIMIT N`). Every bucket strictly older
/// than `max_deleted_s` is now empty and removed directly; the single boundary hour/day
/// containing `max_deleted_s` is refolded if already behind the rollup watermark.
pub(super) async fn reconcile_purged_request_logs_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    max_deleted_s: i64,
) -> Result<(), StoreError> {
    for &kind in HARNESS_ROLLUP_KINDS {
        let granularity = kind.granularity();
        let max_floor = max_deleted_s.div_euclid(granularity) * granularity;
        let delete_sql = format!(
            "DELETE FROM {} WHERE {} < $1",
            kind.rollup_table(),
            kind.bucket_column()
        );
        sqlx::query(&delete_sql)
            .bind(max_floor)
            .execute(&mut **tx)
            .await
            .map_err(to_write_error)?;

        if let Some(watermark) = read_watermark_tx(tx, kind.name()).await?
            && watermark > max_floor
        {
            refold_single_bucket(tx, kind, max_floor).await?;
        }
    }
    Ok(())
}

async fn reconcile_rollups_for_timestamps_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    kinds: &[RollupKind],
    occurred_timestamps: &[i64],
) -> Result<(), StoreError> {
    if occurred_timestamps.is_empty() {
        return Ok(());
    }
    let now_s = OffsetDateTime::now_utc().unix_timestamp();

    for &kind in kinds {
        let Some(watermark) = read_watermark_tx(tx, kind.name()).await? else {
            continue;
        };
        let granularity = kind.granularity();
        let affected_buckets: BTreeSet<i64> = occurred_timestamps
            .iter()
            .map(|&ts| ts.div_euclid(granularity) * granularity)
            .filter(|&bucket| bucket < watermark)
            .collect();
        if affected_buckets.is_empty() {
            continue;
        }

        if affected_buckets.len() <= kind.max_targeted_refolds() {
            for bucket in affected_buckets {
                refold_single_bucket(tx, kind, bucket).await?;
            }
        } else {
            let min_bucket = *affected_buckets.first().expect("non-empty set");
            let delete_sql = format!(
                "DELETE FROM {} WHERE {} >= $1",
                kind.rollup_table(),
                kind.bucket_column()
            );
            sqlx::query(&delete_sql)
                .bind(min_bucket)
                .execute(&mut **tx)
                .await
                .map_err(to_write_error)?;

            if min_bucket > 0 {
                sqlx::query(
                    "UPDATE observability_rollup_watermarks
                     SET watermark_epoch_s = $1, updated_at = $2
                     WHERE rollup_name = $3",
                )
                .bind(min_bucket)
                .bind(now_s)
                .bind(kind.name())
                .execute(&mut **tx)
                .await
                .map_err(to_write_error)?;
            } else {
                sqlx::query("DELETE FROM observability_rollup_watermarks WHERE rollup_name = $1")
                    .bind(kind.name())
                    .execute(&mut **tx)
                    .await
                    .map_err(to_write_error)?;
            }
        }
    }

    Ok(())
}

/// Opens a `REPEATABLE READ READ ONLY` transaction so watermark lookups and subsequent
/// rollup + live-tail queries share the exact same PostgreSQL MVCC snapshot.
pub(super) async fn begin_consistent_read(
    pool: &PgPool,
) -> Result<sqlx::Transaction<'_, sqlx::Postgres>, StoreError> {
    let mut tx = pool.begin().await.map_err(to_query_error)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(to_query_error)?;
    Ok(tx)
}

async fn read_watermark_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    rollup_name: &str,
) -> Result<Option<i64>, StoreError> {
    sqlx::query_scalar(
        "SELECT watermark_epoch_s FROM observability_rollup_watermarks WHERE rollup_name = $1",
    )
    .bind(rollup_name)
    .fetch_optional(&mut **tx)
    .await
    .map_err(to_query_error)
}

pub(super) async fn read_watermarks_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    rollup_names: &[&str],
) -> Result<HashMap<String, i64>, StoreError> {
    let rows = sqlx::query(
        "SELECT rollup_name, watermark_epoch_s
         FROM observability_rollup_watermarks
         WHERE rollup_name = ANY($1)",
    )
    .bind(rollup_names)
    .fetch_all(&mut **tx)
    .await
    .map_err(to_query_error)?;

    let mut map = HashMap::with_capacity(rows.len());
    for row in rows {
        let name: String = row.try_get(0).map_err(to_query_error)?;
        let watermark: i64 = row.try_get(1).map_err(to_query_error)?;
        map.insert(name, watermark);
    }
    Ok(map)
}

pub(super) fn aligned_cutoff_from_watermark(
    watermark: Option<i64>,
    granularity: i64,
    window_start: i64,
    window_end: i64,
) -> Option<i64> {
    if window_start <= 0 || window_start % granularity != 0 || window_end <= window_start {
        return None;
    }
    let watermark = watermark?;
    let cutoff = window_end.min(watermark);
    if cutoff <= window_start {
        return None;
    }
    let aligned = (cutoff / granularity) * granularity;
    (aligned > window_start).then_some(aligned)
}

/// Returns the maximal `[rollup_start, rollup_end)` range of complete `granularity` buckets
/// inside `[window_start, min(window_end, watermark))`, even when `window_start` falls mid-bucket
/// (such as noon-aligned 12-hour leaderboard windows over daily rollups).
pub(super) fn aligned_inner_range(
    watermark: Option<i64>,
    granularity: i64,
    window_start: i64,
    window_end: i64,
) -> Option<(i64, i64)> {
    if window_start <= 0 || window_end <= window_start {
        return None;
    }
    let watermark = watermark?;
    let rollup_start = ((window_start + granularity - 1).div_euclid(granularity)) * granularity;
    let cutoff = window_end.min(watermark);
    if cutoff <= rollup_start {
        return None;
    }
    let rollup_end = cutoff.div_euclid(granularity) * granularity;
    (rollup_end > rollup_start).then_some((rollup_start, rollup_end))
}

/// Returns the aligned rollup cutoff `min(window_end, watermark)` inside `tx` if the window
/// starts on a `granularity` boundary and the rollup covers at least one bucket inside it.
pub(super) async fn aligned_cutoff_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    rollup_name: &str,
    granularity: i64,
    window_start: i64,
    window_end: i64,
) -> Result<Option<i64>, StoreError> {
    if window_start <= 0 || window_start % granularity != 0 || window_end <= window_start {
        return Ok(None);
    }
    let watermark = read_watermark_tx(tx, rollup_name).await?;
    Ok(aligned_cutoff_from_watermark(
        watermark,
        granularity,
        window_start,
        window_end,
    ))
}

async fn advance_rollup(
    pool: &PgPool,
    max_watermark_tracker: &AtomicI64,
    kind: RollupKind,
    target_watermark: i64,
    now_s: i64,
) -> Result<bool, StoreError> {
    if target_watermark <= 0 {
        return Ok(true);
    }
    let rollup_name = kind.name();
    let granularity = kind.granularity();

    for _ in 0..MAX_CHUNKS_PER_ROLLUP {
        let mut tx = pool.begin().await.map_err(to_write_error)?;
        let acquired: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock($1)")
            .bind(ROLLUP_ADVISORY_LOCK_KEY)
            .fetch_one(&mut *tx)
            .await
            .map_err(to_write_error)?;
        if !acquired {
            return Ok(false);
        }

        let cursor = match read_watermark_tx(&mut tx, rollup_name).await? {
            Some(existing) => existing,
            None => {
                let min_ts: Option<i64> = sqlx::query_scalar(&format!(
                    "SELECT MIN(occurred_at) FROM {}",
                    kind.source_table()
                ))
                .fetch_one(&mut *tx)
                .await
                .map_err(to_query_error)?;
                let Some(min_ts) = min_ts else {
                    tx.commit().await.map_err(to_write_error)?;
                    return Ok(true);
                };
                min_ts.div_euclid(granularity) * granularity
            }
        };

        if cursor >= target_watermark {
            max_watermark_tracker.fetch_max(cursor, Ordering::Relaxed);
            tx.commit().await.map_err(to_write_error)?;
            return Ok(true);
        }

        let next = (cursor + CHUNK_SECS).min(target_watermark);
        sqlx::query("SET LOCAL statement_timeout = '60s'")
            .execute(&mut *tx)
            .await
            .map_err(to_write_error)?;
        fold_chunk(&mut tx, kind, cursor, next).await?;
        sqlx::query(
            r#"
            INSERT INTO observability_rollup_watermarks (rollup_name, watermark_epoch_s, updated_at)
            VALUES ($1, $2, $3)
            ON CONFLICT (rollup_name) DO UPDATE SET
                watermark_epoch_s = EXCLUDED.watermark_epoch_s,
                updated_at = EXCLUDED.updated_at
            "#,
        )
        .bind(rollup_name)
        .bind(next)
        .bind(now_s)
        .execute(&mut *tx)
        .await
        .map_err(to_write_error)?;
        tx.commit().await.map_err(to_write_error)?;
        max_watermark_tracker.fetch_max(next, Ordering::Relaxed);
    }

    Ok(true)
}
