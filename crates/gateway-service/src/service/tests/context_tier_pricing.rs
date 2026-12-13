//! Catalog usage pricing with context tiers and image output rates.

use gateway_core::{ContextPricingTier, Money9};
use serde_json::Value;

use super::*;
use crate::service::select_context_tier;

fn tier(above_input_tokens: i64) -> ContextPricingTier {
    ContextPricingTier {
        above_input_tokens,
        input: None,
        output: None,
        cache_read: None,
        cache_write: None,
        cache_write_1h: None,
    }
}

/// $1 input, $2 output, $0.10 cache read per million, and above 1,000 prompt tokens $3
/// input and $6 output with the cache read rate left to the base.
fn tiered_pricing_record() -> ModelPricingRecord {
    let mut record = pricing_record(None);
    record.cache_read_cost_per_million_tokens = Some(Money4::from_scaled(1_000));
    record.context_tiers = vec![ContextPricingTier {
        input: Some(Money4::from_scaled(30_000)),
        output: Some(Money4::from_scaled(60_000)),
        ..tier(1_000)
    }];
    record
}

fn catalog_route() -> ModelRoute {
    let mut route = vertex_embedding_route(Uuid::new_v4());
    route.upstream_model = "gpt-5".to_string();
    route
}

async fn recorded_catalog_usage(
    route: &ModelRoute,
    pricing: ModelPricingRecord,
    provider_usage: Value,
) -> UsageLedgerRecord {
    let repo = Arc::new(UsageAccountingRepo {
        provider: Some(openai_provider(&route.provider_key)),
        pricing: Some(pricing),
        ..Default::default()
    });
    let service = GatewayService::new(repo.clone(), Arc::new(PassThroughPlanner));
    service
        .record_chat_usage(
            &auth(),
            &model(route.model_id),
            route,
            "req_context_tier",
            Some(provider_usage),
            gateway_core::ServiceTierOutcome::default(),
            super::UsageEvidence::Final(UsageEstimateInput::default()),
            OffsetDateTime::now_utc(),
        )
        .await
        .expect("usage should be recorded");
    let events = repo.events.lock().expect("events lock");
    events.first().expect("usage event").clone()
}

#[test]
fn context_tier_applies_only_strictly_above_its_threshold() {
    let tiers = [tier(200_000), tier(272_000)];
    let selected = |prompt_tokens| {
        select_context_tier(&tiers, prompt_tokens).map(|tier| tier.above_input_tokens)
    };

    assert_eq!(selected(Some(200_000)), None);
    assert_eq!(selected(Some(200_001)), Some(200_000));
    assert_eq!(selected(Some(271_999)), Some(200_000));
    assert_eq!(selected(Some(272_000)), Some(200_000));
    assert_eq!(selected(Some(272_001)), Some(272_000));
    assert_eq!(selected(None), None);
    assert_eq!(
        select_context_tier(&[tier(272_000), tier(200_000)], Some(300_000))
            .map(|tier| tier.above_input_tokens),
        Some(272_000),
        "the highest matching threshold wins"
    );
}

#[tokio::test]
async fn inclusive_cache_counters_crossing_the_threshold_bill_the_whole_request_at_the_tier() {
    let event = recorded_catalog_usage(
        &catalog_route(),
        tiered_pricing_record(),
        json!({
            "input_tokens": 1_200,
            "output_tokens": 100,
            "input_tokens_details": {"cached_tokens": 900}
        }),
    )
    .await;

    assert_eq!(event.pricing_status, UsagePricingStatus::Priced);
    assert_eq!(event.pricing_tier_above_input_tokens, Some(1_000));
    assert_eq!(
        event.input_cost_per_million_tokens,
        Some(Money4::from_scaled(30_000))
    );
    assert_eq!(
        event.output_cost_per_million_tokens,
        Some(Money4::from_scaled(60_000))
    );
    assert_eq!(
        event.cache_read_cost_per_million_tokens,
        Some(Money4::from_scaled(1_000)),
        "an unset tier rate inherits the base rate"
    );
    // 300 uncached at $3 ($0.0009) + 900 cached at $0.10 ($0.00009) + 100 output at $6
    // ($0.0006).
    assert_eq!(event.computed_cost_usd, Money9::from_nanos(1_590_000));
}

fn cache_alias_pricing_record() -> ModelPricingRecord {
    let mut record = tiered_pricing_record();
    record.cache_write_cost_per_million_tokens = Some(Money4::from_scaled(12_500));
    record
}

#[tokio::test]
async fn root_chat_cache_aliases_bill_reads_and_writes_without_billing_misses_as_writes() {
    for (aliases, read, write, cost) in [
        (
            json!({"prompt_cache_hit_tokens": 90_000}),
            90_000,
            0,
            159_000_000,
        ),
        (
            json!({"prompt_cache_hit_tokens": 90_000, "prompt_cache_miss_tokens": 30_000}),
            90_000,
            0,
            159_000_000,
        ),
        (json!({"cached_tokens": 90_000}), 90_000, 0, 159_000_000),
        (json!({"prompt_cache_hit_tokens": 0}), 0, 0, 420_000_000),
        (
            json!({"cached_tokens": 90_000, "cache_write_tokens": 20_000}),
            90_000,
            20_000,
            124_000_000,
        ),
        (
            json!({"cache_write_tokens": 20_000}),
            0,
            20_000,
            385_000_000,
        ),
        (
            json!({"cached_tokens": 0, "prompt_cache_hit_tokens": 90_000,
                "prompt_cache_miss_tokens": -1}),
            0,
            0,
            420_000_000,
        ),
    ] {
        let mut usage = json!({"prompt_tokens": 120_000, "completion_tokens": 10_000});
        usage
            .as_object_mut()
            .unwrap()
            .extend(aliases.as_object().unwrap().clone());
        let event = recorded_catalog_usage(
            &catalog_route(),
            cache_alias_pricing_record(),
            usage.clone(),
        )
        .await;

        assert_eq!(event.pricing_status, UsagePricingStatus::Priced, "{usage}");
        assert_eq!(event.prompt_tokens, Some(120_000));
        assert_eq!(event.total_tokens, Some(130_000));
        assert_eq!(event.uncached_input_tokens, Some(120_000 - read - write));
        assert_eq!(event.cache_read_tokens, Some(read));
        assert_eq!(event.cache_write_tokens, Some(write));
        assert_eq!(event.pricing_tier_above_input_tokens, Some(1_000));
        assert_eq!(event.computed_cost_usd, Money9::from_nanos(cost), "{usage}");
        assert_eq!(event.provider_usage, usage);
    }
}

#[tokio::test]
async fn canonical_cache_fields_win_per_field_including_zero_and_partial_details() {
    for details_key in ["prompt_tokens_details", "input_tokens_details"] {
        for (details, aliases, read, write, cost) in [
            (
                json!({"cached_tokens": 60_000, "cache_write_tokens": 10_000}),
                json!({"cached_tokens": 90_000, "cache_write_tokens": 20_000}),
                60_000,
                10_000,
                228_500_000,
            ),
            (
                json!({"cached_tokens": 0, "cache_write_tokens": 0}),
                json!({"cached_tokens": "invalid", "cache_write_tokens": -1,
                    "prompt_cache_hit_tokens": 90_000, "prompt_cache_miss_tokens": 1}),
                0,
                0,
                420_000_000,
            ),
            (
                json!({"cached_tokens": 60_000}),
                json!({"cached_tokens": 90_000, "cache_write_tokens": 20_000}),
                60_000,
                20_000,
                211_000_000,
            ),
            (
                json!({"cache_write_tokens": 0}),
                json!({"cached_tokens": 90_000, "cache_write_tokens": 20_000}),
                90_000,
                0,
                159_000_000,
            ),
            (
                json!({}),
                json!({"prompt_cache_hit_tokens": 90_000, "prompt_cache_miss_tokens": 30_000}),
                90_000,
                0,
                159_000_000,
            ),
            (
                json!({"cache_write_tokens": 10_000}),
                json!({"prompt_cache_hit_tokens": 90_000}),
                90_000,
                10_000,
                141_500_000,
            ),
        ] {
            let mut usage = json!({"prompt_tokens": 120_000, "completion_tokens": 10_000});
            usage[details_key] = details;
            usage
                .as_object_mut()
                .unwrap()
                .extend(aliases.as_object().unwrap().clone());
            let event = recorded_catalog_usage(
                &catalog_route(),
                cache_alias_pricing_record(),
                usage.clone(),
            )
            .await;

            assert_eq!(event.pricing_status, UsagePricingStatus::Priced, "{usage}");
            assert_eq!(event.uncached_input_tokens, Some(120_000 - read - write));
            assert_eq!(event.cache_read_tokens, Some(read));
            assert_eq!(event.cache_write_tokens, Some(write));
            assert_eq!(event.computed_cost_usd, Money9::from_nanos(cost), "{usage}");
            assert_eq!(event.provider_usage, usage);
        }
    }
}

#[tokio::test]
async fn invalid_cache_aliases_and_canonical_fields_keep_ledger_diagnostics_and_legacy_estimates() {
    for fields in [
        json!({"prompt_cache_hit_tokens": -1}),
        json!({"prompt_cache_hit_tokens": "90000"}),
        json!({"prompt_cache_hit_tokens": 90_000.5}),
        json!({"prompt_cache_hit_tokens": 120_001}),
        json!({"prompt_cache_hit_tokens": 90_000, "prompt_cache_miss_tokens": 29_999}),
        json!({"prompt_cache_hit_tokens": 90_000, "prompt_cache_miss_tokens": 30_001}),
        json!({"prompt_cache_hit_tokens": 90_000, "prompt_cache_miss_tokens": -1}),
        json!({"prompt_cache_hit_tokens": 90_000, "prompt_cache_miss_tokens": null}),
        json!({"prompt_cache_hit_tokens": i64::MAX, "prompt_cache_miss_tokens": 1}),
        json!({"cached_tokens": 100_000, "cache_write_tokens": 20_001}),
        json!({"cached_tokens": i64::MAX, "cache_write_tokens": 1}),
        json!({"cache_write_tokens": -1}),
        json!({"prompt_tokens_details": null, "cached_tokens": 90_000}),
        json!({"prompt_tokens_details": {"cached_tokens": null}, "cached_tokens": 90_000}),
        json!({"prompt_tokens_details": {"cached_tokens": -1}, "cached_tokens": 90_000}),
        json!({"prompt_tokens_details": {"cache_write_tokens": "20000"},
            "cached_tokens": 90_000, "cache_write_tokens": 20_000}),
    ] {
        let mut usage = json!({"prompt_tokens": 120_000, "completion_tokens": 10_000});
        usage
            .as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        let event = recorded_catalog_usage(
            &catalog_route(),
            cache_alias_pricing_record(),
            usage.clone(),
        )
        .await;

        assert_eq!(
            event.pricing_status,
            UsagePricingStatus::LegacyEstimated,
            "{usage}"
        );
        assert!(
            event
                .unpriced_reason
                .as_deref()
                .is_some_and(|reason| { reason.starts_with("invalid_cache_token_usage:") }),
            "{usage}: {:?}",
            event.unpriced_reason
        );
        assert_eq!(event.prompt_tokens, Some(120_000));
        assert_eq!(event.uncached_input_tokens, None);
        assert_eq!(event.cache_read_tokens, None);
        assert_eq!(event.cache_write_tokens, None);
        assert_eq!(event.computed_cost_usd, Money9::from_nanos(420_000_000));
        assert_eq!(event.provider_usage, usage);
    }
}

#[tokio::test]
async fn provider_reported_cost_wins_over_valid_or_invalid_root_cache_aliases() {
    for (hit, expected_read) in [(90_000, Some(90_000)), (120_001, None)] {
        let usage = json!({
            "prompt_tokens": 120_000, "completion_tokens": 10_000,
            "prompt_cache_hit_tokens": hit, "cost": 0.0123
        });
        let event = recorded_catalog_usage(
            &catalog_route(),
            cache_alias_pricing_record(),
            usage.clone(),
        )
        .await;

        assert_eq!(event.pricing_status, UsagePricingStatus::Priced);
        assert_eq!(event.pricing_source.as_deref(), Some("provider_reported"));
        assert_eq!(event.computed_cost_usd, Money9::from_nanos(12_300_000));
        assert_eq!(event.cache_read_tokens, expected_read);
        assert_eq!(event.provider_usage, usage);
    }
}

#[tokio::test]
async fn chat_root_aliases_do_not_reinterpret_responses_or_native_exclusive_inputs() {
    for (usage, expected_read, cost) in [
        (
            json!({"input_tokens": 120_000, "output_tokens": 10_000,
                "prompt_cache_hit_tokens": 90_000}),
            None,
            420_000_000,
        ),
        (
            json!({"input_tokens": 30_000, "output_tokens": 10_000,
                "cache_read_input_tokens": 90_000, "prompt_cache_hit_tokens": 1}),
            Some(90_000),
            159_000_000,
        ),
        (
            json!({"prompt_tokens": 30_000, "completion_tokens": 10_000,
                "prompt_cache_hit_tokens": 1,
                "provider_usage": {"input_tokens": 30_000, "cache_read_input_tokens": 90_000}}),
            Some(90_000),
            159_000_000,
        ),
    ] {
        let event = recorded_catalog_usage(
            &catalog_route(),
            cache_alias_pricing_record(),
            usage.clone(),
        )
        .await;

        assert_eq!(event.pricing_status, UsagePricingStatus::Priced);
        assert_eq!(event.prompt_tokens, Some(120_000));
        assert_eq!(event.cache_read_tokens, expected_read);
        assert_eq!(event.computed_cost_usd, Money9::from_nanos(cost));
        assert_eq!(event.provider_usage, usage);
    }
}

#[tokio::test]
async fn exclusive_cache_counters_select_the_tier_from_the_normalized_prompt() {
    // Anthropic-shaped usage: 300 uncached input tokens plus 900 cache reads.
    let event = recorded_catalog_usage(
        &catalog_route(),
        tiered_pricing_record(),
        json!({
            "prompt_tokens": 300,
            "completion_tokens": 100,
            "provider_usage": {"input_tokens": 300, "cache_read_input_tokens": 900}
        }),
    )
    .await;

    assert_eq!(event.prompt_tokens, Some(1_200));
    assert_eq!(event.pricing_tier_above_input_tokens, Some(1_000));
    assert_eq!(event.computed_cost_usd, Money9::from_nanos(1_590_000));
}

#[tokio::test]
async fn native_messages_cache_counters_select_and_bill_the_same_context_tier() {
    let event = recorded_catalog_usage(
        &catalog_route(),
        tiered_pricing_record(),
        json!({"input_tokens": 300, "output_tokens": 100, "cache_read_input_tokens": 900}),
    )
    .await;
    assert_eq!(event.prompt_tokens, Some(1_200));
    assert_eq!(event.cache_read_tokens, Some(900));
    assert_eq!(event.pricing_tier_above_input_tokens, Some(1_000));
    assert_eq!(event.computed_cost_usd, Money9::from_nanos(1_590_000));
}

#[tokio::test]
async fn mixed_ttl_usage_bills_each_write_bucket_and_keeps_provider_reported_cost_precedence() {
    let usage = json!({
        "input_tokens": 100, "output_tokens": 20,
        "cache_read_input_tokens": 900, "cache_creation_input_tokens": 200,
        "cache_creation": {"ephemeral_5m_input_tokens": 80, "ephemeral_1h_input_tokens": 120}
    });
    for reported_cost in [None, Some(0.0123)] {
        let mut usage = usage.clone();
        if let Some(cost) = reported_cost {
            usage["cost"] = json!(cost);
        }
        let event = recorded_catalog_usage(
            &catalog_route(),
            cache_alias_pricing_record(),
            usage.clone(),
        )
        .await;
        assert_eq!(event.prompt_tokens, Some(1_200));
        assert_eq!(event.total_tokens, Some(1_220));
        assert_eq!(event.uncached_input_tokens, Some(100));
        assert_eq!(event.cache_read_tokens, Some(900));
        assert_eq!(event.cache_write_tokens, Some(200));
        assert_eq!(event.cache_write_1h_tokens, Some(120));
        assert_eq!(event.provider_usage, usage);
        assert_eq!(event.pricing_status, UsagePricingStatus::Priced);
        assert_eq!(event.unpriced_reason, None);
        if reported_cost.is_some() {
            assert_eq!(event.computed_cost_usd, Money9::from_nanos(12_300_000));
            assert_eq!(event.pricing_source.as_deref(), Some("provider_reported"));
        } else {
            assert_eq!(
                event.cache_write_1h_cost_per_million_tokens,
                Some(Money4::from_scaled(60_000)),
                "1-hour writes bill at twice the context tier's $3 input rate"
            );
            // $0.0003 uncached + $0.00009 reads + $0.0001 5-minute writes
            // + $0.00072 1-hour writes + $0.00012 output.
            assert_eq!(event.computed_cost_usd, Money9::from_nanos(1_330_000));
        }
    }
}

#[tokio::test]
async fn prompt_at_the_threshold_bills_base_rates() {
    let event = recorded_catalog_usage(
        &catalog_route(),
        tiered_pricing_record(),
        json!({
            "input_tokens": 1_000,
            "output_tokens": 100,
            "input_tokens_details": {"cached_tokens": 900}
        }),
    )
    .await;

    assert_eq!(event.pricing_tier_above_input_tokens, None);
    assert_eq!(
        event.input_cost_per_million_tokens,
        Some(Money4::from_scaled(10_000))
    );
    // 100 uncached at $1 ($0.0001) + 900 cached at $0.10 ($0.00009) + 100 output at $2
    // ($0.0002).
    assert_eq!(event.computed_cost_usd, Money9::from_nanos(390_000));
}

#[tokio::test]
async fn route_pricing_override_ignores_catalog_tiers() {
    let mut route = catalog_route();
    route.pricing_override = Some(RoutePricingOverride {
        input_cost_per_million_tokens: Money4::from_scaled(10_000),
        output_cost_per_million_tokens: Money4::from_scaled(20_000),
        cache_read_cost_per_million_tokens: None,
        cache_write_cost_per_million_tokens: None,
        cache_write_1h_cost_per_million_tokens: None,
        image_output_cost_per_million_tokens: None,
        service_tiers: Vec::new(),
    });
    let event = recorded_catalog_usage(
        &route,
        tiered_pricing_record(),
        json!({"prompt_tokens": 2_000, "completion_tokens": 100}),
    )
    .await;

    assert_eq!(event.pricing_source.as_deref(), Some("configured_override"));
    assert_eq!(event.pricing_tier_above_input_tokens, None);
    // 2,000 input at $1 ($0.002) + 100 output at $2 ($0.0002).
    assert_eq!(event.computed_cost_usd, Money9::from_nanos(2_200_000));
}

#[tokio::test]
async fn provider_reported_cost_wins_over_catalog_tiers() {
    let event = recorded_catalog_usage(
        &catalog_route(),
        tiered_pricing_record(),
        json!({"prompt_tokens": 2_000, "completion_tokens": 100, "cost": 0.0123}),
    )
    .await;

    assert_eq!(event.pricing_source.as_deref(), Some("provider_reported"));
    assert_eq!(event.pricing_tier_above_input_tokens, None);
    assert_eq!(event.computed_cost_usd, Money9::from_nanos(12_300_000));
}

#[tokio::test]
async fn image_output_tokens_are_charged_at_the_catalog_image_rate() {
    let mut pricing = pricing_record(None);
    pricing.output_image_usd_per_million = Some(Money4::from_scaled(300_000));
    let event = recorded_catalog_usage(
        &catalog_route(),
        pricing,
        json!({
            "prompt_tokens": 1_000,
            "completion_tokens": 1_200,
            "completion_tokens_details": {"image_tokens": 1_000}
        }),
    )
    .await;

    assert_eq!(event.pricing_status, UsagePricingStatus::Priced);
    assert_eq!(
        event.image_output_cost_per_million_tokens,
        Some(Money4::from_scaled(300_000))
    );
    // 1,000 input at $1 ($0.001) + 200 text at $2 ($0.0004) + 1,000 image at $30 ($0.03).
    assert_eq!(event.computed_cost_usd, Money9::from_nanos(31_400_000));
}

/// A catalog schedule with $5 input and $40 image output per million but no text output
/// rate, as LiteLLM lists image-only models.
fn image_only_pricing_record() -> ModelPricingRecord {
    let mut record = pricing_record(None);
    record.input_cost_per_million_tokens = Some(Money4::from_scaled(50_000));
    record.output_cost_per_million_tokens = None;
    record.output_image_usd_per_million = Some(Money4::from_scaled(400_000));
    record
}

#[tokio::test]
async fn image_only_completion_is_priced_without_a_text_output_rate() {
    let event = recorded_catalog_usage(
        &catalog_route(),
        image_only_pricing_record(),
        json!({
            "prompt_tokens": 1_000,
            "completion_tokens": 1_000,
            "completion_tokens_details": {"image_tokens": 1_000}
        }),
    )
    .await;

    assert_eq!(event.pricing_status, UsagePricingStatus::Priced);
    assert_eq!(event.unpriced_reason, None);
    // 1,000 input at $5 ($0.005) + 1,000 image at $40 ($0.04).
    assert_eq!(event.computed_cost_usd, Money9::from_nanos(45_000_000));
}

#[tokio::test]
async fn text_completion_tokens_without_a_text_output_rate_stay_unpriced() {
    for provider_usage in [
        json!({
            "prompt_tokens": 1_000,
            "completion_tokens": 1_200,
            "completion_tokens_details": {"image_tokens": 1_000}
        }),
        json!({"prompt_tokens": 1_000, "completion_tokens": 1_000}),
    ] {
        let event = recorded_catalog_usage(
            &catalog_route(),
            image_only_pricing_record(),
            provider_usage,
        )
        .await;

        assert_eq!(event.pricing_status, UsagePricingStatus::Unpriced);
        assert_eq!(
            event.unpriced_reason.as_deref(),
            Some("missing_output_rate")
        );
        assert_eq!(event.computed_cost_usd, Money9::ZERO);
    }
}

#[tokio::test]
async fn image_only_completion_with_invalid_cache_counters_uses_legacy_estimate() {
    let event = recorded_catalog_usage(
        &catalog_route(),
        image_only_pricing_record(),
        json!({
            "input_tokens": 1_000,
            "output_tokens": 1_000,
            "input_tokens_details": {"cached_tokens": 900, "cache_write_tokens": 200},
            "output_tokens_details": {"image_tokens": 1_000}
        }),
    )
    .await;

    assert_eq!(event.pricing_status, UsagePricingStatus::LegacyEstimated);
    assert!(
        event
            .unpriced_reason
            .as_deref()
            .is_some_and(|reason| reason.starts_with("invalid_cache_token_usage:")),
        "{:?}",
        event.unpriced_reason
    );
    // 1,000 input at $5 ($0.005) + 1,000 image at $40 ($0.04).
    assert_eq!(event.computed_cost_usd, Money9::from_nanos(45_000_000));
}
