//! One owner for provider observation, delivery and settlement, including body drop.
use super::*;
use futures_util::stream as futures_stream;

pub(super) struct LoggingBodyStreamState {
    pub(super) upstream: Option<ProviderStream>,
    // Only this owner can take the finalizer. A projecting adapter borrows it
    // synchronously when it pulls its input, never across an await.
    pub(super) finalization: Arc<std::sync::Mutex<Option<StreamFinalization>>>,
    public: Option<gateway_service::StreamResponseCollector>,
    delivery: crate::http::request_tracing::StreamDelivery,
    /// Ends the stream at the shutdown cutoff and tracks finalization, so the
    /// gateway waits for usage and logging before it exits.
    shutdown: crate::shutdown::Shutdown,
}

/// Moved exactly once into an owned task before the first finalization await.
/// The task never owns or drains the upstream HTTP stream.
pub(super) struct StreamFinalization {
    pub(super) service: std::sync::Arc<AppGatewayService>,
    pub(super) metrics: std::sync::Arc<crate::observability::GatewayMetrics>,
    pub(super) auth: AuthenticatedApiKey,
    /// The team the request's rate-limit check counted.
    pub(super) rate_limit_team: RateLimitMemberTeam,
    pub(super) request_log_context: gateway_service::RequestLogContext,
    pub(super) requested_model_key: String,
    pub(super) resolved_model_key: String,
    pub(super) execution_model: gateway_core::GatewayModel,
    pub(super) route: gateway_core::ModelRoute,
    pub(super) routing_receipt: Option<RoutingReceipt>,
    pub(super) provider_key: String,
    pub(super) icon_metadata: RequestLogIconMetadata,
    pub(super) started_at: Instant,
    pub(super) attempt_started_at: OffsetDateTime,
    pub(super) usage_signal: Option<gateway_core::StreamUsageSignal>,
    pub(super) requires_message_stop: bool,
    pub(super) audit: Option<Box<StreamAudit>>,
    pub(super) collector: gateway_service::StreamResponseCollector,
    pub(super) stream_trace: StreamTrace,
    /// Parent of the finalize span. The body can be dropped outside the request span.
    pub(super) request_span: Span,
    #[cfg(test)]
    pub(super) test_gate: Option<StreamFinalizationTestGate>,
}

#[cfg(test)]
pub(super) struct StreamFinalizationTestGate {
    pub(super) after_accounting: bool,
    pub(super) entered: tokio::sync::oneshot::Sender<()>,
    pub(super) resume: tokio::sync::oneshot::Receiver<()>,
}

#[cfg(test)]
pub(super) async fn pause_stream_finalization(
    gate: &mut Option<StreamFinalizationTestGate>,
    after_accounting: bool,
) {
    if gate
        .as_ref()
        .is_some_and(|gate| gate.after_accounting == after_accounting)
    {
        let gate = gate.take().expect("matching finalization checkpoint");
        let _ = gate.entered.send(());
        let _ = gate.resume.await;
    }
}

impl StreamFinalization {
    fn observe(
        &mut self,
        bytes: &[u8],
    ) -> gateway_service::request_logging::StreamChunkObservation {
        if let Some(audit) = &mut self.audit {
            audit.observe(bytes);
        }
        let observation = self.collector.observe_chunk(bytes);
        self.stream_trace.observe_chunk(bytes.len(), observation);
        if observation.ends_stream {
            self.finish_provider_trace();
        }
        observation
    }

    fn finish_provider_trace(&mut self) {
        if self.collector.failure().is_some() {
            self.stream_trace
                .finish("stream_error_event", Some("stream_error_event"));
        } else if self.collector.saw_terminal_event() {
            self.stream_trace.finish("complete", None);
        } else {
            self.stream_trace
                .finish("upstream_premature_eof", Some("upstream_premature_eof"));
        }
    }

    fn metric_labels(&self) -> ChatMetricLabels<'_> {
        ChatMetricLabels {
            requested_model: &self.requested_model_key,
            resolved_model: &self.resolved_model_key,
            provider_key: &self.provider_key,
            stream: true,
        }
    }
}

impl LoggingBodyStreamState {
    pub(super) fn new(
        upstream: ProviderStream,
        finalization: StreamFinalization,
        shutdown: crate::shutdown::Shutdown,
    ) -> Self {
        Self {
            upstream: Some(upstream),
            delivery: finalization
                .stream_trace
                .delivery(finalization.request_span.clone()),
            finalization: Arc::new(std::sync::Mutex::new(Some(finalization))),
            public: None,
            shutdown,
        }
    }

    /// Only a check or adapter that can change the bytes needs two views.
    /// The ordinary live path parses each normalized event once.
    pub(super) fn before_projection(&mut self) -> Result<ProviderStream, GatewayError> {
        let observer = self.finalization.clone();
        let mut upstream = self.upstream.take().ok_or_else(finalizer_unavailable)?;
        let meter = gateway_service::StreamResponseCollector::metering();
        self.public = Some(std::mem::replace(
            &mut observer
                .lock()
                .map_err(|_| finalizer_unavailable())?
                .as_mut()
                .ok_or_else(finalizer_unavailable)?
                .collector,
            meter,
        ));
        Ok(Box::pin(futures_stream::poll_fn(move |cx| {
            let item = std::task::ready!(upstream.as_mut().poll_next(cx));
            let Ok(mut owner) = observer.lock() else {
                return std::task::Poll::Ready(None);
            };
            let Some(state) = owner.as_mut() else {
                return std::task::Poll::Ready(None);
            };
            match &item {
                Some(Ok(chunk)) => {
                    state.observe(chunk);
                }
                Some(Err(_)) => state
                    .stream_trace
                    .finish("stream_transport_error", Some("stream_transport_error")),
                None => state.finish_provider_trace(),
            }
            std::task::Poll::Ready(item)
        })))
    }

    fn take_finalization(&mut self) -> Option<StreamFinalization> {
        // Stop upstream work before awaiting audit, settlement or persistence.
        self.upstream = None;
        // A panic while observing a frame can unwind through Drop. Never try to
        // bill from partially updated evidence or panic again on a poisoned lock.
        let mut state = self.finalization.lock().ok()?.take()?;
        if let Some(mut public) = self.public.take() {
            // The provider meter has no payload. Defer public redaction to the
            // tracked task, especially when the caller dropped the body.
            state.collector.finish();
            public.use_provider_facts(state.collector);
            state.collector = public;
        }
        Some(state)
    }
}

impl Drop for LoggingBodyStreamState {
    fn drop(&mut self) {
        let Some(finalization) = self.take_finalization() else {
            return;
        };
        let termination = if self.shutdown.is_cut_off() {
            StreamTermination::ServerShutdown
        } else {
            record_cancelled_stream_metrics(&finalization);
            StreamTermination::ClientCancelled
        };
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            tracing::warn!(
                request_id = %finalization.request_log_context.request_id,
                provider_key = %finalization.provider_key,
                "cannot persist cancelled stream outside a Tokio runtime"
            );
            return;
        };
        self.shutdown
            .tasks()
            .spawn_on(traced_finalize_stream(finalization, termination), &runtime);
    }
}

fn record_cancelled_stream_metrics(state: &StreamFinalization) {
    let labels = state.metric_labels();
    state.metrics.record_chat_request(&ChatRequestMetric {
        labels: labels.clone(),
        status_code: 499,
        outcome: "client_cancelled",
        latency_seconds: latency_seconds_since(state.started_at),
    });
    state.metrics.record_tool_cardinality(
        &labels,
        state.request_log_context.operation,
        &RequestToolCardinality {
            invoked_tool_count: Some(state.collector.invoked_tool_count()),
            ..state.request_log_context.tool_cardinality
        },
    );
}

fn finalizer_unavailable() -> GatewayError {
    GatewayError::Internal("stream finalizer unavailable".into())
}

/// Keeps an approved buffer's slot while a projection still holds frames derived
/// from it. A projection pulls its input again only after it has handed out every
/// frame from the buffer, so the slot goes then, at EOF, or when the body drops
/// the projection on a terminal frame, an error or cancellation.
pub(super) fn hold_buffer_slot(
    mut approved: ProviderStream,
    slot: tokio::sync::SemaphorePermit<'static>,
) -> ProviderStream {
    let mut slot = Some(slot);
    let mut buffer_taken = false;
    Box::pin(futures_stream::poll_fn(move |cx| {
        if buffer_taken {
            drop(slot.take());
        }
        let item = std::task::ready!(approved.as_mut().poll_next(cx));
        buffer_taken = true;
        if item.is_none() {
            drop(slot.take());
        }
        std::task::Poll::Ready(item)
    }))
}

pub(super) fn wrap_stream_with_request_logging(
    state: LoggingBodyStreamState,
) -> impl futures_util::Stream<Item = Result<axum::body::Bytes, std::io::Error>> {
    futures_stream::unfold(state, |mut state| async move {
        let upstream = state.upstream.as_mut()?;

        // Upstream chunks win over the cutoff, so a stream that is finishing
        // when the drain limit passes still completes.
        let next = tokio::select! {
            biased;
            item = upstream.next() => Some(item),
            () = state.shutdown.cut_off_reached() => None,
        };
        let Some(next) = next else {
            let error = state
                .finalize(StreamTermination::ServerShutdown)
                .await
                .expect_err("shutdown cutoff");
            return Some((Err(std::io::Error::other(error.to_string())), state));
        };
        match next {
            Some(Ok(chunk)) => {
                let observation =
                    match &mut state.public {
                        Some(public) => Some(public.observe_chunk(&chunk)),
                        None => state.finalization.lock().ok().and_then(|mut owner| {
                            owner.as_mut().map(|owner| owner.observe(&chunk))
                        }),
                    };
                let Some(observation) = observation else {
                    state.upstream = None;
                    return Some((Err(std::io::Error::other(finalizer_unavailable())), state));
                };
                if observation.ends_stream
                    && let Err(error) = state.finalize(StreamTermination::Complete).await
                {
                    return Some((Err(std::io::Error::other(error.to_string())), state));
                }
                state.delivery.record_yield(observation.has_text);
                Some((Ok(chunk), state))
            }
            Some(Err(error)) => {
                let error = state
                    .finalize(StreamTermination::Transport(error))
                    .await
                    .expect_err("transport failure");
                Some((Err(std::io::Error::other(error.to_string())), state))
            }
            None => match state.finalize(StreamTermination::Complete).await {
                Ok(()) => None,
                Err(error) => Some((Err(std::io::Error::other(error.to_string())), state)),
            },
        }
    })
}

pub(super) enum StreamTermination {
    Complete,
    BeforeRelease(GatewayError),
    Transport(ProviderError),
    ClientCancelled,
    /// The shutdown drain limit passed before the stream finished.
    ServerShutdown,
}

impl LoggingBodyStreamState {
    pub(super) fn finalize(
        &mut self,
        termination: StreamTermination,
    ) -> impl Future<Output = Result<(), GatewayError>> + use<> {
        let finalization = self.take_finalization();
        // Dropping the join handle detaches, rather than cancels, this bounded
        // persistence task. No body-owned future can interrupt billing or logging.
        let task = finalization.map(|finalization| {
            self.shutdown
                .tasks()
                .spawn(traced_finalize_stream(finalization, termination))
        });
        async move {
            let task = task.ok_or_else(finalizer_unavailable)?;
            task.await.map_err(|error| {
                GatewayError::Internal(format!("stream finalization task failed: {error}"))
            })?
        }
    }
}

/// [`finalize_stream`] in a `gateway.stream.finalize` span under the request span.
/// The request span is stored because a dropped body has no current span.
fn traced_finalize_stream(
    state: StreamFinalization,
    termination: StreamTermination,
) -> impl Future<Output = Result<(), GatewayError>> + use<> {
    // Register synchronously, even on Drop, so an immediate retry waits for
    // this charge. Ledger settlement must never charge the token limit again.
    let charge = charge_rate_limit_tokens(
        &state.service,
        &state.accounting_context(false),
        &gateway_service::request_logging::usage_summary_from_value(state.collector.usage()),
    );
    let span = tracing::info_span!(
        parent: &state.request_span,
        "gateway.stream.finalize",
        request_id = %state.request_log_context.request_id,
        gateway.stream.termination_reason = tracing::field::Empty,
        error.type = tracing::field::Empty,
        otel.status_code = tracing::field::Empty,
    );
    finalize_stream(state, termination, charge).instrument(span)
}

async fn finalize_stream(
    mut state: StreamFinalization,
    termination: StreamTermination,
    charge: Option<tokio::task::JoinHandle<()>>,
) -> Result<(), GatewayError> {
    state.collector.finish();
    let mut end = classify_termination(&mut state, termination);
    if let Some(audit) = state.audit.take() {
        let parse_error = state.collector.saw_terminal_event()
            && end
                .failure
                .as_ref()
                .is_some_and(|f| f.error_code == "stream_parse_error");
        audit.schedule(end.failure.is_none() || parse_error);
    }
    if let Some(charge) = charge
        && let Err(error) = charge.await
    {
        tracing::warn!(%error, "stream token charge task failed");
    }
    #[cfg(test)]
    pause_stream_finalization(&mut state.test_gate, false).await;
    account_stream(&state, end.failure.is_none()).await;
    #[cfg(test)]
    pause_stream_finalization(&mut state.test_gate, true).await;
    if end.failure.is_none()
        && let Some(receipt) = &state.routing_receipt
        && let Err(error) = receipt
            .complete(
                state.service.store().as_ref(),
                state.collector.response_id(),
            )
            .await
    {
        tracing::error!(request_id = %state.request_log_context.request_id,
            error_code = %error.error_code(), "failed to persist successful route binding");
        let span = Span::current();
        span.record("error.type", "routing_state_error");
        span.record("otel.status_code", "ERROR");
        end.fail_routing(error);
    }
    let termination_reason = end.reason;
    Span::current().record("gateway.stream.termination_reason", termination_reason);
    tracing::info!(
        request_id = %state.request_log_context.request_id,
        provider_key = %state.provider_key,
        termination_reason,
        "inference stream terminated"
    );
    log_stream(state, &mut end).await;
    end.error.map_or(Ok(()), Err)
}

struct StreamEnd {
    failure: Option<gateway_service::StreamFailureSummary>,
    error: Option<GatewayError>,
    transport_outcome: Option<(String, bool)>,
    reason: &'static str,
    outcome: &'static str,
}

impl StreamEnd {
    fn fail_routing(&mut self, error: GatewayError) {
        self.failure = Some(gateway_service::StreamFailureSummary {
            status_code: error.http_status_code().into(),
            error_code: error.error_code().to_string(),
        });
        self.reason = "routing_state_error";
        self.outcome = "routing_state_error";
        self.error = Some(error);
    }
}

fn classify_termination(
    state: &mut StreamFinalization,
    termination: StreamTermination,
) -> StreamEnd {
    let cancelled = matches!(termination, StreamTermination::ClientCancelled);
    let shut_down = matches!(
        termination,
        StreamTermination::ServerShutdown
            | StreamTermination::BeforeRelease(GatewayError::ServerShutdown)
    );
    let before_release = matches!(termination, StreamTermination::BeforeRelease(_));
    let (transport, transport_outcome) = match termination {
        StreamTermination::BeforeRelease(error) => {
            state.collector.suppress_payload();
            (Some(error), None)
        }
        StreamTermination::Transport(error) => {
            let detail = error.to_string();
            let retryable = error.is_retryable();
            (Some(GatewayError::from(error)), Some((detail, retryable)))
        }
        StreamTermination::Complete
        | StreamTermination::ClientCancelled
        | StreamTermination::ServerShutdown => (None, None),
    };
    let mut failure = if cancelled {
        Some(gateway_service::StreamFailureSummary {
            status_code: 499,
            error_code: "client_cancelled".to_string(),
        })
    } else if shut_down {
        Some(gateway_service::StreamFailureSummary {
            status_code: 503,
            error_code: SERVER_SHUTDOWN.to_string(),
        })
    } else if let Some(error) = &transport {
        Some(gateway_service::StreamFailureSummary {
            status_code: error.http_status_code().into(),
            error_code: error.error_code().to_string(),
        })
    } else {
        state.collector.failure().cloned()
    };
    let completion_error = (state.requires_message_stop
        && !state.collector.saw_terminal_event()
        && failure.is_none())
    .then(|| {
        GatewayError::Provider(ProviderError::Transport(
            "upstream Anthropic stream ended prematurely before message_stop event".to_string(),
        ))
    });
    if let Some(error) = &completion_error {
        failure = Some(gateway_service::StreamFailureSummary {
            status_code: error.http_status_code().into(),
            error_code: error.error_code().to_string(),
        });
    }
    // An adapter may report a clean transport EOF after a partial answer.
    // Do not publish affinity or estimate a charge without a protocol terminal.
    if !state.collector.saw_terminal_event() && failure.is_none() {
        failure = Some(gateway_service::StreamFailureSummary {
            status_code: 502,
            error_code: "upstream_premature_eof".to_string(),
        });
    }
    let stream_termination = if cancelled {
        "client_cancelled"
    } else if shut_down {
        SERVER_SHUTDOWN
    } else if before_release {
        "before_release_error"
    } else if transport.is_some() {
        "stream_transport_error"
    } else if failure
        .as_ref()
        .is_some_and(|f| f.error_code == "upstream_premature_eof")
    {
        "upstream_premature_eof"
    } else if failure.is_some() {
        "stream_error_event"
    } else {
        "complete"
    };
    state.stream_trace.finish(
        stream_termination,
        failure.as_ref().map(|_| stream_termination),
    );
    let outcome = if shut_down {
        SERVER_SHUTDOWN
    } else if let Some(error) = &transport {
        error.error_type()
    } else if failure.is_some() {
        "upstream_error"
    } else {
        "success"
    };
    StreamEnd {
        failure,
        transport_outcome,
        reason: stream_termination,
        outcome,
        error: if shut_down {
            Some(GatewayError::ServerShutdown)
        } else {
            transport.or(completion_error)
        },
    }
}

async fn account_stream(state: &StreamFinalization, successful: bool) {
    if successful || state.collector.usage().is_some() {
        let context = state.accounting_context(successful);
        let evidence = if successful {
            gateway_service::service::UsageEvidence::Final(context.usage_estimate)
        } else if state.collector.has_final_usage()
            || state
                .usage_signal
                .as_ref()
                .is_some_and(gateway_core::StreamUsageSignal::is_confirmed)
        {
            gateway_service::service::UsageEvidence::Confirmed
        } else {
            gateway_service::service::UsageEvidence::Partial
        };
        record_usage(
            &state.service,
            &state.metrics,
            context,
            state.collector.usage().cloned(),
            evidence,
        )
        .await;
    }
}

async fn log_stream(state: StreamFinalization, end: &mut StreamEnd) {
    let failure = end.failure.take();
    let transport_outcome = end.transport_outcome.take();
    let tool_cardinality = RequestToolCardinality {
        invoked_tool_count: Some(state.collector.invoked_tool_count()),
        ..state.request_log_context.tool_cardinality
    };
    let mut attempt = match failure.as_ref() {
        Some(failure) => stream_failure_attempt(
            &state.request_log_context,
            &state.route,
            state.attempt_started_at,
            failure,
        ),
        None => success_attempt(
            &state.request_log_context,
            &state.route,
            true,
            state.attempt_started_at,
        ),
    };
    if let Some((detail, retryable)) = transport_outcome {
        attempt.error_detail = Some(detail);
        attempt.retryable = retryable;
    }
    let status_code = failure.as_ref().map_or(200, |failure| failure.status_code);
    best_effort_log_stream_result(
        &state.service,
        &state.auth,
        &state.request_log_context,
        gateway_service::StreamLogResultInput {
            provider_key: state.provider_key.clone(),
            icon_metadata: state.icon_metadata.clone(),
            latency_ms: latency_ms_since(state.started_at),
            collector: state.collector,
            failure,
            attempts: vec![attempt],
        },
    )
    .await;
    if end.reason != "client_cancelled" {
        let labels = ChatMetricLabels {
            requested_model: &state.requested_model_key,
            resolved_model: &state.resolved_model_key,
            provider_key: &state.provider_key,
            stream: true,
        };
        state.metrics.record_chat_request(&ChatRequestMetric {
            labels: labels.clone(),
            status_code,
            outcome: end.outcome,
            latency_seconds: latency_seconds_since(state.started_at),
        });
        state.metrics.record_tool_cardinality(
            &labels,
            state.request_log_context.operation,
            &tool_cardinality,
        );
    }
}

impl StreamFinalization {
    fn accounting_context(&self, successful: bool) -> UsageAccountingContext<'_> {
        UsageAccountingContext {
            auth: &self.auth,
            rate_limit_team: self.rate_limit_team,
            model: &self.execution_model,
            route: &self.route,
            request_id: &self.request_log_context.request_id,
            labels: self.metric_labels(),
            operation: self.request_log_context.operation,
            service_tiers: service_tier_outcome(
                &self.request_log_context,
                self.collector.served_service_tier(),
            ),
            usage_estimate: if successful {
                self.request_log_context
                    .usage_estimate(Some(self.collector.output_text_bytes()))
            } else {
                gateway_service::UsageEstimateInput::default()
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routing_store_failure_is_not_an_upstream_failure() {
        let mut end = StreamEnd {
            failure: None,
            error: None,
            transport_outcome: None,
            reason: "complete",
            outcome: "success",
        };
        end.fail_routing(gateway_core::StoreError::Unavailable("offline".into()).into());
        assert_eq!(end.failure.unwrap().status_code, 503);
        assert_eq!(end.outcome, "routing_state_error");
        assert_eq!(end.reason, "routing_state_error");
    }
}
