use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, header},
    response::{IntoResponse, Response},
};
use gateway_core::{
    ApiKeyOwnerKind, BudgetAlertChannel, BudgetAlertDeliveryStatus, BudgetAlertHistoryQuery,
    BudgetAlertRepository, BudgetCadence, BudgetModelSelector, BudgetRecord, BudgetRepository,
    BudgetScope, BudgetSettings, BudgetSource, GatewayError, GlobalRole, IdentityRepository,
    ModelRepository, Money4, Money9, SpendDailyAggregateRecord, SpendModelTokenDailyRecord,
    SpendOwnerTokenDailyRecord, TokenUsageBuckets, UserStatus, budget_window_utc,
};
use gateway_service::{AuditEvent, admin_audit::actions};
use time::{Date, Duration, Month, OffsetDateTime, UtcOffset};
use uuid::Uuid;

use crate::http::{
    admin_auth::{
        require_authenticated_session, require_platform_admin, require_spend_controls_scope,
    },
    admin_contract::{
        BudgetAlertHistoryItemView, BudgetAlertHistoryRequestQuery, BudgetAlertHistoryView,
        BudgetScopeRequest, BudgetScopeView, BudgetServiceAccountScopeKind,
        BudgetServiceAccountScopeView, BudgetSettingsView, BudgetSourceView,
        BudgetUserModelByModelScopeView, BudgetUserModelByUpstreamModelScopeView,
        BudgetUserModelScopeKind, BudgetUserScopeKind, BudgetUserScopeView,
        DeactivateBudgetRequest, DeactivateBudgetResultView, Envelope, FocusExportQuery,
        FocusSelfExportQuery, SpendBudgetsView, SpendDailyPointView, SpendModelBreakdownView,
        SpendModelTokenSeriesView, SpendOwnerBreakdownView, SpendOwnerTokenSeriesView,
        SpendReportQuery, SpendReportView, SpendTokenPointView, SpendTotalsView,
        UpsertBudgetRequest, UpsertBudgetResultView, envelope, format_timestamp,
    },
    audit::AuditRequestMeta,
    error::AppError,
    focus_export::{FocusCsvExport, build_focus_csv_export},
    observability::load_cached_admin_view,
    state::AppState,
};

#[utoipa::path(
    get,
    path = "/api/v1/admin/spend/report",
    params(SpendReportQuery),
    responses((status = 200, body = Envelope<SpendReportView>)),
    security(("session_cookie" = []))
)]
pub async fn get_spend_report(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<SpendReportQuery>,
) -> Result<Json<Envelope<SpendReportView>>, AppError> {
    let current_user = require_authenticated_session(&state, &headers).await?;

    let window_days = parse_window_days(query.days)?;
    let (owner_kind, owner_user_id) = spend_report_scope(
        current_user.user_id,
        current_user.global_role,
        query.owner_kind.as_deref(),
    )?;
    // Every load aggregates the whole window from the usage ledger in several queries, so
    // concurrent dashboards share one load per scope and window for a few seconds.
    let cache_key = format!(
        "{window_days}:{}:{}",
        owner_kind.map(ApiKeyOwnerKind::as_str).unwrap_or("all"),
        owner_user_id.map(|id| id.to_string()).unwrap_or_default(),
    );
    let loader_state = state.clone();
    let view = load_cached_admin_view(
        &state,
        &state.spend_report_cache,
        cache_key,
        "spend_report",
        move || build_spend_report(loader_state, window_days, owner_kind, owner_user_id),
    )
    .await?;

    Ok(Json(envelope(view)))
}

async fn build_spend_report(
    state: AppState,
    window_days: u16,
    owner_kind: Option<ApiKeyOwnerKind>,
    owner_user_id: Option<Uuid>,
) -> Result<SpendReportView, AppError> {
    let (window_start, window_end) = report_window_bounds_utc(window_days)?;

    let (daily_rows, owner_rows, model_rows, owner_token_rows, model_token_rows) = tokio::try_join!(
        state.store.list_usage_daily_aggregates(
            window_start,
            window_end,
            owner_kind,
            owner_user_id
        ),
        state.store.list_usage_owner_aggregates(
            window_start,
            window_end,
            owner_kind,
            owner_user_id
        ),
        state.store.list_usage_model_aggregates(
            window_start,
            window_end,
            owner_kind,
            owner_user_id
        ),
        state.store.list_usage_owner_token_daily_aggregates(
            window_start,
            window_end,
            owner_kind,
            owner_user_id,
        ),
        state.store.list_usage_model_token_daily_aggregates(
            window_start,
            window_end,
            owner_kind,
            owner_user_id,
        ),
    )?;
    let window_day_starts: Vec<OffsetDateTime> = (0..window_days)
        .map(|day_offset| window_start + Duration::days(i64::from(day_offset)))
        .collect();
    let owner_token_series = build_owner_token_series(owner_token_rows, &window_day_starts);
    let model_token_series = build_model_token_series(model_token_rows, &window_day_starts);
    let (daily, totals) = daily_points(daily_rows, &window_day_starts);

    let owners = owner_rows
        .into_iter()
        .map(|row| SpendOwnerBreakdownView {
            owner_kind: row.owner_kind.as_str().to_string(),
            owner_id: row.owner_id.to_string(),
            owner_name: row.owner_name,
            priced_cost_usd_10000: row.priced_cost_usd.as_scaled_i64(),
            priced_request_count: row.priced_request_count,
            unpriced_request_count: row.unpriced_request_count,
            usage_missing_request_count: row.usage_missing_request_count,
        })
        .collect();

    let models = model_rows
        .into_iter()
        .map(|row| SpendModelBreakdownView {
            model_key: row.model_key,
            priced_cost_usd_10000: row.priced_cost_usd.as_scaled_i64(),
            priced_request_count: row.priced_request_count,
            unpriced_request_count: row.unpriced_request_count,
            usage_missing_request_count: row.usage_missing_request_count,
        })
        .collect();

    Ok(SpendReportView {
        window_days,
        owner_kind: owner_kind
            .map(ApiKeyOwnerKind::as_str)
            .unwrap_or("all")
            .to_string(),
        window_start: format_timestamp(window_start),
        window_end: format_timestamp(window_end),
        totals,
        daily,
        owners,
        models,
        owner_token_series,
        model_token_series,
    })
}

/// One point per window day, zero-filled, and the window totals. Days add exactly; the total
/// and each day round to $0.0001 on their own.
fn daily_points(
    rows: Vec<SpendDailyAggregateRecord>,
    window_day_starts: &[OffsetDateTime],
) -> (Vec<SpendDailyPointView>, SpendTotalsView) {
    let mut by_day: std::collections::BTreeMap<_, _> = rows
        .into_iter()
        .map(|row| (row.day_start.unix_timestamp(), row))
        .collect();
    let mut totals = SpendTotalsView {
        priced_cost_usd_10000: 0,
        priced_request_count: 0,
        unpriced_request_count: 0,
        usage_missing_request_count: 0,
        uncached_input_tokens: Some(0),
        cache_read_tokens: Some(0),
        cache_write_tokens: Some(0),
    };
    let mut total_priced_cost = Money9::ZERO;
    let mut daily = Vec::with_capacity(window_day_starts.len());
    for day_start in window_day_starts {
        let Some(row) = by_day.remove(&day_start.unix_timestamp()) else {
            daily.push(SpendDailyPointView {
                day_start: format_timestamp(*day_start),
                priced_cost_usd_10000: 0,
                priced_request_count: 0,
                unpriced_request_count: 0,
                usage_missing_request_count: 0,
            });
            continue;
        };
        totals.uncached_input_tokens =
            add_optional_total(totals.uncached_input_tokens, row.uncached_input_tokens);
        totals.cache_read_tokens =
            add_optional_total(totals.cache_read_tokens, row.cache_read_tokens);
        totals.cache_write_tokens =
            add_optional_total(totals.cache_write_tokens, row.cache_write_tokens);
        total_priced_cost = total_priced_cost.saturating_add(row.priced_cost_usd);
        totals.priced_request_count += row.priced_request_count;
        totals.unpriced_request_count += row.unpriced_request_count;
        totals.usage_missing_request_count += row.usage_missing_request_count;
        daily.push(SpendDailyPointView {
            day_start: format_timestamp(row.day_start),
            priced_cost_usd_10000: row
                .priced_cost_usd
                .round_half_up_to_money4()
                .as_scaled_i64(),
            priced_request_count: row.priced_request_count,
            unpriced_request_count: row.unpriced_request_count,
            usage_missing_request_count: row.usage_missing_request_count,
        });
    }
    totals.priced_cost_usd_10000 = total_priced_cost.round_half_up_to_money4().as_scaled_i64();
    (daily, totals)
}

/// Token buckets keyed by UTC day start (unix seconds).
type TokensByDay = std::collections::HashMap<i64, TokenUsageBuckets>;

/// Matches the owner breakdown, which lists the top ten spenders.
const TOKEN_SERIES_OWNER_LIMIT: usize = 10;
/// Matches the five `--chart-*` palette colours; "Other" renders in a neutral tone.
const TOKEN_SERIES_MODEL_LIMIT: usize = 5;

/// Keeps the heaviest owners by total tokens and zero-fills each across the window. Owners
/// with no tokens (only usage-missing events) are dropped so the charts read as empty.
fn build_owner_token_series(
    rows: Vec<SpendOwnerTokenDailyRecord>,
    window_day_starts: &[OffsetDateTime],
) -> Vec<SpendOwnerTokenSeriesView> {
    let mut grouped: std::collections::HashMap<(&'static str, Uuid), (String, TokensByDay)> =
        std::collections::HashMap::new();
    for row in rows {
        let entry = grouped
            .entry((row.owner_kind.as_str(), row.owner_id))
            .or_insert_with(|| (row.owner_name.clone(), std::collections::HashMap::new()));
        entry.1.insert(row.day_start.unix_timestamp(), row.tokens);
    }

    let mut owners: Vec<_> = grouped
        .into_iter()
        .filter(|(_, (_, days))| total_tokens(days.values()) > 0)
        .collect();
    owners.sort_by(
        |((kind_a, id_a), (_, days_a)), ((kind_b, id_b), (_, days_b))| {
            total_tokens(days_b.values())
                .cmp(&total_tokens(days_a.values()))
                .then_with(|| kind_a.cmp(kind_b))
                .then_with(|| id_a.cmp(id_b))
        },
    );
    owners
        .into_iter()
        .take(TOKEN_SERIES_OWNER_LIMIT)
        .map(
            |((owner_kind, owner_id), (owner_name, days))| SpendOwnerTokenSeriesView {
                owner_kind: owner_kind.to_string(),
                owner_id: owner_id.to_string(),
                owner_name,
                points: token_points(&days, window_day_starts),
            },
        )
        .collect()
}

/// Keeps the heaviest models by total tokens and folds the rest into one `is_other` series.
/// Models with no tokens are dropped so they cannot take a ranked slot.
fn build_model_token_series(
    rows: Vec<SpendModelTokenDailyRecord>,
    window_day_starts: &[OffsetDateTime],
) -> Vec<SpendModelTokenSeriesView> {
    let mut grouped: std::collections::HashMap<String, TokensByDay> =
        std::collections::HashMap::new();
    for row in rows {
        grouped
            .entry(row.model_key)
            .or_default()
            .insert(row.day_start.unix_timestamp(), row.tokens);
    }

    let mut models: Vec<_> = grouped
        .into_iter()
        .filter(|(_, days)| total_tokens(days.values()) > 0)
        .collect();
    models.sort_by(|(key_a, days_a), (key_b, days_b)| {
        total_tokens(days_b.values())
            .cmp(&total_tokens(days_a.values()))
            .then_with(|| key_a.cmp(key_b))
    });
    let rest = if models.len() > TOKEN_SERIES_MODEL_LIMIT {
        models.split_off(TOKEN_SERIES_MODEL_LIMIT)
    } else {
        Vec::new()
    };

    let mut series: Vec<_> = models
        .into_iter()
        .map(|(model_key, days)| SpendModelTokenSeriesView {
            model_key,
            is_other: false,
            points: token_points(&days, window_day_starts),
        })
        .collect();
    if !rest.is_empty() {
        let mut other = TokensByDay::new();
        for (_, days) in rest {
            for (day, tokens) in days {
                add_token_buckets(other.entry(day).or_default(), tokens);
            }
        }
        series.push(SpendModelTokenSeriesView {
            model_key: "Other".to_string(),
            is_other: true,
            points: token_points(&other, window_day_starts),
        });
    }
    series
}

fn token_points(
    days: &TokensByDay,
    window_day_starts: &[OffsetDateTime],
) -> Vec<SpendTokenPointView> {
    window_day_starts
        .iter()
        .map(|day_start| {
            let tokens = days
                .get(&day_start.unix_timestamp())
                .copied()
                .unwrap_or_default();
            SpendTokenPointView {
                day_start: format_timestamp(*day_start),
                request_count: tokens.request_count,
                input_tokens: tokens.input_tokens,
                output_tokens: tokens.output_tokens,
                uncached_input_tokens: tokens.uncached_input_tokens,
                cache_read_tokens: tokens.cache_read_tokens,
                cache_write_tokens: tokens.cache_write_tokens,
            }
        })
        .collect()
}

fn total_tokens<'a>(days: impl Iterator<Item = &'a TokenUsageBuckets>) -> i64 {
    days.map(|tokens| tokens.input_tokens.saturating_add(tokens.output_tokens))
        .fold(0, i64::saturating_add)
}

fn add_token_buckets(total: &mut TokenUsageBuckets, value: TokenUsageBuckets) {
    total.request_count = total.request_count.saturating_add(value.request_count);
    total.input_tokens = total.input_tokens.saturating_add(value.input_tokens);
    total.output_tokens = total.output_tokens.saturating_add(value.output_tokens);
    total.uncached_input_tokens = total
        .uncached_input_tokens
        .saturating_add(value.uncached_input_tokens);
    total.cache_read_tokens = total
        .cache_read_tokens
        .saturating_add(value.cache_read_tokens);
    total.cache_write_tokens = total
        .cache_write_tokens
        .saturating_add(value.cache_write_tokens);
}

fn add_optional_total(total: Option<i64>, value: Option<i64>) -> Option<i64> {
    total.and_then(|total| value.and_then(|value| total.checked_add(value)))
}

#[utoipa::path(
    get,
    path = "/api/v1/admin/spend/focus.csv",
    params(FocusExportQuery),
    responses((status = 200, content_type = "text/csv", body = String)),
    security(("session_cookie" = []))
)]
pub async fn get_admin_focus_export(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<FocusExportQuery>,
) -> Result<Response, AppError> {
    require_platform_admin(&state, &headers).await?;
    let owner_kind = parse_owner_kind(query.owner_kind.as_deref())?;
    let (window_start, window_end) = focus_export_window_bounds_utc(&query)?;

    let rows = state
        .store
        .list_focus_export_aggregates(window_start, window_end, owner_kind, None)
        .await?;
    let diagnostics = state
        .store
        .get_focus_export_diagnostics(window_start, window_end, owner_kind, None)
        .await?;

    Ok(focus_csv_response(build_focus_csv_export(
        &rows,
        diagnostics,
        window_start,
        window_end,
    )))
}

#[utoipa::path(
    get,
    path = "/api/v1/me/spend/focus.csv",
    params(FocusSelfExportQuery),
    responses((status = 200, content_type = "text/csv", body = String)),
    security(("session_cookie" = []))
)]
pub async fn get_my_focus_export(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<FocusSelfExportQuery>,
) -> Result<Response, AppError> {
    let current_user = require_authenticated_session(&state, &headers).await?;
    if current_user.status != UserStatus::Active {
        return Err(AppError(GatewayError::InvalidRequest(
            "only active users can export spend".to_string(),
        )));
    }
    let (window_start, window_end) = focus_self_export_window_bounds_utc(&query)?;

    let rows = state
        .store
        .list_focus_export_aggregates(
            window_start,
            window_end,
            Some(ApiKeyOwnerKind::User),
            Some(current_user.user_id),
        )
        .await?;
    let diagnostics = state
        .store
        .get_focus_export_diagnostics(
            window_start,
            window_end,
            Some(ApiKeyOwnerKind::User),
            Some(current_user.user_id),
        )
        .await?;

    Ok(focus_csv_response(build_focus_csv_export(
        &rows,
        diagnostics,
        window_start,
        window_end,
    )))
}

#[utoipa::path(
    get,
    path = "/api/v1/admin/spend/budgets",
    responses((status = 200, body = Envelope<SpendBudgetsView>)),
    security(("session_cookie" = []))
)]
pub async fn list_spend_budgets(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Envelope<SpendBudgetsView>>, AppError> {
    let (_, scope) = require_spend_controls_scope(&state, &headers).await?;
    let view = super::spend_budget_listing::load_budget_listing(
        state.store.as_ref(),
        scope,
        OffsetDateTime::now_utc(),
    )
    .await?;
    Ok(Json(envelope(view)))
}

#[utoipa::path(
    put,
    path = "/api/v1/admin/spend/budgets",
    request_body = UpsertBudgetRequest,
    responses((status = 200, body = Envelope<UpsertBudgetResultView>)),
    security(("session_cookie" = []))
)]
pub async fn upsert_budget(
    State(state): State<AppState>,
    headers: HeaderMap,
    meta: AuditRequestMeta,
    Json(request): Json<UpsertBudgetRequest>,
) -> Result<Json<Envelope<UpsertBudgetResultView>>, AppError> {
    let actor = require_platform_admin(&state, &headers).await?;
    let scope = parse_budget_scope(&request.scope)?;
    validate_budget_scope_exists(&state, &scope).await?;
    let cadence = parse_budget_cadence(&request.cadence)?;
    let amount_usd = parse_budget_amount(&request.amount_usd)?;
    let timezone = parse_timezone(request.timezone.as_deref())?;
    let settings = BudgetSettings {
        cadence,
        amount_usd,
        hard_limit: request.hard_limit,
        timezone,
    };
    let now = OffsetDateTime::now_utc();

    // The store decides under one write lock whether the save changed anything and
    // which budget it replaced, so a concurrent edit cannot skew either. Saving over
    // a config budget changes its owner to manual, which counts as a change.
    let save = state
        .store
        .set_manual_budget(&scope, &settings, now)
        .await?;
    state.service.invalidate_budget_cache();
    let budget = save.budget;
    if save.changed {
        state
            .audit()
            .record(
                &meta.user_context(&actor),
                AuditEvent::new(actions::BUDGET_SET)
                    .target(&budget.scope_key)
                    .meta("budget_id", budget.budget_id)
                    .before(save.replaced.as_ref().map(budget_audit_summary))
                    .after(budget_audit_summary(&budget)),
            )
            .await;
    }
    let current_window_spend = current_window_spend(&state, &budget, now).await?;
    state
        .service
        .evaluate_budget_alert_after_budget_upsert(&budget, current_window_spend, now)
        .await?;

    Ok(Json(envelope(UpsertBudgetResultView {
        budget_id: budget.budget_id.to_string(),
        scope: scope_to_view(&budget.scope),
        scope_key: budget.scope_key.clone(),
        budget: budget_to_settings_view(&budget),
        budget_source: budget_source_to_view(&budget.source),
        current_window_spend_usd_10000: current_window_spend
            .round_half_up_to_money4()
            .as_scaled_i64(),
    })))
}

#[utoipa::path(
    post,
    path = "/api/v1/admin/spend/budgets/deactivate",
    request_body = DeactivateBudgetRequest,
    responses((status = 200, body = Envelope<DeactivateBudgetResultView>)),
    security(("session_cookie" = []))
)]
pub async fn deactivate_budget(
    State(state): State<AppState>,
    headers: HeaderMap,
    meta: AuditRequestMeta,
    Json(request): Json<DeactivateBudgetRequest>,
) -> Result<Json<Envelope<DeactivateBudgetResultView>>, AppError> {
    let actor = require_platform_admin(&state, &headers).await?;
    let scope = parse_budget_scope(&request.scope)?;
    if let BudgetScope::ServiceAccount { service_account_id } = scope
        && state
            .store
            .count_active_api_keys_for_service_account(service_account_id)
            .await?
            > 0
    {
        return Err(AppError(GatewayError::InvalidRequest(
            "cannot deactivate a service account budget while active service account API keys exist"
                .to_string(),
        )));
    }
    let scope_key = scope.scope_key();

    // The store returns the budget it deactivated as it was just before, read under
    // the write lock, so `before` holds the settings and owner actually turned off.
    let deactivated = state
        .store
        .deactivate_active_budget_returning(&scope, OffsetDateTime::now_utc())
        .await?;
    state.service.invalidate_budget_cache();
    if let Some(budget) = &deactivated {
        state
            .audit()
            .record(
                &meta.user_context(&actor),
                AuditEvent::new(actions::BUDGET_DEACTIVATED)
                    .target(&scope_key)
                    .before(budget_audit_summary(budget)),
            )
            .await;
    }
    let deactivated = deactivated.is_some();
    Ok(Json(envelope(DeactivateBudgetResultView {
        scope: scope_to_view(&scope),
        scope_key,
        deactivated,
    })))
}

#[utoipa::path(
    get,
    path = "/api/v1/admin/spend/budget-alerts",
    params(BudgetAlertHistoryRequestQuery),
    responses((status = 200, body = Envelope<BudgetAlertHistoryView>)),
    security(("session_cookie" = []))
)]
pub async fn list_budget_alert_history(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<BudgetAlertHistoryRequestQuery>,
) -> Result<Json<Envelope<BudgetAlertHistoryView>>, AppError> {
    require_platform_admin(&state, &headers).await?;

    let history = state
        .store
        .list_budget_alert_history(&BudgetAlertHistoryQuery {
            page: query.page.unwrap_or(1),
            page_size: query.page_size.unwrap_or(25),
            owner_kind: parse_owner_kind(query.owner_kind.as_deref())?,
            channel: parse_budget_alert_channel(query.channel.as_deref())?,
            delivery_status: parse_budget_alert_status(query.status.as_deref())?,
        })
        .await?;

    Ok(Json(envelope(BudgetAlertHistoryView {
        items: history
            .items
            .into_iter()
            .map(|item| BudgetAlertHistoryItemView {
                budget_alert_id: item.budget_alert_id.to_string(),
                owner_kind: item.owner_kind.as_str().to_string(),
                owner_id: item.owner_id.to_string(),
                owner_name: item.owner_name,
                channel: item.channel.as_str().to_string(),
                delivery_status: item.delivery_status.as_str().to_string(),
                recipient_summary: item.recipient_summary,
                threshold_bps: item.threshold_bps,
                cadence: item.cadence.as_str().to_string(),
                window_start: format_timestamp(item.window_start),
                window_end: format_timestamp(item.window_end),
                spend_before_usd_10000: item.spend_before_usd.as_scaled_i64(),
                spend_after_usd_10000: item.spend_after_usd.as_scaled_i64(),
                remaining_budget_usd_10000: item.remaining_budget_usd.as_scaled_i64(),
                created_at: format_timestamp(item.created_at),
                last_attempted_at: item.last_attempted_at.map(format_timestamp),
                sent_at: item.sent_at.map(format_timestamp),
                failure_reason: item.failure_reason,
            })
            .collect(),
        page: history.page,
        page_size: history.page_size,
        total: history.total,
    })))
}

/// Settings plus owner, so a save that only takes ownership of a config budget
/// shows what changed.
fn budget_audit_summary(record: &BudgetRecord) -> serde_json::Value {
    serde_json::json!({
        "settings": budget_to_settings_view(record),
        "source": budget_source_to_view(&record.source),
    })
}

pub(super) fn budget_to_settings_view(record: &BudgetRecord) -> BudgetSettingsView {
    BudgetSettingsView {
        cadence: record.settings.cadence.as_str().to_string(),
        amount_usd: record.settings.amount_usd.to_string(),
        amount_usd_10000: record.settings.amount_usd.as_scaled_i64(),
        hard_limit: record.settings.hard_limit,
        timezone: record.settings.timezone.clone(),
    }
}

pub(super) fn budget_source_to_view(source: &BudgetSource) -> BudgetSourceView {
    BudgetSourceView {
        kind: source.kind.as_str().to_string(),
        key: source.key.clone(),
    }
}

fn parse_budget_scope(request: &BudgetScopeRequest) -> Result<BudgetScope, AppError> {
    match request {
        BudgetScopeRequest::User(request) => Ok(BudgetScope::User {
            user_id: parse_uuid(&request.user_id)?,
        }),
        BudgetScopeRequest::ServiceAccount(request) => Ok(BudgetScope::ServiceAccount {
            service_account_id: parse_uuid(&request.service_account_id)?,
        }),
        BudgetScopeRequest::UserModelByModel(request) => Ok(BudgetScope::UserModel {
            user_id: parse_uuid(&request.user_id)?,
            selector: BudgetModelSelector::Model {
                model_id: parse_uuid(&request.model_id)?,
            },
        }),
        BudgetScopeRequest::UserModelByUpstreamModel(request) => {
            let upstream_model = request.upstream_model.trim();
            if upstream_model.is_empty() {
                return Err(AppError(GatewayError::InvalidRequest(
                    "user_model upstream_model cannot be empty".to_string(),
                )));
            }
            Ok(BudgetScope::UserModel {
                user_id: parse_uuid(&request.user_id)?,
                selector: BudgetModelSelector::UpstreamModel {
                    upstream_model: upstream_model.to_string(),
                },
            })
        }
    }
}

async fn validate_budget_scope_exists(
    state: &AppState,
    scope: &BudgetScope,
) -> Result<(), AppError> {
    match scope {
        BudgetScope::User { user_id } => {
            state.store.get_user_by_id(*user_id).await?.ok_or_else(|| {
                AppError(GatewayError::InvalidRequest("user not found".to_string()))
            })?;
        }
        BudgetScope::UserModel { user_id, selector } => {
            state.store.get_user_by_id(*user_id).await?.ok_or_else(|| {
                AppError(GatewayError::InvalidRequest("user not found".to_string()))
            })?;
            if let BudgetModelSelector::Model { model_id } = selector {
                let model_exists = state
                    .store
                    .list_models()
                    .await?
                    .into_iter()
                    .any(|model| model.id == *model_id);
                if !model_exists {
                    return Err(AppError(GatewayError::InvalidRequest(
                        "model not found".to_string(),
                    )));
                }
            }
        }
        BudgetScope::ServiceAccount { service_account_id } => {
            state
                .store
                .get_service_account_by_id(*service_account_id)
                .await?
                .ok_or_else(|| {
                    AppError(GatewayError::InvalidRequest(
                        "service account not found".to_string(),
                    ))
                })?;
        }
    }
    Ok(())
}

pub(super) async fn current_window_spend(
    state: &AppState,
    budget: &BudgetRecord,
    now: OffsetDateTime,
) -> Result<Money9, AppError> {
    let (window_start, window_end) = budget_window_bounds_utc(budget.settings.cadence, now);
    Ok(state
        .store
        .sum_usage_cost_for_budget_scope_in_window(&budget.scope, window_start, window_end)
        .await?)
}

fn scope_to_view(scope: &BudgetScope) -> BudgetScopeView {
    match scope {
        BudgetScope::User { user_id } => BudgetScopeView::User(BudgetUserScopeView {
            kind: BudgetUserScopeKind::User,
            user_id: user_id.to_string(),
        }),
        BudgetScope::ServiceAccount { service_account_id } => {
            BudgetScopeView::ServiceAccount(BudgetServiceAccountScopeView {
                kind: BudgetServiceAccountScopeKind::ServiceAccount,
                service_account_id: service_account_id.to_string(),
            })
        }
        BudgetScope::UserModel {
            user_id,
            selector: BudgetModelSelector::Model { model_id },
        } => BudgetScopeView::UserModelByModel(BudgetUserModelByModelScopeView {
            kind: BudgetUserModelScopeKind::UserModel,
            user_id: user_id.to_string(),
            model_id: model_id.to_string(),
        }),
        BudgetScope::UserModel {
            user_id,
            selector: BudgetModelSelector::UpstreamModel { upstream_model },
        } => BudgetScopeView::UserModelByUpstreamModel(BudgetUserModelByUpstreamModelScopeView {
            kind: BudgetUserModelScopeKind::UserModel,
            user_id: user_id.to_string(),
            upstream_model: upstream_model.trim().to_string(),
        }),
    }
}

pub(super) fn budget_window_bounds_utc(
    cadence: BudgetCadence,
    occurred_at: OffsetDateTime,
) -> (OffsetDateTime, OffsetDateTime) {
    let window = budget_window_utc(cadence, occurred_at);
    (window.period_start, window.observed_end)
}

fn report_window_bounds_utc(
    window_days: u16,
) -> Result<(OffsetDateTime, OffsetDateTime), AppError> {
    let now_utc = OffsetDateTime::now_utc().to_offset(UtcOffset::UTC);
    let window_end = now_utc
        .date()
        .with_hms(0, 0, 0)
        .map_err(|error| {
            AppError(GatewayError::Internal(format!(
                "invalid day start: {error}"
            )))
        })?
        .assume_offset(UtcOffset::UTC)
        + Duration::days(1);
    let window_start = window_end - Duration::days(i64::from(window_days));
    Ok((window_start, window_end))
}

fn parse_window_days(days: Option<u16>) -> Result<u16, AppError> {
    let days = days.unwrap_or(7);
    if days == 7 || days == 30 {
        Ok(days)
    } else {
        Err(AppError(GatewayError::InvalidRequest(
            "days must be either 7 or 30".to_string(),
        )))
    }
}

fn parse_owner_kind(value: Option<&str>) -> Result<Option<ApiKeyOwnerKind>, AppError> {
    match value.unwrap_or("all") {
        "all" => Ok(None),
        "user" => Ok(Some(ApiKeyOwnerKind::User)),
        "service_account" => Ok(Some(ApiKeyOwnerKind::ServiceAccount)),
        other => Err(AppError(GatewayError::InvalidRequest(format!(
            "invalid owner_kind `{other}`"
        )))),
    }
}

fn spend_report_scope(
    current_user_id: Uuid,
    global_role: GlobalRole,
    requested_owner_kind: Option<&str>,
) -> Result<(Option<ApiKeyOwnerKind>, Option<Uuid>), AppError> {
    if global_role == GlobalRole::PlatformAdmin {
        return Ok((parse_owner_kind(requested_owner_kind)?, None));
    }

    Ok((Some(ApiKeyOwnerKind::User), Some(current_user_id)))
}

fn focus_export_window_bounds_utc(
    query: &FocusExportQuery,
) -> Result<(OffsetDateTime, OffsetDateTime), AppError> {
    focus_window_bounds_from_parts(
        query.start.as_deref(),
        query.end.as_deref(),
        query.day.as_deref(),
        query.granularity.as_deref(),
    )
}

fn focus_self_export_window_bounds_utc(
    query: &FocusSelfExportQuery,
) -> Result<(OffsetDateTime, OffsetDateTime), AppError> {
    focus_window_bounds_from_parts(
        query.start.as_deref(),
        query.end.as_deref(),
        query.day.as_deref(),
        query.granularity.as_deref(),
    )
}

fn focus_default_window_bounds_utc() -> Result<(OffsetDateTime, OffsetDateTime), AppError> {
    let now_utc = OffsetDateTime::now_utc().to_offset(UtcOffset::UTC);
    let window_end = date_start_utc(now_utc.date())?;
    let window_start = window_end - Duration::days(30);
    Ok((window_start, window_end))
}

fn focus_window_bounds_from_parts(
    start: Option<&str>,
    end: Option<&str>,
    day: Option<&str>,
    granularity: Option<&str>,
) -> Result<(OffsetDateTime, OffsetDateTime), AppError> {
    if !matches!(granularity, None | Some("daily")) {
        return Err(AppError(GatewayError::InvalidRequest(
            "granularity must be daily".to_string(),
        )));
    }
    if day.is_some() && (start.is_some() || end.is_some()) {
        return Err(AppError(GatewayError::InvalidRequest(
            "day is mutually exclusive with start and end".to_string(),
        )));
    }

    let (start_date, end_date) = if let Some(day) = day {
        let day = parse_utc_date(day, "day")?;
        (day, day)
    } else if start.is_some() || end.is_some() {
        let start = start
            .ok_or_else(|| {
                AppError(GatewayError::InvalidRequest(
                    "start is required when end is supplied".to_string(),
                ))
            })
            .and_then(|value| parse_utc_date(value, "start"))?;
        let end = end
            .ok_or_else(|| {
                AppError(GatewayError::InvalidRequest(
                    "end is required when start is supplied".to_string(),
                ))
            })
            .and_then(|value| parse_utc_date(value, "end"))?;
        (start, end)
    } else {
        return focus_default_window_bounds_utc();
    };

    if end_date < start_date {
        return Err(AppError(GatewayError::InvalidRequest(
            "end must be on or after start".to_string(),
        )));
    }
    let days = (end_date - start_date).whole_days() + 1;
    if days > 90 {
        return Err(AppError(GatewayError::InvalidRequest(
            "FOCUS exports are limited to 90 days".to_string(),
        )));
    }

    Ok((
        date_start_utc(start_date)?,
        date_start_utc(end_date)? + Duration::days(1),
    ))
}

fn parse_utc_date(value: &str, field: &str) -> Result<Date, AppError> {
    if value.len() != 10 {
        return invalid_date(field);
    }
    let mut parts = value.split('-');
    let year = parts.next().and_then(|part| part.parse::<i32>().ok());
    let month = parts.next().and_then(|part| part.parse::<u8>().ok());
    let day = parts.next().and_then(|part| part.parse::<u8>().ok());
    if parts.next().is_some() {
        return invalid_date(field);
    }
    let (Some(year), Some(month), Some(day)) = (year, month, day) else {
        return invalid_date(field);
    };
    let month = Month::try_from(month).map_err(|_| {
        AppError(GatewayError::InvalidRequest(format!(
            "{field} must be a valid YYYY-MM-DD date"
        )))
    })?;
    Date::from_calendar_date(year, month, day).map_err(|_| {
        AppError(GatewayError::InvalidRequest(format!(
            "{field} must be a valid YYYY-MM-DD date"
        )))
    })
}

fn invalid_date<T>(field: &str) -> Result<T, AppError> {
    Err(AppError(GatewayError::InvalidRequest(format!(
        "{field} must be a valid YYYY-MM-DD date"
    ))))
}

fn date_start_utc(date: Date) -> Result<OffsetDateTime, AppError> {
    date.with_hms(0, 0, 0)
        .map_err(|error| {
            AppError(GatewayError::Internal(format!(
                "invalid day start: {error}"
            )))
        })
        .map(|value| value.assume_offset(UtcOffset::UTC))
}

fn focus_csv_response(export: FocusCsvExport) -> Response {
    let content_disposition = format!("attachment; filename=\"{}\"", export.filename);
    (
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (header::CONTENT_DISPOSITION, content_disposition),
            (
                header::HeaderName::from_static("x-focus-excluded-unpriced-requests"),
                export.diagnostics.unpriced_request_count.to_string(),
            ),
            (
                header::HeaderName::from_static("x-focus-excluded-usage-missing-requests"),
                export.diagnostics.usage_missing_request_count.to_string(),
            ),
        ],
        export.body,
    )
        .into_response()
}

fn parse_budget_cadence(value: &str) -> Result<BudgetCadence, AppError> {
    BudgetCadence::from_db(value).ok_or_else(|| {
        AppError(GatewayError::InvalidRequest(format!(
            "invalid budget cadence `{value}`"
        )))
    })
}

fn parse_budget_alert_channel(value: Option<&str>) -> Result<Option<BudgetAlertChannel>, AppError> {
    match value {
        None | Some("all") => Ok(None),
        Some(raw) => BudgetAlertChannel::from_db(raw).map(Some).ok_or_else(|| {
            AppError(GatewayError::InvalidRequest(format!(
                "invalid budget alert channel `{raw}`"
            )))
        }),
    }
}

fn parse_budget_alert_status(
    value: Option<&str>,
) -> Result<Option<BudgetAlertDeliveryStatus>, AppError> {
    match value {
        None | Some("all") => Ok(None),
        Some(raw) => BudgetAlertDeliveryStatus::from_db(raw)
            .map(Some)
            .ok_or_else(|| {
                AppError(GatewayError::InvalidRequest(format!(
                    "invalid budget alert status `{raw}`"
                )))
            }),
    }
}

pub(super) fn parse_budget_amount(value: &str) -> Result<Money4, AppError> {
    let amount = Money4::from_decimal_str(value).map_err(|error| {
        AppError(GatewayError::InvalidRequest(format!(
            "amount_usd is invalid: {error}"
        )))
    })?;
    if amount <= Money4::ZERO {
        return Err(AppError(GatewayError::InvalidRequest(
            "amount_usd must be greater than zero".to_string(),
        )));
    }
    Ok(amount)
}

fn parse_timezone(raw: Option<&str>) -> Result<String, AppError> {
    let timezone = raw.unwrap_or("UTC").trim();
    if timezone.is_empty() {
        return Err(AppError(GatewayError::InvalidRequest(
            "timezone cannot be empty".to_string(),
        )));
    }
    Ok(timezone.to_string())
}

pub(super) fn parse_uuid(raw: &str) -> Result<Uuid, AppError> {
    Uuid::parse_str(raw).map_err(|error| {
        AppError(GatewayError::InvalidRequest(format!(
            "invalid uuid `{raw}`: {error}"
        )))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(input_tokens: i64, cache_read_tokens: i64) -> TokenUsageBuckets {
        TokenUsageBuckets {
            request_count: 1,
            input_tokens,
            output_tokens: 10,
            uncached_input_tokens: input_tokens - cache_read_tokens,
            cache_read_tokens,
            cache_write_tokens: 0,
        }
    }

    #[test]
    fn report_total_rounds_the_exact_sum_of_days_once() {
        let first = OffsetDateTime::from_unix_timestamp(1_795_305_600).expect("day start");
        let days = [first, first + Duration::days(1), first + Duration::days(2)];
        let row = |day_start| SpendDailyAggregateRecord {
            day_start,
            priced_cost_usd: Money9::from_nanos(30_000),
            priced_request_count: 1,
            unpriced_request_count: 0,
            usage_missing_request_count: 0,
            uncached_input_tokens: Some(10),
            cache_read_tokens: Some(0),
            cache_write_tokens: Some(0),
        };

        let (daily, totals) = daily_points(vec![row(days[0]), row(days[2])], &days);

        assert_eq!(
            daily
                .iter()
                .map(|day| day.priced_cost_usd_10000)
                .collect::<Vec<_>>(),
            [0, 0, 0],
            "each $0.00003 day rounds to $0.0000"
        );
        assert_eq!(
            totals.priced_cost_usd_10000, 1,
            "$0.00006 rounds to $0.0001"
        );
        assert_eq!(totals.priced_request_count, 2);
        assert_eq!(totals.uncached_input_tokens, Some(20));
    }

    fn window(days: i64) -> Vec<OffsetDateTime> {
        let start = OffsetDateTime::from_unix_timestamp(1_773_446_400).expect("day");
        (0..days).map(|day| start + Duration::days(day)).collect()
    }

    #[test]
    fn model_token_series_keeps_heaviest_models_and_folds_the_rest_into_other() {
        let days = window(3);
        let mut rows: Vec<_> = (0..8)
            .map(|index| SpendModelTokenDailyRecord {
                day_start: days[1],
                model_key: format!("model-{index}"),
                tokens: tokens(100 * (index + 1), 0),
            })
            .collect();
        rows.push(SpendModelTokenDailyRecord {
            day_start: days[2],
            model_key: "model-0".to_string(),
            tokens: tokens(50, 0),
        });

        let series = build_model_token_series(rows, &days);

        let keys: Vec<_> = series.iter().map(|row| row.model_key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "model-7", "model-6", "model-5", "model-4", "model-3", "Other"
            ]
        );
        let other = series.last().expect("other series");
        assert!(other.is_other);
        assert_eq!(other.points.len(), 3);
        assert_eq!(other.points[0].input_tokens, 0);
        // model-0..=2 (100 + 200 + 300) on day two, model-0 (50) on day three.
        assert_eq!(other.points[1].input_tokens, 600);
        assert_eq!(other.points[1].request_count, 3);
        assert_eq!(other.points[2].input_tokens, 50);
    }

    #[test]
    fn owner_token_series_ranks_by_total_tokens_and_zero_fills_days() {
        let days = window(2);
        let light = Uuid::new_v4();
        let heavy = Uuid::new_v4();
        let rows = vec![
            SpendOwnerTokenDailyRecord {
                day_start: days[0],
                owner_kind: ApiKeyOwnerKind::User,
                owner_id: light,
                owner_name: "Light".to_string(),
                tokens: tokens(100, 50),
            },
            SpendOwnerTokenDailyRecord {
                day_start: days[1],
                owner_kind: ApiKeyOwnerKind::ServiceAccount,
                owner_id: heavy,
                owner_name: "Heavy".to_string(),
                tokens: tokens(1_000, 900),
            },
        ];

        let series = build_owner_token_series(rows, &days);

        assert_eq!(series.len(), 2);
        assert_eq!(series[0].owner_name, "Heavy");
        assert_eq!(series[0].owner_kind, "service_account");
        assert_eq!(series[0].points[0].input_tokens, 0);
        assert_eq!(series[0].points[1].cache_read_tokens, 900);
        assert_eq!(series[1].owner_id, light.to_string());
        assert_eq!(series[1].points[1].input_tokens, 0);
    }

    #[test]
    fn token_series_drop_owners_and_models_without_tokens() {
        let days = window(2);
        let empty = TokenUsageBuckets {
            request_count: 3,
            ..TokenUsageBuckets::default()
        };
        let owner_rows = vec![SpendOwnerTokenDailyRecord {
            day_start: days[0],
            owner_kind: ApiKeyOwnerKind::User,
            owner_id: Uuid::new_v4(),
            owner_name: "Usage missing".to_string(),
            tokens: empty,
        }];
        let model_rows = vec![
            SpendModelTokenDailyRecord {
                day_start: days[0],
                model_key: "usage-missing".to_string(),
                tokens: empty,
            },
            SpendModelTokenDailyRecord {
                day_start: days[1],
                model_key: "fast".to_string(),
                tokens: tokens(100, 0),
            },
        ];

        assert!(build_owner_token_series(owner_rows, &days).is_empty());
        let models = build_model_token_series(model_rows, &days);
        let keys: Vec<_> = models.iter().map(|row| row.model_key.as_str()).collect();
        assert_eq!(keys, ["fast"]);
    }

    #[test]
    fn regular_user_spend_scope_is_forced_to_current_user() {
        let current_user_id = Uuid::new_v4();
        let result = spend_report_scope(current_user_id, GlobalRole::User, Some("service_account"));

        assert!(matches!(
            result,
            Ok((Some(ApiKeyOwnerKind::User), Some(user_id))) if user_id == current_user_id
        ));
    }

    #[test]
    fn platform_admin_spend_scope_preserves_owner_filter() {
        let result = spend_report_scope(
            Uuid::new_v4(),
            GlobalRole::PlatformAdmin,
            Some("service_account"),
        );

        assert!(matches!(
            result,
            Ok((Some(ApiKeyOwnerKind::ServiceAccount), None))
        ));
    }

    fn parse_budget_amount_error(raw: &str) -> GatewayError {
        parse_budget_amount(raw)
            .map_err(|error| error.0)
            .expect_err("amount should be rejected")
    }

    #[test]
    fn budget_amount_rejects_zero_and_negative() {
        for raw in ["0", "0.0000", "-1.5000"] {
            let error = parse_budget_amount_error(raw);
            assert!(
                matches!(
                    &error,
                    GatewayError::InvalidRequest(message)
                        if message == "amount_usd must be greater than zero"
                ),
                "unexpected error for `{raw}`: {error:?}"
            );
        }
    }

    #[test]
    fn budget_amount_names_field_on_parse_failure() {
        let error = parse_budget_amount_error("abc");
        assert!(
            matches!(
                &error,
                GatewayError::InvalidRequest(message) if message.starts_with("amount_usd is invalid: ")
            ),
            "unexpected error: {error:?}"
        );
    }

    #[test]
    fn budget_amount_accepts_positive_value() {
        let amount = parse_budget_amount("12.5000")
            .map_err(|error| error.0)
            .expect("amount should parse");
        assert_eq!(amount, Money4::from_scaled(125_000));
    }
}
