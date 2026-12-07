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
    let raw_lb_buckets = store
        .list_usage_user_bucket_aggregates(window_start, window_end, 12, &[ada.user_id])
        .await
        .expect("raw leaderboard buckets");

    // Populate rollups up to `now` (leaving the 13:30 event in the live tail).
    store
        .refresh_observability_rollups(now)
        .await
        .expect("refresh rollups");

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
            .list_usage_user_bucket_aggregates(window_start, window_end, 12, &[ada.user_id])
            .await
            .expect("rollup leaderboard buckets"),
        &raw_lb_buckets,
        "usage leaderboard buckets",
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
