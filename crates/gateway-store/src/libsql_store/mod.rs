mod agent_analysis;
mod api_keys;
mod attribution;
mod audit_logs;
mod batches;
mod budget_alerts;
mod budget_batch;
mod budget_increases;
mod budgets;
mod gateway_oauth;
mod guardrail_decisions;
mod identity;
mod mcp_access;
mod mcp_aggregate_sessions;
mod mcp_credentials;
mod mcp_registry;
mod mcp_token_overhead;
mod mcp_tool_invocations;
mod models;
mod pricing_catalog;
mod provider_user_credentials;
mod providers;
mod rate_limits;
mod request_logs;
mod review_agent;
mod routing;
mod seed;
mod skills;
#[cfg(test)]
mod skills_tests;
mod support;
#[cfg(test)]
mod transaction_tests;

use std::{sync::Arc, time::Duration};

use anyhow::Context;
use async_trait::async_trait;
use gateway_core::domain::ModelAllowlistPolicy;
use gateway_core::{
    AdminApiKeyRepository, AdminIdentityRepository, ApiKeyModelGrantMode, ApiKeyOwnerKind,
    ApiKeyRecord, ApiKeyRepository, ApiKeySecretMaterialRecord, ApiKeySecretStorageKind,
    ApiKeyStatus, AuthMode, BatchAccessScope, BatchEndpoint, BatchItemPage, BatchItemQuery,
    BatchItemRecord, BatchItemStatus, BatchJobRecord, BatchPage, BatchPollUpdate,
    BatchPricingStatus, BatchQuery, BatchRepository, BatchStatus, BudgetAlertChannel,
    BudgetAlertDeliveryRecord, BudgetAlertDeliveryStatus, BudgetAlertDispatchTask,
    BudgetAlertHistoryPage, BudgetAlertHistoryQuery, BudgetAlertHistoryRecord, BudgetAlertRecord,
    BudgetAlertRepository, BudgetCadence, BudgetModelSelector, BudgetRecord, BudgetRepository,
    BudgetScope, BudgetScopeKind, BudgetSettings, BudgetSource, BudgetSourceKind,
    ExternalMcpAuthMode, ExternalMcpDiscoveryRunRecord, ExternalMcpDiscoveryStatus,
    ExternalMcpServerRecord, ExternalMcpServerStatus, ExternalMcpToolRecord, ExternalMcpTransport,
    FocusExportAggregateRecord, FocusExportDiagnosticsRecord, GatewayModel, GlobalRole,
    IdentityRepository, IdentityUserRecord, MAX_BATCH_PAGE_SIZE, MAX_BATCH_RESULT_PAGE_SIZE,
    MAX_MCP_TOOL_INVOCATION_PAGE_SIZE, McpAccessRepository, McpAccessResolution,
    McpAggregateSessionRecord, McpAggregateSessionRepository, McpCatalogAccessResolution,
    McpCatalogToolRecord, McpGrantSubject, McpOauthClientRecord, McpOauthStateRecord,
    McpRegistryRepository, McpTokenEstimateConfidence, McpTokenEstimateSource,
    McpTokenOverheadRepository, McpToolGrantRecord, McpToolGrantSubjectKind,
    McpToolGrantTargetKind, McpToolInvocationDetail, McpToolInvocationPage,
    McpToolInvocationPayloadRecord, McpToolInvocationQuery, McpToolInvocationRecord,
    McpToolInvocationRepository, McpToolInvocationStatus, McpToolMetadata, McpToolPolicyResult,
    McpToolTokenEstimateRecord, McpToolsetRecord, McpToolsetStatus, McpToolsetToolRecord,
    McpUpstreamCredentialBindingRecord, McpUpstreamCredentialMaterialKind,
    McpUpstreamCredentialOwnerScopeKind, McpUpstreamCredentialRepository,
    McpUpstreamSecretStorageKind, MembershipRole, ModelAccessMode, ModelPricingRecord,
    ModelPricingSyncChanges, ModelRepository, ModelRoute, Money4, Money9, NewApiKeyRecord,
    NewBatchJob, NewExternalMcpServerRecord, NewMcpAggregateSessionRecord, NewMcpToolsetRecord,
    NewReviewAgentRepositoryRecord, NewReviewAgentRunRecord, OauthJitMembership, OauthJitPolicy,
    OauthLoginStateRecord, OauthProviderRecord, OidcJitMembership, OidcJitPolicy,
    OidcLoginStateRecord, OidcProviderRecord, PasswordInvitationRecord, PricingCatalogCacheRecord,
    PricingCatalogRepository, PricingLimits, PricingModalities, PricingProvenance,
    ProviderBatchState, ProviderConnection, ProviderRepository, ProviderUserCredentialRecord,
    ProviderUserCredentialRepository, ProviderUserCredentialStatusRecord,
    RefreshMcpOauthCredentialBindingRecord, RequestAttemptRecord, RequestAttemptRepository,
    RequestAttemptStatus, RequestLogDetail, RequestLogPage, RequestLogPayloadRecord,
    RequestLogQuery, RequestLogRecord, RequestLogRepository, RequestMcpTokenOverheadRecord,
    RequestTag, ReviewAgentProvider, ReviewAgentPullRequestRecord, ReviewAgentPullRequestState,
    ReviewAgentRepository, ReviewAgentRepositoryRecord, ReviewAgentRepositoryStatus,
    ReviewAgentRunRecord, ReviewAgentRunStatus, ReviewAgentSettings,
    SYSTEM_BOOTSTRAP_ADMIN_USER_ID, ServiceAccountRecord, ServiceAccountStatus,
    SpendDailyAggregateRecord, SpendModelAggregateRecord, SpendModelTokenDailyRecord,
    SpendOwnerAggregateRecord, SpendOwnerTokenDailyRecord, StoreError, StoreHealth,
    TeamMembershipRecord, TeamRecord, TokenUsageBuckets, UpdateExternalMcpServerRecord,
    UpdateMcpToolsetRecord, UpdateReviewAgentRepositoryRecord, UpdateReviewAgentRunRecord,
    UpsertExternalMcpToolRecord, UpsertMcpToolGrantRecord,
    UpsertMcpUpstreamCredentialBindingRecord, UpsertProviderUserCredentialRecord,
    UpsertReviewAgentPullRequestRecord, UsageLeaderboardBucketRecord,
    UsageLeaderboardHarnessRecord, UsageLeaderboardUserRecord, UsageLedgerRecord,
    UsagePricingStatus, UserOauthAuthRecord, UserOidcAuthRecord, UserPasswordAuthRecord,
    UserRecord, UserSessionRecord, UserStatus,
};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{
    GatewayStore,
    seed::{
        api_key_uuid, configured_route_candidate_ids, configured_route_groups,
        configured_route_uuid, model_uuid,
    },
};

use support::*;

/// How long a libSQL connection waits for a lock another connection holds.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub struct LibsqlStore {
    database: Arc<libsql::Database>,
    connection: Arc<libsql::Connection>,
    routing_workers: Arc<tokio::sync::Semaphore>,
    shared_cache: bool,
}

impl LibsqlStore {
    pub async fn new_local(path: &str) -> anyhow::Result<Self> {
        // Named memory databases share their schema across this store's connections.
        let shared_cache = path == ":memory:";
        let database_path = if shared_cache {
            format!("file:oceans-{}?mode=memory&cache=shared", Uuid::new_v4())
        } else {
            path.to_string()
        };
        let db = libsql::Builder::new_local(database_path)
            .build()
            .await
            .with_context(|| format!("failed building local libsql database at `{path}`"))?;
        let connection = db.connect().context("failed opening libsql connection")?;
        Self::configure_connection(&connection, shared_cache)
            .await
            .context("failed configuring LibSQL connection")?;
        Ok(Self {
            database: Arc::new(db),
            connection: Arc::new(connection),
            routing_workers: Arc::new(tokio::sync::Semaphore::new(4)),
            shared_cache,
        })
    }

    pub async fn refresh_observability_rollups(
        &self,
        _now: OffsetDateTime,
    ) -> Result<(), StoreError> {
        Ok(())
    }

    pub async fn reset_observability_rollups(&self) -> Result<(), StoreError> {
        Ok(())
    }

    /// Begins a write transaction on a connection of its own. Most store calls share
    /// `self.connection` (skills, routing, and rate limits open their own), so a transaction
    /// there would fail with "cannot start a transaction within a transaction" whenever another
    /// request already holds one, and would pull that request's statements into this
    /// transaction's commit or rollback. `IMMEDIATE` takes the
    /// write lock at `BEGIN` instead of failing on a later read-to-write upgrade.
    pub(super) async fn begin_transaction(&self) -> Result<libsql::Transaction, StoreError> {
        let connection = self.own_connection().await?;
        // Local libSQL calls are synchronous, so SQLite's busy handler would park a Tokio
        // worker for up to the busy timeout while another writer holds the lock. Wait for the
        // write lock asynchronously instead, then restore the handler: once this transaction
        // holds the lock, only its commit waits, and only for readers to finish.
        connection
            .busy_timeout(Duration::ZERO)
            .map_err(to_query_error)?;
        let deadline = tokio::time::Instant::now() + BUSY_TIMEOUT;
        let mut retry_delay = Duration::from_millis(1);
        // The transaction holds its own handle to the connection and closes it when dropped.
        let transaction = loop {
            match connection
                .transaction_with_behavior(libsql::TransactionBehavior::Immediate)
                .await
            {
                Ok(transaction) => break transaction,
                // A shared-cache (`:memory:`) store reports a competing writer as
                // `SQLITE_LOCKED` instead of `SQLITE_BUSY`.
                Err(libsql::Error::SqliteFailure(code, _))
                    if matches!(
                        code & 0xff,
                        libsql::ffi::SQLITE_BUSY | libsql::ffi::SQLITE_LOCKED
                    ) && tokio::time::Instant::now() < deadline =>
                {
                    tokio::time::sleep(retry_delay).await;
                    retry_delay = (retry_delay * 2).min(Duration::from_millis(50));
                }
                Err(error) => return Err(to_query_error(error)),
            }
        };
        connection
            .busy_timeout(BUSY_TIMEOUT)
            .map_err(to_query_error)?;
        Ok(transaction)
    }

    /// Opens a connection separate from the shared one, configured the same way.
    pub(super) async fn own_connection(&self) -> Result<libsql::Connection, StoreError> {
        let connection = self.database.connect().map_err(to_query_error)?;
        Self::configure_connection(&connection, self.shared_cache)
            .await
            .map_err(to_query_error)?;
        Ok(connection)
    }

    async fn configure_connection(
        connection: &libsql::Connection,
        shared_cache: bool,
    ) -> libsql::Result<()> {
        connection.busy_timeout(BUSY_TIMEOUT)?;
        connection.execute("PRAGMA foreign_keys = ON", ()).await?;
        if shared_cache {
            // Shared-cache connections lock tables, and the busy timeout does not cover those
            // locks: a cursor still open on one connection would make another connection's
            // transaction fail at its first write with `SQLITE_LOCKED`. Uncommitted reads take
            // no table read locks, at the cost of dirty reads in the in-memory mode only.
            connection
                .execute("PRAGMA read_uncommitted = 1", ())
                .await?;
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn connection(&self) -> &libsql::Connection {
        &self.connection
    }
}

#[async_trait]
impl StoreHealth for LibsqlStore {
    async fn ping(&self) -> Result<(), StoreError> {
        let mut rows = self
            .connection
            .query("SELECT 1", ())
            .await
            .map_err(|error| StoreError::Unavailable(error.to_string()))?;
        let _ = rows
            .next()
            .await
            .map_err(|error| StoreError::Unavailable(error.to_string()))?;
        Ok(())
    }
}

#[async_trait]
impl GatewayStore for LibsqlStore {
    async fn has_platform_admin(&self) -> Result<bool, StoreError> {
        Self::has_platform_admin(self).await
    }

    async fn upsert_bootstrap_admin_user(
        &self,
        name: &str,
        email: &str,
        must_change_password: bool,
    ) -> Result<UserRecord, StoreError> {
        Self::upsert_bootstrap_admin_user(self, name, email, must_change_password).await
    }

    async fn list_identity_users(&self) -> Result<Vec<IdentityUserRecord>, StoreError> {
        Self::list_identity_users(self).await
    }

    async fn get_identity_user(
        &self,
        user_id: Uuid,
    ) -> Result<Option<IdentityUserRecord>, StoreError> {
        Self::get_identity_user(self, user_id).await
    }

    async fn list_active_teams(&self) -> Result<Vec<TeamRecord>, StoreError> {
        Self::list_active_teams(self).await
    }

    async fn list_teams(&self) -> Result<Vec<TeamRecord>, StoreError> {
        Self::list_teams(self).await
    }

    async fn list_active_service_accounts(&self) -> Result<Vec<ServiceAccountRecord>, StoreError> {
        Self::list_active_service_accounts(self).await
    }

    async fn list_service_accounts(&self) -> Result<Vec<ServiceAccountRecord>, StoreError> {
        Self::list_service_accounts(self).await
    }

    async fn create_service_account(
        &self,
        team_id: Uuid,
        service_account_key: &str,
        service_account_name: &str,
        created_at: OffsetDateTime,
    ) -> Result<ServiceAccountRecord, StoreError> {
        Self::create_service_account(
            self,
            team_id,
            service_account_key,
            service_account_name,
            created_at,
        )
        .await
    }

    async fn create_service_account_with_tags(
        &self,
        team_id: Uuid,
        service_account_key: &str,
        service_account_name: &str,
        tags: &[RequestTag],
        created_at: OffsetDateTime,
    ) -> Result<ServiceAccountRecord, StoreError> {
        Self::create_service_account_with_tags(
            self,
            team_id,
            service_account_key,
            service_account_name,
            tags,
            created_at,
        )
        .await
    }

    async fn update_service_account_name(
        &self,
        service_account_id: Uuid,
        service_account_name: &str,
        updated_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        Self::update_service_account_name(
            self,
            service_account_id,
            service_account_name,
            updated_at,
        )
        .await
    }

    async fn update_service_account_tags(
        &self,
        service_account_id: Uuid,
        tags: &[RequestTag],
        updated_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        Self::update_service_account_tags(self, service_account_id, tags, updated_at).await
    }

    async fn update_service_account_profile(
        &self,
        service_account_id: Uuid,
        service_account_name: &str,
        tags: &[RequestTag],
        updated_at: OffsetDateTime,
    ) -> Result<Option<ServiceAccountRecord>, StoreError> {
        Self::update_service_account_profile(
            self,
            service_account_id,
            service_account_name,
            tags,
            updated_at,
        )
        .await
    }

    async fn disable_service_account(
        &self,
        service_account_id: Uuid,
        disabled_at: OffsetDateTime,
    ) -> Result<Option<ServiceAccountRecord>, StoreError> {
        Self::disable_service_account(self, service_account_id, disabled_at).await
    }

    async fn list_enabled_oidc_providers(&self) -> Result<Vec<OidcProviderRecord>, StoreError> {
        Self::list_enabled_oidc_providers(self).await
    }

    async fn get_enabled_oidc_provider_by_key(
        &self,
        provider_key: &str,
    ) -> Result<Option<OidcProviderRecord>, StoreError> {
        Self::get_enabled_oidc_provider_by_key(self, provider_key).await
    }

    async fn create_oidc_login_state(
        &self,
        state: &gateway_core::OidcLoginStateRecord,
    ) -> Result<(), StoreError> {
        Self::create_oidc_login_state(self, state).await
    }

    async fn consume_oidc_login_state(
        &self,
        state_hash: &str,
        consumed_at: OffsetDateTime,
    ) -> Result<Option<gateway_core::OidcLoginStateRecord>, StoreError> {
        Self::consume_oidc_login_state(self, state_hash, consumed_at).await
    }

    async fn list_enabled_oauth_providers(&self) -> Result<Vec<OauthProviderRecord>, StoreError> {
        Self::list_enabled_oauth_providers(self).await
    }

    async fn get_enabled_oauth_provider_by_key(
        &self,
        provider_key: &str,
    ) -> Result<Option<OauthProviderRecord>, StoreError> {
        Self::get_enabled_oauth_provider_by_key(self, provider_key).await
    }

    async fn create_oauth_login_state(
        &self,
        state: &gateway_core::OauthLoginStateRecord,
    ) -> Result<(), StoreError> {
        Self::create_oauth_login_state(self, state).await
    }

    async fn consume_oauth_login_state(
        &self,
        state_hash: &str,
        consumed_at: OffsetDateTime,
    ) -> Result<Option<gateway_core::OauthLoginStateRecord>, StoreError> {
        Self::consume_oauth_login_state(self, state_hash, consumed_at).await
    }

    async fn create_mcp_oauth_state(
        &self,
        state: &gateway_core::McpOauthStateRecord,
    ) -> Result<(), StoreError> {
        Self::create_mcp_oauth_state(self, state).await
    }

    async fn create_mcp_oauth_state_guarded(
        &self,
        state: &gateway_core::McpOauthStateRecord,
        expected_server: &gateway_core::McpServerOwnershipGuard,
    ) -> Result<(), StoreError> {
        Self::create_mcp_oauth_state_guarded(self, state, expected_server).await
    }

    async fn consume_mcp_oauth_state(
        &self,
        state_hash: &str,
        user_id: Uuid,
        provider_key: &str,
        consumed_at: OffsetDateTime,
    ) -> Result<Option<gateway_core::McpOauthStateRecord>, StoreError> {
        Self::consume_mcp_oauth_state(self, state_hash, user_id, provider_key, consumed_at).await
    }

    async fn mcp_oauth_state_exists(&self, state_hash: &str) -> Result<bool, StoreError> {
        Self::mcp_oauth_state_exists(self, state_hash).await
    }

    async fn get_user_by_email_normalized(
        &self,
        email_normalized: &str,
    ) -> Result<Option<UserRecord>, StoreError> {
        Self::get_user_by_email_normalized(self, email_normalized).await
    }

    async fn get_team_by_key(&self, team_key: &str) -> Result<Option<TeamRecord>, StoreError> {
        Self::get_team_by_key(self, team_key).await
    }

    async fn create_team(&self, team_key: &str, team_name: &str) -> Result<TeamRecord, StoreError> {
        Self::create_team(self, team_key, team_name).await
    }

    async fn update_team_name(
        &self,
        team_id: Uuid,
        team_name: &str,
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        Self::update_team_name(self, team_id, team_name, updated_at).await
    }

    async fn update_team_tags(
        &self,
        team_id: Uuid,
        tags: &[RequestTag],
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        Self::update_team_tags(self, team_id, tags, updated_at).await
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
        Self::create_identity_user(
            self,
            name,
            email,
            email_normalized,
            global_role,
            auth_mode,
            status,
        )
        .await
    }

    async fn update_identity_user(
        &self,
        user_id: Uuid,
        global_role: GlobalRole,
        auth_mode: AuthMode,
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        Self::update_identity_user(self, user_id, global_role, auth_mode, updated_at).await
    }

    async fn update_user_tags(
        &self,
        user_id: Uuid,
        tags: &[RequestTag],
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        Self::update_user_tags(self, user_id, tags, updated_at).await
    }

    async fn deactivate_identity_user(
        &self,
        user_id: Uuid,
        updated_at: OffsetDateTime,
    ) -> Result<UserStatus, StoreError> {
        Self::deactivate_identity_user(self, user_id, updated_at).await
    }

    async fn assign_team_membership(
        &self,
        user_id: Uuid,
        team_id: Uuid,
        role: MembershipRole,
    ) -> Result<(), StoreError> {
        Self::assign_team_membership(self, user_id, team_id, role).await
    }

    async fn remove_team_membership(
        &self,
        team_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<MembershipRole>, StoreError> {
        Self::remove_team_membership(self, team_id, user_id).await
    }

    async fn transfer_team_membership(
        &self,
        user_id: Uuid,
        from_team_id: Uuid,
        to_team_id: Uuid,
        role: MembershipRole,
        updated_at: OffsetDateTime,
    ) -> Result<MembershipRole, StoreError> {
        Self::transfer_team_membership(self, user_id, from_team_id, to_team_id, role, updated_at)
            .await
    }

    async fn get_user_password_auth(
        &self,
        user_id: Uuid,
    ) -> Result<Option<UserPasswordAuthRecord>, StoreError> {
        Self::get_user_password_auth(self, user_id).await
    }

    async fn list_team_memberships(
        &self,
        team_id: Uuid,
    ) -> Result<Vec<TeamMembershipRecord>, StoreError> {
        Self::list_team_memberships(self, team_id).await
    }

    async fn update_team_membership_role(
        &self,
        team_id: Uuid,
        user_id: Uuid,
        role: MembershipRole,
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        Self::update_team_membership_role(self, team_id, user_id, role, updated_at).await
    }

    async fn find_active_password_invitation_for_user(
        &self,
        user_id: Uuid,
        now: OffsetDateTime,
    ) -> Result<Option<PasswordInvitationRecord>, StoreError> {
        Self::find_active_password_invitation_for_user(self, user_id, now).await
    }

    async fn revoke_password_invitations_for_user(
        &self,
        user_id: Uuid,
        revoked_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        Self::revoke_password_invitations_for_user(self, user_id, revoked_at).await
    }

    async fn create_password_invitation(
        &self,
        invitation_id: Uuid,
        user_id: Uuid,
        token_hash: &str,
        expires_at: OffsetDateTime,
        created_at: OffsetDateTime,
    ) -> Result<PasswordInvitationRecord, StoreError> {
        Self::create_password_invitation(
            self,
            invitation_id,
            user_id,
            token_hash,
            expires_at,
            created_at,
        )
        .await
    }

    async fn get_password_invitation(
        &self,
        invitation_id: Uuid,
    ) -> Result<Option<PasswordInvitationRecord>, StoreError> {
        Self::get_password_invitation(self, invitation_id).await
    }

    async fn redeem_password_invitation(
        &self,
        invitation_id: Uuid,
        user_id: Uuid,
        password_hash: &str,
        redeemed_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        Self::redeem_password_invitation(self, invitation_id, user_id, password_hash, redeemed_at)
            .await
    }

    async fn store_user_password(
        &self,
        user_id: Uuid,
        password_hash: &str,
        updated_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        Self::store_user_password(self, user_id, password_hash, updated_at).await
    }

    async fn update_user_status(
        &self,
        user_id: Uuid,
        status: UserStatus,
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        Self::update_user_status(self, user_id, status, updated_at).await
    }

    async fn transition_user_status(
        &self,
        user_id: Uuid,
        from: UserStatus,
        to: UserStatus,
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        Self::transition_user_status(self, user_id, from, to, updated_at).await
    }

    async fn update_user_must_change_password(
        &self,
        user_id: Uuid,
        must_change_password: bool,
        updated_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        Self::update_user_must_change_password(self, user_id, must_change_password, updated_at)
            .await
    }

    async fn create_user_session(
        &self,
        session_id: Uuid,
        user_id: Uuid,
        token_hash: &str,
        expires_at: OffsetDateTime,
        created_at: OffsetDateTime,
    ) -> Result<UserSessionRecord, StoreError> {
        Self::create_user_session(
            self, session_id, user_id, token_hash, expires_at, created_at,
        )
        .await
    }

    async fn get_user_session(
        &self,
        session_id: Uuid,
    ) -> Result<Option<UserSessionRecord>, StoreError> {
        Self::get_user_session(self, session_id).await
    }

    async fn touch_user_session(
        &self,
        session_id: Uuid,
        last_seen_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        Self::touch_user_session(self, session_id, last_seen_at).await
    }

    async fn revoke_user_sessions(
        &self,
        user_id: Uuid,
        revoked_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        Self::revoke_user_sessions(self, user_id, revoked_at).await
    }

    async fn revoke_user_session(
        &self,
        session_id: Uuid,
        revoked_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        Self::revoke_user_session(self, session_id, revoked_at).await
    }

    async fn get_user_oidc_auth(
        &self,
        oidc_provider_id: &str,
        subject: &str,
    ) -> Result<Option<UserOidcAuthRecord>, StoreError> {
        Self::get_user_oidc_auth(self, oidc_provider_id, subject).await
    }

    async fn get_user_oidc_auth_by_user(
        &self,
        user_id: Uuid,
        oidc_provider_id: &str,
    ) -> Result<Option<UserOidcAuthRecord>, StoreError> {
        Self::get_user_oidc_auth_by_user(self, user_id, oidc_provider_id).await
    }

    async fn create_user_oidc_auth(
        &self,
        user_id: Uuid,
        oidc_provider_id: &str,
        subject: &str,
        email_claim: Option<&str>,
        created_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        Self::create_user_oidc_auth(
            self,
            user_id,
            oidc_provider_id,
            subject,
            email_claim,
            created_at,
        )
        .await
    }

    async fn set_user_oidc_link(
        &self,
        user_id: Uuid,
        oidc_provider_id: &str,
        created_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        Self::set_user_oidc_link(self, user_id, oidc_provider_id, created_at).await
    }

    async fn clear_user_oidc_link(&self, user_id: Uuid) -> Result<bool, StoreError> {
        Self::clear_user_oidc_link(self, user_id).await
    }

    async fn get_user_oauth_auth(
        &self,
        oauth_provider_id: &str,
        subject: &str,
    ) -> Result<Option<UserOauthAuthRecord>, StoreError> {
        Self::get_user_oauth_auth(self, oauth_provider_id, subject).await
    }

    async fn get_user_oauth_auth_by_user(
        &self,
        user_id: Uuid,
        oauth_provider_id: &str,
    ) -> Result<Option<UserOauthAuthRecord>, StoreError> {
        Self::get_user_oauth_auth_by_user(self, user_id, oauth_provider_id).await
    }

    async fn create_user_oauth_auth(
        &self,
        user_id: Uuid,
        oauth_provider_id: &str,
        subject: &str,
        email_claim: Option<&str>,
        created_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        Self::create_user_oauth_auth(
            self,
            user_id,
            oauth_provider_id,
            subject,
            email_claim,
            created_at,
        )
        .await
    }

    async fn set_user_oauth_link(
        &self,
        user_id: Uuid,
        oauth_provider_id: &str,
        created_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        Self::set_user_oauth_link(self, user_id, oauth_provider_id, created_at).await
    }

    async fn clear_user_oauth_link(&self, user_id: Uuid) -> Result<bool, StoreError> {
        Self::clear_user_oauth_link(self, user_id).await
    }

    async fn delete_user_password_auth(&self, user_id: Uuid) -> Result<bool, StoreError> {
        Self::delete_user_password_auth(self, user_id).await
    }

    async fn delete_user_oidc_auth(
        &self,
        user_id: Uuid,
        oidc_provider_id: &str,
    ) -> Result<bool, StoreError> {
        Self::delete_user_oidc_auth(self, user_id, oidc_provider_id).await
    }

    async fn delete_user_oauth_auth(
        &self,
        user_id: Uuid,
        oauth_provider_id: &str,
    ) -> Result<bool, StoreError> {
        Self::delete_user_oauth_auth(self, user_id, oauth_provider_id).await
    }

    async fn find_invited_oidc_user(
        &self,
        email_normalized: &str,
        oidc_provider_id: &str,
    ) -> Result<Option<UserRecord>, StoreError> {
        Self::find_invited_oidc_user(self, email_normalized, oidc_provider_id).await
    }

    async fn find_invited_oauth_user(
        &self,
        email_normalized: &str,
        oauth_provider_id: &str,
    ) -> Result<Option<UserRecord>, StoreError> {
        Self::find_invited_oauth_user(self, email_normalized, oauth_provider_id).await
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
        Self::seed_update_identity_user_profile(
            self,
            user_id,
            name,
            email,
            email_normalized,
            request_logging_enabled,
            updated_at,
        )
        .await
    }

    async fn seed_from_inputs(
        &self,
        providers: &[gateway_core::SeedProvider],
        models: &[gateway_core::SeedModel],
        api_keys: &[gateway_core::SeedApiKey],
        service_accounts: &[gateway_core::SeedServiceAccount],
        oidc_providers: &[gateway_core::SeedOidcProvider],
        oauth_providers: &[gateway_core::SeedOauthProvider],
        teams: &[gateway_core::SeedTeam],
        users: &[gateway_core::SeedUser],
    ) -> Result<(), StoreError> {
        self.seed_from_inputs(
            providers,
            models,
            api_keys,
            service_accounts,
            oidc_providers,
            oauth_providers,
            teams,
            users,
        )
        .await
    }

    async fn seed_from_inputs_with_user_budget_default(
        &self,
        providers: &[gateway_core::SeedProvider],
        models: &[gateway_core::SeedModel],
        api_keys: &[gateway_core::SeedApiKey],
        service_accounts: &[gateway_core::SeedServiceAccount],
        oidc_providers: &[gateway_core::SeedOidcProvider],
        oauth_providers: &[gateway_core::SeedOauthProvider],
        teams: &[gateway_core::SeedTeam],
        users: &[gateway_core::SeedUser],
        default_user_budget: Option<&gateway_core::SeedBudget>,
    ) -> Result<(), StoreError> {
        self.seed_from_inputs_with_user_budget_default(
            providers,
            models,
            api_keys,
            service_accounts,
            oidc_providers,
            oauth_providers,
            teams,
            users,
            default_user_budget,
        )
        .await
    }

    async fn list_budget_contacts(&self) -> Result<Vec<gateway_core::BudgetContact>, StoreError> {
        self.list_budget_contacts().await
    }

    async fn reconcile_human_budget_defaults(
        &self,
        defaults: &gateway_core::SeedHumanBudgetDefaults,
        updated_at: OffsetDateTime,
    ) -> Result<(), StoreError> {
        Self::reconcile_human_budget_defaults(self, defaults, updated_at).await
    }

    async fn apply_human_budget_defaults_for_user(
        &self,
        defaults: &gateway_core::SeedHumanBudgetDefaults,
        user_id: Uuid,
        updated_at: OffsetDateTime,
    ) -> Result<bool, StoreError> {
        Self::apply_human_budget_defaults_for_user(self, defaults, user_id, updated_at).await
    }
}

#[async_trait]
impl AdminIdentityRepository for LibsqlStore {
    async fn list_identity_users(&self) -> Result<Vec<IdentityUserRecord>, StoreError> {
        Self::list_identity_users(self).await
    }

    async fn get_identity_user(
        &self,
        user_id: Uuid,
    ) -> Result<Option<IdentityUserRecord>, StoreError> {
        Self::get_identity_user(self, user_id).await
    }

    async fn list_active_teams(&self) -> Result<Vec<TeamRecord>, StoreError> {
        Self::list_active_teams(self).await
    }

    async fn list_teams(&self) -> Result<Vec<TeamRecord>, StoreError> {
        Self::list_teams(self).await
    }

    async fn list_teams_by_ids(&self, team_ids: &[Uuid]) -> Result<Vec<TeamRecord>, StoreError> {
        Self::list_teams_by_ids(self, team_ids).await
    }

    async fn list_active_service_accounts(&self) -> Result<Vec<ServiceAccountRecord>, StoreError> {
        Self::list_active_service_accounts(self).await
    }

    async fn list_active_service_accounts_for_team(
        &self,
        team_id: Uuid,
    ) -> Result<Vec<ServiceAccountRecord>, StoreError> {
        Self::list_active_service_accounts_for_team(self, team_id).await
    }

    async fn list_service_accounts(&self) -> Result<Vec<ServiceAccountRecord>, StoreError> {
        Self::list_service_accounts(self).await
    }
}
