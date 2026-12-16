use std::collections::BTreeMap;

use super::*;
use crate::shared::{datetime_to_unix_millis, parse_uuid, serialize_json, unix_to_datetime};
use gateway_core::{
    HarnessUsageBucketRecord, HarnessUsageDailyRecord, HarnessUsageLeaderRecord,
    MAX_REQUEST_LOG_PAGE_SIZE, RequestLogPurgeResult, RequestTag, RequestTags,
    RequestToolCardinality,
};

const REQUEST_LOG_PURGE_BATCH_SIZE: i64 = 1_000;
/// Cap request log list counts so unfiltered/broad queries stay sub-5ms on multi-million-row
/// tables while small/filtered views (<= 10,000 rows) still return exact totals.
const REQUEST_LOG_COUNT_CAP: i64 = 10_000;

/// Appends dynamic `FROM request_logs [LEFT JOIN users] [WHERE ...]` clauses so Postgres never
/// falls into a generic-plan cliff across 14 `($n IS NULL OR ...)` predicates and omits unused
/// joins/subqueries when their filters are absent.
fn push_request_log_from_where<'a>(
    builder: &mut sqlx::QueryBuilder<'a, sqlx::Postgres>,
    query: &'a RequestLogQuery,
    search: Option<&'a str>,
) {
    builder.push(" FROM request_logs");
    if search.is_some() {
        builder.push(" LEFT JOIN users ON users.user_id = request_logs.user_id");
    }

    let mut has_where = false;
    let push_cond =
        |b: &mut sqlx::QueryBuilder<'a, sqlx::Postgres>, has_where: &mut bool, prefix: &str| {
            b.push(if *has_where { " AND " } else { " WHERE " });
            *has_where = true;
            b.push(prefix);
        };

    if let Some(request_id) = query.request_id.as_deref() {
        push_cond(builder, &mut has_where, "request_logs.request_id = ");
        builder.push_bind(request_id);
    }
    if let Some(model_key) = query.model_key.as_deref() {
        push_cond(builder, &mut has_where, "request_logs.model_key = ");
        builder.push_bind(model_key);
    }
    if let Some(provider_key) = query.provider_key.as_deref() {
        push_cond(builder, &mut has_where, "request_logs.provider_key = ");
        builder.push_bind(provider_key);
    }
    if let Some(status_code) = query.status_code {
        push_cond(builder, &mut has_where, "request_logs.status_code = ");
        builder.push_bind(status_code);
    }
    if let Some(user_id) = query.user_id {
        push_cond(builder, &mut has_where, "request_logs.user_id = ");
        builder.push_bind(user_id.to_string());
    }
    if let Some(team_id) = query.team_id {
        push_cond(builder, &mut has_where, "request_logs.team_id = ");
        builder.push_bind(team_id.to_string());
    }
    if let Some(service_account_id) = query.service_account_id {
        push_cond(
            builder,
            &mut has_where,
            "request_logs.service_account_id = ",
        );
        builder.push_bind(service_account_id.to_string());
    }
    if let Some(service) = query.service.as_deref() {
        push_cond(builder, &mut has_where, "request_logs.caller_service = ");
        builder.push_bind(service);
    }
    if let Some(component) = query.component.as_deref() {
        push_cond(builder, &mut has_where, "request_logs.caller_component = ");
        builder.push_bind(component);
    }
    if let Some(env) = query.env.as_deref() {
        push_cond(builder, &mut has_where, "request_logs.caller_env = ");
        builder.push_bind(env);
    }
    match (query.tag_key.as_deref(), query.tag_value.as_deref()) {
        (Some(tag_key), Some(tag_value)) => {
            push_cond(
                builder,
                &mut has_where,
                "EXISTS (SELECT 1 FROM request_log_tags \
                 WHERE request_log_tags.request_log_id = request_logs.request_log_id \
                   AND request_log_tags.tag_key = ",
            );
            builder.push_bind(tag_key);
            builder.push(" AND request_log_tags.tag_value = ");
            builder.push_bind(tag_value);
            builder.push(")");
        }
        // Preserve parity with libSQL and the prior static SQL where a partial tag filter matches
        // no rows (the HTTP handler rejects partial pairs with 400, but repository callers may pass one).
        (Some(_), None) | (None, Some(_)) => {
            push_cond(builder, &mut has_where, "FALSE");
        }
        (None, None) => {}
    }
    if let Some(search) = search {
        // C collation matches SQLite's ASCII-only lowercasing, independent of database locale.
        push_cond(
            builder,
            &mut has_where,
            "(strpos(lower(request_logs.model_key COLLATE \"C\"), lower(",
        );
        builder.push_bind(search);
        builder.push(
            " COLLATE \"C\")) > 0 \
             OR strpos(lower(request_logs.resolved_model_key COLLATE \"C\"), lower(",
        );
        builder.push_bind(search);
        builder.push(
            " COLLATE \"C\")) > 0 \
             OR strpos(lower(users.name COLLATE \"C\"), lower(",
        );
        builder.push_bind(search);
        builder.push(
            " COLLATE \"C\")) > 0 \
             OR strpos(lower(users.email COLLATE \"C\"), lower(",
        );
        builder.push_bind(search);
        builder.push(" COLLATE \"C\")) > 0)");
    }
    if let Some(min_cost_nanos) = query.min_cost_usd_nanos {
        push_cond(
            builder,
            &mut has_where,
            "EXISTS (SELECT 1 FROM usage_cost_events AS ledger \
             WHERE ledger.request_id = request_logs.request_id \
               AND ledger.api_key_id = request_logs.api_key_id \
               AND ledger.pricing_status IN ('priced', 'legacy_estimated') \
               AND ledger.computed_cost_nanos > ",
        );
        builder.push_bind(min_cost_nanos);
        builder.push(
            " AND (SELECT COUNT(*) FROM request_logs AS same_key \
                   WHERE same_key.request_id = request_logs.request_id \
                     AND same_key.api_key_id = request_logs.api_key_id) = 1)",
        );
    }
}

fn normalize_query(query: &RequestLogQuery) -> (i64, i64) {
    let page = query.page.max(1);
    let page_size = query.page_size.clamp(1, MAX_REQUEST_LOG_PAGE_SIZE);
    let offset = i64::from(page.saturating_sub(1) * page_size);
    (i64::from(page), offset)
}

fn decode_request_log_row(row: &PgRow) -> Result<RequestLogRecord, StoreError> {
    let request_log_id: String = row.try_get(0).map_err(to_query_error)?;
    let api_key_id: String = row.try_get(2).map_err(to_query_error)?;
    let user_id: Option<String> = row.try_get(3).map_err(to_query_error)?;
    let team_id: Option<String> = row.try_get(4).map_err(to_query_error)?;
    let service_account_id: Option<String> = row.try_get(5).map_err(to_query_error)?;
    let has_payload: i64 = row.try_get(14).map_err(to_query_error)?;
    let request_payload_truncated: i64 = row.try_get(15).map_err(to_query_error)?;
    let response_payload_truncated: i64 = row.try_get(16).map_err(to_query_error)?;
    let metadata_json: String = row.try_get(20).map_err(to_query_error)?;
    let occurred_at: i64 = row.try_get(21).map_err(to_query_error)?;

    Ok(RequestLogRecord {
        request_log_id: parse_uuid(&request_log_id)?,
        request_id: row.try_get(1).map_err(to_query_error)?,
        api_key_id: parse_uuid(&api_key_id)?,
        user_id: user_id.as_deref().map(parse_uuid).transpose()?,
        team_id: team_id.as_deref().map(parse_uuid).transpose()?,
        service_account_id: service_account_id.as_deref().map(parse_uuid).transpose()?,
        model_key: row.try_get(6).map_err(to_query_error)?,
        resolved_model_key: row.try_get(7).map_err(to_query_error)?,
        provider_key: row.try_get(8).map_err(to_query_error)?,
        status_code: row.try_get(9).map_err(to_query_error)?,
        latency_ms: row.try_get(10).map_err(to_query_error)?,
        prompt_tokens: row.try_get(11).map_err(to_query_error)?,
        completion_tokens: row.try_get(12).map_err(to_query_error)?,
        total_tokens: row.try_get(13).map_err(to_query_error)?,
        error_code: row.try_get(22).map_err(to_query_error)?,
        has_payload: has_payload == 1,
        request_payload_truncated: request_payload_truncated == 1,
        response_payload_truncated: response_payload_truncated == 1,
        request_tags: RequestTags {
            service: row.try_get(17).map_err(to_query_error)?,
            component: row.try_get(18).map_err(to_query_error)?,
            env: row.try_get(19).map_err(to_query_error)?,
            bespoke: Vec::new(),
        },
        tool_cardinality: RequestToolCardinality {
            referenced_mcp_server_count: row.try_get(23).map_err(to_query_error)?,
            exposed_tool_count: row.try_get(24).map_err(to_query_error)?,
            invoked_tool_count: row.try_get(25).map_err(to_query_error)?,
            filtered_tool_count: row.try_get(26).map_err(to_query_error)?,
            request_tool_count: row.try_get(30).map_err(to_query_error)?,
            invoked_distinct_tool_count: row.try_get(31).map_err(to_query_error)?,
            invoked_mcp_tool_count: row.try_get(32).map_err(to_query_error)?,
        },
        user_agent_raw: row.try_get(27).map_err(to_query_error)?,
        agent_harness_key: row.try_get(28).map_err(to_query_error)?,
        agent_harness_label: row.try_get(29).map_err(to_query_error)?,
        metadata: serde_json::from_str(&metadata_json)
            .map_err(|error| StoreError::Serialization(error.to_string()))?,
        occurred_at: unix_to_datetime(occurred_at)?,
    })
}

pub(crate) fn decode_request_attempt_row(row: &PgRow) -> Result<RequestAttemptRecord, StoreError> {
    let request_attempt_id: String = row.try_get(0).map_err(to_query_error)?;
    let request_log_id: String = row.try_get(1).map_err(to_query_error)?;
    let route_id: String = row.try_get(4).map_err(to_query_error)?;
    let status: String = row.try_get(7).map_err(to_query_error)?;
    let error_detail_truncated: i64 = row.try_get(11).map_err(to_query_error)?;
    let retryable: i64 = row.try_get(12).map_err(to_query_error)?;
    let terminal: i64 = row.try_get(13).map_err(to_query_error)?;
    let produced_final_response: i64 = row.try_get(14).map_err(to_query_error)?;
    let stream: i64 = row.try_get(15).map_err(to_query_error)?;
    let started_at: i64 = row.try_get(16).map_err(to_query_error)?;
    let completed_at: Option<i64> = row.try_get(17).map_err(to_query_error)?;
    let metadata_json: String = row.try_get(19).map_err(to_query_error)?;

    Ok(RequestAttemptRecord {
        request_attempt_id: parse_uuid(&request_attempt_id)?,
        request_log_id: parse_uuid(&request_log_id)?,
        request_id: row.try_get(2).map_err(to_query_error)?,
        attempt_number: row.try_get(3).map_err(to_query_error)?,
        route_id: parse_uuid(&route_id)?,
        provider_key: row.try_get(5).map_err(to_query_error)?,
        upstream_model: row.try_get(6).map_err(to_query_error)?,
        status: RequestAttemptStatus::from_db(&status).ok_or_else(|| {
            StoreError::Serialization(format!("invalid attempt status `{status}`"))
        })?,
        status_code: row.try_get(8).map_err(to_query_error)?,
        error_code: row.try_get(9).map_err(to_query_error)?,
        error_detail: row.try_get(10).map_err(to_query_error)?,
        error_detail_truncated: error_detail_truncated == 1,
        retryable: retryable == 1,
        terminal: terminal == 1,
        produced_final_response: produced_final_response == 1,
        stream: stream == 1,
        started_at: unix_to_datetime(started_at)?,
        completed_at: completed_at.map(unix_to_datetime).transpose()?,
        latency_ms: row.try_get(18).map_err(to_query_error)?,
        metadata: serde_json::from_str(&metadata_json)
            .map_err(|error| StoreError::Serialization(error.to_string()))?,
    })
}

async fn insert_request_log_attempts(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    attempts: &[RequestAttemptRecord],
) -> Result<(), StoreError> {
    for attempt in attempts {
        let metadata_json = serialize_json(&attempt.metadata)?;
        sqlx::query(
            r#"
            INSERT INTO request_log_attempts (
                request_attempt_id, request_log_id, request_id, attempt_number, route_id,
                provider_key, upstream_model, status, status_code, error_code, error_detail,
                error_detail_truncated, retryable, terminal, produced_final_response, stream,
                started_at, completed_at, latency_ms, metadata_json
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20)
            "#,
        )
        .bind(attempt.request_attempt_id.to_string())
        .bind(attempt.request_log_id.to_string())
        .bind(attempt.request_id.as_str())
        .bind(attempt.attempt_number)
        .bind(attempt.route_id.to_string())
        .bind(attempt.provider_key.as_str())
        .bind(attempt.upstream_model.as_str())
        .bind(attempt.status.as_str())
        .bind(attempt.status_code)
        .bind(attempt.error_code.as_deref())
        .bind(attempt.error_detail.as_deref())
        .bind(if attempt.error_detail_truncated { 1_i64 } else { 0_i64 })
        .bind(if attempt.retryable { 1_i64 } else { 0_i64 })
        .bind(if attempt.terminal { 1_i64 } else { 0_i64 })
        .bind(if attempt.produced_final_response { 1_i64 } else { 0_i64 })
        .bind(if attempt.stream { 1_i64 } else { 0_i64 })
        .bind(attempt.started_at.unix_timestamp())
        .bind(attempt.completed_at.map(|value| value.unix_timestamp()))
        .bind(attempt.latency_ms)
        .bind(metadata_json)
        .execute(&mut **tx)
        .await
        .map_err(to_query_error)?;
    }

    Ok(())
}

async fn load_bespoke_tags_for_logs(
    pool: &sqlx::PgPool,
    request_log_ids: &[Uuid],
) -> Result<BTreeMap<Uuid, Vec<RequestTag>>, StoreError> {
    if request_log_ids.is_empty() {
        return Ok(BTreeMap::new());
    }

    let mut builder = sqlx::QueryBuilder::<sqlx::Postgres>::new(
        "SELECT request_log_id, tag_key, tag_value FROM request_log_tags WHERE request_log_id IN (",
    );
    {
        let mut separated = builder.separated(", ");
        for request_log_id in request_log_ids {
            separated.push_bind(request_log_id.to_string());
        }
    }
    builder.push(") ORDER BY request_log_id ASC, tag_key ASC");

    let rows = builder
        .build()
        .fetch_all(pool)
        .await
        .map_err(to_query_error)?;

    let mut tags = BTreeMap::<Uuid, Vec<RequestTag>>::new();
    for row in rows {
        let request_log_id: String = row.try_get(0).map_err(to_query_error)?;
        let request_log_id = parse_uuid(&request_log_id)?;
        let tag_key: String = row.try_get(1).map_err(to_query_error)?;
        let tag_value: String = row.try_get(2).map_err(to_query_error)?;
        tags.entry(request_log_id).or_default().push(RequestTag {
            key: tag_key,
            value: tag_value,
        });
    }

    Ok(tags)
}

#[async_trait]
impl RequestLogRepository for PostgresStore {
    async fn insert_request_log(
        &self,
        log: &RequestLogRecord,
        payload: Option<&RequestLogPayloadRecord>,
    ) -> Result<(), StoreError> {
        self.insert_request_log_with_attempts(log, payload, &[])
            .await
    }

    async fn insert_request_log_with_attempts(
        &self,
        log: &RequestLogRecord,
        payload: Option<&RequestLogPayloadRecord>,
        attempts: &[RequestAttemptRecord],
    ) -> Result<(), StoreError> {
        let metadata_json = serialize_json(&log.metadata)?;
        let mut tx = self.pool.begin().await.map_err(to_query_error)?;

        sqlx::query(
            r#"
            INSERT INTO request_logs (
                request_log_id, request_id, api_key_id, user_id, team_id, service_account_id, model_key,
                resolved_model_key, provider_key, status_code, latency_ms, prompt_tokens,
                completion_tokens, total_tokens, has_payload, request_payload_truncated,
                response_payload_truncated, caller_service, caller_component, caller_env,
                error_code, metadata_json, occurred_at, referenced_mcp_server_count,
                exposed_tool_count, invoked_tool_count, filtered_tool_count, user_agent_raw,
                agent_harness_key, agent_harness_label, request_tool_count,
                invoked_distinct_tool_count, invoked_mcp_tool_count
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, $23, $24, $25, $26, $27, $28, $29, $30, $31, $32, $33)
            "#,
        )
        .bind(log.request_log_id.to_string())
        .bind(log.request_id.as_str())
        .bind(log.api_key_id.to_string())
        .bind(log.user_id.map(|value| value.to_string()))
        .bind(log.team_id.map(|value| value.to_string()))
        .bind(log.service_account_id.map(|value| value.to_string()))
        .bind(log.model_key.as_str())
        .bind(log.resolved_model_key.as_str())
        .bind(log.provider_key.as_str())
        .bind(log.status_code)
        .bind(log.latency_ms)
        .bind(log.prompt_tokens)
        .bind(log.completion_tokens)
        .bind(log.total_tokens)
        .bind(if log.has_payload { 1_i64 } else { 0_i64 })
        .bind(if log.request_payload_truncated {
            1_i64
        } else {
            0_i64
        })
        .bind(if log.response_payload_truncated {
            1_i64
        } else {
            0_i64
        })
        .bind(log.request_tags.service.as_deref())
        .bind(log.request_tags.component.as_deref())
        .bind(log.request_tags.env.as_deref())
        .bind(log.error_code.as_deref())
        .bind(metadata_json)
        .bind(log.occurred_at.unix_timestamp())
        .bind(log.tool_cardinality.referenced_mcp_server_count)
        .bind(log.tool_cardinality.exposed_tool_count)
        .bind(log.tool_cardinality.invoked_tool_count)
        .bind(log.tool_cardinality.filtered_tool_count)
        .bind(log.user_agent_raw.as_deref())
        .bind(log.agent_harness_key.as_str())
        .bind(log.agent_harness_label.as_str())
        .bind(log.tool_cardinality.request_tool_count)
        .bind(log.tool_cardinality.invoked_distinct_tool_count)
        .bind(log.tool_cardinality.invoked_mcp_tool_count)
        .execute(&mut *tx)
        .await
        .map_err(to_query_error)?;

        for tag in &log.request_tags.bespoke {
            sqlx::query(
                r#"
                INSERT INTO request_log_tags (request_log_id, tag_key, tag_value)
                VALUES ($1, $2, $3)
                "#,
            )
            .bind(log.request_log_id.to_string())
            .bind(tag.key.as_str())
            .bind(tag.value.as_str())
            .execute(&mut *tx)
            .await
            .map_err(to_query_error)?;
        }

        insert_request_log_attempts(&mut tx, attempts).await?;

        if let Some(payload) = payload {
            sqlx::query(
                r#"
                INSERT INTO request_log_payloads (request_log_id, request_json, response_json)
                VALUES ($1, $2, $3)
                "#,
            )
            .bind(payload.request_log_id.to_string())
            .bind(&payload.request_json)
            .bind(&payload.response_json)
            .execute(&mut *tx)
            .await
            .map_err(to_query_error)?;
        }

        let occurred_s = log.occurred_at.unix_timestamp();
        if rollups::might_be_behind_watermark(occurred_s, &self.max_rollup_watermark_s) {
            rollups::apply_late_request_log_delta_tx(&mut tx, log).await?;
        }

        tx.commit().await.map_err(to_query_error)?;
        Ok(())
    }

    async fn list_request_logs(
        &self,
        query: &RequestLogQuery,
    ) -> Result<RequestLogPage, StoreError> {
        let (page, offset) = normalize_query(query);
        let page_size = i64::from(query.page_size.clamp(1, MAX_REQUEST_LOG_PAGE_SIZE));
        let search = query.q.as_deref().map(str::trim).filter(|q| !q.is_empty());
        let count_bound = offset.saturating_add(page_size).max(REQUEST_LOG_COUNT_CAP);
        let count_limit = count_bound.saturating_add(1);

        let mut count_builder =
            sqlx::QueryBuilder::<sqlx::Postgres>::new("SELECT COUNT(*)::BIGINT FROM (SELECT 1");
        push_request_log_from_where(&mut count_builder, query, search);
        count_builder.push(" LIMIT ");
        count_builder.push_bind(count_limit);
        count_builder.push(") AS bounded_request_logs");
        let counted: i64 = count_builder
            .build()
            .fetch_one(&self.pool)
            .await
            .map_err(to_query_error)?
            .try_get(0)
            .map_err(to_query_error)?;
        let total_capped = counted > count_bound;
        let total = if total_capped { count_bound } else { counted };

        let mut page_builder = sqlx::QueryBuilder::<sqlx::Postgres>::new(
            r#"SELECT request_logs.request_log_id, request_logs.request_id,
                      request_logs.api_key_id, request_logs.user_id, request_logs.team_id,
                      request_logs.service_account_id, request_logs.model_key,
                      request_logs.resolved_model_key, request_logs.provider_key,
                      request_logs.status_code, request_logs.latency_ms,
                      request_logs.prompt_tokens, request_logs.completion_tokens,
                      request_logs.total_tokens, request_logs.has_payload,
                      request_logs.request_payload_truncated,
                      request_logs.response_payload_truncated, request_logs.caller_service,
                      request_logs.caller_component, request_logs.caller_env,
                      request_logs.metadata_json, request_logs.occurred_at,
                      request_logs.error_code, request_logs.referenced_mcp_server_count,
                      request_logs.exposed_tool_count, request_logs.invoked_tool_count,
                      request_logs.filtered_tool_count, request_logs.user_agent_raw,
                      request_logs.agent_harness_key, request_logs.agent_harness_label,
                      request_logs.request_tool_count, request_logs.invoked_distinct_tool_count,
                      request_logs.invoked_mcp_tool_count"#,
        );
        push_request_log_from_where(&mut page_builder, query, search);
        page_builder.push(
            " ORDER BY request_logs.occurred_at DESC, request_logs.request_log_id DESC LIMIT ",
        );
        page_builder.push_bind(page_size);
        page_builder.push(" OFFSET ");
        page_builder.push_bind(offset);

        let mut items = page_builder
            .build()
            .fetch_all(&self.pool)
            .await
            .map_err(to_query_error)?
            .iter()
            .map(decode_request_log_row)
            .collect::<Result<Vec<_>, _>>()?;

        let request_log_ids = items
            .iter()
            .map(|item| item.request_log_id)
            .collect::<Vec<_>>();
        let tag_map = load_bespoke_tags_for_logs(&self.pool, &request_log_ids).await?;
        for item in &mut items {
            item.request_tags.bespoke = tag_map
                .get(&item.request_log_id)
                .cloned()
                .unwrap_or_default();
        }

        let has_more = total_capped
            || offset.saturating_add(i64::try_from(items.len()).unwrap_or(i64::MAX)) < total;

        Ok(RequestLogPage {
            items,
            page: u32::try_from(page).unwrap_or(u32::MAX),
            page_size: u32::try_from(page_size).unwrap_or(u32::MAX),
            total: u64::try_from(total.max(0)).unwrap_or(u64::MAX),
            total_capped,
            has_more,
        })
    }

    async fn list_harness_usage_leaders(
        &self,
        window_start: time::OffsetDateTime,
        window_end: time::OffsetDateTime,
        limit: u32,
    ) -> Result<Vec<HarnessUsageLeaderRecord>, StoreError> {
        rollups::list_harness_usage_leaders(&self.pool, window_start, window_end, limit).await
    }

    async fn list_harness_usage_bucket_aggregates(
        &self,
        window_start: time::OffsetDateTime,
        window_end: time::OffsetDateTime,
        bucket_hours: u8,
        agent_harness_keys: &[String],
    ) -> Result<Vec<HarnessUsageBucketRecord>, StoreError> {
        rollups::list_harness_usage_bucket_aggregates(
            &self.pool,
            window_start,
            window_end,
            bucket_hours,
            agent_harness_keys,
        )
        .await
    }

    async fn list_user_harness_daily_usage(
        &self,
        window_start: time::OffsetDateTime,
        window_end: time::OffsetDateTime,
        user_id: Uuid,
    ) -> Result<Vec<HarnessUsageDailyRecord>, StoreError> {
        rollups::list_user_harness_daily_usage(&self.pool, window_start, window_end, user_id).await
    }

    async fn get_request_log_detail(
        &self,
        request_log_id: Uuid,
    ) -> Result<RequestLogDetail, StoreError> {
        let row = sqlx::query(
            r#"
            SELECT rl.request_log_id, rl.request_id, rl.api_key_id, rl.user_id, rl.team_id, rl.service_account_id,
                   rl.model_key, rl.resolved_model_key, rl.provider_key, rl.status_code,
                   rl.latency_ms, rl.prompt_tokens, rl.completion_tokens, rl.total_tokens,
                   rl.has_payload, rl.request_payload_truncated, rl.response_payload_truncated,
                   rl.caller_service, rl.caller_component, rl.caller_env,
                   rl.metadata_json, rl.occurred_at, rl.error_code,
                   rl.referenced_mcp_server_count, rl.exposed_tool_count,
                   rl.invoked_tool_count, rl.filtered_tool_count,
                   rl.user_agent_raw, rl.agent_harness_key, rl.agent_harness_label,
                   rl.request_tool_count, rl.invoked_distinct_tool_count,
                   rl.invoked_mcp_tool_count,
                       rlp.request_json, rlp.response_json
            FROM request_logs rl
            LEFT JOIN request_log_payloads rlp
              ON rlp.request_log_id = rl.request_log_id
            WHERE rl.request_log_id = $1
            "#,
        )
        .bind(request_log_id.to_string())
        .fetch_optional(&self.pool)
        .await
        .map_err(to_query_error)?;

        let Some(row) = row else {
            return Err(StoreError::NotFound(format!(
                "request log `{request_log_id}` not found"
            )));
        };

        let mut log = decode_request_log_row(&row)?;
        log.request_tags.bespoke = load_bespoke_tags_for_logs(&self.pool, &[request_log_id])
            .await?
            .remove(&request_log_id)
            .unwrap_or_default();
        let request_json: Option<serde_json::Value> = row.try_get(33).map_err(to_query_error)?;
        let response_json: Option<serde_json::Value> = row.try_get(34).map_err(to_query_error)?;
        let payload = match (request_json, response_json) {
            (Some(request_json), Some(response_json)) => Some(RequestLogPayloadRecord {
                request_log_id,
                request_json,
                response_json,
            }),
            _ => None,
        };

        let attempts = self.list_request_log_attempts(request_log_id).await?;

        Ok(RequestLogDetail {
            log,
            payload,
            attempts,
        })
    }

    async fn purge_request_logs_older_than(
        &self,
        cutoff: OffsetDateTime,
        dry_run: bool,
    ) -> Result<RequestLogPurgeResult, StoreError> {
        let cutoff_unix = cutoff.unix_timestamp();
        let total_row = sqlx::query("SELECT COUNT(*) FROM request_logs WHERE occurred_at < $1")
            .bind(cutoff_unix)
            .fetch_one(&self.pool)
            .await
            .map_err(to_query_error)?;
        let matched_count: i64 = total_row.try_get(0).map_err(to_query_error)?;
        let matched_count = u64::try_from(matched_count.max(0)).unwrap_or(u64::MAX);

        if dry_run {
            return Ok(RequestLogPurgeResult {
                cutoff,
                dry_run,
                matched_count,
                deleted_count: 0,
            });
        }

        sqlx::query("DELETE FROM guardrail_decisions WHERE occurred_at < $1")
            .bind(datetime_to_unix_millis(cutoff)?)
            .execute(&self.pool)
            .await
            .map_err(to_query_error)?;

        let mut deleted_count = 0_u64;
        loop {
            let mut tx = self.pool.begin().await.map_err(to_write_error)?;
            rollups::lock_rollup_writer(&mut tx).await?;
            let row = sqlx::query(
                "WITH deleted AS (
                     DELETE FROM request_logs
                     WHERE request_log_id IN (
                         SELECT request_log_id
                         FROM request_logs
                         WHERE occurred_at < $1
                         ORDER BY occurred_at, request_log_id
                         LIMIT $2
                     )
                     RETURNING occurred_at
                 )
                 SELECT COUNT(*)::BIGINT, MAX(occurred_at) FROM deleted",
            )
            .bind(cutoff_unix)
            .bind(REQUEST_LOG_PURGE_BATCH_SIZE)
            .fetch_one(&mut *tx)
            .await
            .map_err(to_query_error)?;

            let batch_deleted: i64 = row.try_get(0).map_err(to_query_error)?;
            let max_deleted_at: Option<i64> = row.try_get(1).map_err(to_query_error)?;
            if batch_deleted <= 0 {
                tx.commit().await.map_err(to_write_error)?;
                break;
            }
            if let Some(max_deleted_s) = max_deleted_at {
                rollups::reconcile_purged_request_logs_tx(&mut tx, max_deleted_s).await?;
            }
            tx.commit().await.map_err(to_write_error)?;

            deleted_count =
                deleted_count.saturating_add(u64::try_from(batch_deleted).unwrap_or(u64::MAX));
        }

        Ok(RequestLogPurgeResult {
            cutoff,
            dry_run,
            matched_count,
            deleted_count,
        })
    }

    async fn delete_request_logs_by_request_ids(
        &self,
        request_ids: &[String],
    ) -> Result<u64, StoreError> {
        if request_ids.is_empty() {
            return Ok(0);
        }

        let mut tx = self.pool.begin().await.map_err(to_write_error)?;
        rollups::lock_rollup_writer(&mut tx).await?;
        let row = sqlx::query(
            r#"
            WITH deleted AS (
                DELETE FROM request_logs
                WHERE request_id = ANY($1)
                RETURNING occurred_at
            )
            SELECT COUNT(*)::BIGINT,
                   COALESCE(
                       ARRAY_AGG(DISTINCT ((occurred_at / 3600) * 3600)::BIGINT),
                       ARRAY[]::BIGINT[]
                   )
            FROM deleted
            "#,
        )
        .bind(request_ids)
        .fetch_one(&mut *tx)
        .await
        .map_err(to_query_error)?;
        let deleted: i64 = row.try_get(0).map_err(to_query_error)?;
        let affected_hours: Vec<i64> = row.try_get(1).map_err(to_query_error)?;
        if deleted > 0 {
            rollups::reconcile_deleted_request_logs_tx(&mut tx, &affected_hours).await?;
        }
        tx.commit().await.map_err(to_write_error)?;

        Ok(u64::try_from(deleted.max(0)).unwrap_or(u64::MAX))
    }
}

#[async_trait]
impl RequestAttemptRepository for PostgresStore {
    async fn list_request_log_attempts(
        &self,
        request_log_id: Uuid,
    ) -> Result<Vec<RequestAttemptRecord>, StoreError> {
        let rows = sqlx::query(
            r#"
            SELECT request_attempt_id, request_log_id, request_id, attempt_number, route_id,
                   provider_key, upstream_model, status, status_code, error_code, error_detail,
                   error_detail_truncated, retryable, terminal, produced_final_response, stream,
                   started_at, completed_at, latency_ms, metadata_json
            FROM request_log_attempts
            WHERE request_log_id = $1
            ORDER BY attempt_number ASC
            "#,
        )
        .bind(request_log_id.to_string())
        .fetch_all(&self.pool)
        .await
        .map_err(to_query_error)?;

        rows.iter().map(decode_request_attempt_row).collect()
    }
}
