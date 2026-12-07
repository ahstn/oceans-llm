use super::*;

pub(in crate::postgres_store) async fn list_usage_owner_token_daily_aggregates(
    pool: &PgPool,
    window_start: OffsetDateTime,
    window_end: OffsetDateTime,
    owner_kind: Option<ApiKeyOwnerKind>,
    owner_user_id: Option<Uuid>,
) -> Result<Vec<SpendOwnerTokenDailyRecord>, StoreError> {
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
        let rollup_branch = if cutoff.is_some() {
            r#"
            SELECT ((bucket_start / 86400) * 86400)::BIGINT AS day_start,
                   owner_id, request_count, prompt_tokens, completion_tokens,
                   uncached_input_tokens, cache_read_tokens, cache_write_tokens
            FROM usage_hourly_owner_rollups
            WHERE owner_kind = 'user' AND owner_id = $4
              AND bucket_start >= $1 AND bucket_start < $3
            UNION ALL
            "#
        } else {
            ""
        };
        let sql = format!(
            r#"
            WITH agg AS (
                SELECT day_start, owner_id,
                       SUM(request_count)::BIGINT AS request_count,
                       SUM(prompt_tokens)::BIGINT AS prompt_tokens,
                       SUM(completion_tokens)::BIGINT AS completion_tokens,
                       SUM(uncached_input_tokens)::BIGINT AS uncached_input_tokens,
                       SUM(cache_read_tokens)::BIGINT AS cache_read_tokens,
                       SUM(cache_write_tokens)::BIGINT AS cache_write_tokens
                FROM (
                    {rollup_branch}
                    SELECT ((occurred_at / 86400) * 86400)::BIGINT AS day_start,
                           user_id AS owner_id,
                           COUNT(*)::BIGINT AS request_count,
                           COALESCE(SUM(prompt_tokens), 0)::BIGINT AS prompt_tokens,
                           COALESCE(SUM(completion_tokens), 0)::BIGINT AS completion_tokens,
                           COALESCE(SUM(uncached_input_tokens), 0)::BIGINT AS uncached_input_tokens,
                           COALESCE(SUM(cache_read_tokens), 0)::BIGINT AS cache_read_tokens,
                           COALESCE(SUM(cache_write_tokens), 0)::BIGINT AS cache_write_tokens
                    FROM usage_cost_events
                    WHERE occurred_at >= GREATEST($1, $3) AND occurred_at < $2 AND user_id = $4
                    GROUP BY 1, 2
                ) c
                GROUP BY day_start, owner_id
            )
            SELECT agg.day_start, 'user' AS owner_kind, agg.owner_id, users.name AS owner_name,
                   agg.request_count, agg.prompt_tokens, agg.completion_tokens,
                   agg.uncached_input_tokens, agg.cache_read_tokens, agg.cache_write_tokens
            FROM agg
            INNER JOIN users ON users.user_id = agg.owner_id
            ORDER BY agg.day_start ASC, owner_kind ASC, agg.owner_id ASC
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
                SELECT ((bucket_start / 86400) * 86400)::BIGINT AS day_start,
                       owner_kind, owner_id, request_count, prompt_tokens, completion_tokens,
                       uncached_input_tokens, cache_read_tokens, cache_write_tokens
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
                SELECT day_start, owner_kind, owner_id,
                       SUM(request_count)::BIGINT AS request_count,
                       SUM(prompt_tokens)::BIGINT AS prompt_tokens,
                       SUM(completion_tokens)::BIGINT AS completion_tokens,
                       SUM(uncached_input_tokens)::BIGINT AS uncached_input_tokens,
                       SUM(cache_read_tokens)::BIGINT AS cache_read_tokens,
                       SUM(cache_write_tokens)::BIGINT AS cache_write_tokens
                FROM (
                    {rollup_branch}
                    SELECT ((occurred_at / 86400) * 86400)::BIGINT AS day_start,
                           CASE WHEN user_id IS NOT NULL THEN 'user' ELSE 'service_account' END AS owner_kind,
                           COALESCE(user_id, service_account_id) AS owner_id,
                           COUNT(*)::BIGINT AS request_count,
                           COALESCE(SUM(prompt_tokens), 0)::BIGINT AS prompt_tokens,
                           COALESCE(SUM(completion_tokens), 0)::BIGINT AS completion_tokens,
                           COALESCE(SUM(uncached_input_tokens), 0)::BIGINT AS uncached_input_tokens,
                           COALESCE(SUM(cache_read_tokens), 0)::BIGINT AS cache_read_tokens,
                           COALESCE(SUM(cache_write_tokens), 0)::BIGINT AS cache_write_tokens
                    FROM usage_cost_events
                    WHERE occurred_at >= GREATEST($1, $3) AND occurred_at < $2 AND {raw_pred}
                    GROUP BY 1, 2, 3
                ) c
                GROUP BY day_start, owner_kind, owner_id
            )
            SELECT agg.day_start, agg.owner_kind, agg.owner_id,
                   COALESCE(u.name, sa.service_account_name) AS owner_name,
                   agg.request_count, agg.prompt_tokens, agg.completion_tokens,
                   agg.uncached_input_tokens, agg.cache_read_tokens, agg.cache_write_tokens
            FROM agg
            LEFT JOIN users u ON agg.owner_kind = 'user' AND u.user_id = agg.owner_id
            LEFT JOIN service_accounts sa
                ON agg.owner_kind = 'service_account' AND sa.service_account_id = agg.owner_id
            WHERE (agg.owner_kind = 'user' AND u.user_id IS NOT NULL)
               OR (agg.owner_kind = 'service_account' AND sa.service_account_id IS NOT NULL)
            ORDER BY agg.day_start ASC, agg.owner_kind ASC, agg.owner_id ASC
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
        let day_start: i64 = row.try_get(0).map_err(to_query_error)?;
        let owner_kind: String = row.try_get(1).map_err(to_query_error)?;
        let owner_id: String = row.try_get(2).map_err(to_query_error)?;
        output.push(SpendOwnerTokenDailyRecord {
            day_start: crate::shared::unix_to_datetime(day_start)?,
            owner_kind: ApiKeyOwnerKind::from_db(&owner_kind).ok_or_else(|| {
                StoreError::Serialization(format!("unknown owner kind `{owner_kind}`"))
            })?,
            owner_id: crate::shared::parse_uuid(&owner_id)?,
            owner_name: row.try_get(3).map_err(to_query_error)?,
            tokens: token_buckets_from_row(&row, 4)?,
        });
    }
    Ok(output)
}

pub(in crate::postgres_store) async fn list_usage_model_token_daily_aggregates(
    pool: &PgPool,
    window_start: OffsetDateTime,
    window_end: OffsetDateTime,
    owner_kind: Option<ApiKeyOwnerKind>,
    owner_user_id: Option<Uuid>,
) -> Result<Vec<SpendModelTokenDailyRecord>, StoreError> {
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
            SELECT day_start, model_id, upstream_model, request_count, prompt_tokens,
                   completion_tokens, uncached_input_tokens, cache_read_tokens, cache_write_tokens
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
                SELECT day_start, model_id, upstream_model,
                       SUM(request_count)::BIGINT AS request_count,
                       SUM(prompt_tokens)::BIGINT AS prompt_tokens,
                       SUM(completion_tokens)::BIGINT AS completion_tokens,
                       SUM(uncached_input_tokens)::BIGINT AS uncached_input_tokens,
                       SUM(cache_read_tokens)::BIGINT AS cache_read_tokens,
                       SUM(cache_write_tokens)::BIGINT AS cache_write_tokens
                FROM (
                    {rollup_branch}
                    SELECT ((occurred_at / 86400) * 86400)::BIGINT AS day_start,
                           COALESCE(model_id, '') AS model_id,
                           COALESCE(upstream_model, '') AS upstream_model,
                           COUNT(*)::BIGINT AS request_count,
                           COALESCE(SUM(prompt_tokens), 0)::BIGINT AS prompt_tokens,
                           COALESCE(SUM(completion_tokens), 0)::BIGINT AS completion_tokens,
                           COALESCE(SUM(uncached_input_tokens), 0)::BIGINT AS uncached_input_tokens,
                           COALESCE(SUM(cache_read_tokens), 0)::BIGINT AS cache_read_tokens,
                           COALESCE(SUM(cache_write_tokens), 0)::BIGINT AS cache_write_tokens
                    FROM usage_cost_events
                    WHERE occurred_at >= GREATEST($1, $3) AND occurred_at < $2 AND user_id = $4
                    GROUP BY 1, 2, 3
                ) c
                GROUP BY day_start, model_id, upstream_model
            )
            SELECT agg.day_start,
                   COALESCE(g.model_key, agg.upstream_model) AS model_key,
                   SUM(agg.request_count)::BIGINT,
                   SUM(agg.prompt_tokens)::BIGINT,
                   SUM(agg.completion_tokens)::BIGINT,
                   SUM(agg.uncached_input_tokens)::BIGINT,
                   SUM(agg.cache_read_tokens)::BIGINT,
                   SUM(agg.cache_write_tokens)::BIGINT
            FROM agg
            LEFT JOIN gateway_models g ON g.id = NULLIF(agg.model_id, '')
            GROUP BY agg.day_start, COALESCE(g.model_key, agg.upstream_model)
            ORDER BY agg.day_start ASC, model_key ASC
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
                SELECT ((bucket_start / 86400) * 86400)::BIGINT AS day_start,
                       model_id, upstream_model, request_count, prompt_tokens,
                       completion_tokens, uncached_input_tokens, cache_read_tokens, cache_write_tokens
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
                SELECT day_start, model_id, upstream_model,
                       SUM(request_count)::BIGINT AS request_count,
                       SUM(prompt_tokens)::BIGINT AS prompt_tokens,
                       SUM(completion_tokens)::BIGINT AS completion_tokens,
                       SUM(uncached_input_tokens)::BIGINT AS uncached_input_tokens,
                       SUM(cache_read_tokens)::BIGINT AS cache_read_tokens,
                       SUM(cache_write_tokens)::BIGINT AS cache_write_tokens
                FROM (
                    {rollup_branch}
                    SELECT ((occurred_at / 86400) * 86400)::BIGINT AS day_start,
                           COALESCE(model_id, '') AS model_id,
                           COALESCE(upstream_model, '') AS upstream_model,
                           COUNT(*)::BIGINT AS request_count,
                           COALESCE(SUM(prompt_tokens), 0)::BIGINT AS prompt_tokens,
                           COALESCE(SUM(completion_tokens), 0)::BIGINT AS completion_tokens,
                           COALESCE(SUM(uncached_input_tokens), 0)::BIGINT AS uncached_input_tokens,
                           COALESCE(SUM(cache_read_tokens), 0)::BIGINT AS cache_read_tokens,
                           COALESCE(SUM(cache_write_tokens), 0)::BIGINT AS cache_write_tokens
                    FROM usage_cost_events
                    WHERE occurred_at >= GREATEST($1, $3) AND occurred_at < $2 {raw_pred}
                    GROUP BY 1, 2, 3
                ) c
                GROUP BY day_start, model_id, upstream_model
            )
            SELECT agg.day_start,
                   COALESCE(g.model_key, agg.upstream_model) AS model_key,
                   SUM(agg.request_count)::BIGINT,
                   SUM(agg.prompt_tokens)::BIGINT,
                   SUM(agg.completion_tokens)::BIGINT,
                   SUM(agg.uncached_input_tokens)::BIGINT,
                   SUM(agg.cache_read_tokens)::BIGINT,
                   SUM(agg.cache_write_tokens)::BIGINT
            FROM agg
            LEFT JOIN gateway_models g ON g.id = NULLIF(agg.model_id, '')
            GROUP BY agg.day_start, COALESCE(g.model_key, agg.upstream_model)
            ORDER BY agg.day_start ASC, model_key ASC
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
        let day_start: i64 = row.try_get(0).map_err(to_query_error)?;
        output.push(SpendModelTokenDailyRecord {
            day_start: crate::shared::unix_to_datetime(day_start)?,
            model_key: row.try_get(1).map_err(to_query_error)?,
            tokens: token_buckets_from_row(&row, 2)?,
        });
    }
    Ok(output)
}

fn token_buckets_from_row(row: &PgRow, offset: usize) -> Result<TokenUsageBuckets, StoreError> {
    Ok(TokenUsageBuckets {
        request_count: row.try_get(offset).map_err(to_query_error)?,
        input_tokens: row.try_get(offset + 1).map_err(to_query_error)?,
        output_tokens: row.try_get(offset + 2).map_err(to_query_error)?,
        uncached_input_tokens: row.try_get(offset + 3).map_err(to_query_error)?,
        cache_read_tokens: row.try_get(offset + 4).map_err(to_query_error)?,
        cache_write_tokens: row.try_get(offset + 5).map_err(to_query_error)?,
    })
}
