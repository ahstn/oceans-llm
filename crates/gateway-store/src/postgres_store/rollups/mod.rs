//! Watermarked pre-aggregated rollups for observability and profile views.
//!
//! A background task periodically folds closed UTC hours and days from `request_logs` and
//! `usage_cost_events` into compact rollup tables (zero write amplification on the inference hot
//! path). Read queries union closed rollup buckets (`< watermark`) with the bounded live tail
//! (`>= watermark`) so every response stays real-time with exact numerical and NULL parity.

mod harness;
mod leaderboard;
mod usage;
mod usage_tokens;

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

const ROLLUP_HARNESS_HOURLY: &str = "harness_usage_hourly";
const ROLLUP_USAGE_HOURLY_OWNER: &str = "usage_hourly_owner";
const ROLLUP_USAGE_HOURLY_MODEL: &str = "usage_hourly_model";
const ROLLUP_USAGE_DAILY: &str = "usage_daily";
const ROLLUP_USER_HARNESS_DAILY: &str = "user_harness_daily";

/// Arbitrary fixed key ("oceansrl") for `pg_try_advisory_lock` so multi-replica gateways run a
/// single rollup writer at a time.
const ROLLUP_ADVISORY_LOCK_KEY: i64 = 0x6f63_6561_6e73_726c;

const HOUR_SECS: i64 = 3_600;
const DAY_SECS: i64 = 86_400;
/// Lag closed-hour rollups by 1 hour so late/in-flight request writes settle before folding.
const SAFETY_LAG_SECS: i64 = HOUR_SECS;
/// Process at most 1 UTC day per chunk transaction so backfills stay fast and lock-free.
const CHUNK_SECS: i64 = DAY_SECS;
/// Bound chunks per refresh invocation so a single tick always finishes promptly.
const MAX_CHUNKS_PER_ROLLUP: usize = 120;

const USAGE_ROLLUP_NAMES: &[&str] = &[
    ROLLUP_USAGE_HOURLY_OWNER,
    ROLLUP_USAGE_HOURLY_MODEL,
    ROLLUP_USAGE_DAILY,
];

#[derive(Clone, Copy)]
enum RollupKind {
    HarnessHourly,
    UserHarnessDaily,
    UsageHourlyOwner,
    UsageHourlyModel,
    UsageDaily,
}

impl RollupKind {
    const fn name(self) -> &'static str {
        match self {
            Self::HarnessHourly => ROLLUP_HARNESS_HOURLY,
            Self::UserHarnessDaily => ROLLUP_USER_HARNESS_DAILY,
            Self::UsageHourlyOwner => ROLLUP_USAGE_HOURLY_OWNER,
            Self::UsageHourlyModel => ROLLUP_USAGE_HOURLY_MODEL,
            Self::UsageDaily => ROLLUP_USAGE_DAILY,
        }
    }

    const fn source_table(self) -> &'static str {
        match self {
            Self::HarnessHourly | Self::UserHarnessDaily => "request_logs",
            Self::UsageHourlyOwner | Self::UsageHourlyModel | Self::UsageDaily => {
                "usage_cost_events"
            }
        }
    }

    const fn granularity(self) -> i64 {
        match self {
            Self::HarnessHourly | Self::UsageHourlyOwner | Self::UsageHourlyModel => HOUR_SECS,
            Self::UserHarnessDaily | Self::UsageDaily => DAY_SECS,
        }
    }
}

impl PostgresStore {
    /// Advances all observability rollup watermarks up to the latest settled hour/day.
    /// Returns `Ok(())` immediately if another replica holds the rollup advisory lock.
    pub async fn refresh_observability_rollups(
        &self,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        let mut lock_conn = self.pool.acquire().await.map_err(to_query_error)?;
        let acquired: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
            .bind(ROLLUP_ADVISORY_LOCK_KEY)
            .fetch_one(&mut *lock_conn)
            .await
            .map_err(to_query_error)?;
        if !acquired {
            return Ok(());
        }

        let now_s = now.unix_timestamp();
        let hourly_target = ((now_s - SAFETY_LAG_SECS).div_euclid(HOUR_SECS)) * HOUR_SECS;
        let daily_target = ((now_s - SAFETY_LAG_SECS).div_euclid(DAY_SECS)) * DAY_SECS;

        let refresh_result = async {
            advance_rollup(&self.pool, RollupKind::HarnessHourly, hourly_target, now_s).await?;
            advance_rollup(
                &self.pool,
                RollupKind::UserHarnessDaily,
                daily_target,
                now_s,
            )
            .await?;
            advance_rollup(
                &self.pool,
                RollupKind::UsageHourlyOwner,
                hourly_target,
                now_s,
            )
            .await?;
            advance_rollup(
                &self.pool,
                RollupKind::UsageHourlyModel,
                hourly_target,
                now_s,
            )
            .await?;
            advance_rollup(&self.pool, RollupKind::UsageDaily, daily_target, now_s).await?;
            Ok(())
        }
        .await;

        let _ = sqlx::query("SELECT pg_advisory_unlock($1)")
            .bind(ROLLUP_ADVISORY_LOCK_KEY)
            .execute(&mut *lock_conn)
            .await;

        refresh_result
    }
}

/// Resets usage rollup tables and watermarks after out-of-band deletions (e.g. demo seed resets).
pub(super) async fn reset_usage_rollups(pool: &PgPool) -> Result<(), StoreError> {
    let mut tx = pool.begin().await.map_err(to_write_error)?;
    for table in [
        "usage_hourly_owner_rollups",
        "usage_hourly_model_rollups",
        "usage_daily_rollups",
    ] {
        sqlx::query(&format!("DELETE FROM {table}"))
            .execute(&mut *tx)
            .await
            .map_err(to_write_error)?;
    }
    sqlx::query("DELETE FROM observability_rollup_watermarks WHERE rollup_name = ANY($1)")
        .bind(USAGE_ROLLUP_NAMES)
        .execute(&mut *tx)
        .await
        .map_err(to_write_error)?;
    tx.commit().await.map_err(to_write_error)?;
    Ok(())
}

async fn read_watermark(pool: &PgPool, rollup_name: &str) -> Result<Option<i64>, StoreError> {
    sqlx::query_scalar(
        "SELECT watermark_epoch_s FROM observability_rollup_watermarks WHERE rollup_name = $1",
    )
    .bind(rollup_name)
    .fetch_optional(pool)
    .await
    .map_err(to_query_error)
}

/// Returns the aligned rollup cutoff `min(window_end, watermark)` if the window starts on a
/// `granularity` boundary and the rollup already covers at least one bucket inside the window.
async fn aligned_cutoff(
    pool: &PgPool,
    rollup_name: &str,
    granularity: i64,
    window_start: i64,
    window_end: i64,
) -> Result<Option<i64>, StoreError> {
    if window_start <= 0 || window_start % granularity != 0 || window_end <= window_start {
        return Ok(None);
    }
    let Some(watermark) = read_watermark(pool, rollup_name).await? else {
        return Ok(None);
    };
    let cutoff = window_end.min(watermark);
    if cutoff <= window_start {
        return Ok(None);
    }
    let aligned = (cutoff / granularity) * granularity;
    Ok((aligned > window_start).then_some(aligned))
}

async fn advance_rollup(
    pool: &PgPool,
    kind: RollupKind,
    target_watermark: i64,
    now_s: i64,
) -> Result<(), StoreError> {
    if target_watermark <= 0 {
        return Ok(());
    }
    let rollup_name = kind.name();
    let granularity = kind.granularity();
    let mut cursor = match read_watermark(pool, rollup_name).await? {
        Some(existing) => existing,
        None => {
            let min_ts: Option<i64> = sqlx::query_scalar(&format!(
                "SELECT MIN(occurred_at) FROM {}",
                kind.source_table()
            ))
            .fetch_one(pool)
            .await
            .map_err(to_query_error)?;
            let Some(min_ts) = min_ts else {
                return Ok(());
            };
            (min_ts.div_euclid(granularity)) * granularity
        }
    };

    for _ in 0..MAX_CHUNKS_PER_ROLLUP {
        if cursor >= target_watermark {
            break;
        }
        let next = (cursor + CHUNK_SECS).min(target_watermark);
        let mut tx = pool.begin().await.map_err(to_write_error)?;
        sqlx::query("SET LOCAL statement_timeout = '60s'")
            .execute(&mut *tx)
            .await
            .map_err(to_write_error)?;
        match kind {
            RollupKind::HarnessHourly => fold_harness_hourly_chunk(&mut tx, cursor, next).await?,
            RollupKind::UserHarnessDaily => {
                fold_user_harness_daily_chunk(&mut tx, cursor, next).await?
            }
            RollupKind::UsageHourlyOwner => {
                fold_usage_hourly_owner_chunk(&mut tx, cursor, next).await?
            }
            RollupKind::UsageHourlyModel => {
                fold_usage_hourly_model_chunk(&mut tx, cursor, next).await?
            }
            RollupKind::UsageDaily => fold_usage_daily_chunk(&mut tx, cursor, next).await?,
        }
        sqlx::query(
            r#"
            INSERT INTO observability_rollup_watermarks (rollup_name, watermark_epoch_s, updated_at)
            VALUES ($1, $2, $3)
            ON CONFLICT (rollup_name) DO UPDATE SET
                watermark_epoch_s = GREATEST(observability_rollup_watermarks.watermark_epoch_s, EXCLUDED.watermark_epoch_s),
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
        cursor = next;
    }

    Ok(())
}

async fn fold_harness_hourly_chunk(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    from_s: i64,
    to_s: i64,
) -> Result<(), StoreError> {
    sqlx::query(
        r#"
        INSERT INTO harness_usage_hourly_rollups (
            bucket_start, agent_harness_key, min_agent_harness_label, request_count,
            prompt_tokens_count, prompt_tokens_sum,
            completion_tokens_count, completion_tokens_sum,
            total_tokens_count, total_tokens_sum
        )
        SELECT ((occurred_at / 3600) * 3600)::BIGINT AS bucket_start,
               agent_harness_key,
               MIN(agent_harness_label) AS min_agent_harness_label,
               COUNT(*)::BIGINT AS request_count,
               COUNT(prompt_tokens)::BIGINT AS prompt_tokens_count,
               COALESCE(SUM(prompt_tokens), 0)::BIGINT AS prompt_tokens_sum,
               COUNT(completion_tokens)::BIGINT AS completion_tokens_count,
               COALESCE(SUM(completion_tokens), 0)::BIGINT AS completion_tokens_sum,
               COUNT(total_tokens)::BIGINT AS total_tokens_count,
               COALESCE(SUM(total_tokens), 0)::BIGINT AS total_tokens_sum
        FROM request_logs
        WHERE occurred_at >= $1 AND occurred_at < $2
        GROUP BY 1, 2
        ON CONFLICT (bucket_start, agent_harness_key) DO UPDATE SET
            min_agent_harness_label = EXCLUDED.min_agent_harness_label,
            request_count = EXCLUDED.request_count,
            prompt_tokens_count = EXCLUDED.prompt_tokens_count,
            prompt_tokens_sum = EXCLUDED.prompt_tokens_sum,
            completion_tokens_count = EXCLUDED.completion_tokens_count,
            completion_tokens_sum = EXCLUDED.completion_tokens_sum,
            total_tokens_count = EXCLUDED.total_tokens_count,
            total_tokens_sum = EXCLUDED.total_tokens_sum
        "#,
    )
    .bind(from_s)
    .bind(to_s)
    .execute(&mut **tx)
    .await
    .map_err(to_write_error)?;
    Ok(())
}

async fn fold_user_harness_daily_chunk(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    from_s: i64,
    to_s: i64,
) -> Result<(), StoreError> {
    sqlx::query(
        r#"
        INSERT INTO user_harness_daily_rollups (
            day_start, user_id, agent_harness_key, min_agent_harness_label,
            request_count, total_tokens,
            referenced_mcp_server_count_sum, referenced_mcp_server_count_non_null,
            exposed_tool_count_sum, exposed_tool_count_non_null,
            invoked_tool_count_sum, invoked_tool_count_non_null,
            filtered_tool_count_sum, filtered_tool_count_non_null
        )
        SELECT ((occurred_at / 86400) * 86400)::BIGINT AS day_start,
               user_id,
               agent_harness_key,
               MIN(agent_harness_label) AS min_agent_harness_label,
               COUNT(*)::BIGINT AS request_count,
               COALESCE(SUM(total_tokens), 0)::BIGINT AS total_tokens,
               COALESCE(SUM(referenced_mcp_server_count), 0)::BIGINT,
               COUNT(referenced_mcp_server_count)::BIGINT,
               COALESCE(SUM(exposed_tool_count), 0)::BIGINT,
               COUNT(exposed_tool_count)::BIGINT,
               COALESCE(SUM(invoked_tool_count), 0)::BIGINT,
               COUNT(invoked_tool_count)::BIGINT,
               COALESCE(SUM(filtered_tool_count), 0)::BIGINT,
               COUNT(filtered_tool_count)::BIGINT
        FROM request_logs
        WHERE occurred_at >= $1 AND occurred_at < $2
          AND user_id IS NOT NULL
        GROUP BY 1, 2, 3
        ON CONFLICT (day_start, user_id, agent_harness_key) DO UPDATE SET
            min_agent_harness_label = EXCLUDED.min_agent_harness_label,
            request_count = EXCLUDED.request_count,
            total_tokens = EXCLUDED.total_tokens,
            referenced_mcp_server_count_sum = EXCLUDED.referenced_mcp_server_count_sum,
            referenced_mcp_server_count_non_null = EXCLUDED.referenced_mcp_server_count_non_null,
            exposed_tool_count_sum = EXCLUDED.exposed_tool_count_sum,
            exposed_tool_count_non_null = EXCLUDED.exposed_tool_count_non_null,
            invoked_tool_count_sum = EXCLUDED.invoked_tool_count_sum,
            invoked_tool_count_non_null = EXCLUDED.invoked_tool_count_non_null,
            filtered_tool_count_sum = EXCLUDED.filtered_tool_count_sum,
            filtered_tool_count_non_null = EXCLUDED.filtered_tool_count_non_null
        "#,
    )
    .bind(from_s)
    .bind(to_s)
    .execute(&mut **tx)
    .await
    .map_err(to_write_error)?;
    Ok(())
}

async fn fold_usage_hourly_owner_chunk(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    from_s: i64,
    to_s: i64,
) -> Result<(), StoreError> {
    sqlx::query(
        r#"
        INSERT INTO usage_hourly_owner_rollups (
            bucket_start, owner_kind, owner_id, request_count, priced_cost_nanos,
            priced_request_count, unpriced_request_count, usage_missing_request_count,
            prompt_tokens, completion_tokens, uncached_input_tokens,
            cache_read_tokens, cache_write_tokens, incomplete_cache_rows
        )
        SELECT ((occurred_at / 3600) * 3600)::BIGINT AS bucket_start,
               CASE
                   WHEN user_id IS NOT NULL THEN 'user'
                   WHEN service_account_id IS NOT NULL THEN 'service_account'
                   ELSE 'orphaned'
               END AS owner_kind,
               COALESCE(user_id, service_account_id, '') AS owner_id,
               COUNT(*)::BIGINT,
               COALESCE(SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated')
                   THEN computed_cost_nanos ELSE 0 END), 0)::BIGINT,
               SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated') THEN 1 ELSE 0 END)::BIGINT,
               SUM(CASE WHEN pricing_status = 'unpriced' THEN 1 ELSE 0 END)::BIGINT,
               SUM(CASE WHEN pricing_status = 'usage_missing' THEN 1 ELSE 0 END)::BIGINT,
               COALESCE(SUM(prompt_tokens), 0)::BIGINT,
               COALESCE(SUM(completion_tokens), 0)::BIGINT,
               COALESCE(SUM(uncached_input_tokens), 0)::BIGINT,
               COALESCE(SUM(cache_read_tokens), 0)::BIGINT,
               COALESCE(SUM(cache_write_tokens), 0)::BIGINT,
               COUNT(CASE WHEN prompt_tokens IS NOT NULL
                   AND (uncached_input_tokens IS NULL
                        OR cache_read_tokens IS NULL
                        OR cache_write_tokens IS NULL) THEN 1 END)::BIGINT
        FROM usage_cost_events
        WHERE occurred_at >= $1 AND occurred_at < $2
        GROUP BY 1, 2, 3
        ON CONFLICT (bucket_start, owner_kind, owner_id) DO UPDATE SET
            request_count = EXCLUDED.request_count,
            priced_cost_nanos = EXCLUDED.priced_cost_nanos,
            priced_request_count = EXCLUDED.priced_request_count,
            unpriced_request_count = EXCLUDED.unpriced_request_count,
            usage_missing_request_count = EXCLUDED.usage_missing_request_count,
            prompt_tokens = EXCLUDED.prompt_tokens,
            completion_tokens = EXCLUDED.completion_tokens,
            uncached_input_tokens = EXCLUDED.uncached_input_tokens,
            cache_read_tokens = EXCLUDED.cache_read_tokens,
            cache_write_tokens = EXCLUDED.cache_write_tokens,
            incomplete_cache_rows = EXCLUDED.incomplete_cache_rows
        "#,
    )
    .bind(from_s)
    .bind(to_s)
    .execute(&mut **tx)
    .await
    .map_err(to_write_error)?;
    Ok(())
}

async fn fold_usage_hourly_model_chunk(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    from_s: i64,
    to_s: i64,
) -> Result<(), StoreError> {
    sqlx::query(
        r#"
        INSERT INTO usage_hourly_model_rollups (
            bucket_start, owner_kind, model_id, upstream_model, request_count, priced_cost_nanos,
            priced_request_count, unpriced_request_count, usage_missing_request_count,
            prompt_tokens, completion_tokens, uncached_input_tokens,
            cache_read_tokens, cache_write_tokens, incomplete_cache_rows
        )
        SELECT ((occurred_at / 3600) * 3600)::BIGINT AS bucket_start,
               CASE
                   WHEN user_id IS NOT NULL THEN 'user'
                   WHEN service_account_id IS NOT NULL THEN 'service_account'
                   ELSE 'orphaned'
               END AS owner_kind,
               COALESCE(model_id, '') AS model_id,
               COALESCE(upstream_model, '') AS upstream_model,
               COUNT(*)::BIGINT,
               COALESCE(SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated')
                   THEN computed_cost_nanos ELSE 0 END), 0)::BIGINT,
               SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated') THEN 1 ELSE 0 END)::BIGINT,
               SUM(CASE WHEN pricing_status = 'unpriced' THEN 1 ELSE 0 END)::BIGINT,
               SUM(CASE WHEN pricing_status = 'usage_missing' THEN 1 ELSE 0 END)::BIGINT,
               COALESCE(SUM(prompt_tokens), 0)::BIGINT,
               COALESCE(SUM(completion_tokens), 0)::BIGINT,
               COALESCE(SUM(uncached_input_tokens), 0)::BIGINT,
               COALESCE(SUM(cache_read_tokens), 0)::BIGINT,
               COALESCE(SUM(cache_write_tokens), 0)::BIGINT,
               COUNT(CASE WHEN prompt_tokens IS NOT NULL
                   AND (uncached_input_tokens IS NULL
                        OR cache_read_tokens IS NULL
                        OR cache_write_tokens IS NULL) THEN 1 END)::BIGINT
        FROM usage_cost_events
        WHERE occurred_at >= $1 AND occurred_at < $2
        GROUP BY 1, 2, 3, 4
        ON CONFLICT (bucket_start, owner_kind, model_id, upstream_model) DO UPDATE SET
            request_count = EXCLUDED.request_count,
            priced_cost_nanos = EXCLUDED.priced_cost_nanos,
            priced_request_count = EXCLUDED.priced_request_count,
            unpriced_request_count = EXCLUDED.unpriced_request_count,
            usage_missing_request_count = EXCLUDED.usage_missing_request_count,
            prompt_tokens = EXCLUDED.prompt_tokens,
            completion_tokens = EXCLUDED.completion_tokens,
            uncached_input_tokens = EXCLUDED.uncached_input_tokens,
            cache_read_tokens = EXCLUDED.cache_read_tokens,
            cache_write_tokens = EXCLUDED.cache_write_tokens,
            incomplete_cache_rows = EXCLUDED.incomplete_cache_rows
        "#,
    )
    .bind(from_s)
    .bind(to_s)
    .execute(&mut **tx)
    .await
    .map_err(to_write_error)?;
    Ok(())
}

async fn fold_usage_daily_chunk(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    from_s: i64,
    to_s: i64,
) -> Result<(), StoreError> {
    sqlx::query(
        r#"
        INSERT INTO usage_daily_rollups (
            day_start, owner_kind, owner_id, model_id, upstream_model, request_count,
            priced_cost_nanos, priced_request_count, unpriced_request_count,
            usage_missing_request_count, prompt_tokens, completion_tokens,
            uncached_input_tokens, cache_read_tokens, cache_write_tokens, incomplete_cache_rows
        )
        SELECT ((occurred_at / 86400) * 86400)::BIGINT AS day_start,
               CASE
                   WHEN user_id IS NOT NULL THEN 'user'
                   WHEN service_account_id IS NOT NULL THEN 'service_account'
                   ELSE 'orphaned'
               END AS owner_kind,
               COALESCE(user_id, service_account_id, '') AS owner_id,
               COALESCE(model_id, '') AS model_id,
               COALESCE(upstream_model, '') AS upstream_model,
               COUNT(*)::BIGINT,
               COALESCE(SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated')
                   THEN computed_cost_nanos ELSE 0 END), 0)::BIGINT,
               SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated') THEN 1 ELSE 0 END)::BIGINT,
               SUM(CASE WHEN pricing_status = 'unpriced' THEN 1 ELSE 0 END)::BIGINT,
               SUM(CASE WHEN pricing_status = 'usage_missing' THEN 1 ELSE 0 END)::BIGINT,
               COALESCE(SUM(prompt_tokens), 0)::BIGINT,
               COALESCE(SUM(completion_tokens), 0)::BIGINT,
               COALESCE(SUM(uncached_input_tokens), 0)::BIGINT,
               COALESCE(SUM(cache_read_tokens), 0)::BIGINT,
               COALESCE(SUM(cache_write_tokens), 0)::BIGINT,
               COUNT(CASE WHEN prompt_tokens IS NOT NULL
                   AND (uncached_input_tokens IS NULL
                        OR cache_read_tokens IS NULL
                        OR cache_write_tokens IS NULL) THEN 1 END)::BIGINT
        FROM usage_cost_events
        WHERE occurred_at >= $1 AND occurred_at < $2
        GROUP BY 1, 2, 3, 4, 5
        ON CONFLICT (day_start, owner_kind, owner_id, model_id, upstream_model) DO UPDATE SET
            request_count = EXCLUDED.request_count,
            priced_cost_nanos = EXCLUDED.priced_cost_nanos,
            priced_request_count = EXCLUDED.priced_request_count,
            unpriced_request_count = EXCLUDED.unpriced_request_count,
            usage_missing_request_count = EXCLUDED.usage_missing_request_count,
            prompt_tokens = EXCLUDED.prompt_tokens,
            completion_tokens = EXCLUDED.completion_tokens,
            uncached_input_tokens = EXCLUDED.uncached_input_tokens,
            cache_read_tokens = EXCLUDED.cache_read_tokens,
            cache_write_tokens = EXCLUDED.cache_write_tokens,
            incomplete_cache_rows = EXCLUDED.incomplete_cache_rows
        "#,
    )
    .bind(from_s)
    .bind(to_s)
    .execute(&mut **tx)
    .await
    .map_err(to_write_error)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Rollup-backed readers (with automatic live-tail union and exact fallback)
// ---------------------------------------------------------------------------
