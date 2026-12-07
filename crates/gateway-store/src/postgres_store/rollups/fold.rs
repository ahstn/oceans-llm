use super::*;

pub(super) async fn fold_chunk(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    kind: RollupKind,
    from_s: i64,
    to_s: i64,
) -> Result<(), StoreError> {
    match kind {
        RollupKind::HarnessHourly => fold_harness_hourly_chunk(tx, from_s, to_s).await,
        RollupKind::UserHarnessDaily => fold_user_harness_daily_chunk(tx, from_s, to_s).await,
        RollupKind::UsageHourlyOwner => fold_usage_hourly_owner_chunk(tx, from_s, to_s).await,
        RollupKind::UsageHourlyModel => fold_usage_hourly_model_chunk(tx, from_s, to_s).await,
        RollupKind::UsageDaily => fold_usage_daily_chunk(tx, from_s, to_s).await,
    }
}

pub(super) async fn refold_single_bucket(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    kind: RollupKind,
    bucket_start: i64,
) -> Result<(), StoreError> {
    let delete_sql = format!(
        "DELETE FROM {} WHERE {} = $1",
        kind.rollup_table(),
        kind.bucket_column()
    );
    sqlx::query(&delete_sql)
        .bind(bucket_start)
        .execute(&mut **tx)
        .await
        .map_err(to_write_error)?;
    fold_chunk(tx, kind, bucket_start, bucket_start + kind.granularity()).await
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
