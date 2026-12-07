use gateway_core::{
    ApiKeyOwnerKind, ApiKeyRepository, AuthMode, BudgetRepository, GlobalRole, ModelRepository,
    RequestLogRecord, RequestLogRepository, RequestTags, RequestToolCardinality, SeedApiKey,
    SeedModel, SeedProvider, UsagePricingStatus, UserStatus,
};
use serde_json::{Map, json};
use serial_test::serial;
use time::{Duration, OffsetDateTime, Time};
use uuid::Uuid;

use super::{
    build_usage_ledger_record, create_postgres_test_database, drop_postgres_test_database,
    seed_api_key_service_accounts, seed_api_key_teams,
};
use crate::{PostgresStore, StoreConnectionOptions, run_migrations_with_options};

fn assert_debug_eq<T: std::fmt::Debug>(actual: &T, expected: &T, label: &str) {
    assert_eq!(
        format!("{actual:?}"),
        format!("{expected:?}"),
        "{label} mismatch between rollup-backed and raw query"
    );
}

#[tokio::test]
#[serial]
async fn postgres_observability_rollups_match_raw_aggregates_exactly() {
    let Some(test_db) = create_postgres_test_database().await else {
        eprintln!("skipping postgres rollup parity test because TEST_POSTGRES_URL is not set");
        return;
    };
    let options = StoreConnectionOptions::Postgres {
        url: test_db.database_url.clone(),
        max_connections: 5,
    };
    run_migrations_with_options(&options)
        .await
        .expect("postgres migrations");
    let store = PostgresStore::connect(&test_db.database_url, 5)
        .await
        .expect("connect postgres");

    let providers = [SeedProvider {
        provider_key: "openai-prod".to_string(),
        provider_type: "openai_compat".to_string(),
        config: json!({}),
        secrets: None,
    }];
    let models = [SeedModel {
        model_key: "fast".to_string(),
        alias_target_model_key: None,
        max_reasoning_effort: None,
        routing: None,
        description: None,
        tags: Vec::new(),
        rank: 10,
        routes: Vec::new(),
        allowlist: None,
        service_tiers: None,
    }];
    let api_keys = [SeedApiKey {
        name: "dev".to_string(),
        public_id: "rollup1".to_string(),
        secret_hash: "$argon2id$v=19$m=19456,t=2,p=1$8WJ6UydAx2RbDXy+zuYbAw$EF+rEtkc71VhwwvS+TS6EiZZvW6rtrjzXX4XvIsDhbU".to_string(),
        service_account_key: "seed-workloads".to_string(),
        allowed_models: vec!["fast".to_string()],
    }];
    store
        .seed_from_inputs(
            &providers,
            &models,
            &api_keys,
            &seed_api_key_service_accounts(),
            &[],
            &[],
            &seed_api_key_teams(),
            &[],
        )
        .await
        .expect("seed config");

    let ada = store
        .create_identity_user(
            "Ada Lovelace",
            "ada-rollup@example.com",
            "ada-rollup@example.com",
            GlobalRole::User,
            AuthMode::Password,
            UserStatus::Active,
        )
        .await
        .expect("create ada");
    let api_key = store
        .get_api_key_by_public_id("rollup1")
        .await
        .expect("lookup api key")
        .expect("api key exists");
    let model = store
        .get_model_by_key("fast")
        .await
        .expect("lookup model")
        .expect("model exists");

    let today = OffsetDateTime::now_utc()
        .date()
        .with_time(Time::MIDNIGHT)
        .assume_utc();
    let window_start = today - Duration::days(3);
    let window_end = today + Duration::days(1);
    let now = today + Duration::hours(14);

    let events = [
        (
            today - Duration::days(2) + Duration::hours(3),
            "claude_code",
            "Claude Code",
            Some(100),
            Some(40),
            Some(140),
            Some(ada.user_id),
            None,
            Some(model.id),
            "gpt-5",
            UsagePricingStatus::Priced,
            120_000,
            true,
        ),
        (
            today - Duration::days(2) + Duration::hours(15),
            "codex",
            "Codex",
            None,
            Some(20),
            None,
            Some(ada.user_id),
            None,
            None,
            "fallback-model",
            UsagePricingStatus::Unpriced,
            0,
            false,
        ),
        (
            today - Duration::days(1) + Duration::hours(5),
            "claude_code",
            "Claude Code",
            Some(80),
            Some(30),
            Some(110),
            None,
            api_key.owner_service_account_id,
            Some(model.id),
            "gpt-5",
            UsagePricingStatus::Priced,
            250_000,
            true,
        ),
        (
            today + Duration::hours(4),
            "claude_code",
            "Claude Code",
            Some(60),
            Some(20),
            Some(80),
            Some(ada.user_id),
            None,
            Some(model.id),
            "gpt-5",
            UsagePricingStatus::LegacyEstimated,
            90_000,
            true,
        ),
        (
            today + Duration::hours(13) + Duration::minutes(30),
            "opencode",
            "Opencode",
            Some(50),
            Some(15),
            Some(65),
            Some(ada.user_id),
            None,
            Some(model.id),
            "gpt-5",
            UsagePricingStatus::UsageMissing,
            0,
            true,
        ),
    ];

    let mut request_ids = Vec::new();
    for (
        idx,
        (ts, h_key, h_label, pt, ct, tt, uid, said, mid, upstream, status, cost, complete_cache),
    ) in events.into_iter().enumerate()
    {
        let req_id = format!("req-rollup-{idx}");
        request_ids.push(req_id.clone());
        let log = RequestLogRecord {
            request_log_id: Uuid::new_v4(),
            request_id: req_id.clone(),
            api_key_id: api_key.id,
            user_id: uid,
            team_id: api_key.owner_team_id,
            service_account_id: said,
            model_key: "fast".to_string(),
            resolved_model_key: upstream.to_string(),
            provider_key: "openai-prod".to_string(),
            status_code: Some(200),
            latency_ms: Some(42),
            prompt_tokens: pt,
            completion_tokens: ct,
            total_tokens: tt,
            error_code: None,
            has_payload: false,
            request_payload_truncated: false,
            response_payload_truncated: false,
            request_tags: RequestTags::default(),
            tool_cardinality: RequestToolCardinality {
                referenced_mcp_server_count: if idx % 2 == 0 { Some(2) } else { None },
                exposed_tool_count: Some(4 + idx as i64),
                invoked_tool_count: Some(1),
                filtered_tool_count: Some(0),
                ..RequestToolCardinality::default()
            },
            user_agent_raw: Some(h_label.to_string()),
            agent_harness_key: h_key.to_string(),
            agent_harness_label: h_label.to_string(),
            metadata: Map::new(),
            occurred_at: ts,
        };
        store
            .insert_request_log(&log, None)
            .await
            .expect("insert request log");

        let scope = if let Some(user_id) = uid {
            format!("user:{user_id}")
        } else if let Some(sa_id) = said {
            format!("service_account:{sa_id}")
        } else {
            format!("orphaned:{idx}")
        };
        let mut ledger = build_usage_ledger_record(
            &req_id,
            scope,
            api_key.id,
            uid,
            api_key.owner_team_id,
            said,
            mid,
            upstream,
            status,
            cost,
            ts,
        );
        ledger.prompt_tokens = pt;
        ledger.completion_tokens = ct;
        ledger.total_tokens = tt;
        if complete_cache {
            ledger.uncached_input_tokens = pt.map(|p| p / 2);
            ledger.cache_read_tokens = pt.map(|p| p - p / 2);
            ledger.cache_write_tokens = Some(0);
        } else {
            ledger.prompt_tokens = Some(50);
            ledger.uncached_input_tokens = None;
            ledger.cache_read_tokens = None;
            ledger.cache_write_tokens = None;
        }
        store
            .insert_usage_ledger_if_absent(&ledger)
            .await
            .expect("insert usage ledger");
    }

    let raw_harness_leaders = store
        .list_harness_usage_leaders(window_start, window_end, 30)
        .await
        .expect("raw harness leaders");
    let harness_keys: Vec<String> = raw_harness_leaders
        .iter()
        .map(|row| row.agent_harness_key.clone())
        .collect();
    let raw_harness_buckets = store
        .list_harness_usage_bucket_aggregates(window_start, window_end, 12, &harness_keys)
        .await
        .expect("raw harness buckets");
    let raw_user_harness = store
        .list_user_harness_daily_usage(window_start, window_end, ada.user_id)
        .await
        .expect("raw user harness daily");
    let raw_daily_all = store
        .list_usage_daily_aggregates(window_start, window_end, None, None)
        .await
        .expect("raw daily all");
    let raw_daily_user = store
        .list_usage_daily_aggregates(
            window_start,
            window_end,
            Some(ApiKeyOwnerKind::User),
            Some(ada.user_id),
        )
        .await
        .expect("raw daily user");
    let raw_owners_all = store
        .list_usage_owner_aggregates(window_start, window_end, None, None)
        .await
        .expect("raw owners all");
    let raw_models_all = store
        .list_usage_model_aggregates(window_start, window_end, None, None)
        .await
        .expect("raw models all");
    let raw_owner_tokens = store
        .list_usage_owner_token_daily_aggregates(window_start, window_end, None, None)
        .await
        .expect("raw owner tokens");
    let raw_model_tokens_all = store
        .list_usage_model_token_daily_aggregates(window_start, window_end, None, None)
        .await
        .expect("raw model tokens all");
    let raw_model_tokens_user = store
        .list_usage_model_token_daily_aggregates(
            window_start,
            window_end,
            Some(ApiKeyOwnerKind::User),
            Some(ada.user_id),
        )
        .await
        .expect("raw model tokens user");
    let raw_leaderboard = store
        .list_usage_user_leaderboard(window_start, window_end, 30)
        .await
        .expect("raw leaderboard");
    let noon_window_start = today - Duration::days(2) + Duration::hours(12);
    let noon_window_end = today + Duration::hours(12);
    let raw_noon_leaderboard = store
        .list_usage_user_leaderboard(noon_window_start, noon_window_end, 30)
        .await
        .expect("raw noon leaderboard");
    let raw_lb_buckets = store
        .list_usage_user_bucket_aggregates(window_start, window_end, 12, &[ada.user_id])
        .await
        .expect("raw leaderboard buckets");

    // Populate rollups up to `now` (leaving the 13:30 event in the live tail).
    store
        .refresh_observability_rollups(now)
        .await
        .expect("refresh rollups");

    // Verify watermarks actually advanced and each rollup table contains folded fixture rows so
    // the parity assertions below cannot silently pass via raw fallback.
    let expected_hourly_wm = (now.unix_timestamp() - 3_600).div_euclid(3_600) * 3_600;
    let expected_daily_wm = (now.unix_timestamp() - 3_600).div_euclid(86_400) * 86_400;
    for (rollup_name, table_name, expected_wm) in [
        (
            "harness_usage_hourly",
            "harness_usage_hourly_rollups",
            expected_hourly_wm,
        ),
        (
            "user_harness_daily",
            "user_harness_daily_rollups",
            expected_daily_wm,
        ),
        (
            "usage_hourly_owner",
            "usage_hourly_owner_rollups",
            expected_hourly_wm,
        ),
        (
            "usage_hourly_model",
            "usage_hourly_model_rollups",
            expected_hourly_wm,
        ),
        ("usage_daily", "usage_daily_rollups", expected_daily_wm),
    ] {
        let watermark: Option<i64> = sqlx::query_scalar(
            "SELECT watermark_epoch_s FROM observability_rollup_watermarks WHERE rollup_name = $1",
        )
        .bind(rollup_name)
        .fetch_optional(store.pool())
        .await
        .expect("query rollup watermark");
        assert_eq!(
            watermark,
            Some(expected_wm),
            "expected `{rollup_name}` watermark to cover folded buckets"
        );
        let row_count: i64 =
            sqlx::query_scalar(&format!("SELECT COUNT(*)::BIGINT FROM {table_name}"))
                .fetch_one(store.pool())
                .await
                .expect("query rollup row count");
        assert!(
            row_count > 0,
            "expected `{table_name}` to contain folded fixture rows"
        );
    }

    assert_debug_eq(
        &store
            .list_harness_usage_leaders(window_start, window_end, 30)
            .await
            .expect("rollup harness leaders"),
        &raw_harness_leaders,
        "harness leaders",
    );
    assert_debug_eq(
        &store
            .list_harness_usage_bucket_aggregates(window_start, window_end, 12, &harness_keys)
            .await
            .expect("rollup harness buckets"),
        &raw_harness_buckets,
        "harness buckets",
    );
    assert_debug_eq(
        &store
            .list_user_harness_daily_usage(window_start, window_end, ada.user_id)
            .await
            .expect("rollup user harness daily"),
        &raw_user_harness,
        "user harness daily",
    );
    assert_debug_eq(
        &store
            .list_usage_daily_aggregates(window_start, window_end, None, None)
            .await
            .expect("rollup daily all"),
        &raw_daily_all,
        "usage daily all",
    );
    assert_debug_eq(
        &store
            .list_usage_daily_aggregates(
                window_start,
                window_end,
                Some(ApiKeyOwnerKind::User),
                Some(ada.user_id),
            )
            .await
            .expect("rollup daily user"),
        &raw_daily_user,
        "usage daily user",
    );
    assert_debug_eq(
        &store
            .list_usage_owner_aggregates(window_start, window_end, None, None)
            .await
            .expect("rollup owners all"),
        &raw_owners_all,
        "usage owners all",
    );
    assert_debug_eq(
        &store
            .list_usage_model_aggregates(window_start, window_end, None, None)
            .await
            .expect("rollup models all"),
        &raw_models_all,
        "usage models all",
    );
    assert_debug_eq(
        &store
            .list_usage_owner_token_daily_aggregates(window_start, window_end, None, None)
            .await
            .expect("rollup owner tokens"),
        &raw_owner_tokens,
        "usage owner tokens",
    );
    assert_debug_eq(
        &store
            .list_usage_model_token_daily_aggregates(window_start, window_end, None, None)
            .await
            .expect("rollup model tokens all"),
        &raw_model_tokens_all,
        "usage model tokens all",
    );
    assert_debug_eq(
        &store
            .list_usage_model_token_daily_aggregates(
                window_start,
                window_end,
                Some(ApiKeyOwnerKind::User),
                Some(ada.user_id),
            )
            .await
            .expect("rollup model tokens user"),
        &raw_model_tokens_user,
        "usage model tokens user",
    );
    assert_debug_eq(
        &store
            .list_usage_user_leaderboard(window_start, window_end, 30)
            .await
            .expect("rollup leaderboard"),
        &raw_leaderboard,
        "usage leaderboard",
    );
    assert_debug_eq(
        &store
            .list_usage_user_leaderboard(noon_window_start, noon_window_end, 30)
            .await
            .expect("rollup noon leaderboard"),
        &raw_noon_leaderboard,
        "usage noon leaderboard",
    );
    assert_debug_eq(
        &store
            .list_usage_user_bucket_aggregates(window_start, window_end, 12, &[ada.user_id])
            .await
            .expect("rollup leaderboard buckets"),
        &raw_lb_buckets,
        "usage leaderboard buckets",
    );

    // Verify reset_observability_rollups clears all rollup tables + watermarks cleanly and can rebuild.
    store
        .reset_observability_rollups()
        .await
        .expect("reset observability rollups");
    let wm_after_reset: i64 =
        sqlx::query_scalar("SELECT COUNT(*)::BIGINT FROM observability_rollup_watermarks")
            .fetch_one(store.pool())
            .await
            .expect("count watermarks after reset");
    assert_eq!(wm_after_reset, 0);
    store
        .refresh_observability_rollups(now)
        .await
        .expect("rebuild rollups after reset");
    assert_debug_eq(
        &store
            .list_usage_user_leaderboard(noon_window_start, noon_window_end, 30)
            .await
            .expect("rebuilt noon leaderboard"),
        &raw_noon_leaderboard,
        "rebuilt usage noon leaderboard",
    );

    store
        .delete_usage_ledger_events_by_request_ids(&request_ids)
        .await
        .expect("delete usage events");
    assert!(
        store
            .list_usage_daily_aggregates(window_start, window_end, None, None)
            .await
            .expect("daily after delete")
            .is_empty()
    );

    drop(store);
    drop_postgres_test_database(&test_db).await;
}

#[tokio::test]
#[serial]
async fn postgres_observability_rollups_single_connection_late_writes_deletes_and_purges() {
    let Some(test_db) = create_postgres_test_database().await else {
        eprintln!("skipping postgres rollup lifecycle test because TEST_POSTGRES_URL is not set");
        return;
    };
    let options = StoreConnectionOptions::Postgres {
        url: test_db.database_url.clone(),
        max_connections: 1,
    };
    run_migrations_with_options(&options)
        .await
        .expect("postgres migrations");
    // Explicitly test with max_connections = 1 to ensure refresh + consistent readers never deadlock.
    let store = PostgresStore::connect(&test_db.database_url, 1)
        .await
        .expect("connect postgres with max_connections = 1");

    let providers = [SeedProvider {
        provider_key: "openai-prod".to_string(),
        provider_type: "openai_compat".to_string(),
        config: json!({}),
        secrets: None,
    }];
    let models = [SeedModel {
        model_key: "fast".to_string(),
        alias_target_model_key: None,
        max_reasoning_effort: None,
        routing: None,
        description: None,
        tags: Vec::new(),
        rank: 10,
        routes: Vec::new(),
        allowlist: None,
        service_tiers: None,
    }];
    let api_keys = [SeedApiKey {
        name: "dev".to_string(),
        public_id: "rollup2".to_string(),
        secret_hash: "$argon2id$v=19$m=19456,t=2,p=1$8WJ6UydAx2RbDXy+zuYbAw$EF+rEtkc71VhwwvS+TS6EiZZvW6rtrjzXX4XvIsDhbU".to_string(),
        service_account_key: "seed-workloads".to_string(),
        allowed_models: vec!["fast".to_string()],
    }];
    store
        .seed_from_inputs(
            &providers,
            &models,
            &api_keys,
            &seed_api_key_service_accounts(),
            &[],
            &[],
            &seed_api_key_teams(),
            &[],
        )
        .await
        .expect("seed config");

    let ada = store
        .create_identity_user(
            "Ada Lovelace",
            "ada-rollup-2@example.com",
            "ada-rollup-2@example.com",
            GlobalRole::User,
            AuthMode::Password,
            UserStatus::Active,
        )
        .await
        .expect("create ada");
    let api_key = store
        .get_api_key_by_public_id("rollup2")
        .await
        .expect("lookup api key")
        .expect("api key exists");
    let model = store
        .get_model_by_key("fast")
        .await
        .expect("lookup model")
        .expect("model exists");

    let today = OffsetDateTime::now_utc()
        .date()
        .with_time(Time::MIDNIGHT)
        .assume_utc();
    let window_start = today - Duration::days(3);
    let window_end = today + Duration::days(1);
    let now = today + Duration::hours(14);

    let insert_pair = |req_id: &str, h_key: &str, h_label: &str, ts: OffsetDateTime, cost: i64| {
        let log = RequestLogRecord {
            request_log_id: Uuid::new_v4(),
            request_id: req_id.to_string(),
            api_key_id: api_key.id,
            user_id: Some(ada.user_id),
            team_id: api_key.owner_team_id,
            service_account_id: None,
            model_key: "fast".to_string(),
            resolved_model_key: "gpt-5".to_string(),
            provider_key: "openai-prod".to_string(),
            status_code: Some(200),
            latency_ms: Some(20),
            prompt_tokens: Some(100),
            completion_tokens: Some(50),
            total_tokens: Some(150),
            error_code: None,
            has_payload: false,
            request_payload_truncated: false,
            response_payload_truncated: false,
            request_tags: RequestTags::default(),
            tool_cardinality: RequestToolCardinality::default(),
            user_agent_raw: Some(h_label.to_string()),
            agent_harness_key: h_key.to_string(),
            agent_harness_label: h_label.to_string(),
            metadata: Map::new(),
            occurred_at: ts,
        };
        let mut ledger = build_usage_ledger_record(
            req_id,
            format!("user:{}", ada.user_id),
            api_key.id,
            Some(ada.user_id),
            api_key.owner_team_id,
            None,
            Some(model.id),
            "gpt-5",
            UsagePricingStatus::Priced,
            cost,
            ts,
        );
        ledger.prompt_tokens = Some(100);
        ledger.completion_tokens = Some(50);
        ledger.total_tokens = Some(150);
        ledger.uncached_input_tokens = Some(50);
        ledger.cache_read_tokens = Some(50);
        ledger.cache_write_tokens = Some(0);
        (log, ledger)
    };

    // Seed 3 initial events across 2 folded days (D-2 03:10, D-2 03:40, D-1 05:00).
    let (log_a, ledger_a) = insert_pair(
        "req-life-a",
        "claude_code",
        "Claude Code",
        today - Duration::days(2) + Duration::hours(3) + Duration::minutes(10),
        100_000,
    );
    let (log_b, ledger_b) = insert_pair(
        "req-life-b",
        "claude_code",
        "Claude Code",
        today - Duration::days(2) + Duration::hours(3) + Duration::minutes(40),
        200_000,
    );
    let (log_c, ledger_c) = insert_pair(
        "req-life-c",
        "codex",
        "Codex",
        today - Duration::days(1) + Duration::hours(5),
        300_000,
    );
    for (log, ledger) in [
        (&log_a, &ledger_a),
        (&log_b, &ledger_b),
        (&log_c, &ledger_c),
    ] {
        store
            .insert_request_log(log, None)
            .await
            .expect("insert log");
        store
            .insert_usage_ledger_if_absent(ledger)
            .await
            .expect("insert ledger");
    }

    // Refresh on a max_connections = 1 pool — must succeed without deadlocking.
    store
        .refresh_observability_rollups(now)
        .await
        .expect("refresh rollups on single-connection pool");

    // Verify bounded list_request_logs pagination metadata.
    let page1 = store
        .list_request_logs(&gateway_core::RequestLogQuery {
            page: 1,
            page_size: 2,
            ..Default::default()
        })
        .await
        .expect("list page 1");
    assert_eq!(page1.total, 3);
    assert!(!page1.total_capped);
    assert!(page1.has_more);
    let page2 = store
        .list_request_logs(&gateway_core::RequestLogQuery {
            page: 2,
            page_size: 2,
            ..Default::default()
        })
        .await
        .expect("list page 2");
    assert_eq!(page2.total, 3);
    assert!(!page2.total_capped);
    assert!(!page2.has_more);

    // Verify partial tag filter (only tag_key or only tag_value) returns 0 rows, matching libSQL.
    let partial_key_page = store
        .list_request_logs(&gateway_core::RequestLogQuery {
            tag_key: Some("env".to_string()),
            tag_value: None,
            ..Default::default()
        })
        .await
        .expect("list partial tag_key");
    assert_eq!(partial_key_page.total, 0);
    assert!(partial_key_page.items.is_empty());
    let partial_val_page = store
        .list_request_logs(&gateway_core::RequestLogQuery {
            tag_key: None,
            tag_value: Some("prod".to_string()),
            ..Default::default()
        })
        .await
        .expect("list partial tag_value");
    assert_eq!(partial_val_page.total, 0);
    assert!(partial_val_page.items.is_empty());

    // 1. Late-arriving usage + request log behind persisted watermarks (e.g. delayed batch).
    // Uses O(1) additive delta upserts (no full-day raw scan) and must match a full rebuild.
    let (late_log, late_ledger) = insert_pair(
        "req-life-late",
        "opencode",
        "Opencode",
        today - Duration::days(2) + Duration::hours(3) + Duration::minutes(20),
        400_000,
    );
    store
        .insert_request_log(&late_log, None)
        .await
        .expect("insert late log");
    store
        .insert_usage_ledger_if_absent(&late_ledger)
        .await
        .expect("insert late ledger");

    let daily_after_late = store
        .list_usage_daily_aggregates(window_start, window_end, None, None)
        .await
        .expect("daily after late insert");
    let owners_after_late = store
        .list_usage_owner_aggregates(window_start, window_end, None, None)
        .await
        .expect("owners after late insert");
    let models_after_late = store
        .list_usage_model_aggregates(window_start, window_end, None, None)
        .await
        .expect("models after late insert");
    let leaders_after_late = store
        .list_harness_usage_leaders(window_start, window_end, 10)
        .await
        .expect("leaders after late insert");
    let user_daily_after_late = store
        .list_user_harness_daily_usage(window_start, window_end, ada.user_id)
        .await
        .expect("user daily after late insert");
    let total_cost_nanos: i64 = daily_after_late
        .iter()
        .map(|row| row.priced_cost_usd.as_nanos())
        .sum();
    assert_eq!(
        total_cost_nanos,
        1_000_000 * 100_000,
        "late batch usage behind watermark must reconcile immediately into rollups"
    );
    assert!(
        leaders_after_late
            .iter()
            .any(|row| row.agent_harness_key == "opencode" && row.request_count == 1),
        "late request log behind watermark must reconcile immediately into harness rollups"
    );

    // Confirm O(1) late-write delta upserts match a full reset + rebuild identically.
    store
        .reset_observability_rollups()
        .await
        .expect("reset before rebuild comparison");
    store
        .refresh_observability_rollups(now)
        .await
        .expect("rebuild after late insert");
    assert_debug_eq(
        &daily_after_late,
        &store
            .list_usage_daily_aggregates(window_start, window_end, None, None)
            .await
            .expect("rebuilt daily"),
        "late delta daily vs rebuilt",
    );
    assert_debug_eq(
        &owners_after_late,
        &store
            .list_usage_owner_aggregates(window_start, window_end, None, None)
            .await
            .expect("rebuilt owners"),
        "late delta owners vs rebuilt",
    );
    assert_debug_eq(
        &models_after_late,
        &store
            .list_usage_model_aggregates(window_start, window_end, None, None)
            .await
            .expect("rebuilt models"),
        "late delta models vs rebuilt",
    );
    assert_debug_eq(
        &leaders_after_late,
        &store
            .list_harness_usage_leaders(window_start, window_end, 10)
            .await
            .expect("rebuilt leaders"),
        "late delta harness leaders vs rebuilt",
    );
    assert_debug_eq(
        &user_daily_after_late,
        &store
            .list_user_harness_daily_usage(window_start, window_end, ada.user_id)
            .await
            .expect("rebuilt user daily"),
        "late delta user harness daily vs rebuilt",
    );

    // 2. Out-of-band request-log deletion invalidates harness + user-harness rollups.
    let deleted_logs = store
        .delete_request_logs_by_request_ids(&["req-life-c".to_string()])
        .await
        .expect("delete req-life-c");
    assert_eq!(deleted_logs, 1);
    let leaders_after_delete = store
        .list_harness_usage_leaders(window_start, window_end, 10)
        .await
        .expect("leaders after delete");
    assert!(
        !leaders_after_delete
            .iter()
            .any(|row| row.agent_harness_key == "codex"),
        "deleted request log must disappear from harness hourly rollups"
    );
    let user_daily_after_delete = store
        .list_user_harness_daily_usage(window_start, window_end, ada.user_id)
        .await
        .expect("user harness daily after delete");
    assert!(
        !user_daily_after_delete
            .iter()
            .any(|row| row.agent_harness_key == "codex"),
        "deleted request log must disappear from user harness daily rollups"
    );

    // 3. Retention purge with mid-hour and mid-day cutoff (D-2 03:30) removes req-life-a (03:10)
    // and req-life-late (03:20) while preserving req-life-b (03:40) in the same hour and day.
    let purge_cutoff = today - Duration::days(2) + Duration::hours(3) + Duration::minutes(30);
    let purge_result = store
        .purge_request_logs_older_than(purge_cutoff, false)
        .await
        .expect("purge older than mid-hour cutoff");
    assert_eq!(purge_result.deleted_count, 2);

    let leaders_after_purge = store
        .list_harness_usage_leaders(window_start, window_end, 10)
        .await
        .expect("leaders after purge");
    assert_eq!(leaders_after_purge.len(), 1);
    assert_eq!(leaders_after_purge[0].agent_harness_key, "claude_code");
    assert_eq!(leaders_after_purge[0].request_count, 1);

    let user_daily_after_purge = store
        .list_user_harness_daily_usage(window_start, window_end, ada.user_id)
        .await
        .expect("user daily after purge");
    assert_eq!(user_daily_after_purge.len(), 1);
    assert_eq!(user_daily_after_purge[0].agent_harness_key, "claude_code");
    assert_eq!(user_daily_after_purge[0].request_count, 1);

    drop(store);
    drop_postgres_test_database(&test_db).await;
}
