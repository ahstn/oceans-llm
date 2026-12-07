use std::path::PathBuf;

use async_trait::async_trait;
use gateway_core::{
    AdminApiKeyRepository, AdminIdentityRepository, AgentSessionAnalysisRepository,
    ApiKeyRepository, AttributionRepository, AuditLogRepository, AuthMode, BatchRepository,
    BudgetAlertRepository, BudgetRecord, BudgetRepository, GlobalRole, GuardrailDecisionRepository,
    IdentityRepository, IdentityUserRecord, McpAccessRepository, McpAggregateSessionRepository,
    McpOauthStateRecord, McpRegistryRepository, McpTokenOverheadRepository,
    McpToolInvocationRepository, McpUpstreamCredentialRepository, MembershipRole, ModelRepository,
    OauthLoginStateRecord, OauthProviderRecord, OidcLoginStateRecord, OidcProviderRecord,
    PasswordInvitationRecord, PricingCatalogRepository, ProviderRepository,
    ProviderUserCredentialRepository, RateLimitRepository, RequestLogRepository, RequestTag,
    ReviewAgentRepository, RoutingRepository, SeedApiKey, SeedHumanBudgetDefaults, SeedModel,
    SeedOauthProvider, SeedOidcProvider, SeedProvider, SeedServiceAccount, SeedTeam, SeedUser,
    StoreError, StoreHealth, TeamMembershipRecord, TeamRecord, UserOauthAuthRecord,
    UserOidcAuthRecord, UserPasswordAuthRecord, UserRecord, UserSessionRecord, UserStatus,
};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{LibsqlStore, PostgresStore};

// Split plan: keep `GatewayStore` as the composed facade used by callers, then
// move domain-specific admin and identity operations into narrower repository
// traits as those areas receive substantive changes.
#[derive(Debug, Clone)]
pub enum StoreConnectionOptions {
    Libsql { path: PathBuf },
    Postgres { url: String, max_connections: u32 },
}

impl StoreConnectionOptions {
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Libsql { .. } => "libsql",
            Self::Postgres { .. } => "postgres",
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[async_trait]
pub trait GatewayStore:
    ApiKeyRepository
    + AdminApiKeyRepository
    + AuditLogRepository
    + BatchRepository
    + ModelRepository
    + RoutingRepository
    + ProviderRepository
    + ProviderUserCredentialRepository
    + IdentityRepository
    + BudgetRepository
    + BudgetAlertRepository
    + RequestLogRepository
    + GuardrailDecisionRepository
    + ReviewAgentRepository
    + McpRegistryRepository
    + McpAccessRepository
    + McpAggregateSessionRepository
    + McpUpstreamCredentialRepository
    + McpTokenOverheadRepository
    + McpToolInvocationRepository
    + PricingCatalogRepository
    + AgentSessionAnalysisRepository
    + AttributionRepository
    + RateLimitRepository
    + StoreHealth
    + Send
    + Sync
{
    async fn has_platform_admin(&self) -> Result<bool, StoreError>;
    async fn upsert_bootstrap_admin_user(
        &self,
        name: &str,
        email: &str,
        must_change_password: bool,
    ) -> Result<UserRecord, StoreError>;
    async fn list_identity_users(&self) -> Result<Vec<IdentityUserRecord>, StoreError>;
    async fn get_identity_user(
        &self,
        user_id: Uuid,
    ) -> Result<Option<IdentityUserRecord>, StoreError>;
    async fn list_active_teams(&self) -> Result<Vec<TeamRecord>, StoreError>;
    async fn list_teams(&self) -> Result<Vec<TeamRecord>, StoreError>;
    async fn list_active_service_accounts(
        &self,
    ) -> Result<Vec<gateway_core::ServiceAccountRecord>, StoreError>;
    async fn list_service_accounts(
        &self,
    ) -> Result<Vec<gateway_core::ServiceAccountRecord>, StoreError>;
    async fn create_service_account(
        &self,
        team_id: Uuid,
        service_account_key: &str,
        service_account_name: &str,
        created_at: OffsetDateTime,
    ) -> Result<gateway_core::ServiceAccountRecord, StoreError>;
    async fn create_service_account_with_tags(
        &self,
        team_id: Uuid,
        service_account_key: &str,
        service_account_name: &str,
        tags: &[RequestTag],
        created_at: OffsetDateTime,
    ) -> Result<gateway_core::ServiceAccountRecord, StoreError>;
    async fn update_service_account_name(
        &self,
        service_account_id: Uuid,
        service_account_name: &str,
        updated_at: OffsetDateTime,
    ) -> Result<(), StoreError>;
    async fn update_service_account_tags(
        &self,
        service_account_id: Uuid,
        tags: &[RequestTag],
        updated_at: OffsetDateTime,
    ) -> Result<(), StoreError>;
    async fn update_service_account_profile(
        &self,
        service_account_id: Uuid,
        service_account_name: &str,
        tags: &[RequestTag],
        updated_at: OffsetDateTime,
    ) -> Result<Option<gateway_core::ServiceAccountRecord>, StoreError>;
    async fn disable_service_account(
        &self,
        service_account_id: Uuid,
        disabled_at: OffsetDateTime,
    ) -> Result<Option<gateway_core::ServiceAccountRecord>, StoreError>;
    async fn list_enabled_oidc_providers(&self) -> Result<Vec<OidcProviderRecord>, StoreError>;
    async fn get_enabled_oidc_provider_by_key(
        &self,
        provider_key: &str,
    ) -> Result<Option<OidcProviderRecord>, StoreError>;
    async fn create_oidc_login_state(&self, state: &OidcLoginStateRecord)
    -> Result<(), StoreError>;
    async fn consume_oidc_login_state(
        &self,
        state_hash: &str,
        consumed_at: OffsetDateTime,
    ) -> Result<Option<OidcLoginStateRecord>, StoreError>;
    async fn list_enabled_oauth_providers(&self) -> Result<Vec<OauthProviderRecord>, StoreError>;
    async fn get_enabled_oauth_provider_by_key(
        &self,
        provider_key: &str,
    ) -> Result<Option<OauthProviderRecord>, StoreError>;
    async fn create_oauth_login_state(
        &self,
        state: &OauthLoginStateRecord,
    ) -> Result<(), StoreError>;
    async fn consume_oauth_login_state(
        &self,
        state_hash: &str,
        consumed_at: OffsetDateTime,
    ) -> Result<Option<OauthLoginStateRecord>, StoreError>;
    async fn create_mcp_oauth_state(&self, state: &McpOauthStateRecord) -> Result<(), StoreError>;
    /// Like [`Self::create_mcp_oauth_state`], but only while the server still
    /// matches `expected_server`, checked under the lock a settings change
    /// takes. A change that lands first refuses the state; one that lands
    /// after it deletes the state, so the flow cannot finish either way.
    async fn create_mcp_oauth_state_guarded(
        &self,
        state: &McpOauthStateRecord,
        expected_server: &gateway_core::McpServerOwnershipGuard,
    ) -> Result<(), StoreError>;
    /// Atomically consumes an unexpired, unused state for its initiating user and provider.
    async fn consume_mcp_oauth_state(
        &self,
        state_hash: &str,
        user_id: Uuid,
        provider_key: &str,
        consumed_at: OffsetDateTime,
    ) -> Result<Option<McpOauthStateRecord>, StoreError>;
    /// Whether the state row still exists, consumed or not. A change to the
    /// server's auth settings deletes its states, so a callback checks this
    /// after reloading the server.
    async fn mcp_oauth_state_exists(&self, state_hash: &str) -> Result<bool, StoreError>;
    async fn get_user_by_email_normalized(
        &self,
        email_normalized: &str,
    ) -> Result<Option<UserRecord>, StoreError>;
    async fn get_team_by_key(&self, team_key: &str) -> Result<Option<TeamRecord>, StoreError>;
    async fn create_team(&self, team_key: &str, team_name: &str) -> Result<TeamRecord, StoreError>;
    async fn update_team_name(
        &self,
        team_id: Uuid,
        team_name: &str,
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError>;
    async fn update_team_tags(
        &self,
        team_id: Uuid,
        tags: &[RequestTag],
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError>;
    async fn create_identity_user(
        &self,
        name: &str,
        email: &str,
        email_normalized: &str,
        global_role: GlobalRole,
        auth_mode: AuthMode,
        status: UserStatus,
    ) -> Result<UserRecord, StoreError>;
    async fn update_identity_user(
        &self,
        user_id: Uuid,
        global_role: GlobalRole,
        auth_mode: AuthMode,
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError>;
    async fn update_user_tags(
        &self,
        user_id: Uuid,
        tags: &[RequestTag],
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError>;
    async fn deactivate_identity_user(
        &self,
        user_id: Uuid,
        updated_at: OffsetDateTime,
    ) -> Result<UserStatus, StoreError>;
    async fn assign_team_membership(
        &self,
        user_id: Uuid,
        team_id: Uuid,
        role: MembershipRole,
    ) -> Result<(), StoreError>;
    async fn remove_team_membership(
        &self,
        team_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<MembershipRole>, StoreError>;
    async fn transfer_team_membership(
        &self,
        user_id: Uuid,
        from_team_id: Uuid,
        to_team_id: Uuid,
        role: MembershipRole,
        updated_at: OffsetDateTime,
    ) -> Result<MembershipRole, StoreError>;
    async fn get_user_password_auth(
        &self,
        user_id: Uuid,
    ) -> Result<Option<UserPasswordAuthRecord>, StoreError>;
    async fn list_team_memberships(
        &self,
        team_id: Uuid,
    ) -> Result<Vec<TeamMembershipRecord>, StoreError>;
    async fn update_team_membership_role(
        &self,
        team_id: Uuid,
        user_id: Uuid,
        role: MembershipRole,
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError>;
    async fn find_active_password_invitation_for_user(
        &self,
        user_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Option<PasswordInvitationRecord>, StoreError>;
    async fn revoke_password_invitations_for_user(
        &self,
        user_id: Uuid,
        revoked_at: OffsetDateTime,
    ) -> Result<bool, StoreError>;
    async fn create_password_invitation(
        &self,
        invitation_id: Uuid,
        user_id: Uuid,
        token_hash: &str,
        expires_at: OffsetDateTime,
        created_at: OffsetDateTime,
    ) -> Result<PasswordInvitationRecord, StoreError>;
    async fn get_password_invitation(
        &self,
        invitation_id: Uuid,
    ) -> Result<Option<PasswordInvitationRecord>, StoreError>;
    /// In one transaction, claims an unused, unrevoked invitation, stores the
    /// user's password and activates them. `false` means another request already
    /// used the invitation or it was revoked, and nothing is written.
    async fn redeem_password_invitation(
        &self,
        invitation_id: Uuid,
        user_id: Uuid,
        password_hash: &str,
        redeemed_at: OffsetDateTime,
    ) -> Result<bool, StoreError>;
    async fn store_user_password(
        &self,
        user_id: Uuid,
        password_hash: &str,
        updated_at: OffsetDateTime,
    ) -> Result<(), StoreError>;
    /// Sets the status. `false` when the user already had it, so nothing was written.
    async fn update_user_status(
        &self,
        user_id: Uuid,
        status: UserStatus,
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError>;
    /// Moves the user from `from` to `to`. `false` means the user was not in
    /// `from`, for example because a concurrent request already moved them.
    async fn transition_user_status(
        &self,
        user_id: Uuid,
        from: UserStatus,
        to: UserStatus,
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError>;
    async fn update_user_must_change_password(
        &self,
        user_id: Uuid,
        must_change_password: bool,
        updated_at: OffsetDateTime,
    ) -> Result<(), StoreError>;
    async fn create_user_session(
        &self,
        session_id: Uuid,
        user_id: Uuid,
        token_hash: &str,
        expires_at: OffsetDateTime,
        created_at: OffsetDateTime,
    ) -> Result<UserSessionRecord, StoreError>;
    async fn get_user_session(
        &self,
        session_id: Uuid,
    ) -> Result<Option<UserSessionRecord>, StoreError>;
    async fn touch_user_session(
        &self,
        session_id: Uuid,
        last_seen_at: OffsetDateTime,
    ) -> Result<(), StoreError>;
    async fn revoke_user_sessions(
        &self,
        user_id: Uuid,
        revoked_at: OffsetDateTime,
    ) -> Result<(), StoreError>;
    async fn revoke_user_session(
        &self,
        session_id: Uuid,
        revoked_at: OffsetDateTime,
    ) -> Result<bool, StoreError>;
    async fn get_user_oidc_auth(
        &self,
        oidc_provider_id: &str,
        subject: &str,
    ) -> Result<Option<UserOidcAuthRecord>, StoreError>;
    async fn get_user_oidc_auth_by_user(
        &self,
        user_id: Uuid,
        oidc_provider_id: &str,
    ) -> Result<Option<UserOidcAuthRecord>, StoreError>;
    async fn create_user_oidc_auth(
        &self,
        user_id: Uuid,
        oidc_provider_id: &str,
        subject: &str,
        email_claim: Option<&str>,
        created_at: OffsetDateTime,
    ) -> Result<(), StoreError>;
    async fn set_user_oidc_link(
        &self,
        user_id: Uuid,
        oidc_provider_id: &str,
        created_at: OffsetDateTime,
    ) -> Result<bool, StoreError>;
    async fn clear_user_oidc_link(&self, user_id: Uuid) -> Result<bool, StoreError>;
    async fn get_user_oauth_auth(
        &self,
        oauth_provider_id: &str,
        subject: &str,
    ) -> Result<Option<UserOauthAuthRecord>, StoreError>;
    async fn get_user_oauth_auth_by_user(
        &self,
        user_id: Uuid,
        oauth_provider_id: &str,
    ) -> Result<Option<UserOauthAuthRecord>, StoreError>;
    async fn create_user_oauth_auth(
        &self,
        user_id: Uuid,
        oauth_provider_id: &str,
        subject: &str,
        email_claim: Option<&str>,
        created_at: OffsetDateTime,
    ) -> Result<(), StoreError>;
    async fn set_user_oauth_link(
        &self,
        user_id: Uuid,
        oauth_provider_id: &str,
        created_at: OffsetDateTime,
    ) -> Result<bool, StoreError>;
    async fn clear_user_oauth_link(&self, user_id: Uuid) -> Result<bool, StoreError>;
    async fn delete_user_password_auth(&self, user_id: Uuid) -> Result<bool, StoreError>;
    async fn delete_user_oidc_auth(
        &self,
        user_id: Uuid,
        oidc_provider_id: &str,
    ) -> Result<bool, StoreError>;
    async fn delete_user_oauth_auth(
        &self,
        user_id: Uuid,
        oauth_provider_id: &str,
    ) -> Result<bool, StoreError>;
    async fn find_invited_oidc_user(
        &self,
        email_normalized: &str,
        oidc_provider_id: &str,
    ) -> Result<Option<UserRecord>, StoreError>;
    async fn find_invited_oauth_user(
        &self,
        email_normalized: &str,
        oauth_provider_id: &str,
    ) -> Result<Option<UserRecord>, StoreError>;
    async fn seed_update_identity_user_profile(
        &self,
        user_id: Uuid,
        name: &str,
        email: &str,
        email_normalized: &str,
        request_logging_enabled: bool,
        updated_at: OffsetDateTime,
    ) -> Result<(), StoreError>;
    async fn list_budget_contacts(&self) -> Result<Vec<gateway_core::BudgetContact>, StoreError>;
    async fn seed_from_inputs(
        &self,
        providers: &[SeedProvider],
        models: &[SeedModel],
        api_keys: &[SeedApiKey],
        service_accounts: &[SeedServiceAccount],
        oidc_providers: &[SeedOidcProvider],
        oauth_providers: &[SeedOauthProvider],
        teams: &[SeedTeam],
        users: &[SeedUser],
    ) -> Result<(), StoreError>;
    async fn seed_from_inputs_with_user_budget_default(
        &self,
        providers: &[SeedProvider],
        models: &[SeedModel],
        api_keys: &[SeedApiKey],
        service_accounts: &[SeedServiceAccount],
        oidc_providers: &[SeedOidcProvider],
        oauth_providers: &[SeedOauthProvider],
        teams: &[SeedTeam],
        users: &[SeedUser],
        default_user_budget: Option<&gateway_core::SeedBudget>,
    ) -> Result<(), StoreError>;
    async fn reconcile_human_budget_defaults(
        &self,
        defaults: &SeedHumanBudgetDefaults,
        updated_at: OffsetDateTime,
    ) -> Result<(), StoreError>;
    async fn apply_human_budget_defaults_for_user(
        &self,
        defaults: &SeedHumanBudgetDefaults,
        user_id: Uuid,
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError>;
}

#[derive(Clone)]
pub enum AnyStore {
    Libsql(LibsqlStore),
    Postgres(PostgresStore),
}

impl AnyStore {
    pub async fn connect(options: &StoreConnectionOptions) -> anyhow::Result<Self> {
        match options {
            StoreConnectionOptions::Libsql { path } => {
                let path = path.to_str().ok_or_else(|| {
                    anyhow::anyhow!(
                        "libsql database path must be valid utf-8: {}",
                        path.display()
                    )
                })?;
                Ok(Self::Libsql(LibsqlStore::new_local(path).await?))
            }
            StoreConnectionOptions::Postgres {
                url,
                max_connections,
            } => Ok(Self::Postgres(
                PostgresStore::connect(url, *max_connections).await?,
            )),
        }
    }

    pub async fn list_users_by_ids(
        &self,
        user_ids: &[Uuid],
    ) -> Result<Vec<UserRecord>, StoreError> {
        match self {
            Self::Libsql(store) => store.list_users_by_ids(user_ids).await,
            Self::Postgres(store) => store.list_users_by_ids(user_ids).await,
        }
    }

    pub async fn list_service_accounts_by_ids(
        &self,
        service_account_ids: &[Uuid],
    ) -> Result<Vec<gateway_core::ServiceAccountRecord>, StoreError> {
        match self {
            Self::Libsql(store) => {
                store
                    .list_service_accounts_by_ids(service_account_ids)
                    .await
            }
            Self::Postgres(store) => {
                store
                    .list_service_accounts_by_ids(service_account_ids)
                    .await
            }
        }
    }

    pub async fn refresh_observability_rollups(
        &self,
        now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        match self {
            Self::Libsql(store) => store.refresh_observability_rollups(now).await,
            Self::Postgres(store) => store.refresh_observability_rollups(now).await,
        }
    }

    pub async fn reset_observability_rollups(&self) -> Result<(), StoreError> {
        match self {
            Self::Libsql(store) => store.reset_observability_rollups().await,
            Self::Postgres(store) => store.reset_observability_rollups().await,
        }
    }
}

macro_rules! dispatch_store {
    ($self:expr, $method:ident ( $($arg:expr),* )) => {
        match $self {
            Self::Libsql(store) => store.$method($($arg),*).await,
            Self::Postgres(store) => store.$method($($arg),*).await,
        }
    };
}

#[async_trait]
impl StoreHealth for AnyStore {
    async fn ping(&self) -> Result<(), StoreError> {
        dispatch_store!(self, ping())
    }
}

#[async_trait]
impl ApiKeyRepository for AnyStore {
    async fn get_api_key_by_public_id(
        &self,
        public_id: &str,
    ) -> Result<Option<gateway_core::ApiKeyRecord>, StoreError> {
        dispatch_store!(self, get_api_key_by_public_id(public_id))
    }

    async fn touch_api_key_last_used(&self, api_key_id: Uuid) -> Result<(), StoreError> {
        dispatch_store!(self, touch_api_key_last_used(api_key_id))
    }

    async fn get_service_account_by_id(
        &self,
        service_account_id: Uuid,
    ) -> Result<Option<gateway_core::ServiceAccountRecord>, StoreError> {
        dispatch_store!(self, get_service_account_by_id(service_account_id))
    }
}

#[async_trait]
impl AdminApiKeyRepository for AnyStore {
    async fn list_api_keys(&self) -> Result<Vec<gateway_core::ApiKeyRecord>, StoreError> {
        dispatch_store!(self, list_api_keys())
    }

    async fn list_api_keys_for_user_scope(
        &self,
        user_id: Uuid,
        team_id: Option<Uuid>,
    ) -> Result<Vec<gateway_core::ApiKeyRecord>, StoreError> {
        dispatch_store!(self, list_api_keys_for_user_scope(user_id, team_id))
    }

    async fn get_api_key_by_id(
        &self,
        api_key_id: Uuid,
    ) -> Result<Option<gateway_core::ApiKeyRecord>, StoreError> {
        dispatch_store!(self, get_api_key_by_id(api_key_id))
    }

    async fn list_api_keys_by_ids(
        &self,
        api_key_ids: &[Uuid],
    ) -> Result<Vec<gateway_core::ApiKeyRecord>, StoreError> {
        dispatch_store!(self, list_api_keys_by_ids(api_key_ids))
    }

    async fn create_api_key(
        &self,
        api_key: &gateway_core::NewApiKeyRecord,
    ) -> Result<gateway_core::ApiKeyRecord, StoreError> {
        dispatch_store!(self, create_api_key(api_key))
    }

    async fn get_api_key_secret_material(
        &self,
        api_key_id: Uuid,
    ) -> Result<Option<gateway_core::ApiKeySecretMaterialRecord>, StoreError> {
        dispatch_store!(self, get_api_key_secret_material(api_key_id))
    }

    async fn upsert_api_key_secret_material(
        &self,
        material: &gateway_core::ApiKeySecretMaterialRecord,
    ) -> Result<(), StoreError> {
        dispatch_store!(self, upsert_api_key_secret_material(material))
    }

    async fn touch_api_key_secret_material_retrieved(
        &self,
        api_key_id: Uuid,
        retrieved_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        dispatch_store!(
            self,
            touch_api_key_secret_material_retrieved(api_key_id, retrieved_at)
        )
    }

    async fn replace_api_key_model_access(
        &self,
        api_key_id: Uuid,
        model_grant_mode: gateway_core::ApiKeyModelGrantMode,
        model_ids: &[Uuid],
    ) -> Result<Option<gateway_core::ApiKeyModelAccess>, StoreError> {
        dispatch_store!(
            self,
            replace_api_key_model_access(api_key_id, model_grant_mode, model_ids)
        )
    }

    async fn replace_api_key_access(
        &self,
        api_key_id: Uuid,
        access: &gateway_core::ApiKeyAccess,
    ) -> Result<Option<gateway_core::ApiKeyAccess>, StoreError> {
        dispatch_store!(self, replace_api_key_access(api_key_id, access))
    }

    async fn revoke_api_key(
        &self,
        api_key_id: Uuid,
        revoked_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        dispatch_store!(self, revoke_api_key(api_key_id, revoked_at))
    }
}

#[async_trait]
impl ModelRepository for AnyStore {
    async fn list_models(&self) -> Result<Vec<gateway_core::GatewayModel>, StoreError> {
        dispatch_store!(self, list_models())
    }

    async fn list_models_by_keys(
        &self,
        model_keys: &[String],
    ) -> Result<Vec<gateway_core::GatewayModel>, StoreError> {
        dispatch_store!(self, list_models_by_keys(model_keys))
    }

    async fn get_model_by_key(
        &self,
        model_key: &str,
    ) -> Result<Option<gateway_core::GatewayModel>, StoreError> {
        dispatch_store!(self, get_model_by_key(model_key))
    }

    async fn list_models_for_api_key(
        &self,
        api_key_id: Uuid,
    ) -> Result<Vec<gateway_core::GatewayModel>, StoreError> {
        dispatch_store!(self, list_models_for_api_key(api_key_id))
    }

    async fn list_models_for_api_keys(
        &self,
        api_key_ids: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, Vec<gateway_core::GatewayModel>>, StoreError> {
        dispatch_store!(self, list_models_for_api_keys(api_key_ids))
    }

    async fn list_model_allowlists_for_models(
        &self,
        model_ids: &[Uuid],
    ) -> Result<
        std::collections::HashMap<Uuid, gateway_core::domain::ModelAllowlistPolicy>,
        StoreError,
    > {
        dispatch_store!(self, list_model_allowlists_for_models(model_ids))
    }

    async fn list_routes_for_model(
        &self,
        model_id: Uuid,
    ) -> Result<Vec<gateway_core::ModelRoute>, StoreError> {
        dispatch_store!(self, list_routes_for_model(model_id))
    }

    async fn list_routes_for_models(
        &self,
        model_ids: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, Vec<gateway_core::ModelRoute>>, StoreError> {
        dispatch_store!(self, list_routes_for_models(model_ids))
    }
}

#[async_trait]
impl ProviderRepository for AnyStore {
    async fn get_provider_by_key(
        &self,
        provider_key: &str,
    ) -> Result<Option<gateway_core::ProviderConnection>, StoreError> {
        dispatch_store!(self, get_provider_by_key(provider_key))
    }

    async fn list_providers_by_keys(
        &self,
        provider_keys: &[String],
    ) -> Result<std::collections::HashMap<String, gateway_core::ProviderConnection>, StoreError>
    {
        dispatch_store!(self, list_providers_by_keys(provider_keys))
    }
}

#[async_trait]
impl IdentityRepository for AnyStore {
    async fn get_user_by_id(&self, user_id: Uuid) -> Result<Option<UserRecord>, StoreError> {
        dispatch_store!(self, get_user_by_id(user_id))
    }

    async fn get_team_by_id(&self, team_id: Uuid) -> Result<Option<TeamRecord>, StoreError> {
        dispatch_store!(self, get_team_by_id(team_id))
    }

    async fn get_service_account_by_id(
        &self,
        service_account_id: Uuid,
    ) -> Result<Option<gateway_core::ServiceAccountRecord>, StoreError> {
        dispatch_store!(self, get_service_account_by_id(service_account_id))
    }

    async fn get_team_membership_for_user(
        &self,
        user_id: Uuid,
    ) -> Result<Option<TeamMembershipRecord>, StoreError> {
        dispatch_store!(self, get_team_membership_for_user(user_id))
    }

    async fn list_allowed_model_keys_for_user(
        &self,
        user_id: Uuid,
    ) -> Result<Vec<String>, StoreError> {
        dispatch_store!(self, list_allowed_model_keys_for_user(user_id))
    }

    async fn list_allowed_model_keys_for_team(
        &self,
        team_id: Uuid,
    ) -> Result<Vec<String>, StoreError> {
        dispatch_store!(self, list_allowed_model_keys_for_team(team_id))
    }

    async fn list_allowed_model_keys_for_service_account(
        &self,
        service_account_id: Uuid,
    ) -> Result<Vec<String>, StoreError> {
        dispatch_store!(
            self,
            list_allowed_model_keys_for_service_account(service_account_id)
        )
    }

    async fn list_team_memberships(
        &self,
        team_id: Uuid,
    ) -> Result<Vec<TeamMembershipRecord>, StoreError> {
        dispatch_store!(self, list_team_memberships(team_id))
    }
}

#[async_trait]
impl AdminIdentityRepository for AnyStore {
    async fn list_identity_users(&self) -> Result<Vec<IdentityUserRecord>, StoreError> {
        dispatch_store!(self, list_identity_users())
    }

    async fn get_identity_user(
        &self,
        user_id: Uuid,
    ) -> Result<Option<IdentityUserRecord>, StoreError> {
        dispatch_store!(self, get_identity_user(user_id))
    }

    async fn list_active_teams(&self) -> Result<Vec<TeamRecord>, StoreError> {
        dispatch_store!(self, list_active_teams())
    }

    async fn list_teams(&self) -> Result<Vec<TeamRecord>, StoreError> {
        dispatch_store!(self, list_teams())
    }

    async fn list_teams_by_ids(&self, team_ids: &[Uuid]) -> Result<Vec<TeamRecord>, StoreError> {
        dispatch_store!(self, list_teams_by_ids(team_ids))
    }

    async fn list_active_service_accounts(
        &self,
    ) -> Result<Vec<gateway_core::ServiceAccountRecord>, StoreError> {
        dispatch_store!(self, list_active_service_accounts())
    }

    async fn list_active_service_accounts_for_team(
        &self,
        team_id: Uuid,
    ) -> Result<Vec<gateway_core::ServiceAccountRecord>, StoreError> {
        dispatch_store!(self, list_active_service_accounts_for_team(team_id))
    }

    async fn list_service_accounts(
        &self,
    ) -> Result<Vec<gateway_core::ServiceAccountRecord>, StoreError> {
        dispatch_store!(self, list_service_accounts())
    }
}

#[async_trait]
impl BudgetRepository for AnyStore {
    async fn get_budget_states_by_scope_keys(
        &self,
        scope_keys: &[String],
    ) -> Result<Vec<BudgetRecord>, StoreError> {
        dispatch_store!(self, get_budget_states_by_scope_keys(scope_keys))
    }

    async fn upsert_active_budgets_with_source_guard(
        &self,
        upserts: &[gateway_core::BudgetUpsert<'_>],
        updated_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        dispatch_store!(
            self,
            upsert_active_budgets_with_source_guard(upserts, updated_at)
        )
    }

    async fn deactivate_budgets_by_source(
        &self,
        budgets: &[&BudgetRecord],
        updated_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        dispatch_store!(self, deactivate_budgets_by_source(budgets, updated_at))
    }

    async fn sum_usage_cost_by_budget_scope(
        &self,
        windows: &[gateway_core::BudgetScopeWindow<'_>],
    ) -> Result<std::collections::HashMap<String, gateway_core::Money9>, StoreError> {
        dispatch_store!(self, sum_usage_cost_by_budget_scope(windows))
    }

    async fn get_active_budget_by_scope(
        &self,
        scope: &gateway_core::BudgetScope,
    ) -> Result<Option<gateway_core::BudgetRecord>, StoreError> {
        dispatch_store!(self, get_active_budget_by_scope(scope))
    }

    async fn get_latest_budget_by_scope(
        &self,
        scope: &gateway_core::BudgetScope,
    ) -> Result<Option<gateway_core::BudgetRecord>, StoreError> {
        dispatch_store!(self, get_latest_budget_by_scope(scope))
    }

    async fn list_active_budgets(
        &self,
        scope_kind: Option<gateway_core::BudgetScopeKind>,
    ) -> Result<Vec<gateway_core::BudgetRecord>, StoreError> {
        dispatch_store!(self, list_active_budgets(scope_kind))
    }

    async fn upsert_active_budget(
        &self,
        scope: &gateway_core::BudgetScope,
        settings: &gateway_core::BudgetSettings,
        updated_at: OffsetDateTime,
    ) -> Result<gateway_core::BudgetRecord, StoreError> {
        dispatch_store!(self, upsert_active_budget(scope, settings, updated_at))
    }

    async fn set_manual_budget(
        &self,
        scope: &gateway_core::BudgetScope,
        settings: &gateway_core::BudgetSettings,
        updated_at: OffsetDateTime,
    ) -> Result<gateway_core::ManualBudgetSave, StoreError> {
        dispatch_store!(self, set_manual_budget(scope, settings, updated_at))
    }

    async fn upsert_active_budget_with_source(
        &self,
        scope: &gateway_core::BudgetScope,
        settings: &gateway_core::BudgetSettings,
        source: &gateway_core::BudgetSource,
        updated_at: OffsetDateTime,
    ) -> Result<gateway_core::BudgetRecord, StoreError> {
        dispatch_store!(
            self,
            upsert_active_budget_with_source(scope, settings, source, updated_at)
        )
    }

    async fn upsert_active_budget_with_source_guard(
        &self,
        scope: &gateway_core::BudgetScope,
        settings: &gateway_core::BudgetSettings,
        source: &gateway_core::BudgetSource,
        expected_current_source: Option<&gateway_core::BudgetSource>,
        updated_at: OffsetDateTime,
    ) -> Result<Option<gateway_core::BudgetRecord>, StoreError> {
        dispatch_store!(
            self,
            upsert_active_budget_with_source_guard(
                scope,
                settings,
                source,
                expected_current_source,
                updated_at
            )
        )
    }

    async fn deactivate_active_budget(
        &self,
        scope: &gateway_core::BudgetScope,
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        dispatch_store!(self, deactivate_active_budget(scope, updated_at))
    }

    async fn deactivate_active_budget_returning(
        &self,
        scope: &gateway_core::BudgetScope,
        updated_at: OffsetDateTime,
    ) -> Result<Option<gateway_core::BudgetRecord>, StoreError> {
        dispatch_store!(self, deactivate_active_budget_returning(scope, updated_at))
    }

    async fn deactivate_active_budget_by_source(
        &self,
        scope: &gateway_core::BudgetScope,
        source: &gateway_core::BudgetSource,
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        dispatch_store!(
            self,
            deactivate_active_budget_by_source(scope, source, updated_at)
        )
    }

    async fn get_active_budget_increase(
        &self,
        budget_id: uuid::Uuid,
        at: OffsetDateTime,
    ) -> Result<Option<gateway_core::BudgetIncreaseRecord>, StoreError> {
        dispatch_store!(self, get_active_budget_increase(budget_id, at))
    }

    async fn list_active_budget_increases(
        &self,
        at: OffsetDateTime,
    ) -> Result<Vec<gateway_core::BudgetIncreaseRecord>, StoreError> {
        dispatch_store!(self, list_active_budget_increases(at))
    }

    async fn create_budget_increase(
        &self,
        increase: &gateway_core::BudgetIncreaseRecord,
        basis: &gateway_core::BudgetIncreaseBasis,
    ) -> Result<(), StoreError> {
        dispatch_store!(self, create_budget_increase(increase, basis))
    }

    async fn get_usage_ledger_by_request_and_scope(
        &self,
        request_id: &str,
        ownership_scope_key: &str,
    ) -> Result<Option<gateway_core::UsageLedgerRecord>, StoreError> {
        dispatch_store!(
            self,
            get_usage_ledger_by_request_and_scope(request_id, ownership_scope_key)
        )
    }

    async fn get_usage_ledgers_by_request_ids_and_scope(
        &self,
        request_ids: &[String],
        ownership_scope_key: &str,
    ) -> Result<Vec<gateway_core::UsageLedgerRecord>, StoreError> {
        dispatch_store!(
            self,
            get_usage_ledgers_by_request_ids_and_scope(request_ids, ownership_scope_key)
        )
    }

    async fn get_request_log_usage_by_request_ids(
        &self,
        request_ids: &[String],
    ) -> Result<Vec<gateway_core::UsageLedgerRecord>, StoreError> {
        dispatch_store!(self, get_request_log_usage_by_request_ids(request_ids))
    }

    async fn sum_usage_cost_for_budget_scope_in_window(
        &self,
        scope: &gateway_core::BudgetScope,
        window_start: OffsetDateTime,
        window_end: OffsetDateTime,
    ) -> Result<gateway_core::Money9, StoreError> {
        dispatch_store!(
            self,
            sum_usage_cost_for_budget_scope_in_window(scope, window_start, window_end)
        )
    }

    async fn count_active_api_keys_for_service_account(
        &self,
        service_account_id: Uuid,
    ) -> Result<u64, StoreError> {
        dispatch_store!(
            self,
            count_active_api_keys_for_service_account(service_account_id)
        )
    }

    async fn list_usage_daily_aggregates(
        &self,
        window_start: OffsetDateTime,
        window_end: OffsetDateTime,
        owner_kind: Option<gateway_core::ApiKeyOwnerKind>,
        owner_user_id: Option<Uuid>,
    ) -> Result<Vec<gateway_core::SpendDailyAggregateRecord>, StoreError> {
        dispatch_store!(
            self,
            list_usage_daily_aggregates(window_start, window_end, owner_kind, owner_user_id)
        )
    }

    async fn list_usage_owner_aggregates(
        &self,
        window_start: OffsetDateTime,
        window_end: OffsetDateTime,
        owner_kind: Option<gateway_core::ApiKeyOwnerKind>,
        owner_user_id: Option<Uuid>,
    ) -> Result<Vec<gateway_core::SpendOwnerAggregateRecord>, StoreError> {
        dispatch_store!(
            self,
            list_usage_owner_aggregates(window_start, window_end, owner_kind, owner_user_id)
        )
    }

    async fn list_usage_model_aggregates(
        &self,
        window_start: OffsetDateTime,
        window_end: OffsetDateTime,
        owner_kind: Option<gateway_core::ApiKeyOwnerKind>,
        owner_user_id: Option<Uuid>,
    ) -> Result<Vec<gateway_core::SpendModelAggregateRecord>, StoreError> {
        dispatch_store!(
            self,
            list_usage_model_aggregates(window_start, window_end, owner_kind, owner_user_id)
        )
    }

    async fn list_usage_owner_token_daily_aggregates(
        &self,
        window_start: OffsetDateTime,
        window_end: OffsetDateTime,
        owner_kind: Option<gateway_core::ApiKeyOwnerKind>,
        owner_user_id: Option<Uuid>,
    ) -> Result<Vec<gateway_core::SpendOwnerTokenDailyRecord>, StoreError> {
        dispatch_store!(
            self,
            list_usage_owner_token_daily_aggregates(
                window_start,
                window_end,
                owner_kind,
                owner_user_id
            )
        )
    }

    async fn list_usage_model_token_daily_aggregates(
        &self,
        window_start: OffsetDateTime,
        window_end: OffsetDateTime,
        owner_kind: Option<gateway_core::ApiKeyOwnerKind>,
        owner_user_id: Option<Uuid>,
    ) -> Result<Vec<gateway_core::SpendModelTokenDailyRecord>, StoreError> {
        dispatch_store!(
            self,
            list_usage_model_token_daily_aggregates(
                window_start,
                window_end,
                owner_kind,
                owner_user_id
            )
        )
    }

    async fn get_cache_usage_aggregate(
        &self,
        window_start: OffsetDateTime,
        window_end: OffsetDateTime,
        owner_kind: Option<gateway_core::ApiKeyOwnerKind>,
        owner_user_id: Option<Uuid>,
    ) -> Result<gateway_core::CacheUsageAggregateRecord, StoreError> {
        dispatch_store!(
            self,
            get_cache_usage_aggregate(window_start, window_end, owner_kind, owner_user_id)
        )
    }

    async fn list_focus_export_aggregates(
        &self,
        window_start: OffsetDateTime,
        window_end: OffsetDateTime,
        owner_kind: Option<gateway_core::ApiKeyOwnerKind>,
        owner_user_id: Option<Uuid>,
    ) -> Result<Vec<gateway_core::FocusExportAggregateRecord>, StoreError> {
        dispatch_store!(
            self,
            list_focus_export_aggregates(window_start, window_end, owner_kind, owner_user_id)
        )
    }

    async fn get_focus_export_diagnostics(
        &self,
        window_start: OffsetDateTime,
        window_end: OffsetDateTime,
        owner_kind: Option<gateway_core::ApiKeyOwnerKind>,
        owner_user_id: Option<Uuid>,
    ) -> Result<gateway_core::FocusExportDiagnosticsRecord, StoreError> {
        dispatch_store!(
            self,
            get_focus_export_diagnostics(window_start, window_end, owner_kind, owner_user_id)
        )
    }

    async fn list_usage_user_leaderboard(
        &self,
        window_start: OffsetDateTime,
        window_end: OffsetDateTime,
        limit: u32,
    ) -> Result<Vec<gateway_core::UsageLeaderboardUserRecord>, StoreError> {
        dispatch_store!(
            self,
            list_usage_user_leaderboard(window_start, window_end, limit)
        )
    }

    async fn list_usage_user_bucket_aggregates(
        &self,
        window_start: OffsetDateTime,
        window_end: OffsetDateTime,
        bucket_hours: u8,
        user_ids: &[Uuid],
    ) -> Result<Vec<gateway_core::UsageLeaderboardBucketRecord>, StoreError> {
        dispatch_store!(
            self,
            list_usage_user_bucket_aggregates(window_start, window_end, bucket_hours, user_ids)
        )
    }

    async fn insert_usage_ledger_if_absent(
        &self,
        event: &gateway_core::UsageLedgerRecord,
    ) -> Result<bool, StoreError> {
        dispatch_store!(self, insert_usage_ledger_if_absent(event))
    }

    async fn delete_usage_ledger_events_by_request_ids(
        &self,
        request_ids: &[String],
    ) -> Result<u64, StoreError> {
        dispatch_store!(self, delete_usage_ledger_events_by_request_ids(request_ids))
    }
}

#[async_trait]
impl BudgetAlertRepository for AnyStore {
    async fn create_budget_alert_with_deliveries(
        &self,
        alert: &gateway_core::BudgetAlertRecord,
        deliveries: &[gateway_core::BudgetAlertDeliveryRecord],
    ) -> Result<bool, StoreError> {
        dispatch_store!(self, create_budget_alert_with_deliveries(alert, deliveries))
    }

    async fn list_budget_alert_history(
        &self,
        query: &gateway_core::BudgetAlertHistoryQuery,
    ) -> Result<gateway_core::BudgetAlertHistoryPage, StoreError> {
        dispatch_store!(self, list_budget_alert_history(query))
    }

    async fn claim_pending_budget_alert_delivery_tasks(
        &self,
        limit: u32,
        claimed_at: OffsetDateTime,
    ) -> Result<Vec<gateway_core::BudgetAlertDispatchTask>, StoreError> {
        dispatch_store!(
            self,
            claim_pending_budget_alert_delivery_tasks(limit, claimed_at)
        )
    }

    async fn mark_budget_alert_delivery_sent(
        &self,
        delivery_id: Uuid,
        provider_message_id: Option<&str>,
        sent_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        dispatch_store!(
            self,
            mark_budget_alert_delivery_sent(delivery_id, provider_message_id, sent_at)
        )
    }

    async fn mark_budget_alert_delivery_failed(
        &self,
        delivery_id: Uuid,
        failure_reason: &str,
        failed_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        dispatch_store!(
            self,
            mark_budget_alert_delivery_failed(delivery_id, failure_reason, failed_at)
        )
    }
}

#[async_trait]
impl RequestLogRepository for AnyStore {
    async fn insert_request_log(
        &self,
        log: &gateway_core::RequestLogRecord,
        payload: Option<&gateway_core::RequestLogPayloadRecord>,
    ) -> Result<(), StoreError> {
        dispatch_store!(self, insert_request_log(log, payload))
    }

    async fn insert_request_log_with_attempts(
        &self,
        log: &gateway_core::RequestLogRecord,
        payload: Option<&gateway_core::RequestLogPayloadRecord>,
        attempts: &[gateway_core::RequestAttemptRecord],
    ) -> Result<(), StoreError> {
        dispatch_store!(
            self,
            insert_request_log_with_attempts(log, payload, attempts)
        )
    }

    async fn list_request_logs(
        &self,
        query: &gateway_core::RequestLogQuery,
    ) -> Result<gateway_core::RequestLogPage, StoreError> {
        dispatch_store!(self, list_request_logs(query))
    }

    async fn get_request_log_detail(
        &self,
        request_log_id: Uuid,
    ) -> Result<gateway_core::RequestLogDetail, StoreError> {
        dispatch_store!(self, get_request_log_detail(request_log_id))
    }

    async fn list_harness_usage_leaders(
        &self,
        window_start: OffsetDateTime,
        window_end: OffsetDateTime,
        limit: u32,
    ) -> Result<Vec<gateway_core::HarnessUsageLeaderRecord>, StoreError> {
        dispatch_store!(
            self,
            list_harness_usage_leaders(window_start, window_end, limit)
        )
    }

    async fn list_harness_usage_bucket_aggregates(
        &self,
        window_start: OffsetDateTime,
        window_end: OffsetDateTime,
        bucket_hours: u8,
        agent_harness_keys: &[String],
    ) -> Result<Vec<gateway_core::HarnessUsageBucketRecord>, StoreError> {
        dispatch_store!(
            self,
            list_harness_usage_bucket_aggregates(
                window_start,
                window_end,
                bucket_hours,
                agent_harness_keys
            )
        )
    }

    async fn list_user_harness_daily_usage(
        &self,
        window_start: OffsetDateTime,
        window_end: OffsetDateTime,
        user_id: Uuid,
    ) -> Result<Vec<gateway_core::HarnessUsageDailyRecord>, StoreError> {
        dispatch_store!(
            self,
            list_user_harness_daily_usage(window_start, window_end, user_id)
        )
    }

    async fn purge_request_logs_older_than(
        &self,
        cutoff: time::OffsetDateTime,
        dry_run: bool,
    ) -> Result<gateway_core::RequestLogPurgeResult, StoreError> {
        dispatch_store!(self, purge_request_logs_older_than(cutoff, dry_run))
    }

    async fn delete_request_logs_by_request_ids(
        &self,
        request_ids: &[String],
    ) -> Result<u64, StoreError> {
        dispatch_store!(self, delete_request_logs_by_request_ids(request_ids))
    }
}

#[async_trait]
impl gateway_core::RequestAttemptRepository for AnyStore {
    async fn list_request_log_attempts(
        &self,
        request_log_id: Uuid,
    ) -> Result<Vec<gateway_core::RequestAttemptRecord>, StoreError> {
        dispatch_store!(self, list_request_log_attempts(request_log_id))
    }
}

#[async_trait]
impl gateway_core::McpToolInvocationRepository for AnyStore {
    async fn insert_mcp_tool_invocation(
        &self,
        invocation: &gateway_core::McpToolInvocationRecord,
        payload: Option<&gateway_core::McpToolInvocationPayloadRecord>,
    ) -> Result<(), StoreError> {
        dispatch_store!(self, insert_mcp_tool_invocation(invocation, payload))
    }

    async fn list_mcp_tool_invocations(
        &self,
        query: &gateway_core::McpToolInvocationQuery,
    ) -> Result<gateway_core::McpToolInvocationPage, StoreError> {
        dispatch_store!(self, list_mcp_tool_invocations(query))
    }

    async fn list_mcp_tool_invocations_by_request_ids(
        &self,
        query: &gateway_core::McpToolInvocationBatchQuery<'_>,
    ) -> Result<Vec<gateway_core::McpToolInvocationRecord>, StoreError> {
        dispatch_store!(self, list_mcp_tool_invocations_by_request_ids(query))
    }

    async fn get_mcp_tool_invocation_detail(
        &self,
        mcp_tool_invocation_id: Uuid,
    ) -> Result<gateway_core::McpToolInvocationDetail, StoreError> {
        dispatch_store!(self, get_mcp_tool_invocation_detail(mcp_tool_invocation_id))
    }
}

#[async_trait]
impl PricingCatalogRepository for AnyStore {
    async fn get_pricing_catalog_cache(
        &self,
        catalog_key: &str,
    ) -> Result<Option<gateway_core::PricingCatalogCacheRecord>, StoreError> {
        dispatch_store!(self, get_pricing_catalog_cache(catalog_key))
    }

    async fn compare_and_swap_pricing_catalog_cache(
        &self,
        cache: &gateway_core::PricingCatalogCacheRecord,
        expected_fetched_at: Option<OffsetDateTime>,
    ) -> Result<bool, StoreError> {
        dispatch_store!(
            self,
            compare_and_swap_pricing_catalog_cache(cache, expected_fetched_at)
        )
    }

    async fn list_active_model_pricing(
        &self,
    ) -> Result<Vec<gateway_core::ModelPricingRecord>, StoreError> {
        dispatch_store!(self, list_active_model_pricing())
    }

    async fn insert_model_pricing(
        &self,
        record: &gateway_core::ModelPricingRecord,
    ) -> Result<(), StoreError> {
        dispatch_store!(self, insert_model_pricing(record))
    }

    async fn close_model_pricing(
        &self,
        model_pricing_id: Uuid,
        effective_end_at: OffsetDateTime,
        updated_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        dispatch_store!(
            self,
            close_model_pricing(model_pricing_id, effective_end_at, updated_at)
        )
    }

    async fn apply_model_pricing_sync(
        &self,
        changes: &gateway_core::ModelPricingSyncChanges,
        effective_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        dispatch_store!(self, apply_model_pricing_sync(changes, effective_at))
    }

    async fn resolve_model_pricing_at(
        &self,
        pricing_provider_id: &str,
        pricing_model_id: &str,
        occurred_at: OffsetDateTime,
    ) -> Result<Option<gateway_core::ModelPricingRecord>, StoreError> {
        dispatch_store!(
            self,
            resolve_model_pricing_at(pricing_provider_id, pricing_model_id, occurred_at)
        )
    }

    async fn resolve_model_pricing_with_fallback_at(
        &self,
        pricing_provider_id: &str,
        pricing_model_id: &str,
        fallback_model_id: &str,
        occurred_at: OffsetDateTime,
    ) -> Result<Option<gateway_core::ModelPricingRecord>, StoreError> {
        dispatch_store!(
            self,
            resolve_model_pricing_with_fallback_at(
                pricing_provider_id,
                pricing_model_id,
                fallback_model_id,
                occurred_at
            )
        )
    }
}

#[async_trait]
impl GatewayStore for AnyStore {
    async fn has_platform_admin(&self) -> Result<bool, StoreError> {
        dispatch_store!(self, has_platform_admin())
    }

    async fn upsert_bootstrap_admin_user(
        &self,
        name: &str,
        email: &str,
        must_change_password: bool,
    ) -> Result<UserRecord, StoreError> {
        dispatch_store!(
            self,
            upsert_bootstrap_admin_user(name, email, must_change_password)
        )
    }

    async fn list_identity_users(&self) -> Result<Vec<IdentityUserRecord>, StoreError> {
        dispatch_store!(self, list_identity_users())
    }

    async fn get_identity_user(
        &self,
        user_id: Uuid,
    ) -> Result<Option<IdentityUserRecord>, StoreError> {
        dispatch_store!(self, get_identity_user(user_id))
    }

    async fn list_active_teams(&self) -> Result<Vec<TeamRecord>, StoreError> {
        dispatch_store!(self, list_active_teams())
    }

    async fn list_teams(&self) -> Result<Vec<TeamRecord>, StoreError> {
        dispatch_store!(self, list_teams())
    }

    async fn list_active_service_accounts(
        &self,
    ) -> Result<Vec<gateway_core::ServiceAccountRecord>, StoreError> {
        dispatch_store!(self, list_active_service_accounts())
    }

    async fn list_service_accounts(
        &self,
    ) -> Result<Vec<gateway_core::ServiceAccountRecord>, StoreError> {
        dispatch_store!(self, list_service_accounts())
    }

    async fn list_enabled_oidc_providers(&self) -> Result<Vec<OidcProviderRecord>, StoreError> {
        dispatch_store!(self, list_enabled_oidc_providers())
    }

    async fn get_enabled_oidc_provider_by_key(
        &self,
        provider_key: &str,
    ) -> Result<Option<OidcProviderRecord>, StoreError> {
        dispatch_store!(self, get_enabled_oidc_provider_by_key(provider_key))
    }

    async fn create_oidc_login_state(
        &self,
        state: &OidcLoginStateRecord,
    ) -> Result<(), StoreError> {
        dispatch_store!(self, create_oidc_login_state(state))
    }

    async fn consume_oidc_login_state(
        &self,
        state_hash: &str,
        consumed_at: OffsetDateTime,
    ) -> Result<Option<OidcLoginStateRecord>, StoreError> {
        dispatch_store!(self, consume_oidc_login_state(state_hash, consumed_at))
    }

    async fn list_enabled_oauth_providers(&self) -> Result<Vec<OauthProviderRecord>, StoreError> {
        dispatch_store!(self, list_enabled_oauth_providers())
    }

    async fn get_enabled_oauth_provider_by_key(
        &self,
        provider_key: &str,
    ) -> Result<Option<OauthProviderRecord>, StoreError> {
        dispatch_store!(self, get_enabled_oauth_provider_by_key(provider_key))
    }

    async fn create_oauth_login_state(
        &self,
        state: &OauthLoginStateRecord,
    ) -> Result<(), StoreError> {
        dispatch_store!(self, create_oauth_login_state(state))
    }

    async fn consume_oauth_login_state(
        &self,
        state_hash: &str,
        consumed_at: OffsetDateTime,
    ) -> Result<Option<OauthLoginStateRecord>, StoreError> {
        dispatch_store!(self, consume_oauth_login_state(state_hash, consumed_at))
    }

    async fn create_mcp_oauth_state(&self, state: &McpOauthStateRecord) -> Result<(), StoreError> {
        dispatch_store!(self, create_mcp_oauth_state(state))
    }

    async fn create_mcp_oauth_state_guarded(
        &self,
        state: &McpOauthStateRecord,
        expected_server: &gateway_core::McpServerOwnershipGuard,
    ) -> Result<(), StoreError> {
        dispatch_store!(self, create_mcp_oauth_state_guarded(state, expected_server))
    }

    async fn consume_mcp_oauth_state(
        &self,
        state_hash: &str,
        user_id: Uuid,
        provider_key: &str,
        consumed_at: OffsetDateTime,
    ) -> Result<Option<McpOauthStateRecord>, StoreError> {
        dispatch_store!(
            self,
            consume_mcp_oauth_state(state_hash, user_id, provider_key, consumed_at)
        )
    }

    async fn mcp_oauth_state_exists(&self, state_hash: &str) -> Result<bool, StoreError> {
        dispatch_store!(self, mcp_oauth_state_exists(state_hash))
    }

    async fn get_user_by_email_normalized(
        &self,
        email_normalized: &str,
    ) -> Result<Option<UserRecord>, StoreError> {
        dispatch_store!(self, get_user_by_email_normalized(email_normalized))
    }

    async fn get_team_by_key(&self, team_key: &str) -> Result<Option<TeamRecord>, StoreError> {
        dispatch_store!(self, get_team_by_key(team_key))
    }

    async fn create_team(&self, team_key: &str, team_name: &str) -> Result<TeamRecord, StoreError> {
        dispatch_store!(self, create_team(team_key, team_name))
    }

    async fn update_team_name(
        &self,
        team_id: Uuid,
        team_name: &str,
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        dispatch_store!(self, update_team_name(team_id, team_name, updated_at))
    }

    async fn update_team_tags(
        &self,
        team_id: Uuid,
        tags: &[RequestTag],
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        dispatch_store!(self, update_team_tags(team_id, tags, updated_at))
    }

    async fn create_service_account(
        &self,
        team_id: Uuid,
        service_account_key: &str,
        service_account_name: &str,
        created_at: OffsetDateTime,
    ) -> Result<gateway_core::ServiceAccountRecord, StoreError> {
        dispatch_store!(
            self,
            create_service_account(
                team_id,
                service_account_key,
                service_account_name,
                created_at
            )
        )
    }

    async fn create_service_account_with_tags(
        &self,
        team_id: Uuid,
        service_account_key: &str,
        service_account_name: &str,
        tags: &[RequestTag],
        created_at: OffsetDateTime,
    ) -> Result<gateway_core::ServiceAccountRecord, StoreError> {
        dispatch_store!(
            self,
            create_service_account_with_tags(
                team_id,
                service_account_key,
                service_account_name,
                tags,
                created_at
            )
        )
    }

    async fn update_service_account_name(
        &self,
        service_account_id: Uuid,
        service_account_name: &str,
        updated_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        dispatch_store!(
            self,
            update_service_account_name(service_account_id, service_account_name, updated_at)
        )
    }

    async fn update_service_account_tags(
        &self,
        service_account_id: Uuid,
        tags: &[RequestTag],
        updated_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        dispatch_store!(
            self,
            update_service_account_tags(service_account_id, tags, updated_at)
        )
    }

    async fn update_service_account_profile(
        &self,
        service_account_id: Uuid,
        service_account_name: &str,
        tags: &[RequestTag],
        updated_at: OffsetDateTime,
    ) -> Result<Option<gateway_core::ServiceAccountRecord>, StoreError> {
        dispatch_store!(
            self,
            update_service_account_profile(
                service_account_id,
                service_account_name,
                tags,
                updated_at
            )
        )
    }

    async fn disable_service_account(
        &self,
        service_account_id: Uuid,
        disabled_at: OffsetDateTime,
    ) -> Result<Option<gateway_core::ServiceAccountRecord>, StoreError> {
        dispatch_store!(
            self,
            disable_service_account(service_account_id, disabled_at)
        )
    }

    async fn create_identity_user(
        &self,
        name: &str,
        email: &str,
        email_normalized: &str,
        global_role: GlobalRole,
        auth_mode: AuthMode,
        status: UserStatus,
    ) -> Result<UserRecord, StoreError> {
        dispatch_store!(
            self,
            create_identity_user(
                name,
                email,
                email_normalized,
                global_role,
                auth_mode,
                status
            )
        )
    }

    async fn update_identity_user(
        &self,
        user_id: Uuid,
        global_role: GlobalRole,
        auth_mode: AuthMode,
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        dispatch_store!(
            self,
            update_identity_user(user_id, global_role, auth_mode, updated_at)
        )
    }

    async fn update_user_tags(
        &self,
        user_id: Uuid,
        tags: &[RequestTag],
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        dispatch_store!(self, update_user_tags(user_id, tags, updated_at))
    }

    async fn deactivate_identity_user(
        &self,
        user_id: Uuid,
        updated_at: OffsetDateTime,
    ) -> Result<UserStatus, StoreError> {
        dispatch_store!(self, deactivate_identity_user(user_id, updated_at))
    }

    async fn assign_team_membership(
        &self,
        user_id: Uuid,
        team_id: Uuid,
        role: MembershipRole,
    ) -> Result<(), StoreError> {
        dispatch_store!(self, assign_team_membership(user_id, team_id, role))
    }

    async fn remove_team_membership(
        &self,
        team_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<MembershipRole>, StoreError> {
        dispatch_store!(self, remove_team_membership(team_id, user_id))
    }

    async fn transfer_team_membership(
        &self,
        user_id: Uuid,
        from_team_id: Uuid,
        to_team_id: Uuid,
        role: MembershipRole,
        updated_at: OffsetDateTime,
    ) -> Result<MembershipRole, StoreError> {
        dispatch_store!(
            self,
            transfer_team_membership(user_id, from_team_id, to_team_id, role, updated_at)
        )
    }

    async fn get_user_password_auth(
        &self,
        user_id: Uuid,
    ) -> Result<Option<UserPasswordAuthRecord>, StoreError> {
        dispatch_store!(self, get_user_password_auth(user_id))
    }

    async fn list_team_memberships(
        &self,
        team_id: Uuid,
    ) -> Result<Vec<TeamMembershipRecord>, StoreError> {
        dispatch_store!(self, list_team_memberships(team_id))
    }

    async fn update_team_membership_role(
        &self,
        team_id: Uuid,
        user_id: Uuid,
        role: MembershipRole,
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        dispatch_store!(
            self,
            update_team_membership_role(team_id, user_id, role, updated_at)
        )
    }

    async fn find_active_password_invitation_for_user(
        &self,
        user_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Option<PasswordInvitationRecord>, StoreError> {
        dispatch_store!(self, find_active_password_invitation_for_user(user_id, now))
    }

    async fn revoke_password_invitations_for_user(
        &self,
        user_id: Uuid,
        revoked_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        dispatch_store!(
            self,
            revoke_password_invitations_for_user(user_id, revoked_at)
        )
    }

    async fn create_password_invitation(
        &self,
        invitation_id: Uuid,
        user_id: Uuid,
        token_hash: &str,
        expires_at: OffsetDateTime,
        created_at: OffsetDateTime,
    ) -> Result<PasswordInvitationRecord, StoreError> {
        dispatch_store!(
            self,
            create_password_invitation(invitation_id, user_id, token_hash, expires_at, created_at)
        )
    }

    async fn get_password_invitation(
        &self,
        invitation_id: Uuid,
    ) -> Result<Option<PasswordInvitationRecord>, StoreError> {
        dispatch_store!(self, get_password_invitation(invitation_id))
    }

    async fn redeem_password_invitation(
        &self,
        invitation_id: Uuid,
        user_id: Uuid,
        password_hash: &str,
        redeemed_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        dispatch_store!(
            self,
            redeem_password_invitation(invitation_id, user_id, password_hash, redeemed_at)
        )
    }

    async fn store_user_password(
        &self,
        user_id: Uuid,
        password_hash: &str,
        updated_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        dispatch_store!(
            self,
            store_user_password(user_id, password_hash, updated_at)
        )
    }

    async fn update_user_status(
        &self,
        user_id: Uuid,
        status: UserStatus,
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        dispatch_store!(self, update_user_status(user_id, status, updated_at))
    }

    async fn transition_user_status(
        &self,
        user_id: Uuid,
        from: UserStatus,
        to: UserStatus,
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        dispatch_store!(self, transition_user_status(user_id, from, to, updated_at))
    }

    async fn update_user_must_change_password(
        &self,
        user_id: Uuid,
        must_change_password: bool,
        updated_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        dispatch_store!(
            self,
            update_user_must_change_password(user_id, must_change_password, updated_at)
        )
    }

    async fn create_user_session(
        &self,
        session_id: Uuid,
        user_id: Uuid,
        token_hash: &str,
        expires_at: OffsetDateTime,
        created_at: OffsetDateTime,
    ) -> Result<UserSessionRecord, StoreError> {
        dispatch_store!(
            self,
            create_user_session(session_id, user_id, token_hash, expires_at, created_at)
        )
    }

    async fn get_user_session(
        &self,
        session_id: Uuid,
    ) -> Result<Option<UserSessionRecord>, StoreError> {
        dispatch_store!(self, get_user_session(session_id))
    }

    async fn touch_user_session(
        &self,
        session_id: Uuid,
        last_seen_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        dispatch_store!(self, touch_user_session(session_id, last_seen_at))
    }

    async fn revoke_user_sessions(
        &self,
        user_id: Uuid,
        revoked_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        dispatch_store!(self, revoke_user_sessions(user_id, revoked_at))
    }

    async fn revoke_user_session(
        &self,
        session_id: Uuid,
        revoked_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        dispatch_store!(self, revoke_user_session(session_id, revoked_at))
    }

    async fn get_user_oidc_auth(
        &self,
        oidc_provider_id: &str,
        subject: &str,
    ) -> Result<Option<UserOidcAuthRecord>, StoreError> {
        dispatch_store!(self, get_user_oidc_auth(oidc_provider_id, subject))
    }

    async fn get_user_oidc_auth_by_user(
        &self,
        user_id: Uuid,
        oidc_provider_id: &str,
    ) -> Result<Option<UserOidcAuthRecord>, StoreError> {
        dispatch_store!(self, get_user_oidc_auth_by_user(user_id, oidc_provider_id))
    }

    async fn create_user_oidc_auth(
        &self,
        user_id: Uuid,
        oidc_provider_id: &str,
        subject: &str,
        email_claim: Option<&str>,
        created_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        dispatch_store!(
            self,
            create_user_oidc_auth(user_id, oidc_provider_id, subject, email_claim, created_at)
        )
    }

    async fn set_user_oidc_link(
        &self,
        user_id: Uuid,
        oidc_provider_id: &str,
        created_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        dispatch_store!(
            self,
            set_user_oidc_link(user_id, oidc_provider_id, created_at)
        )
    }

    async fn clear_user_oidc_link(&self, user_id: Uuid) -> Result<bool, StoreError> {
        dispatch_store!(self, clear_user_oidc_link(user_id))
    }

    async fn get_user_oauth_auth(
        &self,
        oauth_provider_id: &str,
        subject: &str,
    ) -> Result<Option<UserOauthAuthRecord>, StoreError> {
        dispatch_store!(self, get_user_oauth_auth(oauth_provider_id, subject))
    }

    async fn get_user_oauth_auth_by_user(
        &self,
        user_id: Uuid,
        oauth_provider_id: &str,
    ) -> Result<Option<UserOauthAuthRecord>, StoreError> {
        dispatch_store!(
            self,
            get_user_oauth_auth_by_user(user_id, oauth_provider_id)
        )
    }

    async fn create_user_oauth_auth(
        &self,
        user_id: Uuid,
        oauth_provider_id: &str,
        subject: &str,
        email_claim: Option<&str>,
        created_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        dispatch_store!(
            self,
            create_user_oauth_auth(user_id, oauth_provider_id, subject, email_claim, created_at)
        )
    }

    async fn set_user_oauth_link(
        &self,
        user_id: Uuid,
        oauth_provider_id: &str,
        created_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        dispatch_store!(
            self,
            set_user_oauth_link(user_id, oauth_provider_id, created_at)
        )
    }

    async fn clear_user_oauth_link(&self, user_id: Uuid) -> Result<bool, StoreError> {
        dispatch_store!(self, clear_user_oauth_link(user_id))
    }

    async fn delete_user_password_auth(&self, user_id: Uuid) -> Result<bool, StoreError> {
        dispatch_store!(self, delete_user_password_auth(user_id))
    }

    async fn delete_user_oidc_auth(
        &self,
        user_id: Uuid,
        oidc_provider_id: &str,
    ) -> Result<bool, StoreError> {
        dispatch_store!(self, delete_user_oidc_auth(user_id, oidc_provider_id))
    }

    async fn delete_user_oauth_auth(
        &self,
        user_id: Uuid,
        oauth_provider_id: &str,
    ) -> Result<bool, StoreError> {
        dispatch_store!(self, delete_user_oauth_auth(user_id, oauth_provider_id))
    }

    async fn find_invited_oidc_user(
        &self,
        email_normalized: &str,
        oidc_provider_id: &str,
    ) -> Result<Option<UserRecord>, StoreError> {
        dispatch_store!(
            self,
            find_invited_oidc_user(email_normalized, oidc_provider_id)
        )
    }

    async fn find_invited_oauth_user(
        &self,
        email_normalized: &str,
        oauth_provider_id: &str,
    ) -> Result<Option<UserRecord>, StoreError> {
        dispatch_store!(
            self,
            find_invited_oauth_user(email_normalized, oauth_provider_id)
        )
    }

    async fn seed_update_identity_user_profile(
        &self,
        user_id: Uuid,
        name: &str,
        email: &str,
        email_normalized: &str,
        request_logging_enabled: bool,
        updated_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        dispatch_store!(
            self,
            seed_update_identity_user_profile(
                user_id,
                name,
                email,
                email_normalized,
                request_logging_enabled,
                updated_at
            )
        )
    }

    async fn list_budget_contacts(&self) -> Result<Vec<gateway_core::BudgetContact>, StoreError> {
        dispatch_store!(self, list_budget_contacts())
    }

    async fn seed_from_inputs(
        &self,
        providers: &[SeedProvider],
        models: &[SeedModel],
        api_keys: &[SeedApiKey],
        service_accounts: &[SeedServiceAccount],
        oidc_providers: &[SeedOidcProvider],
        oauth_providers: &[SeedOauthProvider],
        teams: &[SeedTeam],
        users: &[SeedUser],
    ) -> Result<(), StoreError> {
        dispatch_store!(
            self,
            seed_from_inputs(
                providers,
                models,
                api_keys,
                service_accounts,
                oidc_providers,
                oauth_providers,
                teams,
                users
            )
        )
    }

    async fn seed_from_inputs_with_user_budget_default(
        &self,
        providers: &[SeedProvider],
        models: &[SeedModel],
        api_keys: &[SeedApiKey],
        service_accounts: &[SeedServiceAccount],
        oidc_providers: &[SeedOidcProvider],
        oauth_providers: &[SeedOauthProvider],
        teams: &[SeedTeam],
        users: &[SeedUser],
        default_user_budget: Option<&gateway_core::SeedBudget>,
    ) -> Result<(), StoreError> {
        dispatch_store!(
            self,
            seed_from_inputs_with_user_budget_default(
                providers,
                models,
                api_keys,
                service_accounts,
                oidc_providers,
                oauth_providers,
                teams,
                users,
                default_user_budget
            )
        )
    }

    async fn reconcile_human_budget_defaults(
        &self,
        defaults: &SeedHumanBudgetDefaults,
        updated_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        dispatch_store!(self, reconcile_human_budget_defaults(defaults, updated_at))
    }

    async fn apply_human_budget_defaults_for_user(
        &self,
        defaults: &SeedHumanBudgetDefaults,
        user_id: Uuid,
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        dispatch_store!(
            self,
            apply_human_budget_defaults_for_user(defaults, user_id, updated_at)
        )
    }
}
