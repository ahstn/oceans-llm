use std::collections::BTreeMap;

use super::*;
use crate::shared::{datetime_to_unix_millis, parse_uuid, serialize_json, unix_to_datetime};
use gateway_core::{
    HarnessUsageBucketRecord, HarnessUsageDailyRecord, HarnessUsageLeaderRecord,
    MAX_REQUEST_LOG_PAGE_SIZE, RequestLogPurgeResult, RequestTag, RequestTags,
    RequestToolCardinality,
};

const REQUEST_LOG_PURGE_BATCH_SIZE: i64 = 1_000;

/// Shared FROM/WHERE for the request log list count and page queries. `?13` is the free-text
/// search, matched case-insensitively against model keys and the caller's user name/email.
/// `?14` keeps logs whose priced usage cost is above that many nano-dollars, matching usage on
/// `(request_id, api_key_id)` as the list's cost column does. A pair shared by several logs is
/// ambiguous, so, as in the usage lookup, none of those logs match.
const REQUEST_LOG_LIST_FROM_WHERE: &str = r#"
                FROM request_logs
                LEFT JOIN users ON users.user_id = request_logs.user_id
                WHERE (?1 IS NULL OR request_logs.request_id = ?1)
                  AND (?2 IS NULL OR request_logs.model_key = ?2)
                  AND (?3 IS NULL OR request_logs.provider_key = ?3)
                  AND (?4 IS NULL OR request_logs.status_code = ?4)
                  AND (?5 IS NULL OR request_logs.user_id = ?5)
                  AND (?6 IS NULL OR request_logs.team_id = ?6)
                  AND (?7 IS NULL OR request_logs.service_account_id = ?7)
                  AND (?8 IS NULL OR request_logs.caller_service = ?8)
                  AND (?9 IS NULL OR request_logs.caller_component = ?9)
                  AND (?10 IS NULL OR request_logs.caller_env = ?10)
                  AND (
                    (?11 IS NULL AND ?12 IS NULL)
                    OR EXISTS (
                      SELECT 1
                      FROM request_log_tags
                      WHERE request_log_tags.request_log_id = request_logs.request_log_id
                        AND request_log_tags.tag_key = ?11
                        AND request_log_tags.tag_value = ?12
                    )
                  )
                  AND (
                    ?13 IS NULL
                    OR instr(lower(request_logs.model_key), lower(?13)) > 0
                    OR instr(lower(request_logs.resolved_model_key), lower(?13)) > 0
                    OR instr(lower(users.name), lower(?13)) > 0
                    OR instr(lower(users.email), lower(?13)) > 0
                  )
                  AND (
                    ?14 IS NULL
                    OR EXISTS (
                      SELECT 1
                      FROM usage_cost_events AS ledger
                      WHERE ledger.request_id = request_logs.request_id
                        AND ledger.api_key_id = request_logs.api_key_id
                        AND ledger.pricing_status IN ('priced', 'legacy_estimated')
                        AND ledger.computed_cost_nanos > ?14
                        AND (
                          SELECT COUNT(*)
                          FROM request_logs AS same_key
                          WHERE same_key.request_id = request_logs.request_id
                            AND same_key.api_key_id = request_logs.api_key_id
                        ) = 1
                    )
                  )
"#;

fn normalize_query(query: &RequestLogQuery) -> (i64, i64) {
    let page = query.page.max(1);
    let page_size = query.page_size.clamp(1, MAX_REQUEST_LOG_PAGE_SIZE);
    let offset = i64::from(page.saturating_sub(1) * page_size);
    (i64::from(page), offset)
}

fn decode_request_log_row(row: &libsql::Row) -> Result<RequestLogRecord, StoreError> {
    let request_log_id: String = row.get(0).map_err(to_query_error)?;
    let api_key_id: String = row.get(2).map_err(to_query_error)?;
    let user_id: Option<String> = row.get(3).map_err(to_query_error)?;
    let team_id: Option<String> = row.get(4).map_err(to_query_error)?;
    let service_account_id: Option<String> = row.get(5).map_err(to_query_error)?;
    let has_payload: i64 = row.get(14).map_err(to_query_error)?;
    let request_payload_truncated: i64 = row.get(15).map_err(to_query_error)?;
    let response_payload_truncated: i64 = row.get(16).map_err(to_query_error)?;
    let occurred_at: i64 = row.get(21).map_err(to_query_error)?;
    let metadata_json: String = row.get(20).map_err(to_query_error)?;

    Ok(RequestLogRecord {
        request_log_id: parse_uuid(&request_log_id)?,
        request_id: row.get(1).map_err(to_query_error)?,
        api_key_id: parse_uuid(&api_key_id)?,
        user_id: user_id.as_deref().map(parse_uuid).transpose()?,
        team_id: team_id.as_deref().map(parse_uuid).transpose()?,
        service_account_id: service_account_id.as_deref().map(parse_uuid).transpose()?,
        model_key: row.get(6).map_err(to_query_error)?,
        resolved_model_key: row.get(7).map_err(to_query_error)?,
        provider_key: row.get(8).map_err(to_query_error)?,
        status_code: row.get(9).map_err(to_query_error)?,
        latency_ms: row.get(10).map_err(to_query_error)?,
        prompt_tokens: row.get(11).map_err(to_query_error)?,
        completion_tokens: row.get(12).map_err(to_query_error)?,
        total_tokens: row.get(13).map_err(to_query_error)?,
        error_code: row.get(22).map_err(to_query_error)?,
        has_payload: has_payload == 1,
        request_payload_truncated: request_payload_truncated == 1,
        response_payload_truncated: response_payload_truncated == 1,
        request_tags: RequestTags {
            service: row.get(17).map_err(to_query_error)?,
            component: row.get(18).map_err(to_query_error)?,
            env: row.get(19).map_err(to_query_error)?,
            bespoke: Vec::new(),
        },
        tool_cardinality: RequestToolCardinality {
            referenced_mcp_server_count: row.get(23).map_err(to_query_error)?,
            exposed_tool_count: row.get(24).map_err(to_query_error)?,
            invoked_tool_count: row.get(25).map_err(to_query_error)?,
            filtered_tool_count: row.get(26).map_err(to_query_error)?,
            request_tool_count: row.get(30).map_err(to_query_error)?,
            invoked_distinct_tool_count: row.get(31).map_err(to_query_error)?,
            invoked_mcp_tool_count: row.get(32).map_err(to_query_error)?,
        },
        user_agent_raw: row.get(27).map_err(to_query_error)?,
        agent_harness_key: row.get(28).map_err(to_query_error)?,
        agent_harness_label: row.get(29).map_err(to_query_error)?,
        metadata: serde_json::from_str(&metadata_json)
            .map_err(|error| StoreError::Serialization(error.to_string()))?,
        occurred_at: unix_to_datetime(occurred_at)?,
    })
}

pub(crate) fn decode_request_attempt_row(
    row: &libsql::Row,
) -> Result<RequestAttemptRecord, StoreError> {
    let request_attempt_id: String = row.get(0).map_err(to_query_error)?;
    let request_log_id: String = row.get(1).map_err(to_query_error)?;
    let route_id: String = row.get(4).map_err(to_query_error)?;
    let status: String = row.get(7).map_err(to_query_error)?;
    let error_detail_truncated: i64 = row.get(11).map_err(to_query_error)?;
    let retryable: i64 = row.get(12).map_err(to_query_error)?;
    let terminal: i64 = row.get(13).map_err(to_query_error)?;
    let produced_final_response: i64 = row.get(14).map_err(to_query_error)?;
    let stream: i64 = row.get(15).map_err(to_query_error)?;
    let started_at: i64 = row.get(16).map_err(to_query_error)?;
    let completed_at: Option<i64> = row.get(17).map_err(to_query_error)?;
    let metadata_json: String = row.get(19).map_err(to_query_error)?;

    Ok(RequestAttemptRecord {
        request_attempt_id: parse_uuid(&request_attempt_id)?,
        request_log_id: parse_uuid(&request_log_id)?,
        request_id: row.get(2).map_err(to_query_error)?,
        attempt_number: row.get(3).map_err(to_query_error)?,
        route_id: parse_uuid(&route_id)?,
        provider_key: row.get(5).map_err(to_query_error)?,
        upstream_model: row.get(6).map_err(to_query_error)?,
        status: RequestAttemptStatus::from_db(&status).ok_or_else(|| {
            StoreError::Serialization(format!("invalid attempt status `{status}`"))
        })?,
        status_code: row.get(8).map_err(to_query_error)?,
        error_code: row.get(9).map_err(to_query_error)?,
        error_detail: row.get(10).map_err(to_query_error)?,
        error_detail_truncated: error_detail_truncated == 1,
        retryable: retryable == 1,
        terminal: terminal == 1,
        produced_final_response: produced_final_response == 1,
        stream: stream == 1,
        started_at: unix_to_datetime(started_at)?,
        completed_at: completed_at.map(unix_to_datetime).transpose()?,
        latency_ms: row.get(18).map_err(to_query_error)?,
        metadata: serde_json::from_str(&metadata_json)
            .map_err(|error| StoreError::Serialization(error.to_string()))?,
    })
}

async fn insert_request_log_attempts(
    tx: &libsql::Transaction,
    attempts: &[RequestAttemptRecord],
) -> Result<(), StoreError> {
    for attempt in attempts {
        let metadata_json = serialize_json(&attempt.metadata)?;
        tx.execute(
            r#"
                INSERT INTO request_log_attempts (
                    request_attempt_id, request_log_id, request_id, attempt_number, route_id,
                    provider_key, upstream_model, status, status_code, error_code, error_detail,
                    error_detail_truncated, retryable, terminal, produced_final_response, stream,
                    started_at, completed_at, latency_ms, metadata_json
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)
                "#,
            libsql::params![
                attempt.request_attempt_id.to_string(),
                attempt.request_log_id.to_string(),
                attempt.request_id.as_str(),
                attempt.attempt_number,
                attempt.route_id.to_string(),
                attempt.provider_key.as_str(),
                attempt.upstream_model.as_str(),
                attempt.status.as_str(),
                attempt.status_code,
                attempt.error_code.as_deref(),
                attempt.error_detail.as_deref(),
                if attempt.error_detail_truncated { 1_i64 } else { 0_i64 },
                if attempt.retryable { 1_i64 } else { 0_i64 },
                if attempt.terminal { 1_i64 } else { 0_i64 },
                if attempt.produced_final_response { 1_i64 } else { 0_i64 },
                if attempt.stream { 1_i64 } else { 0_i64 },
                attempt.started_at.unix_timestamp(),
                attempt.completed_at.map(|value| value.unix_timestamp()),
                attempt.latency_ms,
                metadata_json,
            ],
        )
        .await
        .map_err(|error| StoreError::Query(error.to_string()))?;
    }

    Ok(())
}

async fn load_bespoke_tags_for_logs(
    connection: &libsql::Connection,
    request_log_ids: &[Uuid],
) -> Result<BTreeMap<Uuid, Vec<RequestTag>>, StoreError> {
    if request_log_ids.is_empty() {
        return Ok(BTreeMap::new());
    }

    let placeholders = (0..request_log_ids.len())
        .map(|index| format!("?{}", index + 1))
        .collect::<Vec<_>>()
        .join(", ");
    let query = format!(
        "SELECT request_log_id, tag_key, tag_value FROM request_log_tags WHERE request_log_id IN ({placeholders}) ORDER BY request_log_id ASC, tag_key ASC"
    );
    let params = request_log_ids
        .iter()
        .map(|id| libsql::Value::Text(id.to_string()))
        .collect::<Vec<_>>();

    let mut rows = connection
        .query(&query, params)
        .await
        .map_err(|error| StoreError::Query(error.to_string()))?;

    let mut tags = BTreeMap::<Uuid, Vec<RequestTag>>::new();
    while let Some(row) = rows
        .next()
        .await
        .map_err(|error| StoreError::Query(error.to_string()))?
    {
        let request_log_id: String = row.get(0).map_err(to_query_error)?;
        let request_log_id = parse_uuid(&request_log_id)?;
        let tag_key: String = row.get(1).map_err(to_query_error)?;
        let tag_value: String = row.get(2).map_err(to_query_error)?;
        tags.entry(request_log_id).or_default().push(RequestTag {
            key: tag_key,
            value: tag_value,
        });
    }

    Ok(tags)
}

#[async_trait]
impl RequestLogRepository for LibsqlStore {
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
        let tx = self.begin_transaction().await?;

        tx.execute(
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
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33)
                "#,
            libsql::params![
                log.request_log_id.to_string(),
                log.request_id.as_str(),
                log.api_key_id.to_string(),
                log.user_id.map(|value| value.to_string()),
                log.team_id.map(|value| value.to_string()),
                log.service_account_id.map(|value| value.to_string()),
                log.model_key.as_str(),
                log.resolved_model_key.as_str(),
                log.provider_key.as_str(),
                log.status_code,
                log.latency_ms,
                log.prompt_tokens,
                log.completion_tokens,
                log.total_tokens,
                if log.has_payload { 1_i64 } else { 0_i64 },
                if log.request_payload_truncated { 1_i64 } else { 0_i64 },
                if log.response_payload_truncated { 1_i64 } else { 0_i64 },
                log.request_tags.service.as_deref(),
                log.request_tags.component.as_deref(),
                log.request_tags.env.as_deref(),
                log.error_code.as_deref(),
                metadata_json,
                log.occurred_at.unix_timestamp(),
                log.tool_cardinality.referenced_mcp_server_count,
                log.tool_cardinality.exposed_tool_count,
                log.tool_cardinality.invoked_tool_count,
                log.tool_cardinality.filtered_tool_count,
                log.user_agent_raw.as_deref(),
                log.agent_harness_key.as_str(),
                log.agent_harness_label.as_str(),
                log.tool_cardinality.request_tool_count,
                log.tool_cardinality.invoked_distinct_tool_count,
                log.tool_cardinality.invoked_mcp_tool_count
            ],
        )
        .await
        .map_err(|error| StoreError::Query(error.to_string()))?;

        for tag in &log.request_tags.bespoke {
            tx.execute(
                r#"
                    INSERT INTO request_log_tags (request_log_id, tag_key, tag_value)
                    VALUES (?1, ?2, ?3)
                    "#,
                libsql::params![
                    log.request_log_id.to_string(),
                    tag.key.as_str(),
                    tag.value.as_str()
                ],
            )
            .await
            .map_err(|error| StoreError::Query(error.to_string()))?;
        }

        insert_request_log_attempts(&tx, attempts).await?;

        if let Some(payload) = payload {
            let request_json = serialize_json(&payload.request_json)?;
            let response_json = serialize_json(&payload.response_json)?;
            tx.execute(
                r#"
                    INSERT INTO request_log_payloads (request_log_id, request_json, response_json)
                    VALUES (?1, ?2, ?3)
                    "#,
                libsql::params![
                    payload.request_log_id.to_string(),
                    request_json,
                    response_json
                ],
            )
            .await
            .map_err(|error| StoreError::Query(error.to_string()))?;
        }

        tx.commit()
            .await
            .map_err(|error| StoreError::Query(error.to_string()))?;

        Ok(())
    }

    async fn list_request_logs(
        &self,
        query: &RequestLogQuery,
    ) -> Result<RequestLogPage, StoreError> {
        let (page, offset) = normalize_query(query);
        let page_size = i64::from(query.page_size.clamp(1, MAX_REQUEST_LOG_PAGE_SIZE));
        let request_id = query.request_id.as_deref();
        let model_key = query.model_key.as_deref();
        let provider_key = query.provider_key.as_deref();
        let user_id = query.user_id.map(|value| value.to_string());
        let team_id = query.team_id.map(|value| value.to_string());
        let service_account_id = query.service_account_id.map(|value| value.to_string());
        let service = query.service.as_deref();
        let component = query.component.as_deref();
        let env = query.env.as_deref();
        let tag_key = query.tag_key.as_deref();
        let tag_value = query.tag_value.as_deref();

        let search = query.q.as_deref().map(str::trim).filter(|q| !q.is_empty());

        let mut count_rows = self
            .connection
            .query(
                &format!("SELECT COUNT(*) {REQUEST_LOG_LIST_FROM_WHERE}"),
                libsql::params![
                    request_id,
                    model_key,
                    provider_key,
                    query.status_code,
                    user_id.clone(),
                    team_id.clone(),
                    service_account_id.clone(),
                    service,
                    component,
                    env,
                    tag_key,
                    tag_value,
                    search,
                    query.min_cost_usd_nanos
                ],
            )
            .await
            .map_err(|error| StoreError::Query(error.to_string()))?;
        let count_row = count_rows
            .next()
            .await
            .map_err(|error| StoreError::Query(error.to_string()))?
            .ok_or_else(|| StoreError::Query("request log count row missing".to_string()))?;
        let total: i64 = count_row.get(0).map_err(to_query_error)?;

        let mut rows = self
            .connection
            .query(
                &format!(
                    r#"
                SELECT request_logs.request_log_id, request_logs.request_id,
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
                       request_logs.invoked_mcp_tool_count
                {REQUEST_LOG_LIST_FROM_WHERE}
                ORDER BY request_logs.occurred_at DESC, request_logs.request_log_id DESC
                LIMIT ?15 OFFSET ?16
                "#
                ),
                libsql::params![
                    request_id,
                    model_key,
                    provider_key,
                    query.status_code,
                    user_id,
                    team_id,
                    service_account_id,
                    service,
                    component,
                    env,
                    tag_key,
                    tag_value,
                    search,
                    query.min_cost_usd_nanos,
                    page_size,
                    offset
                ],
            )
            .await
            .map_err(|error| StoreError::Query(error.to_string()))?;

        let mut items = Vec::new();
        while let Some(row) = rows
            .next()
            .await
            .map_err(|error| StoreError::Query(error.to_string()))?
        {
            items.push(decode_request_log_row(&row)?);
        }

        let request_log_ids = items
            .iter()
            .map(|item| item.request_log_id)
            .collect::<Vec<_>>();
        let tag_map = load_bespoke_tags_for_logs(&self.connection, &request_log_ids).await?;

        for item in &mut items {
            item.request_tags.bespoke = tag_map
                .get(&item.request_log_id)
                .cloned()
                .unwrap_or_default();
        }

        let has_more =
            offset.saturating_add(i64::try_from(items.len()).unwrap_or(i64::MAX)) < total;

        Ok(RequestLogPage {
            items,
            page: u32::try_from(page).unwrap_or(u32::MAX),
            page_size: u32::try_from(page_size).unwrap_or(u32::MAX),
            total: u64::try_from(total.max(0)).unwrap_or(u64::MAX),
            total_capped: false,
            has_more,
        })
    }

    async fn list_harness_usage_leaders(
        &self,
        window_start: time::OffsetDateTime,
        window_end: time::OffsetDateTime,
        limit: u32,
    ) -> Result<Vec<HarnessUsageLeaderRecord>, StoreError> {
        let mut rows = self
            .connection
            .query(
                r#"
                SELECT agent_harness_key,
                       MIN(agent_harness_label) AS agent_harness_label,
                       COUNT(*) AS request_count,
                       CASE WHEN COUNT(*) = COUNT(prompt_tokens)
                           THEN SUM(prompt_tokens) END AS prompt_tokens,
                       CASE WHEN COUNT(*) = COUNT(completion_tokens)
                           THEN SUM(completion_tokens) END AS completion_tokens,
                       CASE WHEN COUNT(*) = COUNT(total_tokens)
                           THEN SUM(total_tokens) END AS total_tokens
                FROM request_logs
                WHERE occurred_at >= ?1
                  AND occurred_at < ?2
                GROUP BY agent_harness_key
                ORDER BY request_count DESC, agent_harness_label ASC, agent_harness_key ASC
                LIMIT ?3
                "#,
                libsql::params![
                    window_start.unix_timestamp(),
                    window_end.unix_timestamp(),
                    i64::from(limit)
                ],
            )
            .await
            .map_err(|error| StoreError::Query(error.to_string()))?;

        let mut leaders = Vec::new();
        while let Some(row) = rows
            .next()
            .await
            .map_err(|error| StoreError::Query(error.to_string()))?
        {
            leaders.push(HarnessUsageLeaderRecord {
                agent_harness_key: row.get(0).map_err(to_query_error)?,
                agent_harness_label: row.get(1).map_err(to_query_error)?,
                request_count: row.get(2).map_err(to_query_error)?,
                prompt_tokens: row.get(3).map_err(to_query_error)?,
                completion_tokens: row.get(4).map_err(to_query_error)?,
                total_tokens: row.get(5).map_err(to_query_error)?,
            });
        }
        Ok(leaders)
    }

    async fn list_harness_usage_bucket_aggregates(
        &self,
        window_start: time::OffsetDateTime,
        window_end: time::OffsetDateTime,
        bucket_hours: u8,
        agent_harness_keys: &[String],
    ) -> Result<Vec<HarnessUsageBucketRecord>, StoreError> {
        if agent_harness_keys.is_empty() {
            return Ok(Vec::new());
        }

        let placeholders = (0..agent_harness_keys.len())
            .map(|index| format!("?{}", index + 4))
            .collect::<Vec<_>>()
            .join(", ");
        let bucket_seconds = i64::from(bucket_hours) * 60 * 60;
        let query = format!(
            r#"
            SELECT agent_harness_key,
                   ?1 + (((occurred_at - ?1) / ?3) * ?3) AS bucket_start,
                   COUNT(*) AS request_count
            FROM request_logs
            WHERE occurred_at >= ?1
              AND occurred_at < ?2
              AND agent_harness_key IN ({placeholders})
            GROUP BY agent_harness_key, bucket_start
            ORDER BY bucket_start ASC, agent_harness_key ASC
            "#
        );
        let mut params = vec![
            libsql::Value::Integer(window_start.unix_timestamp()),
            libsql::Value::Integer(window_end.unix_timestamp()),
            libsql::Value::Integer(bucket_seconds),
        ];
        params.extend(
            agent_harness_keys
                .iter()
                .map(|key| libsql::Value::Text(key.clone())),
        );

        let mut rows = self
            .connection
            .query(&query, params)
            .await
            .map_err(|error| StoreError::Query(error.to_string()))?;

        let mut buckets = Vec::new();
        while let Some(row) = rows
            .next()
            .await
            .map_err(|error| StoreError::Query(error.to_string()))?
        {
            let bucket_start: i64 = row.get(1).map_err(to_query_error)?;
            buckets.push(HarnessUsageBucketRecord {
                agent_harness_key: row.get(0).map_err(to_query_error)?,
                bucket_start: unix_to_datetime(bucket_start)?,
                request_count: row.get(2).map_err(to_query_error)?,
            });
        }
        Ok(buckets)
    }

    async fn list_user_harness_daily_usage(
        &self,
        window_start: time::OffsetDateTime,
        window_end: time::OffsetDateTime,
        user_id: Uuid,
    ) -> Result<Vec<HarnessUsageDailyRecord>, StoreError> {
        let mut rows = self
            .connection
            .query(
                r#"
                SELECT (occurred_at / 86400) * 86400 AS day_start,
                       agent_harness_key,
                       MIN(agent_harness_label) AS agent_harness_label,
                       COUNT(*) AS request_count,
                       COALESCE(SUM(total_tokens), 0) AS total_tokens
                FROM request_logs
                WHERE occurred_at >= ?1
                  AND occurred_at < ?2
                  AND user_id = ?3
                GROUP BY day_start, agent_harness_key
                ORDER BY day_start ASC, agent_harness_key ASC
                "#,
                libsql::params![
                    window_start.unix_timestamp(),
                    window_end.unix_timestamp(),
                    user_id.to_string()
                ],
            )
            .await
            .map_err(|error| StoreError::Query(error.to_string()))?;

        let mut days = Vec::new();
        while let Some(row) = rows
            .next()
            .await
            .map_err(|error| StoreError::Query(error.to_string()))?
        {
            let day_start: i64 = row.get(0).map_err(to_query_error)?;
            days.push(HarnessUsageDailyRecord {
                day_start: unix_to_datetime(day_start)?,
                agent_harness_key: row.get(1).map_err(to_query_error)?,
                agent_harness_label: row.get(2).map_err(to_query_error)?,
                request_count: row.get(3).map_err(to_query_error)?,
                total_tokens: row.get(4).map_err(to_query_error)?,
            });
        }
        Ok(days)
    }

    async fn get_request_log_detail(
        &self,
        request_log_id: Uuid,
    ) -> Result<RequestLogDetail, StoreError> {
        let mut rows = self
            .connection
            .query(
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
                WHERE rl.request_log_id = ?1
                "#,
                [request_log_id.to_string()],
            )
            .await
            .map_err(|error| StoreError::Query(error.to_string()))?;

        let Some(row) = rows
            .next()
            .await
            .map_err(|error| StoreError::Query(error.to_string()))?
        else {
            return Err(StoreError::NotFound(format!(
                "request log `{request_log_id}` not found"
            )));
        };

        let mut log = decode_request_log_row(&row)?;
        let request_json: Option<String> = row.get(33).map_err(to_query_error)?;
        let response_json: Option<String> = row.get(34).map_err(to_query_error)?;
        log.request_tags.bespoke = load_bespoke_tags_for_logs(&self.connection, &[request_log_id])
            .await?
            .remove(&request_log_id)
            .unwrap_or_default();
        let payload = match (request_json, response_json) {
            (Some(request_json), Some(response_json)) => Some(RequestLogPayloadRecord {
                request_log_id,
                request_json: serde_json::from_str(&request_json)
                    .map_err(|error| StoreError::Serialization(error.to_string()))?,
                response_json: serde_json::from_str(&response_json)
                    .map_err(|error| StoreError::Serialization(error.to_string()))?,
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
        // Reads on the shared connection finish before each batch commits on its own
        // connection: an unfinished statement holds a read lock that blocks that commit.
        let matched_count: i64 = {
            let mut count_rows = self
                .connection
                .query(
                    "SELECT COUNT(*) FROM request_logs WHERE occurred_at < ?1",
                    [cutoff_unix],
                )
                .await
                .map_err(|error| StoreError::Query(error.to_string()))?;
            let count_row = count_rows
                .next()
                .await
                .map_err(|error| StoreError::Query(error.to_string()))?
                .ok_or_else(|| {
                    StoreError::Query("request log purge count row missing".to_string())
                })?;
            count_row.get(0).map_err(to_query_error)?
        };
        let matched_count = u64::try_from(matched_count.max(0)).unwrap_or(u64::MAX);

        if dry_run {
            return Ok(RequestLogPurgeResult {
                cutoff,
                dry_run,
                matched_count,
                deleted_count: 0,
            });
        }

        self.connection
            .execute(
                "DELETE FROM guardrail_decisions WHERE occurred_at < ?1",
                [datetime_to_unix_millis(cutoff)?],
            )
            .await
            .map_err(to_query_error)?;

        let mut deleted_count = 0_u64;
        loop {
            let mut rows = self
                .connection
                .query(
                    "SELECT request_log_id
                     FROM request_logs
                     WHERE occurred_at < ?1
                     ORDER BY occurred_at, request_log_id
                     LIMIT ?2",
                    [cutoff_unix, REQUEST_LOG_PURGE_BATCH_SIZE],
                )
                .await
                .map_err(|error| StoreError::Query(error.to_string()))?;

            let mut request_log_ids = Vec::<String>::new();
            while let Some(row) = rows
                .next()
                .await
                .map_err(|error| StoreError::Query(error.to_string()))?
            {
                request_log_ids.push(row.get(0).map_err(to_query_error)?);
            }
            drop(rows);

            if request_log_ids.is_empty() {
                break;
            }

            let placeholders = (0..request_log_ids.len())
                .map(|index| format!("?{}", index + 1))
                .collect::<Vec<_>>()
                .join(", ");
            let params = request_log_ids
                .iter()
                .map(|id| libsql::Value::Text(id.clone()))
                .collect::<Vec<_>>();
            let tx = self.begin_transaction().await?;
            for table in [
                "request_log_payloads",
                "request_log_tags",
                "request_log_attempts",
            ] {
                tx.execute(
                    &format!("DELETE FROM {table} WHERE request_log_id IN ({placeholders})"),
                    params.clone(),
                )
                .await
                .map_err(|error| StoreError::Query(error.to_string()))?;
            }
            let batch_deleted = tx
                .execute(
                    &format!("DELETE FROM request_logs WHERE request_log_id IN ({placeholders})"),
                    params,
                )
                .await
                .map_err(|error| StoreError::Query(error.to_string()))?;
            tx.commit()
                .await
                .map_err(|error| StoreError::Query(error.to_string()))?;

            if batch_deleted == 0 {
                break;
            }

            deleted_count = deleted_count.saturating_add(batch_deleted);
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

        let placeholders = (0..request_ids.len())
            .map(|index| format!("?{}", index + 1))
            .collect::<Vec<_>>()
            .join(", ");
        let params = request_ids
            .iter()
            .map(|id| libsql::Value::Text(id.clone()))
            .collect::<Vec<_>>();
        let tx = self.begin_transaction().await?;
        for table in [
            "request_log_payloads",
            "request_log_tags",
            "request_log_attempts",
        ] {
            tx.execute(
                &format!(
                    "DELETE FROM {table}
                     WHERE request_log_id IN (
                         SELECT request_log_id
                         FROM request_logs
                         WHERE request_id IN ({placeholders})
                     )"
                ),
                params.clone(),
            )
            .await
            .map_err(|error| StoreError::Query(error.to_string()))?;
        }
        let deleted = tx
            .execute(
                &format!("DELETE FROM request_logs WHERE request_id IN ({placeholders})"),
                params,
            )
            .await
            .map_err(|error| StoreError::Query(error.to_string()))?;
        tx.commit()
            .await
            .map_err(|error| StoreError::Query(error.to_string()))?;

        Ok(deleted)
    }
}

#[async_trait]
impl RequestAttemptRepository for LibsqlStore {
    async fn list_request_log_attempts(
        &self,
        request_log_id: Uuid,
    ) -> Result<Vec<RequestAttemptRecord>, StoreError> {
        let mut rows = self
            .connection
            .query(
                r#"
                SELECT request_attempt_id, request_log_id, request_id, attempt_number, route_id,
                       provider_key, upstream_model, status, status_code, error_code, error_detail,
                       error_detail_truncated, retryable, terminal, produced_final_response, stream,
                       started_at, completed_at, latency_ms, metadata_json
                FROM request_log_attempts
                WHERE request_log_id = ?1
                ORDER BY attempt_number ASC
                "#,
                [request_log_id.to_string()],
            )
            .await
            .map_err(|error| StoreError::Query(error.to_string()))?;

        let mut attempts = Vec::new();
        while let Some(row) = rows
            .next()
            .await
            .map_err(|error| StoreError::Query(error.to_string()))?
        {
            attempts.push(decode_request_attempt_row(&row)?);
        }

        Ok(attempts)
    }
}
