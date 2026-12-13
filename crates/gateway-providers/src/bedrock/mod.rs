use std::{collections::BTreeMap, sync::Arc, time::SystemTime};

use async_trait::async_trait;
use aws_config::{Region, default_provider::credentials::DefaultCredentialsChain};
use aws_credential_types::Credentials;
use aws_sigv4::{
    http_request::{SignableBody, SignableRequest, SigningSettings, sign},
    sign::v4,
};
use aws_smithy_runtime_api::client::identity::Identity;
use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64_STANDARD};
use gateway_core::{
    AwsBedrockApiStyle, AwsBedrockRouteCompatibility, CoreChatRequest, CoreEmbeddingsRequest,
    CoreResponsesRequest, ModelRoute, ProviderCapabilities, ProviderClient, ProviderError,
    ProviderRequestContext, ProviderStream, ServiceTier, ServiceTierApi, StreamUsageSignal,
    core_chat_request_to_openai, core_responses_request_to_openai,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tokio::sync::OnceCell;
use url::Url;

use crate::anthropic::{
    normalize_anthropic_messages_stream, normalize_count_tokens_response,
    retain_count_tokens_fields,
};
use crate::http::{
    TracedResponse, execute_json_request, execute_request, join_base_url, map_reqwest_error,
};
use crate::streaming::{normalize_openai_compat_responses_stream, normalize_openai_compat_stream};

#[derive(Debug, Clone)]
pub enum BedrockAuthConfig {
    DefaultChain,
    Bearer {
        token: String,
    },
    StaticCredentials {
        access_key_id: String,
        secret_access_key: String,
        session_token: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BedrockEndpointKind {
    BedrockRuntime,
    BedrockMantle,
}

impl BedrockEndpointKind {
    #[must_use]
    pub const fn signing_service_name(self) -> &'static str {
        match self {
            Self::BedrockRuntime => "bedrock",
            Self::BedrockMantle => "bedrock-mantle",
        }
    }

    #[must_use]
    pub const fn as_config_value(self) -> &'static str {
        match self {
            Self::BedrockRuntime => "bedrock_runtime",
            Self::BedrockMantle => "bedrock_mantle",
        }
    }
}

#[derive(Debug, Clone)]
pub struct BedrockProviderConfig {
    pub provider_key: String,
    pub region: String,
    pub endpoint_kind: BedrockEndpointKind,
    pub endpoint_url: String,
    pub auth: BedrockAuthConfig,
    pub default_headers: BTreeMap<String, String>,
    pub request_timeout_ms: u64,
}

impl BedrockProviderConfig {
    #[must_use]
    pub fn default_endpoint_url(endpoint_kind: BedrockEndpointKind, region: &str) -> String {
        match endpoint_kind {
            BedrockEndpointKind::BedrockRuntime => {
                format!("https://bedrock-runtime.{region}.amazonaws.com")
            }
            BedrockEndpointKind::BedrockMantle => {
                format!("https://bedrock-mantle.{region}.api.aws")
            }
        }
    }

    pub fn resolved_endpoint_url(
        endpoint_kind: BedrockEndpointKind,
        region: &str,
        endpoint_url: Option<&str>,
    ) -> Result<String, url::ParseError> {
        let url = match endpoint_url {
            Some(endpoint_url) => Url::parse(endpoint_url)?,
            None => Url::parse(&Self::default_endpoint_url(endpoint_kind, region))?,
        };

        Ok(url.to_string().trim_end_matches('/').to_string())
    }
}

#[derive(Clone)]
pub struct BedrockProvider {
    config: BedrockProviderConfig,
    client: reqwest::Client,
    default_credentials_chain:
        Arc<OnceCell<credentials::CachedCredentials<DefaultCredentialsChain>>>,
}

impl BedrockProvider {
    pub fn new(config: BedrockProviderConfig) -> Result<Self, ProviderError> {
        let _ = Url::parse(&config.endpoint_url).map_err(|error| {
            ProviderError::InvalidRequest(format!(
                "aws_bedrock provider `{}` endpoint_url is invalid: {error}",
                config.provider_key
            ))
        })?;
        let client = crate::http::provider_http_client(config.request_timeout_ms)?;

        Ok(Self {
            config,
            client,
            default_credentials_chain: Arc::new(OnceCell::new()),
        })
    }

    fn unsupported(method: &str) -> ProviderError {
        ProviderError::NotImplemented(format!(
            "aws_bedrock {method} execution is not implemented yet"
        ))
    }

    fn route_compatibility<'a>(
        &self,
        context: &'a ProviderRequestContext,
    ) -> Result<&'a AwsBedrockRouteCompatibility, ProviderError> {
        let compatibility = context.compatibility.aws_bedrock.as_ref().ok_or_else(|| {
            ProviderError::InvalidRequest(
                "aws_bedrock routes require compatibility.aws_bedrock.api_style".to_string(),
            )
        })?;
        self.validate_endpoint_api_style(compatibility.api_style)?;
        Ok(compatibility)
    }

    fn api_style(
        &self,
        context: &ProviderRequestContext,
    ) -> Result<AwsBedrockApiStyle, ProviderError> {
        Ok(self.route_compatibility(context)?.api_style)
    }

    fn validate_endpoint_api_style(
        &self,
        api_style: AwsBedrockApiStyle,
    ) -> Result<(), ProviderError> {
        let compatible = match self.config.endpoint_kind {
            BedrockEndpointKind::BedrockRuntime => api_style.is_runtime(),
            BedrockEndpointKind::BedrockMantle => api_style.is_mantle(),
        };
        if compatible {
            return Ok(());
        }

        Err(ProviderError::InvalidRequest(format!(
            "aws_bedrock api_style `{:?}` is not compatible with endpoint_kind `{}`",
            api_style,
            self.config.endpoint_kind.as_config_value()
        )))
    }

    fn openai_endpoint(
        &self,
        context: &ProviderRequestContext,
        endpoint_suffix: &str,
    ) -> Result<String, ProviderError> {
        let compatibility = self.route_compatibility(context)?;
        let base_path = compatibility
            .openai_base_path
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                ProviderError::InvalidRequest(
                    "aws_bedrock OpenAI-shaped api_style routes require compatibility.aws_bedrock.openai_base_path"
                        .to_string(),
                )
            })?;
        let base_url = join_base_url(&self.config.endpoint_url, base_path.trim_start_matches('/'))?;
        join_base_url(&base_url, endpoint_suffix)
    }

    fn converse_endpoint(&self, upstream_model: &str) -> String {
        self.bedrock_model_endpoint(upstream_model, "converse")
    }

    fn converse_stream_endpoint(&self, upstream_model: &str) -> String {
        self.bedrock_model_endpoint(upstream_model, "converse-stream")
    }

    fn bedrock_model_endpoint(&self, upstream_model: &str, operation: &str) -> String {
        let encoded_model_id = encode_bedrock_model_id(upstream_model);
        format!(
            "{}/model/{encoded_model_id}/{operation}",
            self.config.endpoint_url
        )
    }

    fn invoke_endpoint(&self, upstream_model: &str) -> String {
        self.bedrock_model_endpoint(upstream_model, "invoke")
    }

    async fn build_chat_request(
        &self,
        request: &CoreChatRequest,
        context: &ProviderRequestContext,
    ) -> Result<reqwest::Request, ProviderError> {
        let api_style = self.api_style(context)?;
        let (body, url, extra_headers) = match api_style {
            AwsBedrockApiStyle::RuntimeConverse => (
                map_chat_request_to_converse(request, context)?,
                self.converse_endpoint(&context.upstream_model),
                Vec::new(),
            ),
            AwsBedrockApiStyle::RuntimeAnthropicInvoke => (
                map_chat_request_to_anthropic_messages(
                    request,
                    context,
                    AnthropicMessagesTarget::RuntimeInvoke,
                )?,
                self.invoke_endpoint(&context.upstream_model),
                Vec::new(),
            ),
            AwsBedrockApiStyle::RuntimeOpenaiChat | AwsBedrockApiStyle::MantleOpenaiChat => (
                map_openai_chat_request(request, context, false)?,
                self.openai_endpoint(context, "chat/completions")?,
                Vec::new(),
            ),
            AwsBedrockApiStyle::MantleAnthropicMessages => (
                map_chat_request_to_anthropic_messages(
                    request,
                    context,
                    AnthropicMessagesTarget::MantleMessages,
                )?,
                join_base_url(&self.config.endpoint_url, "anthropic/v1/messages")?,
                vec![("anthropic-version", "2023-06-01")],
            ),
            AwsBedrockApiStyle::MantleOpenaiResponses => {
                return Err(ProviderError::InvalidRequest(
                    "aws_bedrock api_style `mantle_openai_responses` does not support Chat Completions"
                        .to_string(),
                ));
            }
        };

        self.build_json_request(
            url,
            body,
            context,
            "application/json",
            extra_headers,
            api_style,
        )
        .await
    }

    /// Builds a runtime `CountTokens` call that wraps the body the route would send.
    ///
    /// Invoke routes base64-encode their full InvokeModel body; Converse routes send
    /// the prompt-defining Converse fields. Other api styles have no count API.
    async fn build_count_tokens_request(
        &self,
        request: &CoreChatRequest,
        context: &ProviderRequestContext,
    ) -> Result<reqwest::Request, ProviderError> {
        let api_style = self.api_style(context)?;
        let input = match api_style {
            AwsBedrockApiStyle::RuntimeAnthropicInvoke => {
                let mut body = map_chat_request_to_anthropic_messages(
                    request,
                    context,
                    AnthropicMessagesTarget::RuntimeInvoke,
                )?;
                let betas = crate::anthropic::beta::take_request_betas(
                    &mut body,
                    context,
                    &self.config.default_headers,
                )?;
                if let Some(object) = body.as_object_mut() {
                    crate::anthropic::beta::put_body_betas(object, betas);
                }
                let body = serde_json::to_vec(&body).map_err(|error| {
                    ProviderError::InvalidRequest(format!(
                        "failed to serialize aws_bedrock request: {error}"
                    ))
                })?;
                json!({ "invokeModel": { "body": BASE64_STANDARD.encode(body) } })
            }
            AwsBedrockApiStyle::RuntimeConverse => {
                let body = retain_count_tokens_fields(
                    map_chat_request_to_converse(request, context)?,
                    &[
                        "messages",
                        "system",
                        "toolConfig",
                        "additionalModelRequestFields",
                    ],
                );
                json!({ "converse": body })
            }
            other => {
                return Err(ProviderError::NotImplemented(format!(
                    "aws_bedrock api_style `{other:?}` does not support token counting"
                )));
            }
        };
        self.build_json_request(
            self.bedrock_model_endpoint(
                count_tokens_model_id(&context.upstream_model),
                "count-tokens",
            ),
            json!({ "input": input }),
            context,
            "application/json",
            Vec::new(),
            api_style,
        )
        .await
    }

    async fn build_converse_stream_request(
        &self,
        request: &CoreChatRequest,
        context: &ProviderRequestContext,
    ) -> Result<reqwest::Request, ProviderError> {
        let api_style = self.api_style(context)?;
        if api_style != AwsBedrockApiStyle::RuntimeConverse {
            return Err(ProviderError::InvalidRequest(
                "aws_bedrock ConverseStream requires api_style `runtime_converse`".to_string(),
            ));
        }
        let mut stream_request = request.clone();
        stream_request.stream = true;
        let body = map_chat_request_to_converse(&stream_request, context)?;
        let url = self.converse_stream_endpoint(&context.upstream_model);

        self.build_json_request(
            url,
            body,
            context,
            "application/vnd.amazon.eventstream",
            Vec::new(),
            api_style,
        )
        .await
    }

    async fn build_chat_stream_request(
        &self,
        request: &CoreChatRequest,
        context: &ProviderRequestContext,
    ) -> Result<reqwest::Request, ProviderError> {
        let api_style = self.api_style(context)?;
        match api_style {
            AwsBedrockApiStyle::RuntimeConverse => {
                self.build_converse_stream_request(request, context).await
            }
            AwsBedrockApiStyle::RuntimeOpenaiChat | AwsBedrockApiStyle::MantleOpenaiChat => {
                self.build_json_request(
                    self.openai_endpoint(context, "chat/completions")?,
                    map_openai_chat_request(request, context, true)?,
                    context,
                    "text/event-stream",
                    Vec::new(),
                    api_style,
                )
                .await
            }
            AwsBedrockApiStyle::MantleAnthropicMessages => {
                let mut stream_request = request.clone();
                stream_request.stream = true;
                self.build_json_request(
                    join_base_url(&self.config.endpoint_url, "anthropic/v1/messages")?,
                    map_chat_request_to_anthropic_messages(
                        &stream_request,
                        context,
                        AnthropicMessagesTarget::MantleMessages,
                    )?,
                    context,
                    "text/event-stream",
                    vec![("anthropic-version", "2023-06-01")],
                    api_style,
                )
                .await
            }
            AwsBedrockApiStyle::RuntimeAnthropicInvoke => Err(ProviderError::InvalidRequest(
                "aws_bedrock api_style `runtime_anthropic_invoke` does not support streaming"
                    .to_string(),
            )),
            AwsBedrockApiStyle::MantleOpenaiResponses => Err(ProviderError::InvalidRequest(
                "aws_bedrock api_style `mantle_openai_responses` does not support Chat Completions streaming"
                    .to_string(),
            )),
        }
    }

    async fn build_responses_request(
        &self,
        request: &CoreResponsesRequest,
        context: &ProviderRequestContext,
        stream: bool,
    ) -> Result<reqwest::Request, ProviderError> {
        let api_style = self.api_style(context)?;
        if api_style != AwsBedrockApiStyle::MantleOpenaiResponses {
            return Err(ProviderError::InvalidRequest(format!(
                "aws_bedrock responses require api_style `mantle_openai_responses`, got `{:?}`",
                api_style
            )));
        }

        self.build_json_request(
            self.openai_endpoint(context, "responses")?,
            map_openai_responses_request(request, context, stream)?,
            context,
            if stream {
                "text/event-stream"
            } else {
                "application/json"
            },
            Vec::new(),
            api_style,
        )
        .await
    }

    #[tracing::instrument(name = "gateway.provider.prepare_request", skip_all)]
    async fn build_json_request(
        &self,
        url: String,
        mut body: Value,
        context: &ProviderRequestContext,
        accept: &'static str,
        mut extra_headers: Vec<(&'static str, &'static str)>,
        api_style: AwsBedrockApiStyle,
    ) -> Result<reqwest::Request, ProviderError> {
        let anthropic = matches!(
            api_style,
            AwsBedrockApiStyle::RuntimeAnthropicInvoke
                | AwsBedrockApiStyle::MantleAnthropicMessages
        );
        let mut betas = Vec::new();
        // CountTokens already contains the merged betas in its base64-encoded InvokeModel body.
        if anthropic && !url.ends_with("/count-tokens") {
            betas = crate::anthropic::beta::take_request_betas(
                &mut body,
                context,
                &self.config.default_headers,
            )?;
            if api_style == AwsBedrockApiStyle::RuntimeAnthropicInvoke
                && let Some(object) = body.as_object_mut()
            {
                crate::anthropic::beta::put_body_betas(object, std::mem::take(&mut betas));
            }
        }
        // Only generation runs on a service tier, so token counting sends none.
        if !url.ends_with("/count-tokens")
            && let Some(tier) = service_tier::apply_service_tier(&mut body, context, api_style)?
        {
            extra_headers.push((service_tier::SERVICE_TIER_HEADER, tier));
        }
        let body = serde_json::to_vec(&body).map_err(|error| {
            ProviderError::InvalidRequest(format!(
                "failed to serialize aws_bedrock request: {error}"
            ))
        })?;
        let mut request = self.client.post(url).body(body);
        request = request.header("content-type", "application/json");
        request = request.header("accept", accept);

        for (name, value) in &self.config.default_headers {
            if anthropic && name.eq_ignore_ascii_case("anthropic-beta") {
                continue;
            }
            request = request.header(name, value);
        }

        if api_style == AwsBedrockApiStyle::MantleAnthropicMessages {
            request = crate::anthropic::native::request_headers(
                request,
                context,
                &self.config.default_headers,
            );
        }
        for (name, value) in &context.extra_headers {
            if anthropic && name.eq_ignore_ascii_case("anthropic-beta") {
                continue;
            }
            if let Some(value) = value.as_str() {
                request = request.header(name, value);
            }
        }

        if !betas.is_empty() {
            request = request.header("anthropic-beta", betas.join(","));
        }

        request = request.header("x-request-id", &context.request_id);

        let mut request = request.build().map_err(map_reqwest_error)?;
        for (name, value) in extra_headers {
            // Platform-pinned headers replace every caller/default value, not append.
            request.headers_mut().insert(
                reqwest::header::HeaderName::from_static(name),
                reqwest::header::HeaderValue::from_static(value),
            );
        }

        self.apply_auth(request, api_style).await
    }

    #[tracing::instrument(name = "gateway.provider.credentials", skip_all)]
    async fn apply_auth(
        &self,
        mut request: reqwest::Request,
        api_style: AwsBedrockApiStyle,
    ) -> Result<reqwest::Request, ProviderError> {
        match &self.config.auth {
            BedrockAuthConfig::Bearer { token } => {
                request.headers_mut().remove(reqwest::header::AUTHORIZATION);
                request.headers_mut().remove("x-api-key");
                if api_style == AwsBedrockApiStyle::MantleAnthropicMessages {
                    let auth_value =
                        reqwest::header::HeaderValue::from_str(token).map_err(|error| {
                            ProviderError::InvalidRequest(format!(
                                "aws_bedrock api key cannot be used as a header: {error}"
                            ))
                        })?;
                    request.headers_mut().insert("x-api-key", auth_value);
                } else {
                    let auth_value =
                        reqwest::header::HeaderValue::from_str(&format!("Bearer {token}"))
                            .map_err(|error| {
                                ProviderError::InvalidRequest(format!(
                                    "aws_bedrock bearer token cannot be used as a header: {error}"
                                ))
                            })?;
                    request
                        .headers_mut()
                        .insert(reqwest::header::AUTHORIZATION, auth_value);
                }
                Ok(request)
            }
            BedrockAuthConfig::DefaultChain => {
                let provider = self.default_credentials_provider().await;
                let credentials = provider
                    .credentials()
                    .await
                    .map_err(|error| ProviderError::Transport(error.to_string()))?;
                self.sign_request(request, credentials)
            }
            BedrockAuthConfig::StaticCredentials {
                access_key_id,
                secret_access_key,
                session_token,
            } => self.sign_request(
                request,
                Credentials::new(
                    access_key_id,
                    secret_access_key,
                    session_token.clone(),
                    None,
                    "oceans-llm-static-bedrock-credentials",
                ),
            ),
        }
    }

    async fn default_credentials_provider(
        &self,
    ) -> &credentials::CachedCredentials<DefaultCredentialsChain> {
        self.default_credentials_chain
            .get_or_init(|| async {
                let provider = DefaultCredentialsChain::builder()
                    .region(Region::new(self.config.region.clone()))
                    .build()
                    .await;
                credentials::CachedCredentials::new(provider)
            })
            .await
    }

    fn sign_request(
        &self,
        mut request: reqwest::Request,
        credentials: Credentials,
    ) -> Result<reqwest::Request, ProviderError> {
        request.headers_mut().remove(reqwest::header::AUTHORIZATION);
        request.headers_mut().remove("x-api-key");
        request.headers_mut().remove("x-amz-date");
        request.headers_mut().remove("x-amz-security-token");

        // Keep the diagnostic request ID, but do not sign it. Intermediaries can
        // replace this header, which would invalidate an otherwise valid SigV4
        // signature before the request reaches Bedrock.
        let request_id = request.headers_mut().remove("x-request-id");

        let method = request.method().as_str().to_string();
        let uri = request.url().as_str().to_string();
        let body = request
            .body()
            .and_then(reqwest::Body::as_bytes)
            .ok_or_else(|| {
                ProviderError::InvalidRequest(
                    "aws_bedrock SigV4 signing requires an in-memory request body".to_string(),
                )
            })?
            .to_vec();

        let headers = request
            .headers()
            .iter()
            .map(|(name, value)| {
                value
                    .to_str()
                    .map(|value| (name.as_str(), value))
                    .map_err(|error| {
                        ProviderError::InvalidRequest(format!(
                            "aws_bedrock request header `{name}` cannot be signed: {error}"
                        ))
                    })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let identity: Identity = credentials.into();
        let signing_params = v4::SigningParams::builder()
            .identity(&identity)
            .region(&self.config.region)
            .name(self.config.endpoint_kind.signing_service_name())
            .time(SystemTime::now())
            .settings(SigningSettings::default())
            .build()
            .map_err(|error| {
                ProviderError::Transport(format!(
                    "failed to build aws_bedrock SigV4 signing parameters: {error}"
                ))
            })?
            .into();
        let signable_request = SignableRequest::new(
            method.as_str(),
            uri.as_str(),
            headers.iter().copied(),
            SignableBody::Bytes(&body),
        )
        .map_err(|error| {
            ProviderError::Transport(format!(
                "failed to construct aws_bedrock SigV4 canonical request: {error}"
            ))
        })?;

        let (signing_instructions, _signature) = sign(signable_request, &signing_params)
            .map_err(|error| {
                ProviderError::Transport(format!("failed to sign aws_bedrock request: {error}"))
            })?
            .into_parts();
        for header in signing_instructions.headers() {
            let value = reqwest::header::HeaderValue::from_str(header.1).map_err(|error| {
                ProviderError::Transport(format!(
                    "aws_bedrock SigV4 signer produced invalid header `{}`: {error}",
                    header.0
                ))
            })?;
            request.headers_mut().insert(
                reqwest::header::HeaderName::from_bytes(header.0.as_bytes()).map_err(|error| {
                    ProviderError::Transport(format!(
                        "aws_bedrock SigV4 signer produced invalid header name `{}`: {error}",
                        header.0
                    ))
                })?,
                value,
            );
        }

        if let Some(request_id) = request_id {
            request.headers_mut().insert("x-request-id", request_id);
        }

        Ok(request)
    }

    async fn execute_stream_request(
        &self,
        request: reqwest::Request,
    ) -> Result<TracedResponse, ProviderError> {
        let response = execute_request(
            &self.client,
            request,
            "aws_bedrock",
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

        Ok(response)
    }
}

/// Geographic prefixes of cross-Region inference profile IDs.
const INFERENCE_PROFILE_PREFIXES: &[&str] = &[
    "us.", "us-gov.", "eu.", "apac.", "jp.", "au.", "ca.", "global.",
];

/// `CountTokens` accepts foundation model IDs only, so a cross-Region inference
/// profile such as `us.anthropic.claude-sonnet-4-6`, or its
/// `arn:...:inference-profile/us.anthropic.claude-sonnet-4-6` ARN, is counted
/// against `anthropic.claude-sonnet-4-6`. Other ARNs pass through unchanged:
/// application inference profile IDs are opaque, so they cannot be mapped to
/// a foundation model without calling Bedrock.
fn count_tokens_model_id(upstream_model: &str) -> &str {
    let profile_id = if upstream_model.starts_with("arn:") {
        // arn:partition:service:region:account:resource. The resource may
        // itself contain `:`, as in `...-v1:0`, so split at most five times.
        match upstream_model
            .splitn(6, ':')
            .nth(5)
            .and_then(|resource| resource.strip_prefix("inference-profile/"))
        {
            Some(profile_id) => profile_id,
            None => return upstream_model,
        }
    } else {
        upstream_model
    };
    INFERENCE_PROFILE_PREFIXES
        .iter()
        .find_map(|prefix| profile_id.strip_prefix(prefix))
        .unwrap_or(upstream_model)
}

#[async_trait]
impl ProviderClient for BedrockProvider {
    fn supports_native_messages(&self, context: &ProviderRequestContext) -> bool {
        matches!(
            self.api_style(context),
            Ok(AwsBedrockApiStyle::RuntimeAnthropicInvoke
                | AwsBedrockApiStyle::MantleAnthropicMessages)
        )
    }

    async fn messages(
        &self,
        request: &CoreChatRequest,
        context: &ProviderRequestContext,
    ) -> Result<gateway_core::NativeMessagesResponse<Value>, ProviderError> {
        let request = self.build_chat_request(request, context).await?;
        let response = crate::anthropic::native::execute_request(
            &self.client,
            request,
            "aws_bedrock",
            &self.config.provider_key,
        )
        .await?;
        let served_tier = service_tier::invoke_served_tier(response.headers());
        let mut native = crate::anthropic::native::json_response(response).await?;
        service_tier::report_native_served_tier(&mut native.body, served_tier);
        Ok(native)
    }

    async fn messages_stream(
        &self,
        request: &CoreChatRequest,
        context: &ProviderRequestContext,
    ) -> Result<gateway_core::NativeMessagesResponse<ProviderStream>, ProviderError> {
        let request = self.build_chat_stream_request(request, context).await?;
        let response = crate::anthropic::native::execute_request(
            &self.client,
            request,
            "aws_bedrock",
            &self.config.provider_key,
        )
        .await?;
        Ok(crate::anthropic::native::stream_response(response))
    }

    fn provider_key(&self) -> &str {
        &self.config.provider_key
    }

    fn provider_type(&self) -> &str {
        "aws_bedrock"
    }

    fn service_tiers(&self, route: &ModelRoute, _api: ServiceTierApi) -> &'static [ServiceTier] {
        bedrock_service_tiers(&route.compatibility)
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            chat_completions: true,
            responses: true,
            stream: true,
            embeddings: false,
            images: false,
            decisions: false,
            tools: true,
            vision: true,
            json_schema: true,
            developer_role: true,
        }
    }

    async fn chat_completions(
        &self,
        request: &CoreChatRequest,
        context: &ProviderRequestContext,
    ) -> Result<Value, ProviderError> {
        let api_style = self.api_style(context)?;
        let request = self.build_chat_request(request, context).await?;
        let response = execute_request(
            &self.client,
            request,
            "aws_bedrock",
            &self.config.provider_key,
        )
        .await
        .map_err(map_reqwest_error)?;
        let status = response.status();
        let invoke_tier = service_tier::invoke_served_tier(response.headers());
        let text = response.text().await.map_err(map_reqwest_error)?;

        if !status.is_success() {
            return Err(ProviderError::UpstreamHttp {
                status: status.as_u16(),
                body: text,
            });
        }

        let value: Value = serde_json::from_str(&text).map_err(|error| {
            ProviderError::Transport(format!("invalid JSON from aws_bedrock chat: {error}"))
        })?;
        match api_style {
            AwsBedrockApiStyle::RuntimeConverse => normalize_converse_response(&value, context),
            AwsBedrockApiStyle::RuntimeAnthropicInvoke
            | AwsBedrockApiStyle::MantleAnthropicMessages => {
                let mut completion =
                    normalize_anthropic_messages_response(&value, context, "aws_bedrock");
                crate::service_tier::report_served_tier(&mut completion, invoke_tier);
                Ok(completion)
            }
            AwsBedrockApiStyle::RuntimeOpenaiChat | AwsBedrockApiStyle::MantleOpenaiChat => {
                Ok(value)
            }
            AwsBedrockApiStyle::MantleOpenaiResponses => Err(ProviderError::InvalidRequest(
                "aws_bedrock api_style `mantle_openai_responses` does not support Chat Completions"
                    .to_string(),
            )),
        }
    }

    async fn count_tokens(
        &self,
        request: &CoreChatRequest,
        context: &ProviderRequestContext,
    ) -> Result<Value, ProviderError> {
        let request = self.build_count_tokens_request(request, context).await?;
        let value = execute_json_request(
            &self.client,
            request,
            "aws_bedrock",
            &self.config.provider_key,
        )
        .await?;
        normalize_count_tokens_response(&value, "inputTokens", "aws_bedrock")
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
        let api_style = self.api_style(context)?;
        let request = self.build_chat_stream_request(request, context).await?;
        let response = self.execute_stream_request(request).await?;

        match api_style {
            AwsBedrockApiStyle::RuntimeConverse => Ok(normalize_bedrock_converse_stream(
                response.bytes_stream(),
                context.clone(),
                usage,
            )),
            AwsBedrockApiStyle::RuntimeOpenaiChat | AwsBedrockApiStyle::MantleOpenaiChat => {
                Ok(normalize_openai_compat_stream(response.bytes_stream()))
            }
            AwsBedrockApiStyle::MantleAnthropicMessages => Ok(normalize_anthropic_messages_stream(
                response.bytes_stream(),
                context.clone(),
                "aws_bedrock",
            )),
            AwsBedrockApiStyle::RuntimeAnthropicInvoke
            | AwsBedrockApiStyle::MantleOpenaiResponses => {
                Err(ProviderError::InvalidRequest(format!(
                    "aws_bedrock api_style `{:?}` does not support Chat Completions streaming",
                    api_style
                )))
            }
        }
    }

    async fn embeddings(
        &self,
        _request: &CoreEmbeddingsRequest,
        _context: &ProviderRequestContext,
    ) -> Result<Value, ProviderError> {
        Err(Self::unsupported("embeddings"))
    }

    async fn responses(
        &self,
        request: &CoreResponsesRequest,
        context: &ProviderRequestContext,
    ) -> Result<Value, ProviderError> {
        let request = self
            .build_responses_request(request, context, false)
            .await?;
        let response = execute_request(
            &self.client,
            request,
            "aws_bedrock",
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

        serde_json::from_str(&text).map_err(|error| {
            ProviderError::Transport(format!("invalid JSON from aws_bedrock responses: {error}"))
        })
    }

    async fn responses_stream(
        &self,
        request: &CoreResponsesRequest,
        context: &ProviderRequestContext,
    ) -> Result<ProviderStream, ProviderError> {
        let request = self.build_responses_request(request, context, true).await?;
        let response = self.execute_stream_request(request).await?;

        Ok(normalize_openai_compat_responses_stream(
            response.bytes_stream(),
        ))
    }
}

fn encode_bedrock_model_id(model_id: &str) -> String {
    let encoded: String = url::form_urlencoded::byte_serialize(model_id.as_bytes())
        .collect::<String>()
        .replace('+', "%20");
    if model_id.starts_with("arn:") {
        encoded.replace("%3A", ":").replace("%2F", "/")
    } else {
        encoded
    }
}

mod converse_replay;
mod converse_stream;
mod credentials;
mod eventstream;
mod request;
mod response;
mod service_tier;

use converse_stream::normalize_bedrock_converse_stream;
use request::*;
pub(crate) use request::{
    AnthropicMessagesTarget, map_chat_request_to_anthropic_messages, merge_object_overrides,
};
pub(crate) use response::normalize_anthropic_messages_response;
use response::*;
pub(crate) use service_tier::bedrock_service_tiers;

#[cfg(test)]
mod tests;
