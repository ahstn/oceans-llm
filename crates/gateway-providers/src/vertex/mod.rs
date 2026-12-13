use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

use async_trait::async_trait;
use gateway_core::{
    BatchCapabilities, CoreChatRequest, CoreEmbeddingsRequest, CoreResponsesRequest, ModelRoute,
    ProviderBatchRequest, ProviderBatchResult, ProviderBatchState, ProviderCapabilities,
    ProviderClient, ProviderError, ProviderRequestContext, ProviderStream, ServiceTier,
    ServiceTierApi, StreamUsageSignal,
};
use serde_json::Value;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{
    anthropic::{
        normalize_anthropic_response, normalize_anthropic_stream, normalize_count_tokens_response,
        service_tier::{ClaudePlatform, claude_service_tiers},
    },
    http::{execute_request, map_reqwest_error},
    service_tier::{DEFAULT_FLEX_PRIORITY, DEFAULT_ONLY, DEFAULT_PRIORITY, checked_service_tier},
    token::{
        AccessTokenSource, AdcTokenSource, CLOUD_PLATFORM_SCOPE, CachedAccessTokenSource,
        ServiceAccountTokenSource, StaticBearerTokenSource,
    },
};

mod anthropic;
mod batch;
mod embeddings;
mod error;
mod gemini;
mod google_content;
mod google_conversation;
mod google_replay;
mod google_request;
mod google_response;
mod google_stream;
mod google_tools;
#[cfg(test)]
mod tests;

use anthropic::{map_vertex_anthropic_count_tokens_request, map_vertex_anthropic_request};
use embeddings::{
    GoogleEmbeddingOutput, extract_google_embedding_outputs, map_google_embedding_request,
    normalize_google_embedding_outputs, partial_google_embedding_failure,
    validate_vertex_embedding_model, vertex_embedding_method,
};
use error::VertexAdapterError;
use google_request::map_google_request;
use google_response::normalize_google_response;
use google_stream::normalize_google_stream;

const ANTHROPIC_USAGE_SOURCE: &str = "vertex_anthropic";
const PROVIDER_NAMESPACE: &str = "gcp_vertex";

/// Selects the shared capacity grade a Gemini request runs on. Standard sends nothing.
const SHARED_REQUEST_TYPE_HEADER: &str = "X-Vertex-AI-LLM-Shared-Request-Type";

/// Vertex host that serves a location: `global` and the multi-region `us`/`eu` endpoints have
/// dedicated hosts; every other location is a regional `{region}-aiplatform.googleapis.com`.
#[must_use]
pub fn vertex_api_host_for_location(location: &str) -> String {
    match location {
        "global" => "aiplatform.googleapis.com".to_string(),
        "us" | "eu" => format!("aiplatform.{location}.rep.googleapis.com"),
        region => format!("{region}-aiplatform.googleapis.com"),
    }
}

#[derive(Debug, Clone)]
pub enum VertexAuthConfig {
    Adc,
    ServiceAccount { credentials_path: PathBuf },
    Bearer { token: String },
}

#[derive(Debug, Clone)]
pub struct VertexProviderConfig {
    pub provider_key: String,
    pub project_id: String,
    pub location: String,
    pub api_host: String,
    pub auth: VertexAuthConfig,
    pub default_headers: BTreeMap<String, String>,
    pub request_timeout_ms: u64,
    pub batch: Option<VertexBatchConfig>,
}

#[derive(Debug, Clone)]
pub struct VertexBatchConfig {
    pub bigquery_project_id: String,
    pub dataset: String,
}

#[derive(Clone)]
pub struct VertexProvider {
    config: VertexProviderConfig,
    client: reqwest::Client,
    access_token_source: CachedAccessTokenSource,
}

impl VertexProvider {
    pub fn new(config: VertexProviderConfig) -> Result<Self, ProviderError> {
        let client =
            crate::http::provider_http_client_without_redirects(config.request_timeout_ms)?;

        let source: Arc<dyn AccessTokenSource> = match &config.auth {
            VertexAuthConfig::Adc => {
                Arc::new(AdcTokenSource::new(CLOUD_PLATFORM_SCOPE.to_string())?)
            }
            VertexAuthConfig::ServiceAccount { credentials_path } => {
                Arc::new(ServiceAccountTokenSource::new(
                    credentials_path.clone(),
                    CLOUD_PLATFORM_SCOPE.to_string(),
                )?)
            }
            VertexAuthConfig::Bearer { token } => {
                Arc::new(StaticBearerTokenSource::new(token.clone()))
            }
        };

        Ok(Self {
            config,
            client,
            access_token_source: CachedAccessTokenSource::new(source),
        })
    }

    #[tracing::instrument(name = "gateway.provider.prepare_request", skip_all)]
    async fn build_request(
        &self,
        endpoint: &str,
        body: &Value,
        context: &ProviderRequestContext,
        family: PublisherFamily,
    ) -> Result<reqwest::Request, ProviderError> {
        // Claude bodies already carry `speed`; Gemini takes the tier as a header.
        let service_tier = checked_service_tier(
            context,
            vertex_service_tiers(&self.config.location, &context.upstream_model),
        )?;
        let token = self.access_token_source.token().await?;
        let body = body.clone();
        let request = self.client.post(endpoint).bearer_auth(token);
        let request = match family {
            PublisherFamily::Google => {
                let request = self.apply_request_headers(request.json(&body), context, family);
                match service_tier {
                    Some(tier @ (ServiceTier::Flex | ServiceTier::Priority)) => {
                        request.header(SHARED_REQUEST_TYPE_HEADER, tier.as_str())
                    }
                    _ => request,
                }
            }
            PublisherFamily::Anthropic => {
                anthropic::prepare_request(request, body, context, &self.config.default_headers)?
            }
        };
        request.build().map_err(map_reqwest_error)
    }

    fn apply_request_headers(
        &self,
        mut request: reqwest::RequestBuilder,
        context: &ProviderRequestContext,
        family: PublisherFamily,
    ) -> reqwest::RequestBuilder {
        if family == PublisherFamily::Anthropic {
            return anthropic::request_headers(request, context, &self.config.default_headers);
        }
        request = request.header("x-request-id", &context.request_id);
        for (name, value) in &self.config.default_headers {
            request = request.header(name, value);
        }
        for (name, value) in &context.extra_headers {
            if let Some(value) = value.as_str() {
                request = request.header(name, value);
            }
        }
        request
    }

    fn model_endpoint(&self, publisher: &str, model_id: &str, method: &str) -> String {
        let host = self.config.api_host.trim_end_matches('/');
        let scheme = if host.starts_with("http://") || host.starts_with("https://") {
            ""
        } else {
            "https://"
        };
        format!(
            "{scheme}{host}/v1/projects/{}/locations/{}/publishers/{publisher}/models/{model_id}:{method}",
            self.config.project_id, self.config.location
        )
    }

    /// Sends a mapped body and returns the upstream JSON, or the upstream HTTP failure.
    async fn post_json(
        &self,
        endpoint: &str,
        body: &Value,
        context: &ProviderRequestContext,
        family: PublisherFamily,
    ) -> Result<Value, ProviderError> {
        let request = self.build_request(endpoint, body, context, family).await?;
        let response = execute_request(
            &self.client,
            request,
            PROVIDER_NAMESPACE,
            &self.config.provider_key,
        )
        .await
        .map_err(map_reqwest_error)?;
        let status = response.status();
        let text = response.text().await.map_err(map_reqwest_error)?;
        if !status.is_success() {
            return Err(ProviderError::UpstreamHttp {
                status: status.as_u16(),
                body: text,
            });
        }
        serde_json::from_str(&text)
            .map_err(|error| ProviderError::Transport(format!("invalid JSON from vertex: {error}")))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PublisherFamily {
    Google,
    Anthropic,
}

/// The tiers a Vertex route to `upstream_model` can send from `location`. Gemini sells Flex
/// PayGo on the `global` endpoint only, and Priority PayGo on `global` and the `us` and `eu`
/// multi-region endpoints. Claude sells fast mode on the models Google-managed Vertex lists.
pub(crate) fn vertex_service_tiers(location: &str, upstream_model: &str) -> &'static [ServiceTier] {
    match parse_upstream_model(upstream_model) {
        Ok((PublisherFamily::Google, _, _)) => match location {
            "global" => DEFAULT_FLEX_PRIORITY,
            "us" | "eu" => DEFAULT_PRIORITY,
            _ => DEFAULT_ONLY,
        },
        Ok((PublisherFamily::Anthropic, _, model_id)) => {
            claude_service_tiers(model_id, ClaudePlatform::Vertex)
        }
        Err(_) => DEFAULT_ONLY,
    }
}

fn parse_upstream_model(
    upstream_model: &str,
) -> Result<(PublisherFamily, &str, &str), VertexAdapterError> {
    let (publisher, model_id) = upstream_model
        .split_once('/')
        .filter(|(publisher, model_id)| !publisher.is_empty() && !model_id.is_empty())
        .ok_or_else(|| VertexAdapterError::InvalidUpstreamModel(upstream_model.to_string()))?;
    let family = match publisher {
        "google" => PublisherFamily::Google,
        "anthropic" => PublisherFamily::Anthropic,
        other => return Err(VertexAdapterError::UnsupportedPublisher(other.to_string())),
    };
    Ok((family, publisher, model_id))
}

#[async_trait]
impl ProviderClient for VertexProvider {
    fn supports_native_messages(&self, context: &ProviderRequestContext) -> bool {
        parse_upstream_model(&context.upstream_model)
            .is_ok_and(|(family, _, _)| matches!(family, PublisherFamily::Anthropic))
    }

    async fn messages(
        &self,
        request: &CoreChatRequest,
        context: &ProviderRequestContext,
    ) -> Result<gateway_core::NativeMessagesResponse<Value>, ProviderError> {
        let (family, publisher, model_id) = parse_upstream_model(&context.upstream_model)?;
        let body =
            map_vertex_anthropic_request(request, context, false, &self.config.default_headers)?;
        let request = self
            .build_request(
                &self.model_endpoint(publisher, model_id, "rawPredict"),
                &body,
                context,
                family,
            )
            .await?;
        let response = crate::anthropic::native::execute_request(
            &self.client,
            request,
            PROVIDER_NAMESPACE,
            &self.config.provider_key,
        )
        .await?;
        crate::anthropic::native::json_response(response).await
    }

    async fn messages_stream(
        &self,
        request: &CoreChatRequest,
        context: &ProviderRequestContext,
    ) -> Result<gateway_core::NativeMessagesResponse<ProviderStream>, ProviderError> {
        let (family, publisher, model_id) = parse_upstream_model(&context.upstream_model)?;
        let body =
            map_vertex_anthropic_request(request, context, true, &self.config.default_headers)?;
        let request = self
            .build_request(
                &self.model_endpoint(publisher, model_id, "streamRawPredict"),
                &body,
                context,
                family,
            )
            .await?;
        let response = crate::anthropic::native::execute_request(
            &self.client,
            request,
            PROVIDER_NAMESPACE,
            &self.config.provider_key,
        )
        .await?;
        Ok(crate::anthropic::native::stream_response(response))
    }

    fn provider_key(&self) -> &str {
        &self.config.provider_key
    }

    fn provider_type(&self) -> &str {
        PROVIDER_NAMESPACE
    }

    fn service_tiers(&self, route: &ModelRoute, _api: ServiceTierApi) -> &'static [ServiceTier] {
        vertex_service_tiers(&self.config.location, &route.upstream_model)
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities::with_dimensions(true, true, false, true, true, true, true)
    }

    fn batch_capabilities(&self) -> BatchCapabilities {
        self.batch_capabilities_impl()
    }

    async fn submit_batch(
        &self,
        request: &ProviderBatchRequest,
    ) -> gateway_core::ProviderBatchSubmission {
        self.submit_batch_impl(request).await
    }

    async fn inspect_batch(
        &self,
        provider_batch_id: &str,
        context: &ProviderRequestContext,
    ) -> Result<ProviderBatchState, ProviderError> {
        self.inspect_batch_impl(provider_batch_id, context).await
    }

    async fn cancel_batch(
        &self,
        provider_batch_id: &str,
        context: &ProviderRequestContext,
    ) -> Result<ProviderBatchState, ProviderError> {
        self.cancel_batch_impl(provider_batch_id, context).await
    }

    async fn batch_results(
        &self,
        state: &ProviderBatchState,
        context: &ProviderRequestContext,
    ) -> Result<Vec<ProviderBatchResult>, ProviderError> {
        self.batch_results_impl(state, context).await
    }

    async fn chat_completions(
        &self,
        request: &CoreChatRequest,
        context: &ProviderRequestContext,
    ) -> Result<Value, ProviderError> {
        let (family, publisher, model_id) = parse_upstream_model(&context.upstream_model)?;
        match family {
            PublisherFamily::Google => {
                let body = map_google_request(request, context, model_id, false)?;
                let endpoint = self.model_endpoint(publisher, model_id, "generateContent");
                let value = self.post_json(&endpoint, &body, context, family).await?;
                normalize_google_response(&value, context).map_err(|error| {
                    ProviderError::PartialUsage {
                        source: Box::new(error.into()),
                        provider_usage: google_response::map_google_usage(&value),
                    }
                })
            }
            PublisherFamily::Anthropic => {
                let body = map_vertex_anthropic_request(
                    request,
                    context,
                    false,
                    &self.config.default_headers,
                )?;
                let endpoint = self.model_endpoint(publisher, model_id, "rawPredict");
                let value = self.post_json(&endpoint, &body, context, family).await?;
                Ok(normalize_anthropic_response(
                    &value,
                    context,
                    PROVIDER_NAMESPACE,
                    ANTHROPIC_USAGE_SOURCE,
                ))
            }
        }
    }

    async fn count_tokens(
        &self,
        request: &CoreChatRequest,
        context: &ProviderRequestContext,
    ) -> Result<Value, ProviderError> {
        let (family, publisher, model_id) = parse_upstream_model(&context.upstream_model)?;
        if family != PublisherFamily::Anthropic {
            return Err(ProviderError::NotImplemented(format!(
                "vertex {publisher} models do not support Messages token counting"
            )));
        }
        let body = map_vertex_anthropic_count_tokens_request(
            request,
            context,
            model_id,
            &self.config.default_headers,
        )?;
        let endpoint = self.model_endpoint(publisher, "count-tokens", "rawPredict");
        let value = self.post_json(&endpoint, &body, context, family).await?;
        normalize_count_tokens_response(&value, "input_tokens", PROVIDER_NAMESPACE)
    }

    async fn chat_completions_stream(
        &self,
        request: &CoreChatRequest,
        context: &ProviderRequestContext,
    ) -> Result<ProviderStream, ProviderError> {
        self.metered_chat_stream(request, context, StreamUsageSignal::default())
            .await
    }

    async fn metered_chat_stream(
        &self,
        request: &CoreChatRequest,
        context: &ProviderRequestContext,
        usage: StreamUsageSignal,
    ) -> Result<ProviderStream, ProviderError> {
        let (family, publisher, model_id) = parse_upstream_model(&context.upstream_model)?;
        let (endpoint, body) = match family {
            PublisherFamily::Google => (
                format!(
                    "{}?alt=sse",
                    self.model_endpoint(publisher, model_id, "streamGenerateContent")
                ),
                map_google_request(request, context, model_id, true)?,
            ),
            PublisherFamily::Anthropic => (
                self.model_endpoint(publisher, model_id, "streamRawPredict"),
                map_vertex_anthropic_request(request, context, true, &self.config.default_headers)?,
            ),
        };

        let request = self
            .build_request(&endpoint, &body, context, family)
            .await?;
        let response = execute_request(
            &self.client,
            request,
            PROVIDER_NAMESPACE,
            &self.config.provider_key,
        )
        .await
        .map_err(map_reqwest_error)?;
        let status = response.status();
        if !status.is_success() {
            let body = response.text().await.map_err(map_reqwest_error)?;
            return Err(ProviderError::UpstreamHttp {
                status: status.as_u16(),
                body,
            });
        }

        let stream_id = format!("chatcmpl-{}", Uuid::new_v4().simple());
        let created = OffsetDateTime::now_utc().unix_timestamp();
        let model = context.model_key.clone();
        let upstream = response.bytes_stream();

        Ok(match family {
            PublisherFamily::Google => {
                normalize_google_stream(upstream, stream_id, created, model, usage)
            }
            PublisherFamily::Anthropic => normalize_anthropic_stream(
                upstream,
                stream_id,
                created,
                model,
                PROVIDER_NAMESPACE,
                ANTHROPIC_USAGE_SOURCE,
            ),
        })
    }

    async fn embeddings(
        &self,
        request: &CoreEmbeddingsRequest,
        context: &ProviderRequestContext,
    ) -> Result<Value, ProviderError> {
        let (family, publisher, model_id) = parse_upstream_model(&context.upstream_model)?;
        if family != PublisherFamily::Google {
            return Err(ProviderError::InvalidRequest(
                "vertex embeddings are only supported for google/* text embedding models"
                    .to_string(),
            ));
        }
        validate_vertex_embedding_model(model_id)?;

        let mapped = map_google_embedding_request(request, context, model_id)?;
        let endpoint = self.model_endpoint(publisher, model_id, vertex_embedding_method(model_id));
        let mut outputs: Vec<GoogleEmbeddingOutput> = Vec::with_capacity(mapped.input_count);
        for (body, expected) in mapped.bodies.iter().zip(&mapped.batch_sizes) {
            let request = self.build_request(&endpoint, body, context, family).await?;
            let response = match execute_request(
                &self.client,
                request,
                PROVIDER_NAMESPACE,
                &self.config.provider_key,
            )
            .await
            {
                Ok(response) => response,
                Err(error) => {
                    return Err(partial_google_embedding_failure(
                        map_reqwest_error(error),
                        &outputs,
                        false,
                    ));
                }
            };
            let status = response.status();
            let text = match response.text().await {
                Ok(text) => text,
                Err(error) => {
                    return Err(partial_google_embedding_failure(
                        map_reqwest_error(error),
                        &outputs,
                        true,
                    ));
                }
            };
            if !status.is_success() {
                return Err(partial_google_embedding_failure(
                    ProviderError::UpstreamHttp {
                        status: status.as_u16(),
                        body: text,
                    },
                    &outputs,
                    false,
                ));
            }

            let value: Value = match serde_json::from_str(&text) {
                Ok(value) => value,
                Err(error) => {
                    return Err(partial_google_embedding_failure(
                        ProviderError::Transport(format!(
                            "invalid JSON from vertex embeddings: {error}"
                        )),
                        &outputs,
                        true,
                    ));
                }
            };
            match extract_google_embedding_outputs(&value, outputs.len(), *expected, model_id) {
                Ok(batch) => outputs.extend(batch),
                Err(error) => return Err(partial_google_embedding_failure(error, &outputs, true)),
            }
        }

        normalize_google_embedding_outputs(outputs, context)
    }

    async fn responses(
        &self,
        _request: &CoreResponsesRequest,
        _context: &ProviderRequestContext,
    ) -> Result<Value, ProviderError> {
        Err(ProviderError::InvalidRequest(
            "vertex responses are not supported in this v1 runtime".to_string(),
        ))
    }

    async fn responses_stream(
        &self,
        _request: &CoreResponsesRequest,
        _context: &ProviderRequestContext,
    ) -> Result<ProviderStream, ProviderError> {
        Err(ProviderError::InvalidRequest(
            "vertex responses streaming is not supported in this v1 runtime".to_string(),
        ))
    }
}
