use std::{sync::Arc, time::Duration};

#[cfg(any(test, debug_assertions))]
use std::{collections::BTreeMap, sync::Mutex};

use anyhow::Context;
use opentelemetry::{
    KeyValue, global,
    metrics::{Counter, Histogram},
    trace::TracerProvider as _,
};
use opentelemetry_otlp::WithExportConfig;
use opentelemetry_sdk::{
    Resource,
    metrics::{PeriodicReader, SdkMeterProvider},
    propagation::TraceContextPropagator,
    trace::{Sampler, SdkTracerProvider},
};
use tracing_subscriber::{EnvFilter, layer::SubscriberExt, util::SubscriberInitExt};

use crate::config::ServerConfig;
use gateway_core::RequestToolCardinality;
use gateway_service::RecordedChatUsage;

#[derive(Clone)]
pub struct GatewayMetrics {
    requests: Counter<u64>,
    request_duration: Histogram<f64>,
    decisions_requests: Counter<u64>,
    decisions_request_duration: Histogram<f64>,
    embeddings_requests: Counter<u64>,
    embeddings_request_duration: Histogram<f64>,
    images_requests: Counter<u64>,
    images_request_duration: Histogram<f64>,
    tokens: Counter<u64>,
    cost_usd: Counter<f64>,
    tool_cardinality: Histogram<u64>,
    mcp_tool_invocations: Counter<u64>,
    mcp_tool_invocation_duration: Histogram<f64>,
    guardrail_decisions: Counter<u64>,
    stream_audits: Counter<u64>,
    guardrail_decision_duration: Histogram<f64>,
    mcp_discovery_refreshes: Counter<u64>,
    mcp_discovery_refresh_duration: Histogram<f64>,
    usage_records: Counter<u64>,
    usage_record_failures: Counter<u64>,
    rate_limit_decisions: Counter<u64>,
    password_login_attempts: Counter<u64>,
    admin_view_cache_requests: Counter<u64>,
    admin_view_cache_load_duration: Histogram<f64>,
    #[cfg(any(test, debug_assertions))]
    test_counters: Arc<TestMetricCounters>,
}

pub struct ObservabilityGuard {
    pub metrics: Arc<GatewayMetrics>,
    tracer_provider: Option<SdkTracerProvider>,
    meter_provider: Option<SdkMeterProvider>,
}

#[derive(Debug, Clone)]
pub struct ChatMetricLabels<'a> {
    pub requested_model: &'a str,
    pub resolved_model: &'a str,
    pub provider_key: &'a str,
    pub stream: bool,
}

#[derive(Debug, Clone)]
pub struct ChatRequestMetric<'a> {
    pub labels: ChatMetricLabels<'a>,
    pub status_code: i64,
    pub outcome: &'a str,
    pub latency_seconds: f64,
}

/// One Decisions API request. Decisions has its own request metric rather
/// than `gateway.chat.requests`: it never streams, carries no tools, and has
/// two routes, so the chat labels (`stream`, the fixed chat `http.route`) and
/// the tool-cardinality histogram do not describe it.
#[derive(Debug, Clone)]
pub struct DecisionsRequestMetric<'a> {
    pub http_route: &'a str,
    /// The caller's wire format: `openai` or `system_one`.
    pub request_format: &'a str,
    pub requested_model: &'a str,
    pub resolved_model: &'a str,
    pub provider_key: &'a str,
    pub status_code: i64,
    pub outcome: &'a str,
    pub latency_seconds: f64,
}

/// One `POST /v1/embeddings` or `POST /v1/images` request. Each operation has
/// its own request metric pair for the same reasons as Decisions: no
/// streaming, no tools, and a latency profile that would skew the chat
/// duration histogram.
#[derive(Debug, Clone)]
pub struct OperationRequestMetric<'a> {
    pub requested_model: &'a str,
    pub resolved_model: &'a str,
    pub provider_key: &'a str,
    pub status_code: i64,
    pub outcome: &'a str,
    pub latency_seconds: f64,
}

#[derive(Debug, Clone)]
pub struct McpToolInvocationMetric<'a> {
    pub status: &'a str,
    pub policy_result: &'a str,
    pub owner_kind: &'a str,
    pub latency_seconds: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct McpDiscoveryRefreshMetric<'a> {
    pub server_id: &'a str,
    pub result: &'a str,
    pub status: &'a str,
    pub latency_seconds: f64,
}

#[cfg(any(test, debug_assertions))]
#[derive(Debug, Default)]
struct TestMetricCounters {
    requests: Mutex<u64>,
    request_outcomes: Mutex<BTreeMap<String, u64>>,
    decisions_requests: Mutex<BTreeMap<TestDecisionsRequest, u64>>,
    embeddings_requests: Mutex<BTreeMap<TestEmbeddingsRequest, u64>>,
    images_requests: Mutex<BTreeMap<TestImagesRequest, u64>>,
}

#[cfg(any(test, debug_assertions))]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TestMetricSnapshot {
    pub requests: u64,
    pub request_outcomes: BTreeMap<String, u64>,
    /// Sample counts per label set, so debug builds stay bounded by label
    /// cardinality rather than by traffic.
    pub decisions_requests: BTreeMap<TestDecisionsRequest, u64>,
    pub embeddings_requests: BTreeMap<TestEmbeddingsRequest, u64>,
    pub images_requests: BTreeMap<TestImagesRequest, u64>,
}

#[cfg(any(test, debug_assertions))]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct TestDecisionsRequest {
    pub http_route: String,
    pub request_format: String,
    pub provider_key: String,
    pub status_code: i64,
    pub outcome: String,
}

#[cfg(any(test, debug_assertions))]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct TestEmbeddingsRequest {
    pub provider_key: String,
    pub status_code: i64,
    pub outcome: String,
}

#[cfg(any(test, debug_assertions))]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct TestImagesRequest {
    pub provider_key: String,
    pub status_code: i64,
    pub outcome: String,
}

impl Default for GatewayMetrics {
    fn default() -> Self {
        Self::new()
    }
}

impl GatewayMetrics {
    #[must_use]
    pub fn new() -> Self {
        let meter = global::meter("gateway");
        Self {
            requests: meter
                .u64_counter("gateway.chat.requests")
                .with_description("Total chat completion requests")
                .build(),
            request_duration: meter
                .f64_histogram("gateway.chat.request.duration")
                .with_unit("s")
                .with_description("Chat completion request duration in seconds")
                .build(),
            decisions_requests: meter
                .u64_counter("gateway.decisions.requests")
                .with_description("Total Decisions API requests")
                .build(),
            decisions_request_duration: meter
                .f64_histogram("gateway.decisions.request.duration")
                .with_unit("s")
                .with_description("Decisions API request duration in seconds")
                .build(),
            embeddings_requests: meter
                .u64_counter("gateway.embeddings.requests")
                .with_description("Total embeddings requests")
                .build(),
            embeddings_request_duration: meter
                .f64_histogram("gateway.embeddings.request.duration")
                .with_unit("s")
                .with_description("Embeddings request duration in seconds")
                .build(),
            images_requests: meter
                .u64_counter("gateway.images.requests")
                .with_description("Total image generation requests")
                .build(),
            images_request_duration: meter
                .f64_histogram("gateway.images.request.duration")
                .with_unit("s")
                .with_description("Image generation request duration in seconds")
                .build(),
            tokens: meter
                .u64_counter("gateway.chat.tokens")
                .with_description("Chat token totals by token type")
                .build(),
            cost_usd: meter
                .f64_counter("gateway.chat.cost.usd")
                .with_description("Operational chat request cost totals in USD")
                .build(),
            tool_cardinality: meter
                .u64_histogram("gateway.chat.tool_cardinality")
                .with_description("Per-request MCP and tool cardinality counts")
                .build(),
            mcp_tool_invocations: meter
                .u64_counter("gateway.mcp.tool_invocations")
                .with_description("MCP tool invocation totals")
                .build(),
            mcp_tool_invocation_duration: meter
                .f64_histogram("gateway.mcp.tool_invocation.duration")
                .with_unit("s")
                .with_description("MCP tool invocation duration in seconds")
                .build(),
            stream_audits: meter
                .u64_counter("gateway.guardrails.stream_audits")
                .with_description("Live stream audits by capture and inspection outcome")
                .build(),
            guardrail_decisions: meter
                .u64_counter("gateway.guardrails.decisions")
                .with_description("Guardrail decisions by phase, action, and evaluator")
                .build(),
            guardrail_decision_duration: meter
                .f64_histogram("gateway.guardrails.decision.duration")
                .with_unit("s")
                .with_description("Guardrail evaluator duration in seconds")
                .build(),
            mcp_discovery_refreshes: meter
                .u64_counter("gateway.mcp.discovery.refreshes")
                .with_description("MCP discovery refresh attempts")
                .build(),
            mcp_discovery_refresh_duration: meter
                .f64_histogram("gateway.mcp.discovery.refresh.duration")
                .with_unit("s")
                .with_description("MCP discovery refresh duration in seconds")
                .build(),
            usage_records: meter
                .u64_counter("gateway.chat.usage_records")
                .with_description("Chat usage records by pricing status")
                .build(),
            usage_record_failures: meter
                .u64_counter("gateway.chat.usage_record_failures")
                .with_description("Post-success chat usage record failures")
                .build(),
            rate_limit_decisions: meter
                .u64_counter("gateway.rate_limit.decisions")
                .with_description("Rate-limit checks by operation and outcome")
                .build(),
            password_login_attempts: meter
                .u64_counter("gateway.auth.password_login.attempts")
                .with_description("Password login attempts by bounded outcome")
                .build(),
            admin_view_cache_requests: meter
                .u64_counter("gateway.admin.view_cache.requests")
                .with_description("Admin global-view cache requests by result")
                .build(),
            admin_view_cache_load_duration: meter
                .f64_histogram("gateway.admin.view_cache.load.duration")
                .with_unit("s")
                .with_description("Admin global-view cache load duration in seconds")
                .build(),
            #[cfg(any(test, debug_assertions))]
            test_counters: Arc::new(TestMetricCounters::default()),
        }
    }

    pub fn record_chat_request(&self, metric: &ChatRequestMetric<'_>) {
        let mut attrs = base_attrs(&metric.labels);
        attrs.push(KeyValue::new("http.route", "/v1/chat/completions"));
        attrs.push(KeyValue::new("http.method", "POST"));
        attrs.push(KeyValue::new(
            "http.response.status_code",
            metric.status_code,
        ));
        attrs.push(KeyValue::new("outcome", metric.outcome.to_string()));

        self.requests.add(1, &attrs);
        self.request_duration.record(metric.latency_seconds, &attrs);
        #[cfg(any(test, debug_assertions))]
        {
            let mut requests = self.test_counters.requests.lock().expect("requests lock");
            *requests += 1;
            let mut outcomes = self
                .test_counters
                .request_outcomes
                .lock()
                .expect("request outcomes lock");
            *outcomes.entry(metric.outcome.to_string()).or_default() += 1;
        }
    }

    pub fn record_decisions_request(&self, metric: &DecisionsRequestMetric<'_>) {
        let attrs = [
            KeyValue::new("requested_model", metric.requested_model.to_string()),
            KeyValue::new("resolved_model", metric.resolved_model.to_string()),
            KeyValue::new("provider", metric.provider_key.to_string()),
            KeyValue::new("http.route", metric.http_route.to_string()),
            KeyValue::new("http.method", "POST"),
            KeyValue::new("http.response.status_code", metric.status_code),
            KeyValue::new("request_format", metric.request_format.to_string()),
            KeyValue::new("outcome", metric.outcome.to_string()),
        ];

        self.decisions_requests.add(1, &attrs);
        self.decisions_request_duration
            .record(metric.latency_seconds, &attrs);
        #[cfg(any(test, debug_assertions))]
        {
            *self
                .test_counters
                .decisions_requests
                .lock()
                .expect("decisions requests lock")
                .entry(TestDecisionsRequest {
                    http_route: metric.http_route.to_string(),
                    request_format: metric.request_format.to_string(),
                    provider_key: metric.provider_key.to_string(),
                    status_code: metric.status_code,
                    outcome: metric.outcome.to_string(),
                })
                .or_default() += 1;
        }
    }

    pub fn record_embeddings_request(&self, metric: &OperationRequestMetric<'_>) {
        record_operation_request(
            &self.embeddings_requests,
            &self.embeddings_request_duration,
            "/v1/embeddings",
            metric,
        );
        #[cfg(any(test, debug_assertions))]
        {
            *self
                .test_counters
                .embeddings_requests
                .lock()
                .expect("embeddings requests lock")
                .entry(TestEmbeddingsRequest {
                    provider_key: metric.provider_key.to_string(),
                    status_code: metric.status_code,
                    outcome: metric.outcome.to_string(),
                })
                .or_default() += 1;
        }
    }

    /// Every Images API path records `http.route=/v1/images`, as the
    /// embeddings alias records `/v1/embeddings`.
    pub fn record_images_request(&self, metric: &OperationRequestMetric<'_>) {
        record_operation_request(
            &self.images_requests,
            &self.images_request_duration,
            "/v1/images",
            metric,
        );
        #[cfg(any(test, debug_assertions))]
        {
            *self
                .test_counters
                .images_requests
                .lock()
                .expect("images requests lock")
                .entry(TestImagesRequest {
                    provider_key: metric.provider_key.to_string(),
                    status_code: metric.status_code,
                    outcome: metric.outcome.to_string(),
                })
                .or_default() += 1;
        }
    }

    pub fn record_usage(&self, labels: &ChatMetricLabels<'_>, usage: &RecordedChatUsage) {
        let mut attrs = base_attrs(labels);
        attrs.push(KeyValue::new(
            "pricing_status",
            usage.pricing_status.as_str().to_string(),
        ));
        if let Some(reason) = usage.unpriced_reason.as_deref() {
            attrs.push(KeyValue::new(
                "usage_reason",
                usage_reason_category(reason).to_string(),
            ));
        }
        self.usage_records.add(1, &attrs);

        for (token_type, value) in [
            ("prompt", usage.prompt_tokens),
            ("uncached_input", usage.uncached_input_tokens),
            ("cache_read", usage.cache_read_tokens),
            ("cache_write", usage.cache_write_tokens),
            ("completion", usage.completion_tokens),
            ("total", usage.total_tokens),
        ] {
            if let Some(value) = value.and_then(|value| u64::try_from(value).ok()) {
                let mut token_attrs = attrs.clone();
                token_attrs.push(KeyValue::new("token_type", token_type));
                self.tokens.add(value, &token_attrs);
            }
        }

        if let Some(cost_usd) = usage.cost_usd
            && cost_usd > 0.0
        {
            self.cost_usd.add(cost_usd, &attrs);
        }
    }

    pub fn record_usage_record_failure(&self, labels: &ChatMetricLabels<'_>, operation: &str) {
        let mut attrs = base_attrs(labels);
        attrs.push(KeyValue::new("operation", operation.to_string()));
        self.usage_record_failures.add(1, &attrs);
    }

    /// `outcome` is `admitted`, `rejected` or `store_error`; requests no policy
    /// matched are not counted.
    pub fn record_rate_limit_decision(&self, operation: &str, outcome: &str) {
        self.rate_limit_decisions.add(
            1,
            &[
                KeyValue::new("rate_limit.operation", operation.to_string()),
                KeyValue::new("rate_limit.outcome", outcome.to_string()),
            ],
        );
    }

    pub fn record_password_login(&self, outcome: &str) {
        self.password_login_attempts
            .add(1, &[KeyValue::new("outcome", outcome.to_string())]);
    }

    pub fn record_stream_audit(&self, outcome: &'static str) {
        self.stream_audits
            .add(1, &[KeyValue::new("outcome", outcome)]);
    }

    pub fn record_guardrail_decision(
        &self,
        phase: &str,
        action: &str,
        evaluator: &str,
        failure_disposition: Option<&str>,
        latency_micros: u64,
    ) {
        let attributes = [
            KeyValue::new("guardrail.phase", phase.to_string()),
            KeyValue::new("guardrail.action", action.to_string()),
            KeyValue::new("guardrail.evaluator", evaluator.to_string()),
            KeyValue::new(
                "guardrail.failure_disposition",
                failure_disposition.unwrap_or("none").to_string(),
            ),
        ];
        self.guardrail_decisions.add(1, &attributes);
        self.guardrail_decision_duration
            .record(latency_micros as f64 / 1_000_000.0, &attributes);
    }

    pub fn record_admin_view_cache_request(&self, view: &str, result: &str) {
        self.admin_view_cache_requests.add(
            1,
            &[
                KeyValue::new("view", view.to_string()),
                KeyValue::new("result", result.to_string()),
            ],
        );
    }

    pub fn record_admin_view_cache_load(&self, view: &str, outcome: &str, duration: Duration) {
        self.admin_view_cache_load_duration.record(
            duration.as_secs_f64(),
            &[
                KeyValue::new("view", view.to_string()),
                KeyValue::new("outcome", outcome.to_string()),
            ],
        );
    }

    pub fn record_tool_cardinality(
        &self,
        labels: &ChatMetricLabels<'_>,
        operation: &str,
        cardinality: &RequestToolCardinality,
    ) {
        for (dimension, value) in [
            (
                "referenced_mcp_servers",
                cardinality.referenced_mcp_server_count,
            ),
            ("exposed_tools", cardinality.exposed_tool_count),
            ("invoked_tools", cardinality.invoked_tool_count),
            ("filtered_tools", cardinality.filtered_tool_count),
        ] {
            let Some(value) = value.and_then(|value| u64::try_from(value).ok()) else {
                continue;
            };
            let mut attrs = base_attrs(labels);
            attrs.push(KeyValue::new("operation", operation.to_string()));
            attrs.push(KeyValue::new("dimension", dimension));
            self.tool_cardinality.record(value, &attrs);
        }
    }

    pub fn record_mcp_tool_invocation(&self, metric: &McpToolInvocationMetric<'_>) {
        let attrs = vec![
            KeyValue::new("status", metric.status.to_string()),
            KeyValue::new("policy_result", metric.policy_result.to_string()),
            KeyValue::new("owner_kind", metric.owner_kind.to_string()),
        ];

        self.mcp_tool_invocations.add(1, &attrs);
        if let Some(latency_seconds) = metric.latency_seconds
            && latency_seconds >= 0.0
        {
            self.mcp_tool_invocation_duration
                .record(latency_seconds, &attrs);
        }
    }

    pub fn record_mcp_discovery_refresh(&self, metric: &McpDiscoveryRefreshMetric<'_>) {
        let attrs = vec![
            KeyValue::new("server_id", metric.server_id.to_string()),
            KeyValue::new("result", metric.result.to_string()),
            KeyValue::new("status", metric.status.to_string()),
        ];

        self.mcp_discovery_refreshes.add(1, &attrs);
        if metric.latency_seconds >= 0.0 {
            self.mcp_discovery_refresh_duration
                .record(metric.latency_seconds, &attrs);
        }
    }

    #[cfg(any(test, debug_assertions))]
    pub fn test_snapshot(&self) -> TestMetricSnapshot {
        TestMetricSnapshot {
            requests: *self.test_counters.requests.lock().expect("requests lock"),
            request_outcomes: self
                .test_counters
                .request_outcomes
                .lock()
                .expect("request outcomes lock")
                .clone(),
            decisions_requests: self
                .test_counters
                .decisions_requests
                .lock()
                .expect("decisions requests lock")
                .clone(),
            embeddings_requests: self
                .test_counters
                .embeddings_requests
                .lock()
                .expect("embeddings requests lock")
                .clone(),
            images_requests: self
                .test_counters
                .images_requests
                .lock()
                .expect("images requests lock")
                .clone(),
        }
    }
}

/// One sample of an operation's own request counter and duration histogram.
fn record_operation_request(
    requests: &Counter<u64>,
    duration: &Histogram<f64>,
    http_route: &'static str,
    metric: &OperationRequestMetric<'_>,
) {
    let attrs = [
        KeyValue::new("requested_model", metric.requested_model.to_string()),
        KeyValue::new("resolved_model", metric.resolved_model.to_string()),
        KeyValue::new("provider", metric.provider_key.to_string()),
        KeyValue::new("http.route", http_route),
        KeyValue::new("http.method", "POST"),
        KeyValue::new("http.response.status_code", metric.status_code),
        KeyValue::new("outcome", metric.outcome.to_string()),
    ];
    requests.add(1, &attrs);
    duration.record(metric.latency_seconds, &attrs);
}

fn usage_reason_category(reason: &str) -> &str {
    reason.split([':', ';']).next().unwrap_or(reason)
}

fn base_attrs(labels: &ChatMetricLabels<'_>) -> Vec<KeyValue> {
    vec![
        KeyValue::new("requested_model", labels.requested_model.to_string()),
        KeyValue::new("resolved_model", labels.resolved_model.to_string()),
        KeyValue::new("provider", labels.provider_key.to_string()),
        KeyValue::new("stream", labels.stream),
    ]
}

pub fn init_observability(config: &ServerConfig) -> anyhow::Result<ObservabilityGuard> {
    global::set_text_map_propagator(TraceContextPropagator::new());

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        "gateway=info,gateway_core=info,gateway_service=info,gateway_store=info,gateway_providers=info"
            .parse()
            .expect("default tracing filter should parse")
    });

    let resource = Resource::builder_empty()
        .with_attributes([
            KeyValue::new("service.name", "oceans-llm-gateway"),
            KeyValue::new("service.namespace", "oceans-llm"),
            KeyValue::new("service.version", env!("CARGO_PKG_VERSION")),
        ])
        .build();

    let tracer_provider = if let Some(endpoint) = &config.otel_endpoint {
        let exporter = opentelemetry_otlp::SpanExporter::builder()
            .with_tonic()
            .with_endpoint(endpoint)
            .build()
            .context("failed constructing OTLP span exporter")?;

        let tracer_provider = SdkTracerProvider::builder()
            .with_resource(resource.clone())
            .with_sampler(Sampler::ParentBased(Box::new(Sampler::TraceIdRatioBased(
                config.otel_trace_sample_ratio,
            ))))
            .with_batch_exporter(exporter)
            .build();
        let tracer = tracer_provider.tracer("gateway");
        global::set_tracer_provider(tracer_provider.clone());

        init_subscriber(
            filter,
            config.log_format.as_str(),
            Some(tracing_opentelemetry::layer().with_tracer(tracer)),
        );

        Some(tracer_provider)
    } else {
        init_subscriber(
            filter,
            config.log_format.as_str(),
            Option::<
                tracing_opentelemetry::OpenTelemetryLayer<
                    tracing_subscriber::Registry,
                    opentelemetry_sdk::trace::Tracer,
                >,
            >::None,
        );
        None
    };

    let meter_provider = if let Some(endpoint) = config
        .otel_metrics_endpoint
        .as_ref()
        .or(config.otel_endpoint.as_ref())
    {
        let exporter = opentelemetry_otlp::MetricExporter::builder()
            .with_tonic()
            .with_endpoint(endpoint)
            .build()
            .context("failed constructing OTLP metric exporter")?;
        let reader = PeriodicReader::builder(exporter)
            .with_interval(Duration::from_secs(config.otel_export_interval_secs))
            .build();
        let meter_provider = SdkMeterProvider::builder()
            .with_resource(resource)
            .with_reader(reader)
            .build();
        global::set_meter_provider(meter_provider.clone());
        Some(meter_provider)
    } else {
        None
    };

    Ok(ObservabilityGuard {
        metrics: Arc::new(GatewayMetrics::new()),
        tracer_provider,
        meter_provider,
    })
}

impl ObservabilityGuard {
    pub fn shutdown(self) -> anyhow::Result<()> {
        if let Some(meter_provider) = self.meter_provider {
            meter_provider
                .shutdown()
                .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        }
        if let Some(tracer_provider) = self.tracer_provider {
            tracer_provider
                .shutdown()
                .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        }
        Ok(())
    }
}

fn init_subscriber(
    filter: EnvFilter,
    log_format: &str,
    telemetry_layer: Option<
        tracing_opentelemetry::OpenTelemetryLayer<
            tracing_subscriber::Registry,
            opentelemetry_sdk::trace::Tracer,
        >,
    >,
) {
    match (log_format, telemetry_layer) {
        ("json", Some(telemetry_layer)) => tracing_subscriber::registry()
            .with(telemetry_layer)
            .with(filter)
            .with(tracing_subscriber::fmt::layer().json())
            .init(),
        ("json", None) => tracing_subscriber::registry()
            .with(filter)
            .with(tracing_subscriber::fmt::layer().json())
            .init(),
        (_, Some(telemetry_layer)) => tracing_subscriber::registry()
            .with(telemetry_layer)
            .with(filter)
            .with(tracing_subscriber::fmt::layer())
            .init(),
        (_, None) => tracing_subscriber::registry()
            .with(filter)
            .with(tracing_subscriber::fmt::layer())
            .init(),
    }
}
