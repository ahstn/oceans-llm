use super::*;
use gateway_core::{HarnessUsageBucketRecord, HarnessUsageDailyRecord, HarnessUsageLeaderRecord};

pub(in crate::postgres_store) async fn list_harness_usage_leaders(
    pool: &PgPool,
    window_start: OffsetDateTime,
    window_end: OffsetDateTime,
    limit: u32,
) -> Result<Vec<HarnessUsageLeaderRecord>, StoreError> {
    let start_s = window_start.unix_timestamp();
    let end_s = window_end.unix_timestamp();
    let mut tx = begin_consistent_read(pool).await?;
    let rows = if let Some(cutoff) =
        aligned_cutoff_tx(&mut tx, ROLLUP_HARNESS_HOURLY, HOUR_SECS, start_s, end_s).await?
    {
        sqlx::query(
            r#"
            WITH combined AS (
                SELECT agent_harness_key, min_agent_harness_label AS agent_harness_label,
                       request_count, prompt_tokens_count, prompt_tokens_sum,
                       completion_tokens_count, completion_tokens_sum,
                       total_tokens_count, total_tokens_sum
                FROM harness_usage_hourly_rollups
                WHERE bucket_start >= $1 AND bucket_start < $3
                UNION ALL
                SELECT agent_harness_key, MIN(agent_harness_label) AS agent_harness_label,
                       COUNT(*)::BIGINT,
                       COUNT(prompt_tokens)::BIGINT, COALESCE(SUM(prompt_tokens), 0)::BIGINT,
                       COUNT(completion_tokens)::BIGINT, COALESCE(SUM(completion_tokens), 0)::BIGINT,
                       COUNT(total_tokens)::BIGINT, COALESCE(SUM(total_tokens), 0)::BIGINT
                FROM request_logs
                WHERE occurred_at >= GREATEST($1, $3) AND occurred_at < $2
                GROUP BY agent_harness_key
            )
            SELECT agent_harness_key,
                   MIN(agent_harness_label) AS agent_harness_label,
                   SUM(request_count)::BIGINT AS request_count,
                   CASE WHEN SUM(request_count) = SUM(prompt_tokens_count)
                       THEN SUM(prompt_tokens_sum)::BIGINT END AS prompt_tokens,
                   CASE WHEN SUM(request_count) = SUM(completion_tokens_count)
                       THEN SUM(completion_tokens_sum)::BIGINT END AS completion_tokens,
                   CASE WHEN SUM(request_count) = SUM(total_tokens_count)
                       THEN SUM(total_tokens_sum)::BIGINT END AS total_tokens
            FROM combined
            GROUP BY agent_harness_key
            ORDER BY request_count DESC, agent_harness_label ASC, agent_harness_key ASC
            LIMIT $4
            "#,
        )
        .bind(start_s)
        .bind(end_s)
        .bind(cutoff)
        .bind(i64::from(limit))
        .fetch_all(&mut *tx)
        .await
        .map_err(to_query_error)?
    } else {
        sqlx::query(
            r#"
            SELECT agent_harness_key,
                   MIN(agent_harness_label) AS agent_harness_label,
                   COUNT(*)::BIGINT AS request_count,
                   CASE WHEN COUNT(*) = COUNT(prompt_tokens)
                       THEN SUM(prompt_tokens)::BIGINT END AS prompt_tokens,
                   CASE WHEN COUNT(*) = COUNT(completion_tokens)
                       THEN SUM(completion_tokens)::BIGINT END AS completion_tokens,
                   CASE WHEN COUNT(*) = COUNT(total_tokens)
                       THEN SUM(total_tokens)::BIGINT END AS total_tokens
            FROM request_logs
            WHERE occurred_at >= $1 AND occurred_at < $2
            GROUP BY agent_harness_key
            ORDER BY request_count DESC, agent_harness_label ASC, agent_harness_key ASC
            LIMIT $3
            "#,
        )
        .bind(start_s)
        .bind(end_s)
        .bind(i64::from(limit))
        .fetch_all(&mut *tx)
        .await
        .map_err(to_query_error)?
    };
    tx.commit().await.map_err(to_query_error)?;

    rows.iter()
        .map(|row| {
            Ok(HarnessUsageLeaderRecord {
                agent_harness_key: row.try_get(0).map_err(to_query_error)?,
                agent_harness_label: row.try_get(1).map_err(to_query_error)?,
                request_count: row.try_get(2).map_err(to_query_error)?,
                prompt_tokens: row.try_get(3).map_err(to_query_error)?,
                completion_tokens: row.try_get(4).map_err(to_query_error)?,
                total_tokens: row.try_get(5).map_err(to_query_error)?,
            })
        })
        .collect()
}

pub(in crate::postgres_store) async fn list_harness_usage_bucket_aggregates(
    pool: &PgPool,
    window_start: OffsetDateTime,
    window_end: OffsetDateTime,
    bucket_hours: u8,
    agent_harness_keys: &[String],
) -> Result<Vec<HarnessUsageBucketRecord>, StoreError> {
    if agent_harness_keys.is_empty() {
        return Ok(Vec::new());
    }
    let start_s = window_start.unix_timestamp();
    let end_s = window_end.unix_timestamp();
    let bucket_secs = i64::from(bucket_hours) * HOUR_SECS;

    let mut tx = begin_consistent_read(pool).await?;
    let rows = if let Some(cutoff) =
        aligned_cutoff_tx(&mut tx, ROLLUP_HARNESS_HOURLY, HOUR_SECS, start_s, end_s).await?
    {
        sqlx::query(
            r#"
            WITH combined AS (
                SELECT agent_harness_key,
                       $1 + (((bucket_start - $1) / $3) * $3) AS bucket_start,
                       request_count
                FROM harness_usage_hourly_rollups
                WHERE bucket_start >= $1 AND bucket_start < $4
                  AND agent_harness_key = ANY($5)
                UNION ALL
                SELECT agent_harness_key,
                       $1 + (((occurred_at - $1) / $3) * $3) AS bucket_start,
                       COUNT(*)::BIGINT AS request_count
                FROM request_logs
                WHERE occurred_at >= $4 AND occurred_at < $2
                  AND agent_harness_key = ANY($5)
                GROUP BY 1, 2
            )
            SELECT agent_harness_key, bucket_start, SUM(request_count)::BIGINT AS request_count
            FROM combined
            GROUP BY agent_harness_key, bucket_start
            ORDER BY bucket_start ASC, agent_harness_key ASC
            "#,
        )
        .bind(start_s)
        .bind(end_s)
        .bind(bucket_secs)
        .bind(cutoff)
        .bind(agent_harness_keys)
        .fetch_all(&mut *tx)
        .await
        .map_err(to_query_error)?
    } else {
        sqlx::query(
            r#"
            SELECT agent_harness_key,
                   $1 + (((occurred_at - $1) / $3) * $3) AS bucket_start,
                   COUNT(*)::BIGINT AS request_count
            FROM request_logs
            WHERE occurred_at >= $1
              AND occurred_at < $2
              AND agent_harness_key = ANY($4)
            GROUP BY agent_harness_key, bucket_start
            ORDER BY bucket_start ASC, agent_harness_key ASC
            "#,
        )
        .bind(start_s)
        .bind(end_s)
        .bind(bucket_secs)
        .bind(agent_harness_keys)
        .fetch_all(&mut *tx)
        .await
        .map_err(to_query_error)?
    };
    tx.commit().await.map_err(to_query_error)?;

    rows.iter()
        .map(|row| {
            let bucket_start: i64 = row.try_get(1).map_err(to_query_error)?;
            Ok(HarnessUsageBucketRecord {
                agent_harness_key: row.try_get(0).map_err(to_query_error)?,
                bucket_start: crate::shared::unix_to_datetime(bucket_start)?,
                request_count: row.try_get(2).map_err(to_query_error)?,
            })
        })
        .collect()
}

pub(in crate::postgres_store) async fn list_user_harness_daily_usage(
    pool: &PgPool,
    window_start: OffsetDateTime,
    window_end: OffsetDateTime,
    user_id: Uuid,
) -> Result<Vec<HarnessUsageDailyRecord>, StoreError> {
    let start_s = window_start.unix_timestamp();
    let end_s = window_end.unix_timestamp();
    let user_id_str = user_id.to_string();

    let mut tx = begin_consistent_read(pool).await?;
    let rows = if let Some(cutoff) =
        aligned_cutoff_tx(&mut tx, ROLLUP_USER_HARNESS_DAILY, DAY_SECS, start_s, end_s).await?
    {
        sqlx::query(
            r#"
            WITH combined AS (
                SELECT day_start, agent_harness_key, min_agent_harness_label AS agent_harness_label,
                       request_count, total_tokens
                FROM user_harness_daily_rollups
                WHERE user_id = $4 AND day_start >= $1 AND day_start < $3
                UNION ALL
                SELECT ((occurred_at / 86400) * 86400)::BIGINT AS day_start,
                       agent_harness_key,
                       MIN(agent_harness_label) AS agent_harness_label,
                       COUNT(*)::BIGINT AS request_count,
                       COALESCE(SUM(total_tokens), 0)::BIGINT AS total_tokens
                FROM request_logs
                WHERE user_id = $4 AND occurred_at >= $3 AND occurred_at < $2
                GROUP BY 1, 2
            )
            SELECT day_start,
                   agent_harness_key,
                   MIN(agent_harness_label) AS agent_harness_label,
                   SUM(request_count)::BIGINT AS request_count,
                   SUM(total_tokens)::BIGINT AS total_tokens
            FROM combined
            GROUP BY day_start, agent_harness_key
            ORDER BY day_start ASC, agent_harness_key ASC
            "#,
        )
        .bind(start_s)
        .bind(end_s)
        .bind(cutoff)
        .bind(user_id_str)
        .fetch_all(&mut *tx)
        .await
        .map_err(to_query_error)?
    } else {
        sqlx::query(
            r#"
            SELECT ((occurred_at / 86400) * 86400)::BIGINT AS day_start,
                   agent_harness_key,
                   MIN(agent_harness_label) AS agent_harness_label,
                   COUNT(*)::BIGINT AS request_count,
                   COALESCE(SUM(total_tokens), 0)::BIGINT AS total_tokens
            FROM request_logs
            WHERE occurred_at >= $1 AND occurred_at < $2 AND user_id = $3
            GROUP BY day_start, agent_harness_key
            ORDER BY day_start ASC, agent_harness_key ASC
            "#,
        )
        .bind(start_s)
        .bind(end_s)
        .bind(user_id_str)
        .fetch_all(&mut *tx)
        .await
        .map_err(to_query_error)?
    };
    tx.commit().await.map_err(to_query_error)?;

    rows.iter()
        .map(|row| {
            let day_start: i64 = row.try_get(0).map_err(to_query_error)?;
            Ok(HarnessUsageDailyRecord {
                day_start: crate::shared::unix_to_datetime(day_start)?,
                agent_harness_key: row.try_get(1).map_err(to_query_error)?,
                agent_harness_label: row.try_get(2).map_err(to_query_error)?,
                request_count: row.try_get(3).map_err(to_query_error)?,
                total_tokens: row.try_get(4).map_err(to_query_error)?,
            })
        })
        .collect()
}
