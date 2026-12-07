use super::*;

pub(in crate::postgres_store) async fn list_usage_daily_aggregates(
    pool: &PgPool,
    window_start: OffsetDateTime,
    window_end: OffsetDateTime,
    owner_kind: Option<ApiKeyOwnerKind>,
    owner_user_id: Option<Uuid>,
) -> Result<Vec<SpendDailyAggregateRecord>, StoreError> {
    if owner_kind == Some(ApiKeyOwnerKind::ServiceAccount) && owner_user_id.is_some() {
        return Ok(Vec::new());
    }
    let start_s = window_start.unix_timestamp();
    let end_s = window_end.unix_timestamp();

    let mut tx = begin_consistent_read(pool).await?;
    let rows = if let Some(user_id) = owner_user_id {
        let user_id_str = user_id.to_string();
        if let Some(cutoff) =
            aligned_cutoff_tx(&mut tx, ROLLUP_USAGE_DAILY, DAY_SECS, start_s, end_s).await?
        {
            sqlx::query(
                r#"
                WITH combined AS (
                    SELECT day_start, priced_cost_nanos, priced_request_count,
                           unpriced_request_count, usage_missing_request_count,
                           uncached_input_tokens, cache_read_tokens, cache_write_tokens,
                           incomplete_cache_rows
                    FROM usage_daily_rollups
                    WHERE owner_kind = 'user' AND owner_id = $4
                      AND day_start >= $1 AND day_start < $3
                    UNION ALL
                    SELECT ((occurred_at / 86400) * 86400)::BIGINT AS day_start,
                           COALESCE(SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated')
                               THEN computed_cost_nanos ELSE 0 END), 0)::BIGINT,
                           SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated') THEN 1 ELSE 0 END)::BIGINT,
                           SUM(CASE WHEN pricing_status = 'unpriced' THEN 1 ELSE 0 END)::BIGINT,
                           SUM(CASE WHEN pricing_status = 'usage_missing' THEN 1 ELSE 0 END)::BIGINT,
                           COALESCE(SUM(uncached_input_tokens), 0)::BIGINT,
                           COALESCE(SUM(cache_read_tokens), 0)::BIGINT,
                           COALESCE(SUM(cache_write_tokens), 0)::BIGINT,
                           COUNT(CASE WHEN prompt_tokens IS NOT NULL
                               AND (uncached_input_tokens IS NULL
                                    OR cache_read_tokens IS NULL
                                    OR cache_write_tokens IS NULL) THEN 1 END)::BIGINT
                    FROM usage_cost_events
                    WHERE occurred_at >= GREATEST($1, $3) AND occurred_at < $2 AND user_id = $4
                    GROUP BY 1
                )
                SELECT day_start,
                       SUM(priced_cost_nanos)::BIGINT,
                       SUM(priced_request_count)::BIGINT,
                       SUM(unpriced_request_count)::BIGINT,
                       SUM(usage_missing_request_count)::BIGINT,
                       CASE WHEN SUM(incomplete_cache_rows) = 0 THEN SUM(uncached_input_tokens)::BIGINT END,
                       CASE WHEN SUM(incomplete_cache_rows) = 0 THEN SUM(cache_read_tokens)::BIGINT END,
                       CASE WHEN SUM(incomplete_cache_rows) = 0 THEN SUM(cache_write_tokens)::BIGINT END
                FROM combined
                GROUP BY day_start
                ORDER BY day_start ASC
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
                       COALESCE(SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated')
                           THEN computed_cost_nanos ELSE 0 END), 0)::BIGINT,
                       SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated') THEN 1 ELSE 0 END)::BIGINT,
                       SUM(CASE WHEN pricing_status = 'unpriced' THEN 1 ELSE 0 END)::BIGINT,
                       SUM(CASE WHEN pricing_status = 'usage_missing' THEN 1 ELSE 0 END)::BIGINT,
                       CASE WHEN COUNT(CASE WHEN prompt_tokens IS NOT NULL
                           AND (uncached_input_tokens IS NULL
                                OR cache_read_tokens IS NULL
                                OR cache_write_tokens IS NULL) THEN 1 END) = 0
                           THEN COALESCE(SUM(uncached_input_tokens), 0)::BIGINT END,
                       CASE WHEN COUNT(CASE WHEN prompt_tokens IS NOT NULL
                           AND (uncached_input_tokens IS NULL
                                OR cache_read_tokens IS NULL
                                OR cache_write_tokens IS NULL) THEN 1 END) = 0
                           THEN COALESCE(SUM(cache_read_tokens), 0)::BIGINT END,
                       CASE WHEN COUNT(CASE WHEN prompt_tokens IS NOT NULL
                           AND (uncached_input_tokens IS NULL
                                OR cache_read_tokens IS NULL
                                OR cache_write_tokens IS NULL) THEN 1 END) = 0
                           THEN COALESCE(SUM(cache_write_tokens), 0)::BIGINT END
                FROM usage_cost_events
                WHERE occurred_at >= $1 AND occurred_at < $2 AND user_id = $3
                GROUP BY day_start
                ORDER BY day_start ASC
                "#,
            )
            .bind(start_s)
            .bind(end_s)
            .bind(user_id_str)
            .fetch_all(&mut *tx)
            .await
            .map_err(to_query_error)?
        }
    } else if let Some(cutoff) = aligned_cutoff_tx(
        &mut tx,
        ROLLUP_USAGE_HOURLY_OWNER,
        HOUR_SECS,
        start_s,
        end_s,
    )
    .await?
    {
        let (rollup_owner_pred, raw_owner_pred) = match owner_kind {
            Some(ApiKeyOwnerKind::User) => ("AND owner_kind = 'user'", "AND user_id IS NOT NULL"),
            Some(ApiKeyOwnerKind::ServiceAccount) => (
                "AND owner_kind = 'service_account'",
                "AND service_account_id IS NOT NULL",
            ),
            None => ("", ""),
        };
        let sql = format!(
            r#"
            WITH combined AS (
                SELECT ((bucket_start / 86400) * 86400)::BIGINT AS day_start,
                       priced_cost_nanos, priced_request_count, unpriced_request_count,
                       usage_missing_request_count, uncached_input_tokens,
                       cache_read_tokens, cache_write_tokens, incomplete_cache_rows
                FROM usage_hourly_owner_rollups
                WHERE bucket_start >= $1 AND bucket_start < $3 {rollup_owner_pred}
                UNION ALL
                SELECT ((occurred_at / 86400) * 86400)::BIGINT AS day_start,
                       COALESCE(SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated')
                           THEN computed_cost_nanos ELSE 0 END), 0)::BIGINT,
                       SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated') THEN 1 ELSE 0 END)::BIGINT,
                       SUM(CASE WHEN pricing_status = 'unpriced' THEN 1 ELSE 0 END)::BIGINT,
                       SUM(CASE WHEN pricing_status = 'usage_missing' THEN 1 ELSE 0 END)::BIGINT,
                       COALESCE(SUM(uncached_input_tokens), 0)::BIGINT,
                       COALESCE(SUM(cache_read_tokens), 0)::BIGINT,
                       COALESCE(SUM(cache_write_tokens), 0)::BIGINT,
                       COUNT(CASE WHEN prompt_tokens IS NOT NULL
                           AND (uncached_input_tokens IS NULL
                                OR cache_read_tokens IS NULL
                                OR cache_write_tokens IS NULL) THEN 1 END)::BIGINT
                FROM usage_cost_events
                WHERE occurred_at >= GREATEST($1, $3) AND occurred_at < $2 {raw_owner_pred}
                GROUP BY 1
            )
            SELECT day_start,
                   SUM(priced_cost_nanos)::BIGINT,
                   SUM(priced_request_count)::BIGINT,
                   SUM(unpriced_request_count)::BIGINT,
                   SUM(usage_missing_request_count)::BIGINT,
                   CASE WHEN SUM(incomplete_cache_rows) = 0 THEN SUM(uncached_input_tokens)::BIGINT END,
                   CASE WHEN SUM(incomplete_cache_rows) = 0 THEN SUM(cache_read_tokens)::BIGINT END,
                   CASE WHEN SUM(incomplete_cache_rows) = 0 THEN SUM(cache_write_tokens)::BIGINT END
            FROM combined
            GROUP BY day_start
            ORDER BY day_start ASC
            "#
        );
        sqlx::query(&sql)
            .bind(start_s)
            .bind(end_s)
            .bind(cutoff)
            .fetch_all(&mut *tx)
            .await
            .map_err(to_query_error)?
    } else {
        let raw_owner_pred = match owner_kind {
            Some(ApiKeyOwnerKind::User) => "AND user_id IS NOT NULL",
            Some(ApiKeyOwnerKind::ServiceAccount) => "AND service_account_id IS NOT NULL",
            None => "",
        };
        let sql = format!(
            r#"
            SELECT ((occurred_at / 86400) * 86400)::BIGINT AS day_start,
                   COALESCE(SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated')
                       THEN computed_cost_nanos ELSE 0 END), 0)::BIGINT,
                   SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated') THEN 1 ELSE 0 END)::BIGINT,
                   SUM(CASE WHEN pricing_status = 'unpriced' THEN 1 ELSE 0 END)::BIGINT,
                   SUM(CASE WHEN pricing_status = 'usage_missing' THEN 1 ELSE 0 END)::BIGINT,
                   CASE WHEN COUNT(CASE WHEN prompt_tokens IS NOT NULL
                       AND (uncached_input_tokens IS NULL
                            OR cache_read_tokens IS NULL
                            OR cache_write_tokens IS NULL) THEN 1 END) = 0
                       THEN COALESCE(SUM(uncached_input_tokens), 0)::BIGINT END,
                   CASE WHEN COUNT(CASE WHEN prompt_tokens IS NOT NULL
                       AND (uncached_input_tokens IS NULL
                            OR cache_read_tokens IS NULL
                            OR cache_write_tokens IS NULL) THEN 1 END) = 0
                       THEN COALESCE(SUM(cache_read_tokens), 0)::BIGINT END,
                   CASE WHEN COUNT(CASE WHEN prompt_tokens IS NOT NULL
                       AND (uncached_input_tokens IS NULL
                            OR cache_read_tokens IS NULL
                            OR cache_write_tokens IS NULL) THEN 1 END) = 0
                       THEN COALESCE(SUM(cache_write_tokens), 0)::BIGINT END
            FROM usage_cost_events
            WHERE occurred_at >= $1 AND occurred_at < $2 {raw_owner_pred}
            GROUP BY day_start
            ORDER BY day_start ASC
            "#
        );
        sqlx::query(&sql)
            .bind(start_s)
            .bind(end_s)
            .fetch_all(&mut *tx)
            .await
            .map_err(to_query_error)?
    };
    tx.commit().await.map_err(to_query_error)?;

    let mut output = Vec::with_capacity(rows.len());
    for row in rows {
        let day_start: i64 = row.try_get(0).map_err(to_query_error)?;
        output.push(SpendDailyAggregateRecord {
            day_start: crate::shared::unix_to_datetime(day_start)?,
            priced_cost_usd: Money9::from_nanos(row.try_get::<i64, _>(1).map_err(to_query_error)?),
            priced_request_count: row.try_get(2).map_err(to_query_error)?,
            unpriced_request_count: row.try_get(3).map_err(to_query_error)?,
            usage_missing_request_count: row.try_get(4).map_err(to_query_error)?,
            uncached_input_tokens: row.try_get(5).map_err(to_query_error)?,
            cache_read_tokens: row.try_get(6).map_err(to_query_error)?,
            cache_write_tokens: row.try_get(7).map_err(to_query_error)?,
        });
    }
    Ok(output)
}

pub(in crate::postgres_store) async fn list_usage_owner_aggregates(
    pool: &PgPool,
    window_start: OffsetDateTime,
    window_end: OffsetDateTime,
    owner_kind: Option<ApiKeyOwnerKind>,
    owner_user_id: Option<Uuid>,
) -> Result<Vec<SpendOwnerAggregateRecord>, StoreError> {
    if owner_kind == Some(ApiKeyOwnerKind::ServiceAccount) && owner_user_id.is_some() {
        return Ok(Vec::new());
    }
    let start_s = window_start.unix_timestamp();
    let end_s = window_end.unix_timestamp();
    let mut tx = begin_consistent_read(pool).await?;
    let cutoff = aligned_cutoff_tx(
        &mut tx,
        ROLLUP_USAGE_HOURLY_OWNER,
        HOUR_SECS,
        start_s,
        end_s,
    )
    .await?;
    let tail_start = cutoff.unwrap_or(start_s);

    let rows = if let Some(user_id) = owner_user_id {
        let user_id_str = user_id.to_string();
        let sql = if cutoff.is_some() {
            r#"
            WITH agg AS (
                SELECT owner_id, SUM(priced_cost_nanos)::BIGINT AS priced_cost_nanos,
                       SUM(priced_request_count)::BIGINT AS priced_request_count,
                       SUM(unpriced_request_count)::BIGINT AS unpriced_request_count,
                       SUM(usage_missing_request_count)::BIGINT AS usage_missing_request_count
                FROM (
                    SELECT owner_id, priced_cost_nanos, priced_request_count,
                           unpriced_request_count, usage_missing_request_count
                    FROM usage_hourly_owner_rollups
                    WHERE owner_kind = 'user' AND owner_id = $4
                      AND bucket_start >= $1 AND bucket_start < $3
                    UNION ALL
                    SELECT user_id AS owner_id,
                           COALESCE(SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated')
                               THEN computed_cost_nanos ELSE 0 END), 0)::BIGINT,
                           SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated') THEN 1 ELSE 0 END)::BIGINT,
                           SUM(CASE WHEN pricing_status = 'unpriced' THEN 1 ELSE 0 END)::BIGINT,
                           SUM(CASE WHEN pricing_status = 'usage_missing' THEN 1 ELSE 0 END)::BIGINT
                    FROM usage_cost_events
                    WHERE occurred_at >= GREATEST($1, $3) AND occurred_at < $2 AND user_id = $4
                    GROUP BY user_id
                ) c
                GROUP BY owner_id
            )
            SELECT 'user' AS owner_kind, agg.owner_id, users.name AS owner_name,
                   agg.priced_cost_nanos, agg.priced_request_count,
                   agg.unpriced_request_count, agg.usage_missing_request_count
            FROM agg
            INNER JOIN users ON users.user_id = agg.owner_id
            ORDER BY agg.priced_cost_nanos DESC, users.name ASC
            "#
        } else {
            r#"
            WITH agg AS (
                SELECT user_id AS owner_id,
                       COALESCE(SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated')
                           THEN computed_cost_nanos ELSE 0 END), 0)::BIGINT AS priced_cost_nanos,
                       SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated') THEN 1 ELSE 0 END)::BIGINT AS priced_request_count,
                       SUM(CASE WHEN pricing_status = 'unpriced' THEN 1 ELSE 0 END)::BIGINT AS unpriced_request_count,
                       SUM(CASE WHEN pricing_status = 'usage_missing' THEN 1 ELSE 0 END)::BIGINT AS usage_missing_request_count
                FROM usage_cost_events
                WHERE occurred_at >= GREATEST($1, $3) AND occurred_at < $2 AND user_id = $4
                GROUP BY user_id
            )
            SELECT 'user' AS owner_kind, agg.owner_id, users.name AS owner_name,
                   agg.priced_cost_nanos, agg.priced_request_count,
                   agg.unpriced_request_count, agg.usage_missing_request_count
            FROM agg
            INNER JOIN users ON users.user_id = agg.owner_id
            ORDER BY agg.priced_cost_nanos DESC, users.name ASC
            "#
        };
        sqlx::query(sql)
            .bind(start_s)
            .bind(end_s)
            .bind(tail_start)
            .bind(user_id_str)
            .fetch_all(&mut *tx)
            .await
            .map_err(to_query_error)?
    } else {
        let (rollup_pred, raw_pred) = match owner_kind {
            Some(ApiKeyOwnerKind::User) => ("owner_kind = 'user'", "user_id IS NOT NULL"),
            Some(ApiKeyOwnerKind::ServiceAccount) => (
                "owner_kind = 'service_account'",
                "service_account_id IS NOT NULL",
            ),
            None => (
                "owner_kind IN ('user', 'service_account')",
                "(user_id IS NOT NULL OR service_account_id IS NOT NULL)",
            ),
        };
        let rollup_branch = if cutoff.is_some() {
            format!(
                r#"
                SELECT owner_kind, owner_id, priced_cost_nanos, priced_request_count,
                       unpriced_request_count, usage_missing_request_count
                FROM usage_hourly_owner_rollups
                WHERE bucket_start >= $1 AND bucket_start < $3 AND {rollup_pred}
                UNION ALL
                "#
            )
        } else {
            String::new()
        };
        let sql = format!(
            r#"
            WITH agg AS (
                SELECT owner_kind, owner_id,
                       SUM(priced_cost_nanos)::BIGINT AS priced_cost_nanos,
                       SUM(priced_request_count)::BIGINT AS priced_request_count,
                       SUM(unpriced_request_count)::BIGINT AS unpriced_request_count,
                       SUM(usage_missing_request_count)::BIGINT AS usage_missing_request_count
                FROM (
                    {rollup_branch}
                    SELECT CASE WHEN user_id IS NOT NULL THEN 'user' ELSE 'service_account' END AS owner_kind,
                           COALESCE(user_id, service_account_id) AS owner_id,
                           COALESCE(SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated')
                               THEN computed_cost_nanos ELSE 0 END), 0)::BIGINT AS priced_cost_nanos,
                           SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated') THEN 1 ELSE 0 END)::BIGINT AS priced_request_count,
                           SUM(CASE WHEN pricing_status = 'unpriced' THEN 1 ELSE 0 END)::BIGINT AS unpriced_request_count,
                           SUM(CASE WHEN pricing_status = 'usage_missing' THEN 1 ELSE 0 END)::BIGINT AS usage_missing_request_count
                    FROM usage_cost_events
                    WHERE occurred_at >= GREATEST($1, $3) AND occurred_at < $2 AND {raw_pred}
                    GROUP BY 1, 2
                ) c
                GROUP BY owner_kind, owner_id
            )
            SELECT agg.owner_kind, agg.owner_id,
                   COALESCE(u.name, sa.service_account_name) AS owner_name,
                   agg.priced_cost_nanos, agg.priced_request_count,
                   agg.unpriced_request_count, agg.usage_missing_request_count
            FROM agg
            LEFT JOIN users u ON agg.owner_kind = 'user' AND u.user_id = agg.owner_id
            LEFT JOIN service_accounts sa
                ON agg.owner_kind = 'service_account' AND sa.service_account_id = agg.owner_id
            WHERE (agg.owner_kind = 'user' AND u.user_id IS NOT NULL)
               OR (agg.owner_kind = 'service_account' AND sa.service_account_id IS NOT NULL)
            ORDER BY agg.priced_cost_nanos DESC, owner_name ASC
            "#
        );
        sqlx::query(&sql)
            .bind(start_s)
            .bind(end_s)
            .bind(tail_start)
            .fetch_all(&mut *tx)
            .await
            .map_err(to_query_error)?
    };
    tx.commit().await.map_err(to_query_error)?;

    let mut output = Vec::with_capacity(rows.len());
    for row in rows {
        let owner_kind: String = row.try_get(0).map_err(to_query_error)?;
        let owner_id: String = row.try_get(1).map_err(to_query_error)?;
        output.push(SpendOwnerAggregateRecord {
            owner_kind: ApiKeyOwnerKind::from_db(&owner_kind).ok_or_else(|| {
                StoreError::Serialization(format!("unknown owner kind `{owner_kind}`"))
            })?,
            owner_id: crate::shared::parse_uuid(&owner_id)?,
            owner_name: row.try_get(2).map_err(to_query_error)?,
            priced_cost_usd: Money9::from_nanos(row.try_get::<i64, _>(3).map_err(to_query_error)?)
                .round_half_up_to_money4(),
            priced_request_count: row.try_get(4).map_err(to_query_error)?,
            unpriced_request_count: row.try_get(5).map_err(to_query_error)?,
            usage_missing_request_count: row.try_get(6).map_err(to_query_error)?,
        });
    }
    Ok(output)
}

pub(in crate::postgres_store) async fn list_usage_model_aggregates(
    pool: &PgPool,
    window_start: OffsetDateTime,
    window_end: OffsetDateTime,
    owner_kind: Option<ApiKeyOwnerKind>,
    owner_user_id: Option<Uuid>,
) -> Result<Vec<SpendModelAggregateRecord>, StoreError> {
    if owner_kind == Some(ApiKeyOwnerKind::ServiceAccount) && owner_user_id.is_some() {
        return Ok(Vec::new());
    }
    let start_s = window_start.unix_timestamp();
    let end_s = window_end.unix_timestamp();

    let mut tx = begin_consistent_read(pool).await?;
    let rows = if let Some(user_id) = owner_user_id {
        let user_id_str = user_id.to_string();
        let cutoff =
            aligned_cutoff_tx(&mut tx, ROLLUP_USAGE_DAILY, DAY_SECS, start_s, end_s).await?;
        let tail_start = cutoff.unwrap_or(start_s);
        let rollup_branch = if cutoff.is_some() {
            r#"
            SELECT model_id, upstream_model, priced_cost_nanos, priced_request_count,
                   unpriced_request_count, usage_missing_request_count
            FROM usage_daily_rollups
            WHERE owner_kind = 'user' AND owner_id = $4
              AND day_start >= $1 AND day_start < $3
            UNION ALL
            "#
        } else {
            ""
        };
        let sql = format!(
            r#"
            WITH agg AS (
                SELECT model_id, upstream_model,
                       SUM(priced_cost_nanos)::BIGINT AS priced_cost_nanos,
                       SUM(priced_request_count)::BIGINT AS priced_request_count,
                       SUM(unpriced_request_count)::BIGINT AS unpriced_request_count,
                       SUM(usage_missing_request_count)::BIGINT AS usage_missing_request_count
                FROM (
                    {rollup_branch}
                    SELECT COALESCE(model_id, '') AS model_id,
                           COALESCE(upstream_model, '') AS upstream_model,
                           COALESCE(SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated')
                               THEN computed_cost_nanos ELSE 0 END), 0)::BIGINT AS priced_cost_nanos,
                           SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated') THEN 1 ELSE 0 END)::BIGINT AS priced_request_count,
                           SUM(CASE WHEN pricing_status = 'unpriced' THEN 1 ELSE 0 END)::BIGINT AS unpriced_request_count,
                           SUM(CASE WHEN pricing_status = 'usage_missing' THEN 1 ELSE 0 END)::BIGINT AS usage_missing_request_count
                    FROM usage_cost_events
                    WHERE occurred_at >= GREATEST($1, $3) AND occurred_at < $2 AND user_id = $4
                    GROUP BY 1, 2
                ) c
                GROUP BY model_id, upstream_model
            )
            SELECT COALESCE(g.model_key, agg.upstream_model) AS model_key,
                   SUM(agg.priced_cost_nanos)::BIGINT AS priced_cost_nanos,
                   SUM(agg.priced_request_count)::BIGINT,
                   SUM(agg.unpriced_request_count)::BIGINT,
                   SUM(agg.usage_missing_request_count)::BIGINT
            FROM agg
            LEFT JOIN gateway_models g ON g.id = NULLIF(agg.model_id, '')
            GROUP BY COALESCE(g.model_key, agg.upstream_model)
            ORDER BY priced_cost_nanos DESC, model_key ASC
            "#
        );
        sqlx::query(&sql)
            .bind(start_s)
            .bind(end_s)
            .bind(tail_start)
            .bind(user_id_str)
            .fetch_all(&mut *tx)
            .await
            .map_err(to_query_error)?
    } else {
        let cutoff = aligned_cutoff_tx(
            &mut tx,
            ROLLUP_USAGE_HOURLY_MODEL,
            HOUR_SECS,
            start_s,
            end_s,
        )
        .await?;
        let tail_start = cutoff.unwrap_or(start_s);
        let (rollup_pred, raw_pred) = match owner_kind {
            Some(ApiKeyOwnerKind::User) => ("AND owner_kind = 'user'", "AND user_id IS NOT NULL"),
            Some(ApiKeyOwnerKind::ServiceAccount) => (
                "AND owner_kind = 'service_account'",
                "AND service_account_id IS NOT NULL",
            ),
            None => ("", ""),
        };
        let rollup_branch = if cutoff.is_some() {
            format!(
                r#"
                SELECT model_id, upstream_model, priced_cost_nanos, priced_request_count,
                       unpriced_request_count, usage_missing_request_count
                FROM usage_hourly_model_rollups
                WHERE bucket_start >= $1 AND bucket_start < $3 {rollup_pred}
                UNION ALL
                "#
            )
        } else {
            String::new()
        };
        let sql = format!(
            r#"
            WITH agg AS (
                SELECT model_id, upstream_model,
                       SUM(priced_cost_nanos)::BIGINT AS priced_cost_nanos,
                       SUM(priced_request_count)::BIGINT AS priced_request_count,
                       SUM(unpriced_request_count)::BIGINT AS unpriced_request_count,
                       SUM(usage_missing_request_count)::BIGINT AS usage_missing_request_count
                FROM (
                    {rollup_branch}
                    SELECT COALESCE(model_id, '') AS model_id,
                           COALESCE(upstream_model, '') AS upstream_model,
                           COALESCE(SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated')
                               THEN computed_cost_nanos ELSE 0 END), 0)::BIGINT AS priced_cost_nanos,
                           SUM(CASE WHEN pricing_status IN ('priced', 'legacy_estimated') THEN 1 ELSE 0 END)::BIGINT AS priced_request_count,
                           SUM(CASE WHEN pricing_status = 'unpriced' THEN 1 ELSE 0 END)::BIGINT AS unpriced_request_count,
                           SUM(CASE WHEN pricing_status = 'usage_missing' THEN 1 ELSE 0 END)::BIGINT AS usage_missing_request_count
                    FROM usage_cost_events
                    WHERE occurred_at >= GREATEST($1, $3) AND occurred_at < $2 {raw_pred}
                    GROUP BY 1, 2
                ) c
                GROUP BY model_id, upstream_model
            )
            SELECT COALESCE(g.model_key, agg.upstream_model) AS model_key,
                   SUM(agg.priced_cost_nanos)::BIGINT AS priced_cost_nanos,
                   SUM(agg.priced_request_count)::BIGINT,
                   SUM(agg.unpriced_request_count)::BIGINT,
                   SUM(agg.usage_missing_request_count)::BIGINT
            FROM agg
            LEFT JOIN gateway_models g ON g.id = NULLIF(agg.model_id, '')
            GROUP BY COALESCE(g.model_key, agg.upstream_model)
            ORDER BY priced_cost_nanos DESC, model_key ASC
            "#
        );
        sqlx::query(&sql)
            .bind(start_s)
            .bind(end_s)
            .bind(tail_start)
            .fetch_all(&mut *tx)
            .await
            .map_err(to_query_error)?
    };
    tx.commit().await.map_err(to_query_error)?;

    let mut output = Vec::with_capacity(rows.len());
    for row in rows {
        output.push(SpendModelAggregateRecord {
            model_key: row.try_get(0).map_err(to_query_error)?,
            priced_cost_usd: Money9::from_nanos(row.try_get::<i64, _>(1).map_err(to_query_error)?)
                .round_half_up_to_money4(),
            priced_request_count: row.try_get(2).map_err(to_query_error)?,
            unpriced_request_count: row.try_get(3).map_err(to_query_error)?,
            usage_missing_request_count: row.try_get(4).map_err(to_query_error)?,
        });
    }
    Ok(output)
}
