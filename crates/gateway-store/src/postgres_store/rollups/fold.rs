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

/// Applies a single late-arriving usage ledger row directly as an O(1) additive delta upsert
/// to every usage rollup table whose watermark already covers the row's bucket, avoiding full-day
/// raw scans inside the caller's write transaction.
pub(super) async fn upsert_late_usage_delta(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    event: &UsageLedgerRecord,
    apply_hourly_owner: bool,
    apply_hourly_model: bool,
    apply_daily: bool,
) -> Result<(), StoreError> {
    let occurred_s = event.occurred_at.unix_timestamp();
    let hour_bucket = occurred_s.div_euclid(HOUR_SECS) * HOUR_SECS;
    let day_bucket = occurred_s.div_euclid(DAY_SECS) * DAY_SECS;
    let (owner_kind, owner_id) = if let Some(user_id) = event.user_id {
        ("user", user_id.to_string())
    } else if let Some(sa_id) = event.service_account_id {
        ("service_account", sa_id.to_string())
    } else {
        ("orphaned", String::new())
    };
    let model_id = event.model_id.map(|id| id.to_string()).unwrap_or_default();
    let upstream_model = event.upstream_model.as_str();

    let is_priced = matches!(
        event.pricing_status,
        UsagePricingStatus::Priced | UsagePricingStatus::LegacyEstimated
    );
    let priced_cost_nanos: i64 = if is_priced {
        event.computed_cost_usd.as_nanos()
    } else {
        0
    };
    let priced_request_count = i64::from(is_priced);
    let unpriced_request_count = i64::from(event.pricing_status == UsagePricingStatus::Unpriced);
    let usage_missing_request_count =
        i64::from(event.pricing_status == UsagePricingStatus::UsageMissing);
    let prompt_tokens = event.prompt_tokens.unwrap_or(0);
    let completion_tokens = event.completion_tokens.unwrap_or(0);
    let uncached_input_tokens = event.uncached_input_tokens.unwrap_or(0);
    let cache_read_tokens = event.cache_read_tokens.unwrap_or(0);
    let cache_write_tokens = event.cache_write_tokens.unwrap_or(0);
    let incomplete_cache_rows = i64::from(
        event.prompt_tokens.is_some()
            && (event.uncached_input_tokens.is_none()
                || event.cache_read_tokens.is_none()
                || event.cache_write_tokens.is_none()),
    );

    if apply_hourly_owner {
        sqlx::query(
            r#"
            INSERT INTO usage_hourly_owner_rollups (
                bucket_start, owner_kind, owner_id, request_count, priced_cost_nanos,
                priced_request_count, unpriced_request_count, usage_missing_request_count,
                prompt_tokens, completion_tokens, uncached_input_tokens,
                cache_read_tokens, cache_write_tokens, incomplete_cache_rows
            ) VALUES ($1, $2, $3, 1, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
            ON CONFLICT (bucket_start, owner_kind, owner_id) DO UPDATE SET
                request_count = usage_hourly_owner_rollups.request_count + EXCLUDED.request_count,
                priced_cost_nanos = usage_hourly_owner_rollups.priced_cost_nanos + EXCLUDED.priced_cost_nanos,
                priced_request_count = usage_hourly_owner_rollups.priced_request_count + EXCLUDED.priced_request_count,
                unpriced_request_count = usage_hourly_owner_rollups.unpriced_request_count + EXCLUDED.unpriced_request_count,
                usage_missing_request_count = usage_hourly_owner_rollups.usage_missing_request_count + EXCLUDED.usage_missing_request_count,
                prompt_tokens = usage_hourly_owner_rollups.prompt_tokens + EXCLUDED.prompt_tokens,
                completion_tokens = usage_hourly_owner_rollups.completion_tokens + EXCLUDED.completion_tokens,
                uncached_input_tokens = usage_hourly_owner_rollups.uncached_input_tokens + EXCLUDED.uncached_input_tokens,
                cache_read_tokens = usage_hourly_owner_rollups.cache_read_tokens + EXCLUDED.cache_read_tokens,
                cache_write_tokens = usage_hourly_owner_rollups.cache_write_tokens + EXCLUDED.cache_write_tokens,
                incomplete_cache_rows = usage_hourly_owner_rollups.incomplete_cache_rows + EXCLUDED.incomplete_cache_rows
            "#,
        )
        .bind(hour_bucket)
        .bind(owner_kind)
        .bind(&owner_id)
        .bind(priced_cost_nanos)
        .bind(priced_request_count)
        .bind(unpriced_request_count)
        .bind(usage_missing_request_count)
        .bind(prompt_tokens)
        .bind(completion_tokens)
        .bind(uncached_input_tokens)
        .bind(cache_read_tokens)
        .bind(cache_write_tokens)
        .bind(incomplete_cache_rows)
        .execute(&mut **tx)
        .await
        .map_err(to_write_error)?;
    }

    if apply_hourly_model {
        sqlx::query(
            r#"
            INSERT INTO usage_hourly_model_rollups (
                bucket_start, owner_kind, model_id, upstream_model, request_count, priced_cost_nanos,
                priced_request_count, unpriced_request_count, usage_missing_request_count,
                prompt_tokens, completion_tokens, uncached_input_tokens,
                cache_read_tokens, cache_write_tokens, incomplete_cache_rows
            ) VALUES ($1, $2, $3, $4, 1, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
            ON CONFLICT (bucket_start, owner_kind, model_id, upstream_model) DO UPDATE SET
                request_count = usage_hourly_model_rollups.request_count + EXCLUDED.request_count,
                priced_cost_nanos = usage_hourly_model_rollups.priced_cost_nanos + EXCLUDED.priced_cost_nanos,
                priced_request_count = usage_hourly_model_rollups.priced_request_count + EXCLUDED.priced_request_count,
                unpriced_request_count = usage_hourly_model_rollups.unpriced_request_count + EXCLUDED.unpriced_request_count,
                usage_missing_request_count = usage_hourly_model_rollups.usage_missing_request_count + EXCLUDED.usage_missing_request_count,
                prompt_tokens = usage_hourly_model_rollups.prompt_tokens + EXCLUDED.prompt_tokens,
                completion_tokens = usage_hourly_model_rollups.completion_tokens + EXCLUDED.completion_tokens,
                uncached_input_tokens = usage_hourly_model_rollups.uncached_input_tokens + EXCLUDED.uncached_input_tokens,
                cache_read_tokens = usage_hourly_model_rollups.cache_read_tokens + EXCLUDED.cache_read_tokens,
                cache_write_tokens = usage_hourly_model_rollups.cache_write_tokens + EXCLUDED.cache_write_tokens,
                incomplete_cache_rows = usage_hourly_model_rollups.incomplete_cache_rows + EXCLUDED.incomplete_cache_rows
            "#,
        )
        .bind(hour_bucket)
        .bind(owner_kind)
        .bind(&model_id)
        .bind(upstream_model)
        .bind(priced_cost_nanos)
        .bind(priced_request_count)
        .bind(unpriced_request_count)
        .bind(usage_missing_request_count)
        .bind(prompt_tokens)
        .bind(completion_tokens)
        .bind(uncached_input_tokens)
        .bind(cache_read_tokens)
        .bind(cache_write_tokens)
        .bind(incomplete_cache_rows)
        .execute(&mut **tx)
        .await
        .map_err(to_write_error)?;
    }

    if apply_daily {
        sqlx::query(
            r#"
            INSERT INTO usage_daily_rollups (
                day_start, owner_kind, owner_id, model_id, upstream_model, request_count,
                priced_cost_nanos, priced_request_count, unpriced_request_count,
                usage_missing_request_count, prompt_tokens, completion_tokens,
                uncached_input_tokens, cache_read_tokens, cache_write_tokens, incomplete_cache_rows
            ) VALUES ($1, $2, $3, $4, $5, 1, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)
            ON CONFLICT (day_start, owner_kind, owner_id, model_id, upstream_model) DO UPDATE SET
                request_count = usage_daily_rollups.request_count + EXCLUDED.request_count,
                priced_cost_nanos = usage_daily_rollups.priced_cost_nanos + EXCLUDED.priced_cost_nanos,
                priced_request_count = usage_daily_rollups.priced_request_count + EXCLUDED.priced_request_count,
                unpriced_request_count = usage_daily_rollups.unpriced_request_count + EXCLUDED.unpriced_request_count,
                usage_missing_request_count = usage_daily_rollups.usage_missing_request_count + EXCLUDED.usage_missing_request_count,
                prompt_tokens = usage_daily_rollups.prompt_tokens + EXCLUDED.prompt_tokens,
                completion_tokens = usage_daily_rollups.completion_tokens + EXCLUDED.completion_tokens,
                uncached_input_tokens = usage_daily_rollups.uncached_input_tokens + EXCLUDED.uncached_input_tokens,
                cache_read_tokens = usage_daily_rollups.cache_read_tokens + EXCLUDED.cache_read_tokens,
                cache_write_tokens = usage_daily_rollups.cache_write_tokens + EXCLUDED.cache_write_tokens,
                incomplete_cache_rows = usage_daily_rollups.incomplete_cache_rows + EXCLUDED.incomplete_cache_rows
            "#,
        )
        .bind(day_bucket)
        .bind(owner_kind)
        .bind(&owner_id)
        .bind(&model_id)
        .bind(upstream_model)
        .bind(priced_cost_nanos)
        .bind(priced_request_count)
        .bind(unpriced_request_count)
        .bind(usage_missing_request_count)
        .bind(prompt_tokens)
        .bind(completion_tokens)
        .bind(uncached_input_tokens)
        .bind(cache_read_tokens)
        .bind(cache_write_tokens)
        .bind(incomplete_cache_rows)
        .execute(&mut **tx)
        .await
        .map_err(to_write_error)?;
    }

    Ok(())
}

/// Applies a single late-arriving request log directly as an O(1) additive delta upsert to
/// harness rollup tables whose watermark already covers the row's bucket.
pub(super) async fn upsert_late_request_log_delta(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    log: &RequestLogRecord,
    apply_harness_hourly: bool,
    apply_user_harness_daily: bool,
) -> Result<(), StoreError> {
    let occurred_s = log.occurred_at.unix_timestamp();
    let hour_bucket = occurred_s.div_euclid(HOUR_SECS) * HOUR_SECS;
    let day_bucket = occurred_s.div_euclid(DAY_SECS) * DAY_SECS;

    if apply_harness_hourly {
        sqlx::query(
            r#"
            INSERT INTO harness_usage_hourly_rollups (
                bucket_start, agent_harness_key, min_agent_harness_label, request_count,
                prompt_tokens_count, prompt_tokens_sum,
                completion_tokens_count, completion_tokens_sum,
                total_tokens_count, total_tokens_sum
            ) VALUES ($1, $2, $3, 1, $4, $5, $6, $7, $8, $9)
            ON CONFLICT (bucket_start, agent_harness_key) DO UPDATE SET
                min_agent_harness_label = LEAST(
                    harness_usage_hourly_rollups.min_agent_harness_label,
                    EXCLUDED.min_agent_harness_label
                ),
                request_count = harness_usage_hourly_rollups.request_count + EXCLUDED.request_count,
                prompt_tokens_count = harness_usage_hourly_rollups.prompt_tokens_count + EXCLUDED.prompt_tokens_count,
                prompt_tokens_sum = harness_usage_hourly_rollups.prompt_tokens_sum + EXCLUDED.prompt_tokens_sum,
                completion_tokens_count = harness_usage_hourly_rollups.completion_tokens_count + EXCLUDED.completion_tokens_count,
                completion_tokens_sum = harness_usage_hourly_rollups.completion_tokens_sum + EXCLUDED.completion_tokens_sum,
                total_tokens_count = harness_usage_hourly_rollups.total_tokens_count + EXCLUDED.total_tokens_count,
                total_tokens_sum = harness_usage_hourly_rollups.total_tokens_sum + EXCLUDED.total_tokens_sum
            "#,
        )
        .bind(hour_bucket)
        .bind(log.agent_harness_key.as_str())
        .bind(log.agent_harness_label.as_str())
        .bind(i64::from(log.prompt_tokens.is_some()))
        .bind(log.prompt_tokens.unwrap_or(0))
        .bind(i64::from(log.completion_tokens.is_some()))
        .bind(log.completion_tokens.unwrap_or(0))
        .bind(i64::from(log.total_tokens.is_some()))
        .bind(log.total_tokens.unwrap_or(0))
        .execute(&mut **tx)
        .await
        .map_err(to_write_error)?;
    }

    if apply_user_harness_daily && let Some(user_id) = log.user_id {
        let tc = &log.tool_cardinality;
        sqlx::query(
            r#"
            INSERT INTO user_harness_daily_rollups (
                day_start, user_id, agent_harness_key, min_agent_harness_label,
                request_count, total_tokens,
                referenced_mcp_server_count_sum, referenced_mcp_server_count_non_null,
                exposed_tool_count_sum, exposed_tool_count_non_null,
                invoked_tool_count_sum, invoked_tool_count_non_null,
                filtered_tool_count_sum, filtered_tool_count_non_null
            ) VALUES ($1, $2, $3, $4, 1, $5, $6, $7, $8, $9, $10, $11, $12, $13)
            ON CONFLICT (day_start, user_id, agent_harness_key) DO UPDATE SET
                min_agent_harness_label = LEAST(
                    user_harness_daily_rollups.min_agent_harness_label,
                    EXCLUDED.min_agent_harness_label
                ),
                request_count = user_harness_daily_rollups.request_count + EXCLUDED.request_count,
                total_tokens = user_harness_daily_rollups.total_tokens + EXCLUDED.total_tokens,
                referenced_mcp_server_count_sum = user_harness_daily_rollups.referenced_mcp_server_count_sum + EXCLUDED.referenced_mcp_server_count_sum,
                referenced_mcp_server_count_non_null = user_harness_daily_rollups.referenced_mcp_server_count_non_null + EXCLUDED.referenced_mcp_server_count_non_null,
                exposed_tool_count_sum = user_harness_daily_rollups.exposed_tool_count_sum + EXCLUDED.exposed_tool_count_sum,
                exposed_tool_count_non_null = user_harness_daily_rollups.exposed_tool_count_non_null + EXCLUDED.exposed_tool_count_non_null,
                invoked_tool_count_sum = user_harness_daily_rollups.invoked_tool_count_sum + EXCLUDED.invoked_tool_count_sum,
                invoked_tool_count_non_null = user_harness_daily_rollups.invoked_tool_count_non_null + EXCLUDED.invoked_tool_count_non_null,
                filtered_tool_count_sum = user_harness_daily_rollups.filtered_tool_count_sum + EXCLUDED.filtered_tool_count_sum,
                filtered_tool_count_non_null = user_harness_daily_rollups.filtered_tool_count_non_null + EXCLUDED.filtered_tool_count_non_null
            "#,
        )
        .bind(day_bucket)
        .bind(user_id.to_string())
        .bind(log.agent_harness_key.as_str())
        .bind(log.agent_harness_label.as_str())
        .bind(log.total_tokens.unwrap_or(0))
        .bind(tc.referenced_mcp_server_count.unwrap_or(0))
        .bind(i64::from(tc.referenced_mcp_server_count.is_some()))
        .bind(tc.exposed_tool_count.unwrap_or(0))
        .bind(i64::from(tc.exposed_tool_count.is_some()))
        .bind(tc.invoked_tool_count.unwrap_or(0))
        .bind(i64::from(tc.invoked_tool_count.is_some()))
        .bind(tc.filtered_tool_count.unwrap_or(0))
        .bind(i64::from(tc.filtered_tool_count.is_some()))
        .execute(&mut **tx)
        .await
        .map_err(to_write_error)?;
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
