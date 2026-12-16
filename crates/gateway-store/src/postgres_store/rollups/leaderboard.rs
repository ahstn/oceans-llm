use super::*;
use gateway_core::RequestToolCardinalityAverages;

pub(in crate::postgres_store) async fn list_usage_user_leaderboard(
    pool: &PgPool,
    window_start: OffsetDateTime,
    window_end: OffsetDateTime,
    limit: u32,
) -> Result<Vec<UsageLeaderboardUserRecord>, StoreError> {
    let start_s = window_start.unix_timestamp();
    let end_s = window_end.unix_timestamp();

    let mut tx = begin_consistent_read(pool).await?;
    let watermarks = read_watermarks_tx(
        &mut tx,
        &[
            ROLLUP_USAGE_HOURLY_OWNER,
            ROLLUP_USAGE_DAILY,
            ROLLUP_USER_HARNESS_DAILY,
        ],
    )
    .await?;
    let owner_cutoff = aligned_cutoff_from_watermark(
        watermarks.get(ROLLUP_USAGE_HOURLY_OWNER).copied(),
        HOUR_SECS,
        start_s,
        end_s,
    );
    let daily_range = aligned_inner_range(
        watermarks.get(ROLLUP_USAGE_DAILY).copied(),
        DAY_SECS,
        start_s,
        end_s,
    );
    let harness_range = aligned_inner_range(
        watermarks.get(ROLLUP_USER_HARNESS_DAILY).copied(),
        DAY_SECS,
        start_s,
        end_s,
    );
    let owner_tail = owner_cutoff.unwrap_or(start_s);
    let (daily_start, daily_end) = daily_range.unwrap_or((start_s, start_s));
    let (harness_start, harness_end) = harness_range.unwrap_or((start_s, start_s));

    let owner_rollup_branch = if owner_cutoff.is_some() {
        r#"
        SELECT owner_id AS user_id, priced_cost_nanos, request_count
        FROM usage_hourly_owner_rollups
        WHERE owner_kind = 'user' AND bucket_start >= $1 AND bucket_start < $4
        UNION ALL
        "#
    } else {
        ""
    };
    let daily_opening_raw_branch = if daily_range.is_some_and(|(d_start, _)| d_start > start_s) {
        r#"
        SELECT u.user_id,
               COALESCE(u.model_id, '') AS model_id,
               COALESCE(u.upstream_model, '') AS upstream_model,
               COUNT(*)::BIGINT AS request_count,
               COALESCE(SUM(CASE WHEN u.pricing_status IN ('priced', 'legacy_estimated')
                   THEN u.computed_cost_nanos ELSE 0 END), 0)::BIGINT AS priced_cost_nanos
        FROM usage_cost_events u
        INNER JOIN limited_users lu ON lu.user_id = u.user_id
        WHERE u.occurred_at >= $1 AND u.occurred_at < $5
        GROUP BY u.user_id, 2, 3
        UNION ALL
        "#
    } else {
        ""
    };
    let daily_rollup_branch = if daily_range.is_some() {
        r#"
        SELECT r.owner_id AS user_id, r.model_id, r.upstream_model,
               r.request_count, r.priced_cost_nanos
        FROM usage_daily_rollups r
        INNER JOIN limited_users lu ON lu.user_id = r.owner_id
        WHERE r.owner_kind = 'user' AND r.day_start >= $5 AND r.day_start < $6
        UNION ALL
        "#
    } else {
        ""
    };
    let harness_opening_raw_branch = if harness_range.is_some_and(|(h_start, _)| h_start > start_s)
    {
        r#"
        SELECT rl.user_id,
               rl.agent_harness_key,
               MIN(rl.agent_harness_label) AS agent_harness_label,
               COUNT(*)::BIGINT AS request_count,
               COALESCE(SUM(rl.referenced_mcp_server_count), 0)::BIGINT AS referenced_mcp_server_count_sum,
               COUNT(rl.referenced_mcp_server_count)::BIGINT AS referenced_mcp_server_count_non_null,
               COALESCE(SUM(rl.exposed_tool_count), 0)::BIGINT AS exposed_tool_count_sum,
               COUNT(rl.exposed_tool_count)::BIGINT AS exposed_tool_count_non_null,
               COALESCE(SUM(rl.invoked_tool_count), 0)::BIGINT AS invoked_tool_count_sum,
               COUNT(rl.invoked_tool_count)::BIGINT AS invoked_tool_count_non_null,
               COALESCE(SUM(rl.filtered_tool_count), 0)::BIGINT AS filtered_tool_count_sum,
               COUNT(rl.filtered_tool_count)::BIGINT AS filtered_tool_count_non_null
        FROM request_logs rl
        INNER JOIN limited_users lu ON lu.user_id = rl.user_id
        WHERE rl.occurred_at >= $1 AND rl.occurred_at < $7
        GROUP BY rl.user_id, rl.agent_harness_key
        UNION ALL
        "#
    } else {
        ""
    };
    let harness_rollup_branch = if harness_range.is_some() {
        r#"
        SELECT h.user_id, h.agent_harness_key, h.min_agent_harness_label AS agent_harness_label,
               h.request_count,
               h.referenced_mcp_server_count_sum, h.referenced_mcp_server_count_non_null,
               h.exposed_tool_count_sum, h.exposed_tool_count_non_null,
               h.invoked_tool_count_sum, h.invoked_tool_count_non_null,
               h.filtered_tool_count_sum, h.filtered_tool_count_non_null
        FROM user_harness_daily_rollups h
        INNER JOIN limited_users lu ON lu.user_id = h.user_id
        WHERE h.day_start >= $7 AND h.day_start < $8
        UNION ALL
        "#
    } else {
        ""
    };

    let sql = format!(
        r#"
        WITH user_totals AS (
            SELECT c.user_id,
                   users.name AS user_name,
                   SUM(c.priced_cost_nanos)::BIGINT AS priced_cost_nanos,
                   SUM(c.request_count)::BIGINT AS total_request_count
            FROM (
                {owner_rollup_branch}
                SELECT user_id,
                       COALESCE(SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated')
                           THEN computed_cost_nanos ELSE 0 END), 0)::BIGINT AS priced_cost_nanos,
                       COUNT(*)::BIGINT AS request_count
                FROM usage_cost_events
                WHERE occurred_at >= GREATEST($1, $4) AND occurred_at < $2 AND user_id IS NOT NULL
                GROUP BY user_id
            ) c
            INNER JOIN users ON users.user_id = c.user_id
            GROUP BY c.user_id, users.name
        ),
        limited_users AS MATERIALIZED (
            SELECT user_id, user_name, priced_cost_nanos, total_request_count
            FROM user_totals
            ORDER BY priced_cost_nanos DESC, total_request_count DESC, user_name ASC, user_id ASC
            LIMIT $3
        ),
        model_totals AS (
            SELECT m.user_id,
                   COALESCE(g.model_key, m.upstream_model) AS model_key,
                   SUM(m.request_count)::BIGINT AS request_count,
                   SUM(m.priced_cost_nanos)::BIGINT AS priced_cost_nanos
            FROM (
                {daily_opening_raw_branch}
                {daily_rollup_branch}
                SELECT u.user_id,
                       COALESCE(u.model_id, '') AS model_id,
                       COALESCE(u.upstream_model, '') AS upstream_model,
                       COUNT(*)::BIGINT AS request_count,
                       COALESCE(SUM(CASE WHEN u.pricing_status IN ('priced', 'legacy_estimated')
                           THEN u.computed_cost_nanos ELSE 0 END), 0)::BIGINT AS priced_cost_nanos
                FROM usage_cost_events u
                INNER JOIN limited_users lu ON lu.user_id = u.user_id
                WHERE u.occurred_at >= GREATEST($1, $6) AND u.occurred_at < $2
                GROUP BY u.user_id, 2, 3
            ) m
            LEFT JOIN gateway_models g ON g.id = NULLIF(m.model_id, '')
            GROUP BY m.user_id, COALESCE(g.model_key, m.upstream_model)
        ),
        ranked_models AS (
            SELECT user_id, model_key,
                   ROW_NUMBER() OVER (
                       PARTITION BY user_id
                       ORDER BY request_count DESC, priced_cost_nanos DESC, model_key ASC
                   ) AS model_rank
            FROM model_totals
        ),
        harness_and_tools AS (
            SELECT user_id,
                   agent_harness_key,
                   MIN(agent_harness_label) AS agent_harness_label,
                   SUM(request_count)::BIGINT AS request_count,
                   SUM(referenced_mcp_server_count_sum)::BIGINT AS ref_sum,
                   SUM(referenced_mcp_server_count_non_null)::BIGINT AS ref_cnt,
                   SUM(exposed_tool_count_sum)::BIGINT AS exp_sum,
                   SUM(exposed_tool_count_non_null)::BIGINT AS exp_cnt,
                   SUM(invoked_tool_count_sum)::BIGINT AS inv_sum,
                   SUM(invoked_tool_count_non_null)::BIGINT AS inv_cnt,
                   SUM(filtered_tool_count_sum)::BIGINT AS flt_sum,
                   SUM(filtered_tool_count_non_null)::BIGINT AS flt_cnt
            FROM (
                {harness_opening_raw_branch}
                {harness_rollup_branch}
                SELECT rl.user_id,
                       rl.agent_harness_key,
                       MIN(rl.agent_harness_label) AS agent_harness_label,
                       COUNT(*)::BIGINT AS request_count,
                       COALESCE(SUM(rl.referenced_mcp_server_count), 0)::BIGINT AS referenced_mcp_server_count_sum,
                       COUNT(rl.referenced_mcp_server_count)::BIGINT AS referenced_mcp_server_count_non_null,
                       COALESCE(SUM(rl.exposed_tool_count), 0)::BIGINT AS exposed_tool_count_sum,
                       COUNT(rl.exposed_tool_count)::BIGINT AS exposed_tool_count_non_null,
                       COALESCE(SUM(rl.invoked_tool_count), 0)::BIGINT AS invoked_tool_count_sum,
                       COUNT(rl.invoked_tool_count)::BIGINT AS invoked_tool_count_non_null,
                       COALESCE(SUM(rl.filtered_tool_count), 0)::BIGINT AS filtered_tool_count_sum,
                       COUNT(rl.filtered_tool_count)::BIGINT AS filtered_tool_count_non_null
                FROM request_logs rl
                INNER JOIN limited_users lu ON lu.user_id = rl.user_id
                WHERE rl.occurred_at >= GREATEST($1, $8) AND rl.occurred_at < $2
                GROUP BY rl.user_id, rl.agent_harness_key
            ) ht
            GROUP BY user_id, agent_harness_key
        ),
        ranked_harnesses AS (
            SELECT user_id, agent_harness_key, agent_harness_label,
                   ROW_NUMBER() OVER (
                       PARTITION BY user_id
                       ORDER BY request_count DESC, agent_harness_label ASC, agent_harness_key ASC
                   ) AS harness_rank
            FROM harness_and_tools
        ),
        tool_totals AS (
            SELECT user_id,
                   SUM(ref_sum)::DOUBLE PRECISION / NULLIF(SUM(ref_cnt), 0) AS avg_ref,
                   SUM(exp_sum)::DOUBLE PRECISION / NULLIF(SUM(exp_cnt), 0) AS avg_exp,
                   SUM(inv_sum)::DOUBLE PRECISION / NULLIF(SUM(inv_cnt), 0) AS avg_inv,
                   SUM(flt_sum)::DOUBLE PRECISION / NULLIF(SUM(flt_cnt), 0) AS avg_flt
            FROM harness_and_tools
            GROUP BY user_id
        )
        SELECT lu.user_id,
               lu.user_name,
               lu.priced_cost_nanos,
               lu.total_request_count,
               rm.model_key,
               rh.agent_harness_key,
               rh.agent_harness_label,
               tt.avg_ref,
               tt.avg_exp,
               tt.avg_inv,
               tt.avg_flt
        FROM limited_users lu
        LEFT JOIN ranked_models rm ON rm.user_id = lu.user_id AND rm.model_rank = 1
        LEFT JOIN ranked_harnesses rh ON rh.user_id = lu.user_id AND rh.harness_rank = 1
        LEFT JOIN tool_totals tt ON tt.user_id = lu.user_id
        ORDER BY lu.priced_cost_nanos DESC, lu.total_request_count DESC, lu.user_name ASC, lu.user_id ASC
        "#
    );

    let rows = sqlx::query(&sql)
        .bind(start_s)
        .bind(end_s)
        .bind(i64::from(limit))
        .bind(owner_tail)
        .bind(daily_start)
        .bind(daily_end)
        .bind(harness_start)
        .bind(harness_end)
        .fetch_all(&mut *tx)
        .await
        .map_err(to_query_error)?;
    tx.commit().await.map_err(to_query_error)?;

    let mut output = Vec::with_capacity(rows.len());
    for row in rows {
        let harness_key: Option<String> = row.try_get(5).map_err(to_query_error)?;
        let harness_label: Option<String> = row.try_get(6).map_err(to_query_error)?;
        output.push(UsageLeaderboardUserRecord {
            user_id: crate::shared::parse_uuid(
                &row.try_get::<String, _>(0).map_err(to_query_error)?,
            )?,
            user_name: row.try_get(1).map_err(to_query_error)?,
            priced_cost_usd: Money9::from_nanos(row.try_get::<i64, _>(2).map_err(to_query_error)?)
                .round_half_up_to_money4(),
            total_request_count: row.try_get(3).map_err(to_query_error)?,
            top_model_key: row.try_get(4).map_err(to_query_error)?,
            most_used_harness: harness_key
                .zip(harness_label)
                .map(|(key, label)| UsageLeaderboardHarnessRecord { key, label }),
            tool_cardinality_averages: RequestToolCardinalityAverages {
                referenced_mcp_server_count: row.try_get(7).map_err(to_query_error)?,
                exposed_tool_count: row.try_get(8).map_err(to_query_error)?,
                invoked_tool_count: row.try_get(9).map_err(to_query_error)?,
                filtered_tool_count: row.try_get(10).map_err(to_query_error)?,
            },
        });
    }
    Ok(output)
}

pub(in crate::postgres_store) async fn list_usage_user_bucket_aggregates(
    pool: &PgPool,
    window_start: OffsetDateTime,
    window_end: OffsetDateTime,
    bucket_hours: u8,
    user_ids: &[Uuid],
) -> Result<Vec<UsageLeaderboardBucketRecord>, StoreError> {
    if user_ids.is_empty() {
        return Ok(Vec::new());
    }
    let start_s = window_start.unix_timestamp();
    let end_s = window_end.unix_timestamp();
    let bucket_secs = i64::from(bucket_hours) * HOUR_SECS;
    let user_id_strings: Vec<String> = user_ids.iter().map(Uuid::to_string).collect();

    let mut tx = begin_consistent_read(pool).await?;
    let rows = if let Some(cutoff) = aligned_cutoff_tx(
        &mut tx,
        ROLLUP_USAGE_HOURLY_OWNER,
        HOUR_SECS,
        start_s,
        end_s,
    )
    .await?
    {
        sqlx::query(
            r#"
            WITH combined AS (
                SELECT owner_id AS user_id,
                       (bucket_start / $3) * $3 AS bucket_start,
                       priced_cost_nanos
                FROM usage_hourly_owner_rollups
                WHERE owner_kind = 'user'
                  AND owner_id = ANY($5)
                  AND bucket_start >= $1 AND bucket_start < $4
                UNION ALL
                SELECT user_id,
                       (occurred_at / $3) * $3 AS bucket_start,
                       COALESCE(SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated')
                           THEN computed_cost_nanos ELSE 0 END), 0)::BIGINT AS priced_cost_nanos
                FROM usage_cost_events
                WHERE user_id = ANY($5)
                  AND occurred_at >= $4 AND occurred_at < $2
                GROUP BY 1, 2
            )
            SELECT user_id, bucket_start, SUM(priced_cost_nanos)::BIGINT AS priced_cost_nanos
            FROM combined
            GROUP BY user_id, bucket_start
            ORDER BY bucket_start ASC, user_id ASC
            "#,
        )
        .bind(start_s)
        .bind(end_s)
        .bind(bucket_secs)
        .bind(cutoff)
        .bind(&user_id_strings)
        .fetch_all(&mut *tx)
        .await
        .map_err(to_query_error)?
    } else {
        sqlx::query(
            r#"
            SELECT user_id,
                   (occurred_at / $3) * $3 AS bucket_start,
                   COALESCE(SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated')
                       THEN computed_cost_nanos ELSE 0 END), 0)::BIGINT AS priced_cost_nanos
            FROM usage_cost_events
            WHERE user_id = ANY($4)
              AND occurred_at >= $1 AND occurred_at < $2
            GROUP BY user_id, bucket_start
            ORDER BY bucket_start ASC, user_id ASC
            "#,
        )
        .bind(start_s)
        .bind(end_s)
        .bind(bucket_secs)
        .bind(&user_id_strings)
        .fetch_all(&mut *tx)
        .await
        .map_err(to_query_error)?
    };
    tx.commit().await.map_err(to_query_error)?;

    let mut output = Vec::with_capacity(rows.len());
    for row in rows {
        output.push(UsageLeaderboardBucketRecord {
            user_id: crate::shared::parse_uuid(
                &row.try_get::<String, _>(0).map_err(to_query_error)?,
            )?,
            bucket_start: crate::shared::unix_to_datetime(
                row.try_get::<i64, _>(1).map_err(to_query_error)?,
            )?,
            priced_cost_usd: Money9::from_nanos(row.try_get::<i64, _>(2).map_err(to_query_error)?)
                .round_half_up_to_money4(),
        });
    }
    Ok(output)
}
