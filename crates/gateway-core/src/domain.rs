use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use time::{Date, Duration, Month, OffsetDateTime, UtcOffset};
use uuid::Uuid;

use crate::credential_scopes::ApiKeyAccess;
use crate::protocol::decisions::DecisionsWireFormat;
use crate::provider::ProviderCapabilities;
use crate::route_capabilities::PartialCapabilities;
use crate::routing::ModelRoutingPolicy;
use crate::service_tier::ServiceTier;

pub const SYSTEM_BOOTSTRAP_ADMIN_USER_ID: &str = "00000000-0000-0000-0000-000000000002";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(transparent)]
pub struct Money4 {
    amount_10000: i64,
}

impl Money4 {
    pub const SCALE: i64 = 10_000;
    pub const ZERO: Self = Self { amount_10000: 0 };

    #[must_use]
    pub const fn from_scaled(amount_10000: i64) -> Self {
        Self { amount_10000 }
    }

    #[must_use]
    pub const fn as_scaled_i64(self) -> i64 {
        self.amount_10000
    }

    #[must_use]
    pub fn checked_add(self, other: Self) -> Option<Self> {
        self.amount_10000
            .checked_add(other.amount_10000)
            .map(Self::from_scaled)
    }

    #[must_use]
    pub const fn saturating_add(self, other: Self) -> Self {
        Self::from_scaled(self.amount_10000.saturating_add(other.amount_10000))
    }

    #[must_use]
    pub fn checked_sub(self, other: Self) -> Option<Self> {
        self.amount_10000
            .checked_sub(other.amount_10000)
            .map(Self::from_scaled)
    }

    pub fn from_decimal_str(value: &str) -> Result<Self, String> {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return Err("money value cannot be empty".to_string());
        }

        let (negative, digits) = if let Some(stripped) = trimmed.strip_prefix('-') {
            (true, stripped)
        } else {
            (false, trimmed)
        };

        let mut parts = digits.split('.');
        let integer_part = parts
            .next()
            .ok_or_else(|| "money value is missing integer part".to_string())?;
        let fraction_part = parts.next().unwrap_or_default();

        if parts.next().is_some() {
            return Err(format!(
                "money value `{value}` has too many decimal separators"
            ));
        }
        if integer_part.is_empty() || !integer_part.chars().all(|ch| ch.is_ascii_digit()) {
            return Err(format!("money value `{value}` has an invalid integer part"));
        }
        if fraction_part.len() > 4 || !fraction_part.chars().all(|ch| ch.is_ascii_digit()) {
            return Err(format!(
                "money value `{value}` has an invalid fractional part"
            ));
        }

        let integer = integer_part
            .parse::<i64>()
            .map_err(|error| format!("failed parsing integer money value `{value}`: {error}"))?;
        let mut scaled = integer
            .checked_mul(Self::SCALE)
            .ok_or_else(|| format!("money value `{value}` overflowed"))?;

        if !fraction_part.is_empty() {
            let fraction = fraction_part.parse::<i64>().map_err(|error| {
                format!("failed parsing fractional money value `{value}`: {error}")
            })?;
            let scale = 10_i64.pow((4 - fraction_part.len()) as u32);
            scaled = scaled
                .checked_add(
                    fraction
                        .checked_mul(scale)
                        .ok_or_else(|| format!("money value `{value}` overflowed"))?,
                )
                .ok_or_else(|| format!("money value `{value}` overflowed"))?;
        }

        if negative {
            scaled = scaled
                .checked_neg()
                .ok_or_else(|| format!("money value `{value}` overflowed"))?;
        }

        Ok(Self::from_scaled(scaled))
    }

    #[must_use]
    pub const fn is_negative(self) -> bool {
        self.amount_10000 < 0
    }

    #[must_use]
    pub fn format_4dp(self) -> String {
        let is_negative = self.amount_10000 < 0;
        let absolute = self.amount_10000.unsigned_abs();
        let integer = absolute / (Self::SCALE as u64);
        let fraction = absolute % (Self::SCALE as u64);
        if is_negative {
            format!("-{integer}.{fraction:04}")
        } else {
            format!("{integer}.{fraction:04}")
        }
    }
}

impl std::fmt::Display for Money4 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.format_4dp())
    }
}

/// Exact USD amount in nano-dollars ($0.000000001). Ledger charges and spend sums use it,
/// so many sub-$0.0001 charges add up exactly; values round to `Money4` once, at the edge.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Money9 {
    amount_nanos: i64,
}

impl Money9 {
    /// Nano-dollars in one dollar.
    pub const SCALE: i64 = 1_000_000_000;
    pub const ZERO: Self = Self::from_nanos(0);
    /// Nano-dollars in one four-decimal-place unit.
    const NANOS_PER_MONEY4: i64 = Self::SCALE / Money4::SCALE;
    /// Decimal places retained for ledger charges.
    const PLACES: i64 = 9;

    #[must_use]
    pub const fn from_nanos(amount_nanos: i64) -> Self {
        Self { amount_nanos }
    }

    #[must_use]
    pub const fn as_nanos(self) -> i64 {
        self.amount_nanos
    }

    #[must_use]
    pub fn from_money4(value: Money4) -> Option<Self> {
        value
            .as_scaled_i64()
            .checked_mul(Self::NANOS_PER_MONEY4)
            .map(Self::from_nanos)
    }

    #[must_use]
    pub fn round_half_up_to_money4(self) -> Money4 {
        let divisor = Self::NANOS_PER_MONEY4;
        let quotient = self.amount_nanos / divisor;
        let remainder = self.amount_nanos % divisor;
        Money4::from_scaled(
            quotient
                + if remainder >= divisor / 2 {
                    1
                } else if remainder <= -(divisor / 2) {
                    -1
                } else {
                    0
                },
        )
    }

    #[must_use]
    pub fn checked_add(self, other: Self) -> Option<Self> {
        self.amount_nanos
            .checked_add(other.amount_nanos)
            .map(Self::from_nanos)
    }

    #[must_use]
    pub fn checked_sub(self, other: Self) -> Option<Self> {
        self.amount_nanos
            .checked_sub(other.amount_nanos)
            .map(Self::from_nanos)
    }

    #[must_use]
    pub const fn saturating_add(self, other: Self) -> Self {
        Self::from_nanos(self.amount_nanos.saturating_add(other.amount_nanos))
    }

    #[must_use]
    pub const fn is_negative(self) -> bool {
        self.amount_nanos < 0
    }

    /// Parses a non-negative provider cost, rounding half up only below one nano-dollar.
    pub fn from_reported_cost_str(value: &str) -> Result<Self, String> {
        let invalid = || format!("cost `{value}` is not a decimal amount");
        let text = value.trim();
        if text.starts_with('-') {
            return Err(format!("cost `{value}` cannot be negative"));
        }
        let (mantissa, exponent) = match text.split_once(['e', 'E']) {
            Some((mantissa, exponent)) => {
                (mantissa, exponent.parse::<i32>().map_err(|_| invalid())?)
            }
            None => (text, 0),
        };
        let (integer, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let is_digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
        if integer.is_empty()
            || !is_digits(integer)
            || !is_digits(fraction)
            || mantissa.ends_with('.')
        {
            return Err(invalid());
        }
        // Only the first discarded digit affects half-up rounding.
        let significant =
            usize::try_from((Self::PLACES + 1 + i64::from(exponent)).max(0)).unwrap_or(usize::MAX);
        let fraction = fraction[..fraction.len().min(significant)].trim_end_matches('0');
        let overflow = || format!("cost `{value}` overflowed");
        let mut units = 0_i128;
        for digit in integer.bytes().chain(fraction.bytes()) {
            units = units
                .checked_mul(10)
                .and_then(|units| units.checked_add(i128::from(digit - b'0')))
                .ok_or_else(overflow)?;
        }
        if units == 0 {
            return Ok(Self::ZERO);
        }
        let scale = fraction.len() as i64 - i64::from(exponent);
        let nanos = if scale <= Self::PLACES {
            u32::try_from(Self::PLACES - scale)
                .ok()
                .and_then(|shift| 10_i128.checked_pow(shift))
                .and_then(|factor| units.checked_mul(factor))
                .ok_or_else(overflow)?
        } else {
            match u32::try_from(scale - Self::PLACES)
                .ok()
                .and_then(|excess| 10_i128.checked_pow(excess))
            {
                Some(divisor) => {
                    let remainder = units % divisor;
                    units / divisor + i128::from(remainder >= divisor - remainder)
                }
                None => 0,
            }
        };
        i64::try_from(nanos)
            .map(Self::from_nanos)
            .map_err(|_| overflow())
    }
}

impl std::fmt::Display for Money9 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let absolute = self.amount_nanos.unsigned_abs();
        let integer = absolute / Self::SCALE as u64;
        let fraction = absolute % Self::SCALE as u64;
        if self.is_negative() {
            f.write_str("-")?;
        }
        write!(f, "{integer}.{fraction:09}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMode {
    Password,
    Oidc,
    Oauth,
}

impl AuthMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::Oidc => "oidc",
            Self::Oauth => "oauth",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "password" => Some(Self::Password),
            "oidc" => Some(Self::Oidc),
            "oauth" => Some(Self::Oauth),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GlobalRole {
    PlatformAdmin,
    User,
}

impl GlobalRole {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PlatformAdmin => "platform_admin",
            Self::User => "user",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "platform_admin" => Some(Self::PlatformAdmin),
            "user" => Some(Self::User),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserStatus {
    Active,
    Invited,
    Disabled,
}

impl UserStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Invited => "invited",
            Self::Disabled => "disabled",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "active" => Some(Self::Active),
            "invited" => Some(Self::Invited),
            "disabled" => Some(Self::Disabled),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MembershipRole {
    Owner,
    Admin,
    Member,
}

impl MembershipRole {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Admin => "admin",
            Self::Member => "member",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "owner" => Some(Self::Owner),
            "admin" => Some(Self::Admin),
            "member" => Some(Self::Member),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelAccessMode {
    All,
    Restricted,
}

impl ModelAccessMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Restricted => "restricted",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "all" => Some(Self::All),
            "restricted" => Some(Self::Restricted),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetCadence {
    Daily,
    Weekly,
    Monthly,
}

impl BudgetCadence {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "daily" => Some(Self::Daily),
            "weekly" => Some(Self::Weekly),
            "monthly" => Some(Self::Monthly),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetWindow {
    pub period_start: OffsetDateTime,
    pub period_end: OffsetDateTime,
    pub observed_end: OffsetDateTime,
}

/// Compute the UTC enforcement window that contains `occurred_at`.
///
/// `observed_end` is one second past `occurred_at` (capped at `period_end`) so
/// spend sums include ledger rows stamped in the same second as the request.
#[must_use]
pub fn budget_window_utc(cadence: BudgetCadence, occurred_at: OffsetDateTime) -> BudgetWindow {
    let now_utc = occurred_at.to_offset(UtcOffset::UTC);
    let date = now_utc.date();
    let day_start = date.midnight().assume_offset(UtcOffset::UTC);

    let (period_start, period_end) = match cadence {
        BudgetCadence::Daily => (day_start, day_start + Duration::days(1)),
        BudgetCadence::Weekly => {
            let days_from_monday = i64::from(now_utc.weekday().number_days_from_monday());
            let start = day_start - Duration::days(days_from_monday);
            (start, start + Duration::days(7))
        }
        BudgetCadence::Monthly => {
            let start = date
                .replace_day(1)
                .expect("day 1 is valid for every month")
                .midnight()
                .assume_offset(UtcOffset::UTC);
            let (next_year, next_month) = next_calendar_month(date.year(), date.month());
            let end = Date::from_calendar_date(next_year, next_month, 1)
                .expect("day 1 is valid for every month")
                .midnight()
                .assume_offset(UtcOffset::UTC);
            (start, end)
        }
    };
    let observed_end = std::cmp::min(now_utc + Duration::seconds(1), period_end);

    BudgetWindow {
        period_start,
        period_end,
        observed_end,
    }
}

const fn next_calendar_month(year: i32, month: Month) -> (i32, Month) {
    match month {
        Month::January => (year, Month::February),
        Month::February => (year, Month::March),
        Month::March => (year, Month::April),
        Month::April => (year, Month::May),
        Month::May => (year, Month::June),
        Month::June => (year, Month::July),
        Month::July => (year, Month::August),
        Month::August => (year, Month::September),
        Month::September => (year, Month::October),
        Month::October => (year, Month::November),
        Month::November => (year, Month::December),
        Month::December => (year + 1, Month::January),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApiKeyOwnerKind {
    User,
    ServiceAccount,
}

impl ApiKeyOwnerKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::ServiceAccount => "service_account",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "user" => Some(Self::User),
            "service_account" => Some(Self::ServiceAccount),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceAccountStatus {
    Active,
    Disabled,
}

impl ServiceAccountStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Disabled => "disabled",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "active" => Some(Self::Active),
            "disabled" => Some(Self::Disabled),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApiKeyStatus {
    Active,
    Revoked,
}

impl ApiKeyStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Revoked => "revoked",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "active" => Some(Self::Active),
            "revoked" => Some(Self::Revoked),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApiKeyModelGrantMode {
    All,
    Explicit,
}

/// An API key's grant mode and the models it is granted, in id order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiKeyModelAccess {
    pub model_grant_mode: ApiKeyModelGrantMode,
    pub model_ids: Vec<Uuid>,
}

impl ApiKeyModelGrantMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Explicit => "explicit",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "all" => Some(Self::All),
            "explicit" => Some(Self::Explicit),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiKeyRecord {
    pub id: Uuid,
    pub public_id: String,
    pub secret_hash: String,
    pub name: String,
    pub status: ApiKeyStatus,
    pub model_grant_mode: ApiKeyModelGrantMode,
    pub owner_kind: ApiKeyOwnerKind,
    pub owner_user_id: Option<Uuid>,
    pub owner_team_id: Option<Uuid>,
    pub owner_service_account_id: Option<Uuid>,
    pub access: ApiKeyAccess,
    pub created_at: OffsetDateTime,
    pub last_used_at: Option<OffsetDateTime>,
    pub revoked_at: Option<OffsetDateTime>,
}

impl ApiKeyRecord {
    /// Whether the key can still authenticate: active and not revoked.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.status == ApiKeyStatus::Active && self.revoked_at.is_none()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewApiKeyRecord {
    pub name: String,
    pub public_id: String,
    pub secret_hash: String,
    pub model_grant_mode: ApiKeyModelGrantMode,
    pub owner_kind: ApiKeyOwnerKind,
    pub owner_user_id: Option<Uuid>,
    pub owner_team_id: Option<Uuid>,
    pub owner_service_account_id: Option<Uuid>,
    pub access: ApiKeyAccess,
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamRecord {
    pub team_id: Uuid,
    pub team_key: String,
    pub team_name: String,
    pub status: String,
    pub model_access_mode: ModelAccessMode,
    #[serde(default)]
    pub tags: Vec<RequestTag>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceAccountRecord {
    pub service_account_id: Uuid,
    pub team_id: Uuid,
    pub service_account_key: String,
    pub service_account_name: String,
    pub status: ServiceAccountStatus,
    pub model_access_mode: ModelAccessMode,
    pub metadata: Value,
    #[serde(default)]
    pub tags: Vec<RequestTag>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub disabled_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserRecord {
    pub user_id: Uuid,
    pub name: String,
    pub email: String,
    pub email_normalized: String,
    pub global_role: GlobalRole,
    pub auth_mode: AuthMode,
    pub status: UserStatus,
    pub must_change_password: bool,
    pub request_logging_enabled: bool,
    pub model_access_mode: ModelAccessMode,
    #[serde(default)]
    pub tags: Vec<RequestTag>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserPasswordAuthRecord {
    pub user_id: Uuid,
    pub password_hash: String,
    pub password_updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdentityUserRecord {
    pub user: UserRecord,
    pub team_id: Option<Uuid>,
    pub team_name: Option<String>,
    pub membership_role: Option<MembershipRole>,
    pub oidc_provider_id: Option<String>,
    pub oidc_provider_key: Option<String>,
    pub oauth_provider_id: Option<String>,
    pub oauth_provider_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TeamMembershipRecord {
    pub team_id: Uuid,
    pub user_id: Uuid,
    pub role: MembershipRole,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OidcProviderRecord {
    pub oidc_provider_id: String,
    pub provider_key: String,
    pub provider_type: String,
    pub label: String,
    pub issuer_url: String,
    pub client_id: String,
    pub client_secret_ref: String,
    pub scopes: Vec<String>,
    pub enabled: bool,
    pub jit: OidcJitPolicy,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OauthProviderRecord {
    pub oauth_provider_id: String,
    pub provider_key: String,
    pub provider_type: String,
    pub label: String,
    pub client_id: String,
    pub client_secret_ref: String,
    pub scopes: Vec<String>,
    pub allowed_email_domains: Vec<String>,
    pub sso_email_verification_enabled: bool,
    pub enabled: bool,
    pub jit: OauthJitPolicy,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OidcJitPolicy {
    pub enabled: bool,
    pub global_role: GlobalRole,
    pub membership: Option<OidcJitMembership>,
    pub request_logging_enabled: bool,
}

impl Default for OidcJitPolicy {
    fn default() -> Self {
        Self {
            enabled: false,
            global_role: GlobalRole::User,
            membership: None,
            request_logging_enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OidcJitMembership {
    pub team_key: String,
    pub role: MembershipRole,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OauthJitPolicy {
    pub enabled: bool,
    pub global_role: GlobalRole,
    pub membership: Option<OauthJitMembership>,
    pub request_logging_enabled: bool,
}

impl Default for OauthJitPolicy {
    fn default() -> Self {
        Self {
            enabled: false,
            global_role: GlobalRole::User,
            membership: None,
            request_logging_enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OauthJitMembership {
    pub team_key: String,
    pub role: MembershipRole,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OidcLoginStateRecord {
    pub state_hash: String,
    pub oidc_provider_id: String,
    pub nonce: String,
    pub pkce_verifier: String,
    pub redirect_to: String,
    pub login_hint: Option<String>,
    pub expires_at: OffsetDateTime,
    pub consumed_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OauthLoginStateRecord {
    pub state_hash: String,
    pub oauth_provider_id: String,
    pub pkce_verifier: String,
    pub redirect_to: String,
    pub login_hint: Option<String>,
    pub expires_at: OffsetDateTime,
    pub consumed_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpOauthStateRecord {
    pub state_hash: String,
    pub user_id: Uuid,
    pub mcp_server_id: Uuid,
    pub provider_key: String,
    pub pkce_verifier: String,
    pub redirect_to: String,
    pub resource: String,
    pub scopes: Vec<String>,
    /// The issuer the authorization response must come from (RFC 9207), for
    /// an authorization server configured on the server row.
    pub expected_issuer: Option<String>,
    /// Whether the authorization response must carry `iss`.
    pub issuer_required: bool,
    pub expires_at: OffsetDateTime,
    pub consumed_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
}

/// An OAuth client that Oceans registered with an upstream MCP authorization
/// server through RFC 7591 dynamic client registration. The client secret and
/// registration access token stay in the encrypted blob.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpOauthClientRecord {
    pub mcp_server_id: Uuid,
    pub issuer: String,
    pub redirect_uri: String,
    pub client_id: String,
    pub token_endpoint_auth_method: String,
    pub secret_ciphertext: Option<String>,
    pub secret_nonce: Option<String>,
    pub secret_key_id: Option<String>,
    pub client_secret_expires_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserOidcAuthRecord {
    pub user_id: Uuid,
    pub oidc_provider_id: String,
    pub subject: String,
    pub email_claim: Option<String>,
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserOauthAuthRecord {
    pub user_id: Uuid,
    pub oauth_provider_id: String,
    pub subject: String,
    pub email_claim: Option<String>,
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PasswordInvitationRecord {
    pub invitation_id: Uuid,
    pub user_id: Uuid,
    pub token_hash: String,
    pub expires_at: OffsetDateTime,
    pub consumed_at: Option<OffsetDateTime>,
    pub revoked_at: Option<OffsetDateTime>,
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserSessionRecord {
    pub session_id: Uuid,
    pub user_id: Uuid,
    pub token_hash: String,
    pub expires_at: OffsetDateTime,
    pub created_at: OffsetDateTime,
    pub last_seen_at: OffsetDateTime,
    pub revoked_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BudgetAlertChannel {
    Email,
}

impl BudgetAlertChannel {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Email => "email",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "email" => Some(Self::Email),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BudgetAlertDeliveryStatus {
    Pending,
    Sent,
    Failed,
}

impl BudgetAlertDeliveryStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Sent => "sent",
            Self::Failed => "failed",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "pending" => Some(Self::Pending),
            "sent" => Some(Self::Sent),
            "failed" => Some(Self::Failed),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudgetAlertRecord {
    pub budget_alert_id: Uuid,
    pub ownership_scope_key: String,
    pub owner_kind: ApiKeyOwnerKind,
    pub owner_id: Uuid,
    pub owner_name: String,
    pub budget_id: Uuid,
    pub cadence: BudgetCadence,
    pub threshold_bps: i32,
    pub window_start: OffsetDateTime,
    pub window_end: OffsetDateTime,
    pub spend_before_usd: Money4,
    pub spend_after_usd: Money4,
    pub remaining_budget_usd: Money4,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudgetAlertDeliveryRecord {
    pub budget_alert_delivery_id: Uuid,
    pub budget_alert_id: Uuid,
    pub channel: BudgetAlertChannel,
    pub delivery_status: BudgetAlertDeliveryStatus,
    pub recipient: Option<String>,
    pub provider_message_id: Option<String>,
    pub failure_reason: Option<String>,
    pub queued_at: OffsetDateTime,
    pub last_attempted_at: Option<OffsetDateTime>,
    pub sent_at: Option<OffsetDateTime>,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudgetAlertDispatchTask {
    pub alert: BudgetAlertRecord,
    pub delivery: BudgetAlertDeliveryRecord,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudgetAlertHistoryQuery {
    pub page: u32,
    pub page_size: u32,
    pub owner_kind: Option<ApiKeyOwnerKind>,
    pub channel: Option<BudgetAlertChannel>,
    pub delivery_status: Option<BudgetAlertDeliveryStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudgetAlertHistoryRecord {
    pub budget_alert_id: Uuid,
    pub owner_kind: ApiKeyOwnerKind,
    pub owner_id: Uuid,
    pub owner_name: String,
    pub channel: BudgetAlertChannel,
    pub delivery_status: BudgetAlertDeliveryStatus,
    pub recipient_summary: String,
    pub threshold_bps: i32,
    pub cadence: BudgetCadence,
    pub window_start: OffsetDateTime,
    pub window_end: OffsetDateTime,
    pub spend_before_usd: Money4,
    pub spend_after_usd: Money4,
    pub remaining_budget_usd: Money4,
    pub created_at: OffsetDateTime,
    pub last_attempted_at: Option<OffsetDateTime>,
    pub sent_at: Option<OffsetDateTime>,
    pub failure_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudgetAlertHistoryPage {
    pub items: Vec<BudgetAlertHistoryRecord>,
    pub page: u32,
    pub page_size: u32,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpendDailyAggregateRecord {
    pub day_start: OffsetDateTime,
    /// Exact, so a sum over days rounds to $0.0001 only once.
    pub priced_cost_usd: Money9,
    pub priced_request_count: i64,
    pub unpriced_request_count: i64,
    pub usage_missing_request_count: i64,
    pub uncached_input_tokens: Option<i64>,
    pub cache_read_tokens: Option<i64>,
    pub cache_write_tokens: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpendOwnerAggregateRecord {
    pub owner_kind: ApiKeyOwnerKind,
    pub owner_id: Uuid,
    pub owner_name: String,
    pub priced_cost_usd: Money4,
    pub priced_request_count: i64,
    pub unpriced_request_count: i64,
    pub usage_missing_request_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpendModelAggregateRecord {
    pub model_key: String,
    pub priced_cost_usd: Money4,
    pub priced_request_count: i64,
    pub unpriced_request_count: i64,
    pub usage_missing_request_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CacheUsageAggregateRecord {
    pub uncached_input_tokens: Option<i64>,
    pub cache_read_tokens: Option<i64>,
    pub cache_write_tokens: Option<i64>,
}

/// Token volumes for one grouping key over one UTC day. Cache buckets only sum events whose
/// provider reported a cache split, so `input_tokens` can exceed their total; the difference is
/// input with no cache breakdown.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct TokenUsageBuckets {
    pub request_count: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub uncached_input_tokens: i64,
    pub cache_read_tokens: i64,
    pub cache_write_tokens: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpendOwnerTokenDailyRecord {
    pub day_start: OffsetDateTime,
    pub owner_kind: ApiKeyOwnerKind,
    pub owner_id: Uuid,
    pub owner_name: String,
    pub tokens: TokenUsageBuckets,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpendModelTokenDailyRecord {
    pub day_start: OffsetDateTime,
    pub model_key: String,
    pub tokens: TokenUsageBuckets,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FocusExportAggregateRecord {
    pub day_start: OffsetDateTime,
    pub owner_kind: ApiKeyOwnerKind,
    pub owner_id: Uuid,
    pub owner_name: String,
    pub owner_tags: Vec<RequestTag>,
    pub model_id: Option<Uuid>,
    pub model_key: String,
    pub provider_key: String,
    pub upstream_model: String,
    pub pricing_status: UsagePricingStatus,
    pub pricing_row_id: Option<Uuid>,
    pub prompt_tokens: i64,
    pub uncached_input_tokens: Option<i64>,
    pub cache_read_tokens: Option<i64>,
    pub cache_write_tokens: Option<i64>,
    pub completion_tokens: i64,
    pub total_tokens: i64,
    pub request_count: i64,
    pub computed_cost_usd: Money4,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FocusExportDiagnosticsRecord {
    pub unpriced_request_count: i64,
    pub usage_missing_request_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageLeaderboardHarnessRecord {
    pub key: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageLeaderboardUserRecord {
    pub user_id: Uuid,
    pub user_name: String,
    pub priced_cost_usd: Money4,
    pub total_request_count: i64,
    pub top_model_key: Option<String>,
    pub most_used_harness: Option<UsageLeaderboardHarnessRecord>,
    pub tool_cardinality_averages: RequestToolCardinalityAverages,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageLeaderboardBucketRecord {
    pub user_id: Uuid,
    pub bucket_start: OffsetDateTime,
    pub priced_cost_usd: Money4,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HarnessUsageLeaderRecord {
    pub agent_harness_key: String,
    pub agent_harness_label: String,
    pub request_count: i64,
    pub prompt_tokens: Option<i64>,
    pub completion_tokens: Option<i64>,
    pub total_tokens: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HarnessUsageBucketRecord {
    pub agent_harness_key: String,
    pub bucket_start: OffsetDateTime,
    pub request_count: i64,
}

/// Per-day request volume for one user and one agent harness.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HarnessUsageDailyRecord {
    pub day_start: OffsetDateTime,
    pub agent_harness_key: String,
    pub agent_harness_label: String,
    pub request_count: i64,
    pub total_tokens: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageLedgerRecord {
    pub usage_event_id: Uuid,
    pub request_id: String,
    pub ownership_scope_key: String,
    pub api_key_id: Uuid,
    pub user_id: Option<Uuid>,
    pub team_id: Option<Uuid>,
    pub service_account_id: Option<Uuid>,
    pub actor_user_id: Option<Uuid>,
    pub model_id: Option<Uuid>,
    #[serde(default)]
    pub model_route_id: Option<Uuid>,
    pub provider_key: String,
    pub upstream_model: String,
    pub prompt_tokens: Option<i64>,
    #[serde(default)]
    pub uncached_input_tokens: Option<i64>,
    #[serde(default)]
    pub cache_read_tokens: Option<i64>,
    #[serde(default)]
    pub cache_write_tokens: Option<i64>,
    /// The 1-hour-TTL share of `cache_write_tokens`; the rest are 5-minute writes.
    #[serde(default)]
    pub cache_write_1h_tokens: Option<i64>,
    pub completion_tokens: Option<i64>,
    /// Image tokens the provider reported within `completion_tokens`.
    #[serde(default)]
    pub image_output_tokens: Option<i64>,
    pub total_tokens: Option<i64>,
    pub provider_usage: Value,
    pub pricing_status: UsagePricingStatus,
    pub unpriced_reason: Option<String>,
    pub pricing_row_id: Option<Uuid>,
    pub pricing_provider_id: Option<String>,
    pub pricing_model_id: Option<String>,
    pub pricing_source: Option<String>,
    pub pricing_source_etag: Option<String>,
    pub pricing_source_fetched_at: Option<OffsetDateTime>,
    pub pricing_last_updated: Option<String>,
    pub input_cost_per_million_tokens: Option<Money4>,
    pub output_cost_per_million_tokens: Option<Money4>,
    #[serde(default)]
    pub cache_read_cost_per_million_tokens: Option<Money4>,
    #[serde(default)]
    pub cache_write_cost_per_million_tokens: Option<Money4>,
    /// Rate that priced `cache_write_1h_tokens`.
    #[serde(default)]
    pub cache_write_1h_cost_per_million_tokens: Option<Money4>,
    #[serde(default)]
    pub image_output_cost_per_million_tokens: Option<Money4>,
    /// Context tier threshold that priced this event; `None` for the base
    /// rate, route overrides, and provider-reported cost.
    #[serde(default)]
    pub pricing_tier_above_input_tokens: Option<i64>,
    /// Tier the caller asked for, after route and policy; `None` when none was asked.
    #[serde(default)]
    pub requested_service_tier: Option<ServiceTier>,
    /// Tier the provider reported serving; `None` when the response did not say.
    #[serde(default)]
    pub served_service_tier: Option<ServiceTier>,
    pub computed_cost_usd: Money9,
    pub occurred_at: OffsetDateTime,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UsagePricingStatus {
    Priced,
    Unpriced,
    UsageMissing,
    LegacyEstimated,
}

impl UsagePricingStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Priced => "priced",
            Self::Unpriced => "unpriced",
            Self::UsageMissing => "usage_missing",
            Self::LegacyEstimated => "legacy_estimated",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "priced" => Some(Self::Priced),
            "unpriced" => Some(Self::Unpriced),
            "usage_missing" => Some(Self::UsageMissing),
            "legacy_estimated" => Some(Self::LegacyEstimated),
            _ => None,
        }
    }

    #[must_use]
    pub const fn counts_toward_spend(self) -> bool {
        matches!(self, Self::Priced | Self::LegacyEstimated)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RequestTag {
    pub key: String,
    pub value: String,
}

pub const MAX_ENTITY_TAGS: usize = 5;
pub const MAX_TAG_KEY_LEN: usize = 32;
pub const MAX_TAG_VALUE_LEN: usize = 64;

pub fn validate_entity_tags(
    tags: &[RequestTag],
    context: &str,
) -> Result<Vec<RequestTag>, crate::GatewayError> {
    let mut seen = BTreeSet::new();
    let mut normalized = Vec::with_capacity(tags.len());
    for tag in tags {
        let tag = RequestTag {
            key: validate_tag_key(&tag.key, context)?,
            value: validate_tag_value(&tag.value, context)?,
        };
        if matches!(tag.key.as_str(), "service" | "component" | "env") {
            return Err(crate::GatewayError::InvalidRequest(format!(
                "{context} may not redefine reserved tag key `{}`",
                tag.key
            )));
        }
        if !seen.insert(tag.key.clone()) {
            return Err(crate::GatewayError::InvalidRequest(format!(
                "{context} contains duplicate tag key `{}`",
                tag.key
            )));
        }
        normalized.push(tag);
    }

    if normalized.len() > MAX_ENTITY_TAGS {
        return Err(crate::GatewayError::InvalidRequest(format!(
            "{context} supports at most {MAX_ENTITY_TAGS} tags"
        )));
    }

    Ok(normalized)
}

pub fn validate_tag_key(value: &str, context: &str) -> Result<String, crate::GatewayError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(crate::GatewayError::InvalidRequest(format!(
            "{context} key cannot be empty"
        )));
    }
    if trimmed.len() > MAX_TAG_KEY_LEN {
        return Err(crate::GatewayError::InvalidRequest(format!(
            "{context} key `{trimmed}` exceeds {MAX_TAG_KEY_LEN} characters"
        )));
    }

    let mut chars = trimmed.chars();
    let Some(first) = chars.next() else {
        return Err(crate::GatewayError::InvalidRequest(format!(
            "{context} key cannot be empty"
        )));
    };
    if !first.is_ascii_lowercase() {
        return Err(crate::GatewayError::InvalidRequest(format!(
            "{context} key `{trimmed}` must start with a lowercase ASCII letter"
        )));
    }
    if !chars
        .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '-' | '_' | '.'))
    {
        return Err(crate::GatewayError::InvalidRequest(format!(
            "{context} key `{trimmed}` may only contain lowercase ASCII letters, digits, `.`, `_`, or `-`"
        )));
    }

    Ok(trimmed.to_string())
}

pub fn validate_tag_value(value: &str, context: &str) -> Result<String, crate::GatewayError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(crate::GatewayError::InvalidRequest(format!(
            "{context} value cannot be empty"
        )));
    }
    if trimmed.len() > MAX_TAG_VALUE_LEN {
        return Err(crate::GatewayError::InvalidRequest(format!(
            "{context} value `{trimmed}` exceeds {MAX_TAG_VALUE_LEN} characters"
        )));
    }
    if !trimmed.chars().all(|ch| {
        ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '-' | '_' | '.' | '/' | ':')
    }) {
        return Err(crate::GatewayError::InvalidRequest(format!(
            "{context} value `{trimmed}` may only contain lowercase ASCII letters, digits, `.`, `_`, `-`, `/`, or `:`"
        )));
    }

    Ok(trimmed.to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RequestTags {
    pub service: Option<String>,
    pub component: Option<String>,
    pub env: Option<String>,
    #[serde(default)]
    pub bespoke: Vec<RequestTag>,
}

impl RequestTags {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.service.is_none()
            && self.component.is_none()
            && self.env.is_none()
            && self.bespoke.is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestLogRecord {
    pub request_log_id: Uuid,
    pub request_id: String,
    pub api_key_id: Uuid,
    pub user_id: Option<Uuid>,
    pub team_id: Option<Uuid>,
    pub service_account_id: Option<Uuid>,
    pub model_key: String,
    pub resolved_model_key: String,
    pub provider_key: String,
    pub status_code: Option<i64>,
    pub latency_ms: Option<i64>,
    pub prompt_tokens: Option<i64>,
    pub completion_tokens: Option<i64>,
    pub total_tokens: Option<i64>,
    pub error_code: Option<String>,
    pub has_payload: bool,
    pub request_payload_truncated: bool,
    pub response_payload_truncated: bool,
    pub request_tags: RequestTags,
    pub tool_cardinality: RequestToolCardinality,
    pub user_agent_raw: Option<String>,
    pub agent_harness_key: String,
    pub agent_harness_label: String,
    pub metadata: Map<String, Value>,
    pub occurred_at: OffsetDateTime,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct RequestToolCardinality {
    pub referenced_mcp_server_count: Option<i64>,
    pub exposed_tool_count: Option<i64>,
    pub invoked_tool_count: Option<i64>,
    pub filtered_tool_count: Option<i64>,
    /// Tools declared in the client request body, before any MCP grant inventory replaces
    /// `exposed_tool_count`.
    pub request_tool_count: Option<i64>,
    /// Distinct tool names the model called, whereas `invoked_tool_count` counts every call.
    pub invoked_distinct_tool_count: Option<i64>,
    /// Calls among `invoked_tool_count` that target MCP tools: provider-run MCP calls and
    /// client tools named `mcp__<server>__<tool>`.
    pub invoked_mcp_tool_count: Option<i64>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq)]
pub struct RequestToolCardinalityAverages {
    pub referenced_mcp_server_count: Option<f64>,
    pub exposed_tool_count: Option<f64>,
    pub invoked_tool_count: Option<f64>,
    pub filtered_tool_count: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestLogPayloadRecord {
    pub request_log_id: Uuid,
    pub request_json: Value,
    pub response_json: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequestAttemptStatus {
    Success,
    ProviderError,
    StreamStartError,
    StreamError,
}

impl RequestAttemptStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::ProviderError => "provider_error",
            Self::StreamStartError => "stream_start_error",
            Self::StreamError => "stream_error",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "success" => Some(Self::Success),
            "provider_error" => Some(Self::ProviderError),
            "stream_start_error" => Some(Self::StreamStartError),
            "stream_error" => Some(Self::StreamError),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestAttemptRecord {
    pub request_attempt_id: Uuid,
    pub request_log_id: Uuid,
    pub request_id: String,
    pub attempt_number: i64,
    pub route_id: Uuid,
    pub provider_key: String,
    pub upstream_model: String,
    pub status: RequestAttemptStatus,
    pub status_code: Option<i64>,
    pub error_code: Option<String>,
    pub error_detail: Option<String>,
    pub error_detail_truncated: bool,
    pub retryable: bool,
    pub terminal: bool,
    pub produced_final_response: bool,
    pub stream: bool,
    pub started_at: OffsetDateTime,
    pub completed_at: Option<OffsetDateTime>,
    pub latency_ms: Option<i64>,
    pub metadata: Map<String, Value>,
}

pub const MAX_REQUEST_LOG_PAGE_SIZE: u32 = 200;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RequestLogQuery {
    pub page: u32,
    pub page_size: u32,
    pub request_id: Option<String>,
    pub model_key: Option<String>,
    pub provider_key: Option<String>,
    pub status_code: Option<i64>,
    pub user_id: Option<Uuid>,
    pub team_id: Option<Uuid>,
    pub service_account_id: Option<Uuid>,
    pub service: Option<String>,
    pub component: Option<String>,
    pub env: Option<String>,
    pub tag_key: Option<String>,
    pub tag_value: Option<String>,
    /// Case-insensitive substring match on model keys or user name/email.
    pub q: Option<String>,
    /// Only logs whose priced usage cost is strictly above this many nano-dollars.
    #[serde(default)]
    pub min_cost_usd_nanos: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestLogPage {
    pub items: Vec<RequestLogRecord>,
    pub page: u32,
    pub page_size: u32,
    pub total: u64,
    /// True when `total` is a lower-bound cap rather than an exact count of all matching rows.
    #[serde(default)]
    pub total_capped: bool,
    /// True when at least one additional matching row exists beyond the current page.
    #[serde(default)]
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestLogDetail {
    pub log: RequestLogRecord,
    pub payload: Option<RequestLogPayloadRecord>,
    pub attempts: Vec<RequestAttemptRecord>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RequestLogRetentionWindow {
    #[serde(rename = "1d")]
    OneDay,
    #[serde(rename = "3d")]
    ThreeDays,
    #[serde(rename = "7d")]
    SevenDays,
}

impl RequestLogRetentionWindow {
    #[must_use]
    pub const fn days(self) -> i64 {
        match self {
            Self::OneDay => 1,
            Self::ThreeDays => 3,
            Self::SevenDays => 7,
        }
    }

    #[must_use]
    pub fn cutoff_at(self, now: OffsetDateTime) -> OffsetDateTime {
        now - time::Duration::days(self.days())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestLogPurgeResult {
    pub cutoff: OffsetDateTime,
    pub dry_run: bool,
    pub matched_count: u64,
    pub deleted_count: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpToolInvocationStatus {
    Success,
    Unauthorized,
    PolicyDenied,
    UpstreamError,
    GatewayError,
    Timeout,
    InvalidRequest,
}

impl McpToolInvocationStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Unauthorized => "unauthorized",
            Self::PolicyDenied => "policy_denied",
            Self::UpstreamError => "upstream_error",
            Self::GatewayError => "gateway_error",
            Self::Timeout => "timeout",
            Self::InvalidRequest => "invalid_request",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "success" => Some(Self::Success),
            "unauthorized" => Some(Self::Unauthorized),
            "policy_denied" => Some(Self::PolicyDenied),
            "upstream_error" => Some(Self::UpstreamError),
            "gateway_error" => Some(Self::GatewayError),
            "timeout" => Some(Self::Timeout),
            "invalid_request" => Some(Self::InvalidRequest),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpToolPolicyResult {
    Allowed,
    Denied,
    NotEvaluated,
}

impl McpToolPolicyResult {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Allowed => "allowed",
            Self::Denied => "denied",
            Self::NotEvaluated => "not_evaluated",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "allowed" => Some(Self::Allowed),
            "denied" => Some(Self::Denied),
            "not_evaluated" => Some(Self::NotEvaluated),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalMcpTransport {
    StreamableHttp,
}

impl ExternalMcpTransport {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StreamableHttp => "streamable_http",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "streamable_http" => Some(Self::StreamableHttp),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalMcpServerStatus {
    Active,
    Disabled,
}

impl ExternalMcpServerStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Disabled => "disabled",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "active" => Some(Self::Active),
            "disabled" => Some(Self::Disabled),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalMcpAuthMode {
    None,
    GatewayStaticHeader,
    GatewayBearerToken,
    UserPassthrough,
    OauthObo,
}

impl ExternalMcpAuthMode {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::GatewayStaticHeader => "gateway_static_header",
            Self::GatewayBearerToken => "gateway_bearer_token",
            Self::UserPassthrough => "user_passthrough",
            Self::OauthObo => "oauth_obo",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "none" => Some(Self::None),
            "gateway_static_header" => Some(Self::GatewayStaticHeader),
            "gateway_bearer_token" => Some(Self::GatewayBearerToken),
            "user_passthrough" => Some(Self::UserPassthrough),
            "oauth_obo" => Some(Self::OauthObo),
            _ => None,
        }
    }

    #[must_use]
    pub const fn supports_gateway_discovery(self) -> bool {
        matches!(
            self,
            Self::None | Self::GatewayStaticHeader | Self::GatewayBearerToken
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExternalMcpDiscoveryStatus {
    Success,
    Failed,
    AuthRequired,
    Disabled,
}

impl ExternalMcpDiscoveryStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Failed => "failed",
            Self::AuthRequired => "auth_required",
            Self::Disabled => "disabled",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "success" => Some(Self::Success),
            "failed" => Some(Self::Failed),
            "auth_required" => Some(Self::AuthRequired),
            "disabled" => Some(Self::Disabled),
            _ => None,
        }
    }
}

/// Who may be granted a server's tools, and who sees it in the admin catalog.
/// See `docs/adr/2026-10-17-delegated-mcp-server-ownership.md`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpServerVisibility {
    /// Only subjects of the owning team can be granted the server's tools.
    Team,
    /// Published to the organisation catalog.
    #[default]
    Organisation,
}

impl McpServerVisibility {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Team => "team",
            Self::Organisation => "organisation",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "team" => Some(Self::Team),
            "organisation" => Some(Self::Organisation),
            _ => None,
        }
    }
}

/// The accountable owner of an MCP server. The default is platform-owned and
/// published to the organisation, which is what every server was before
/// ownership existed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerOwnership {
    /// The owning team; `None` means the platform owns the server.
    pub owner_team_id: Option<Uuid>,
    pub owner_contact: Option<String>,
    pub visibility: McpServerVisibility,
}

impl McpServerOwnership {
    #[must_use]
    pub fn team(team_id: Uuid, owner_contact: Option<String>) -> Self {
        Self {
            owner_team_id: Some(team_id),
            owner_contact,
            visibility: McpServerVisibility::Team,
        }
    }

    #[must_use]
    pub fn owned_by(&self, team_id: Uuid) -> bool {
        self.owner_team_id == Some(team_id)
    }

    /// Whether a caller whose current team is `team_id` can reach the server:
    /// it is published to the organisation, or that team owns it. This is the
    /// one visibility rule every access path applies; the store's
    /// `list_team_only_mcp_server_ids_outside` and `is_mcp_server_hidden_from`
    /// are its SQL form, and a store test holds them to it.
    #[must_use]
    pub fn is_reachable_from(&self, team_id: Option<Uuid>) -> bool {
        mcp_server_reachable_from(self.visibility, self.owner_team_id, team_id)
    }
}

/// The server columns a store reads under the write lock to check a
/// [`McpServerOwnershipGuard`].
#[derive(Debug, Clone, Copy)]
pub struct McpServerGuardRow<'a> {
    pub mcp_server_id: Uuid,
    pub owner_team_id: Option<Uuid>,
    pub visibility: McpServerVisibility,
    pub server_url: &'a str,
    pub auth_mode: ExternalMcpAuthMode,
    pub auth_config: &'a Map<String, Value>,
}

impl<'a> McpServerGuardRow<'a> {
    #[must_use]
    pub fn of(server: &'a ExternalMcpServerRecord) -> Self {
        Self {
            mcp_server_id: server.mcp_server_id,
            owner_team_id: server.ownership.owner_team_id,
            visibility: server.ownership.visibility,
            server_url: &server.server_url,
            auth_mode: server.auth_mode,
            auth_config: &server.auth_config,
        }
    }
}

/// The owner and visibility a grant or credential write was authorized
/// against. A store write that carries one happens only while the server
/// still has them, checked in the same transaction with the server row
/// locked; otherwise it is a conflict and nothing is written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpServerOwnershipGuard {
    pub mcp_server_id: Uuid,
    pub owner_team_id: Option<Uuid>,
    pub visibility: McpServerVisibility,
    /// When set, the server must also still have this URL. Credential writes
    /// pin it, so a credential is never stored for a destination it was not
    /// authorized for.
    pub server_url: Option<String>,
    /// When set, the server must also still have this auth mode and config.
    /// OAuth writes pin it, so a token bundle or registered client is never
    /// stored for endpoints a settings change has since replaced.
    pub auth_settings: Option<(ExternalMcpAuthMode, Map<String, Value>)>,
}

/// The rule behind [`McpServerOwnership::is_reachable_from`], for callers that
/// hold only a server's visibility and owning team.
#[must_use]
pub fn mcp_server_reachable_from(
    visibility: McpServerVisibility,
    owner_team_id: Option<Uuid>,
    team_id: Option<Uuid>,
) -> bool {
    visibility == McpServerVisibility::Organisation
        || owner_team_id.is_some_and(|owner| Some(owner) == team_id)
}

impl McpServerOwnershipGuard {
    /// [`McpServerOwnership::is_reachable_from`] for the server this guard pins.
    #[must_use]
    pub fn is_reachable_from(&self, team_id: Option<Uuid>) -> bool {
        mcp_server_reachable_from(self.visibility, self.owner_team_id, team_id)
    }

    #[must_use]
    pub fn of(server: &ExternalMcpServerRecord) -> Self {
        Self {
            mcp_server_id: server.mcp_server_id,
            owner_team_id: server.ownership.owner_team_id,
            visibility: server.ownership.visibility,
            server_url: None,
            auth_settings: None,
        }
    }

    /// Also requires the server's current URL, auth mode and auth config, the
    /// settings an OAuth exchange or registration ran against.
    #[must_use]
    pub fn with_auth_settings(self, server: &ExternalMcpServerRecord) -> Self {
        let mut guard = self.with_server_url(&server.server_url);
        guard.auth_settings = Some((server.auth_mode, server.auth_config.clone()));
        guard
    }

    /// Also requires the server's current URL.
    #[must_use]
    pub fn with_server_url(mut self, server_url: &str) -> Self {
        self.server_url = Some(server_url.to_string());
        self
    }

    /// Whether a server row read under the write lock still matches.
    #[must_use]
    pub fn matches(&self, server: &McpServerGuardRow<'_>) -> bool {
        self.mcp_server_id == server.mcp_server_id
            && self.owner_team_id == server.owner_team_id
            && self.visibility == server.visibility
            && self
                .server_url
                .as_deref()
                .is_none_or(|url| url == server.server_url)
            && self
                .auth_settings
                .as_ref()
                .is_none_or(|(auth_mode, auth_config)| {
                    *auth_mode == server.auth_mode && auth_config == server.auth_config
                })
    }

    /// The conflict a store returns when the server no longer matches.
    #[must_use]
    pub fn conflict(&self) -> crate::StoreError {
        crate::StoreError::Conflict(format!(
            "external MCP server `{}` changed owner or visibility; reload it and try again",
            self.mcp_server_id
        ))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalMcpServerRecord {
    pub mcp_server_id: Uuid,
    pub server_key: String,
    pub display_name: String,
    pub description: Option<String>,
    pub transport: ExternalMcpTransport,
    pub server_url: String,
    pub auth_mode: ExternalMcpAuthMode,
    pub auth_config: Map<String, Value>,
    pub timeout_ms: i64,
    pub status: ExternalMcpServerStatus,
    pub last_discovery_status: Option<ExternalMcpDiscoveryStatus>,
    pub last_discovery_at: Option<OffsetDateTime>,
    pub last_successful_discovery_at: Option<OffsetDateTime>,
    pub last_error_summary: Option<String>,
    pub last_tool_count: Option<i64>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub disabled_at: Option<OffsetDateTime>,
    pub ownership: McpServerOwnership,
    /// Set once a team has owned the server, until a platform admin saves its
    /// settings: a team may have chosen its URL and auth endpoints, which a
    /// platform admin has not vouched for.
    pub team_destinations: bool,
    /// Hold new and changed tools until an admin approves them.
    #[serde(default)]
    pub approve_tool_changes: bool,
}

impl ExternalMcpServerRecord {
    /// Whether the server's traffic keeps the public-address guard: it is
    /// team-owned, or a team set destinations no platform admin has vouched
    /// for since, so a takeover never widens where they can reach.
    #[must_use]
    pub fn guards_destinations(&self) -> bool {
        self.ownership.owner_team_id.is_some() || self.team_destinations
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewExternalMcpServerRecord {
    pub server_key: String,
    pub display_name: String,
    pub description: Option<String>,
    pub transport: ExternalMcpTransport,
    pub server_url: String,
    pub auth_mode: ExternalMcpAuthMode,
    pub auth_config: Map<String, Value>,
    pub timeout_ms: i64,
    pub ownership: McpServerOwnership,
    pub created_at: OffsetDateTime,
    #[serde(default)]
    pub approve_tool_changes: bool,
}

/// A settings save. The owning team is changed only by
/// [`TransferExternalMcpServerOwnershipRecord`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateExternalMcpServerRecord {
    pub mcp_server_id: Uuid,
    pub display_name: String,
    pub description: Option<String>,
    pub server_url: String,
    pub auth_mode: ExternalMcpAuthMode,
    pub auth_config: Map<String, Value>,
    pub timeout_ms: i64,
    /// `None` keeps the contact the server has when the write runs, read under
    /// the write lock; `Some(None)` clears it.
    pub owner_contact: Option<Option<String>>,
    /// A change to `team` is refused while access would be stranded, checked
    /// in the same write exactly as a narrowing transfer is, so a server is
    /// never left narrowed without the settings saved with it.
    pub visibility: McpServerVisibility,
    /// When set and the URL changes, the save fails with a conflict while the
    /// server holds a user-scoped, `secret_ref` or other team's credential,
    /// counted under the write lock, since the gateway would send it to the new
    /// URL. Set for team admins.
    pub retarget_owner_credentials_only: bool,
    /// When set, the save also needs the server to still have this URL and
    /// these auth settings, checked under the write lock, so a stale form
    /// cannot overwrite a newer change, such as bring back a removed secret.
    pub expected_server: Option<McpServerOwnershipGuard>,
    /// The owning team the caller was authorized against. The save fails with a
    /// conflict when the server has changed owner since.
    pub expected_owner_team_id: Option<Uuid>,
    /// The visibility the caller's change was authorized against, checked the
    /// same way, so a save cannot republish a server another request narrowed.
    pub expected_visibility: McpServerVisibility,
    /// Set for a platform admin: the save vouches for the server's
    /// destinations, clearing [`ExternalMcpServerRecord::team_destinations`].
    pub vouch_for_destinations: bool,
    pub updated_at: OffsetDateTime,
    pub approve_tool_changes: bool,
}

/// The outcome of [`UpdateExternalMcpServerRecord`]. `previous` is `None`
/// when the save changed nothing.
#[derive(Debug, Clone)]
pub struct ExternalMcpServerUpdate {
    pub current: ExternalMcpServerRecord,
    pub previous: Option<ExternalMcpServerRecord>,
    /// Users' OAuth bindings the save revoked because the endpoints that issued
    /// them changed, as they stand after the revoke.
    pub revoked_oauth_bindings: Vec<McpUpstreamCredentialBindingRecord>,
}

impl ExternalMcpServerUpdate {
    #[must_use]
    pub fn unchanged(current: ExternalMcpServerRecord) -> Self {
        Self {
            current,
            previous: None,
            revoked_oauth_bindings: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferExternalMcpServerOwnershipRecord {
    pub mcp_server_id: Uuid,
    pub ownership: McpServerOwnership,
    /// When set, the write happens only if the server still has exactly this
    /// ownership, checked under the write lock; otherwise it is a conflict.
    /// Rollbacks use it so they never overwrite a newer transfer.
    pub expected_ownership: Option<McpServerOwnership>,
    /// When the new ownership limits the server to a team, refuse the write
    /// while access would be stranded: a grant held outside that team, or one
    /// of the server's tools in an active tool set. Checked inside the write
    /// with the server row locked, so a racing grant either is counted or is
    /// refused by its own guard.
    pub require_no_stranded_access: bool,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalMcpToolRecord {
    pub mcp_tool_id: Uuid,
    pub mcp_server_id: Uuid,
    pub upstream_name: String,
    pub display_name: String,
    pub description: Option<String>,
    pub input_schema: Value,
    #[serde(default)]
    pub metadata: McpToolMetadata,
    /// Admin tags and annotation overrides. Discovery never writes them.
    #[serde(default)]
    pub policy: crate::mcp_tool_policy::McpToolPolicy,
    /// Approval state. The definition fields hold the served version.
    #[serde(default)]
    pub review: crate::mcp_tool_review::McpToolReviewState,
    pub schema_hash: String,
    pub schema_version: i64,
    pub is_active: bool,
    pub first_discovered_at: OffsetDateTime,
    pub last_discovered_at: OffsetDateTime,
    pub deactivated_at: Option<OffsetDateTime>,
}

/// Optional members of an upstream MCP tool definition, stored as declared.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct McpToolMetadata {
    pub title: Option<String>,
    /// Behaviour hints such as `readOnlyHint`, kept with their upstream names.
    pub annotations: Option<Map<String, Value>>,
    pub output_schema: Option<Value>,
}

impl McpToolMetadata {
    /// Reads a boolean hint such as `readOnlyHint`. Absent or non-boolean
    /// values return `None`, so callers can apply the protocol defaults.
    #[must_use]
    pub fn hint(&self, name: &str) -> Option<bool> {
        self.annotations.as_ref()?.get(name)?.as_bool()
    }
}

/// One active tool an API key is granted, directly or through an active tool
/// set, with the server key its MCP server list is checked against.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpApiKeyToolAccess {
    pub api_key_id: Uuid,
    pub mcp_tool_id: Uuid,
    pub mcp_server_id: Uuid,
    pub server_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpCatalogToolRecord {
    pub server: ExternalMcpServerRecord,
    pub tool: ExternalMcpToolRecord,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct McpCatalogAccessResolution {
    pub allowed_tools: Vec<McpCatalogToolRecord>,
    pub referenced_server_count: i64,
    pub exposed_tool_count: i64,
    pub filtered_tool_count: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpUpstreamCredentialOwnerScopeKind {
    User,
    Team,
    ServiceAccount,
}

impl McpUpstreamCredentialOwnerScopeKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Team => "team",
            Self::ServiceAccount => "service_account",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "user" => Some(Self::User),
            "team" => Some(Self::Team),
            "service_account" => Some(Self::ServiceAccount),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpUpstreamCredentialMaterialKind {
    StaticHeader,
    BearerToken,
    OauthTokens,
}

impl McpUpstreamCredentialMaterialKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StaticHeader => "static_header",
            Self::BearerToken => "bearer_token",
            Self::OauthTokens => "oauth_tokens",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "static_header" => Some(Self::StaticHeader),
            "bearer_token" => Some(Self::BearerToken),
            "oauth_tokens" => Some(Self::OauthTokens),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpUpstreamSecretStorageKind {
    EncryptedBlob,
    SecretRef,
}

impl McpUpstreamSecretStorageKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::EncryptedBlob => "encrypted_blob",
            Self::SecretRef => "secret_ref",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "encrypted_blob" => Some(Self::EncryptedBlob),
            "secret_ref" => Some(Self::SecretRef),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpUpstreamCredentialBindingRecord {
    pub credential_binding_id: Uuid,
    pub mcp_server_id: Uuid,
    pub owner_scope_kind: McpUpstreamCredentialOwnerScopeKind,
    pub owner_scope_key: String,
    pub owner_user_id: Option<Uuid>,
    pub owner_team_id: Option<Uuid>,
    pub owner_service_account_id: Option<Uuid>,
    pub material_kind: McpUpstreamCredentialMaterialKind,
    pub header_name: Option<String>,
    pub storage_kind: McpUpstreamSecretStorageKind,
    pub secret_ciphertext: Option<String>,
    pub secret_nonce: Option<String>,
    pub secret_key_id: Option<String>,
    pub secret_ref: Option<String>,
    pub expires_at: Option<OffsetDateTime>,
    pub metadata: Map<String, Value>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub last_used_at: Option<OffsetDateTime>,
    pub revoked_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertMcpUpstreamCredentialBindingRecord {
    pub credential_binding_id: Option<Uuid>,
    pub mcp_server_id: Uuid,
    pub owner_scope_kind: McpUpstreamCredentialOwnerScopeKind,
    pub owner_scope_key: String,
    pub owner_user_id: Option<Uuid>,
    pub owner_team_id: Option<Uuid>,
    pub owner_service_account_id: Option<Uuid>,
    pub material_kind: McpUpstreamCredentialMaterialKind,
    pub header_name: Option<String>,
    pub storage_kind: McpUpstreamSecretStorageKind,
    pub secret_ciphertext: Option<String>,
    pub secret_nonce: Option<String>,
    pub secret_key_id: Option<String>,
    pub secret_ref: Option<String>,
    pub expires_at: Option<OffsetDateTime>,
    pub metadata: Map<String, Value>,
    pub updated_at: OffsetDateTime,
    /// When set, the write is conditional on the binding's server, as
    /// [`McpServerOwnershipGuard`] describes.
    pub expected_server: Option<McpServerOwnershipGuard>,
    /// For a write naming `credential_binding_id`, what the caller was
    /// authorized against: `Some(Some(pin))` the binding it replaces, and
    /// `Some(None)` that no binding has the ID, so the write is a create. The
    /// store compares it with the row it locks, so a binding changed, or
    /// created with that ID, meanwhile makes the write a conflict. `None`
    /// skips the check.
    pub expected_replaced: Option<Option<McpCredentialBindingPin>>,
}

/// What a replacement's authorization relied on in the binding it replaces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpCredentialBindingPin {
    pub mcp_server_id: Uuid,
    /// Encodes the owner scope kind and its IDs.
    pub owner_scope_key: String,
    pub uses_secret_ref: bool,
}

impl McpCredentialBindingPin {
    #[must_use]
    pub fn matches(&self, binding: &McpUpstreamCredentialBindingRecord) -> bool {
        self.mcp_server_id == binding.mcp_server_id
            && self.owner_scope_key == binding.owner_scope_key
            && self.uses_secret_ref == binding.secret_ref.is_some()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RefreshMcpOauthCredentialBindingRecord {
    pub credential_binding_id: Uuid,
    pub expected_secret_ciphertext: String,
    pub secret_ciphertext: String,
    pub secret_nonce: String,
    pub secret_key_id: String,
    pub expires_at: OffsetDateTime,
    pub metadata: Map<String, Value>,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertExternalMcpToolRecord {
    pub mcp_server_id: Uuid,
    pub upstream_name: String,
    pub display_name: String,
    pub description: Option<String>,
    pub input_schema: Value,
    pub metadata: McpToolMetadata,
    pub schema_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalMcpDiscoveryRunRecord {
    /// The server's status revision, read before discovery loaded the server. When set,
    /// recording the run fails with a conflict once the revision has moved, so a result that
    /// started before a disable or enable (on any gateway replica, even a disable then enable)
    /// can't overwrite it. Not stored.
    #[serde(default)]
    pub expected_status_revision: Option<i64>,
    pub discovery_run_id: Uuid,
    pub mcp_server_id: Uuid,
    pub status: ExternalMcpDiscoveryStatus,
    pub started_at: OffsetDateTime,
    pub finished_at: OffsetDateTime,
    pub discovered_tool_count: i64,
    pub active_tool_count: i64,
    pub schema_set_hash: Option<String>,
    pub error_summary: Option<String>,
    pub details: Map<String, Value>,
    /// When set, the run, and for a success its tools, are stored only while
    /// the server still matches, checked under the write lock. A refresh can
    /// take a while, so a transfer or settings change in between makes it a
    /// conflict rather than letting a former owner's result land.
    pub expected_server: Option<McpServerOwnershipGuard>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpToolsetStatus {
    Active,
    Disabled,
}

impl McpToolsetStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Disabled => "disabled",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "active" => Some(Self::Active),
            "disabled" => Some(Self::Disabled),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpToolGrantSubjectKind {
    ApiKey,
    User,
    Team,
    ServiceAccount,
}

impl McpToolGrantSubjectKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ApiKey => "api_key",
            Self::User => "user",
            Self::Team => "team",
            Self::ServiceAccount => "service_account",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "api_key" => Some(Self::ApiKey),
            "user" => Some(Self::User),
            "team" => Some(Self::Team),
            "service_account" => Some(Self::ServiceAccount),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpToolGrantTargetKind {
    Tool,
    Toolset,
}

impl McpToolGrantTargetKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Tool => "tool",
            Self::Toolset => "toolset",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "tool" => Some(Self::Tool),
            "toolset" => Some(Self::Toolset),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpGrantSubject {
    pub subject_kind: McpToolGrantSubjectKind,
    pub subject_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolsetRecord {
    pub toolset_id: Uuid,
    pub toolset_key: String,
    pub display_name: String,
    pub description: Option<String>,
    pub status: McpToolsetStatus,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub disabled_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewMcpToolsetRecord {
    pub toolset_key: String,
    pub display_name: String,
    pub description: Option<String>,
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateMcpToolsetRecord {
    pub toolset_id: Uuid,
    pub display_name: String,
    pub description: Option<String>,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolsetToolRecord {
    pub toolset_id: Uuid,
    pub mcp_tool_id: Uuid,
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolGrantRecord {
    pub grant_id: Uuid,
    pub subject_kind: McpToolGrantSubjectKind,
    pub subject_id: Uuid,
    pub target_kind: McpToolGrantTargetKind,
    pub target_id: Uuid,
    pub is_active: bool,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub revoked_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertMcpToolGrantRecord {
    pub subject_kind: McpToolGrantSubjectKind,
    pub subject_id: Uuid,
    pub target_kind: McpToolGrantTargetKind,
    pub target_id: Uuid,
    pub updated_at: OffsetDateTime,
    /// When set, the grant is written only while the target tool belongs to
    /// this server and the server still has this owner and visibility.
    pub expected_server: Option<McpServerOwnershipGuard>,
    /// When set, the subject's team (`None` for no team) the grant was
    /// authorized against, checked in the same transaction: a user or key that
    /// moved team in between is not granted on the old team's terms.
    pub expected_subject_team: Option<Option<Uuid>>,
}

/// Which tool columns an access resolution loads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpToolProjection {
    /// Identity, schema and lifecycle columns, plus the annotations and admin
    /// policy that tag rules are evaluated from. The title and output schema
    /// are left out, because authorization does not read them.
    Access,
    /// As [`Self::Access`], without the counts: `exposed_tool_count` and
    /// `filtered_tool_count` are left at zero, so no count of the whole
    /// catalog runs. For callers that read only which tools are granted.
    AccessUncounted,
    /// Also loads the title, annotations and output schema.
    Full,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct McpAccessResolution {
    pub allowed_tools: Vec<ExternalMcpToolRecord>,
    pub referenced_server_count: i64,
    pub exposed_tool_count: i64,
    pub filtered_tool_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpAggregateSessionRecord {
    pub session_id: Uuid,
    pub token_hash: String,
    /// Set for API-key sessions; exactly one of this and the grant is set.
    pub api_key_id: Option<Uuid>,
    /// Set for sessions opened with an MCP client OAuth token.
    pub gateway_oauth_grant_id: Option<Uuid>,
    pub owner_kind: ApiKeyOwnerKind,
    pub owner_user_id: Option<Uuid>,
    pub owner_team_id: Option<Uuid>,
    pub owner_service_account_id: Option<Uuid>,
    pub protocol_version: String,
    pub initialized: bool,
    pub expires_at: OffsetDateTime,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub revoked_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewMcpAggregateSessionRecord {
    pub session_id: Uuid,
    pub token_hash: String,
    /// Set for API-key sessions; exactly one of this and the grant is set.
    pub api_key_id: Option<Uuid>,
    /// Set for sessions opened with an MCP client OAuth token.
    pub gateway_oauth_grant_id: Option<Uuid>,
    pub owner_kind: ApiKeyOwnerKind,
    pub owner_user_id: Option<Uuid>,
    pub owner_team_id: Option<Uuid>,
    pub owner_service_account_id: Option<Uuid>,
    pub protocol_version: String,
    pub expires_at: OffsetDateTime,
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpTokenEstimateSource {
    LocalTokenizer,
    ConservativeFallback,
}

impl McpTokenEstimateSource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LocalTokenizer => "local_tokenizer",
            Self::ConservativeFallback => "conservative_fallback",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "local_tokenizer" => Some(Self::LocalTokenizer),
            "conservative_fallback" => Some(Self::ConservativeFallback),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum McpTokenEstimateConfidence {
    High,
    Low,
}

impl McpTokenEstimateConfidence {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Low => "low",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "high" => Some(Self::High),
            "low" => Some(Self::Low),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolTokenEstimateRecord {
    pub cache_key: String,
    pub provider_family: String,
    pub model_or_encoding: String,
    pub mcp_server_id: Uuid,
    pub mcp_tool_id: Uuid,
    pub tool_name: String,
    pub schema_hash: String,
    pub description_hash: String,
    pub protocol_version: String,
    pub serializer_version: String,
    pub estimated_tokens: i64,
    pub estimator_source: McpTokenEstimateSource,
    pub confidence: McpTokenEstimateConfidence,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub expires_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestMcpTokenOverheadRecord {
    pub request_id: String,
    pub request_log_id: Option<Uuid>,
    pub model_key: Option<String>,
    pub provider_family: String,
    pub model_or_encoding: String,
    pub exposed_tool_count: i64,
    pub estimated_definition_tokens: i64,
    pub estimated_result_tokens: Option<i64>,
    pub estimator_source: McpTokenEstimateSource,
    pub confidence: McpTokenEstimateConfidence,
    pub cache_hit_count: i64,
    pub cache_miss_count: i64,
    pub context_window_tokens: Option<i64>,
    pub context_window_percent_bps: Option<i64>,
    pub metadata: Map<String, Value>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolInvocationRecord {
    pub mcp_tool_invocation_id: Uuid,
    pub request_log_id: Option<Uuid>,
    pub request_id: String,
    pub api_key_id: Option<Uuid>,
    pub user_id: Option<Uuid>,
    pub team_id: Option<Uuid>,
    pub owner_kind: ApiKeyOwnerKind,
    pub server_id: Option<Uuid>,
    pub server_display_key: String,
    pub server_display_name: String,
    pub tool_id: Option<Uuid>,
    pub tool_display_key: String,
    pub tool_display_name: String,
    pub status: McpToolInvocationStatus,
    pub policy_result: McpToolPolicyResult,
    pub latency_ms: Option<i64>,
    pub error_code: Option<String>,
    pub has_payload: bool,
    pub arguments_payload_truncated: bool,
    pub result_payload_truncated: bool,
    pub arguments_payload_redacted: bool,
    pub result_payload_redacted: bool,
    pub metadata: Map<String, Value>,
    /// MCP JSON-RPC method this row records, such as `tools/call`, `tools/list`,
    /// `resources/read`, or `prompts/get`. Unparseable requests use `invalid`.
    #[serde(default = "default_mcp_invocation_method")]
    pub mcp_method: String,
    /// Served schema version of the tool a `tools/call` used.
    #[serde(default)]
    pub tool_schema_version: Option<i64>,
    pub occurred_at: OffsetDateTime,
}

fn default_mcp_invocation_method() -> String {
    "tools/call".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolInvocationPayloadRecord {
    pub mcp_tool_invocation_id: Uuid,
    pub arguments_json: Value,
    pub result_json: Value,
}

pub const MAX_MCP_TOOL_INVOCATION_PAGE_SIZE: u32 = 500;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct McpToolInvocationQuery {
    pub page: u32,
    pub page_size: u32,
    pub request_id: Option<String>,
    pub server_display_key: Option<String>,
    pub server_display_name: Option<String>,
    pub tool_display_key: Option<String>,
    pub tool_display_name: Option<String>,
    pub api_key_id: Option<Uuid>,
    pub user_id: Option<Uuid>,
    pub team_id: Option<Uuid>,
    pub status: Option<McpToolInvocationStatus>,
    pub policy_result: Option<McpToolPolicyResult>,
    pub occurred_at_start: Option<OffsetDateTime>,
    pub occurred_at_end: Option<OffsetDateTime>,
    pub mcp_method: Option<String>,
}

/// Loads a bounded batch with exact owners and inclusive whole-second time bounds.
#[derive(Debug, Clone, Copy)]
pub struct McpToolInvocationBatchQuery<'a> {
    pub request_ids: &'a [&'a str],
    /// `None` matches only rows with a NULL user.
    pub user_id: Option<Uuid>,
    /// `None` matches only rows with a NULL team.
    pub team_id: Option<Uuid>,
    pub occurred_at_start: OffsetDateTime,
    pub occurred_at_end: OffsetDateTime,
    pub limit: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolInvocationPage {
    pub items: Vec<McpToolInvocationRecord>,
    pub page: u32,
    pub page_size: u32,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolInvocationDetail {
    pub invocation: McpToolInvocationRecord,
    pub payload: Option<McpToolInvocationPayloadRecord>,
}

pub const MAX_GUARDRAIL_DECISION_PAGE_SIZE: u32 = 500;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuardrailDecisionEventRecord {
    pub decision_id: Uuid,
    pub request_id: Option<String>,
    pub mcp_tool_invocation_id: Option<Uuid>,
    pub phase: String,
    pub effective_scope: String,
    pub evaluator: String,
    pub managed_service: Option<String>,
    pub pack_id: Option<String>,
    pub rule_id: Option<String>,
    pub action: String,
    pub reason_code: String,
    pub latency_micros: i64,
    pub failure_disposition: Option<String>,
    pub transformed: bool,
    pub content_hash: String,
    pub occurred_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GuardrailDecisionQuery {
    pub page: u32,
    pub page_size: u32,
    pub request_id: Option<String>,
    pub phase: Option<String>,
    pub action: Option<String>,
    pub evaluator: Option<String>,
    pub occurred_at_start: Option<OffsetDateTime>,
    pub occurred_at_end: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuardrailDecisionPage {
    pub items: Vec<GuardrailDecisionEventRecord>,
    pub page: u32,
    pub page_size: u32,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PricingCatalogCacheRecord {
    pub catalog_key: String,
    pub source: String,
    pub etag: Option<String>,
    pub fetched_at: OffsetDateTime,
    pub snapshot_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RoutePricingOverride {
    /// Rates for the tier the route serves by default: its `service_tier`, else default.
    pub input_cost_per_million_tokens: Money4,
    pub output_cost_per_million_tokens: Money4,
    pub cache_read_cost_per_million_tokens: Option<Money4>,
    pub cache_write_cost_per_million_tokens: Option<Money4>,
    /// Rate for 1-hour cache writes. Without it, they bill at twice the input rate.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write_1h_cost_per_million_tokens: Option<Money4>,
    /// Rate for image output tokens. Without it, image tokens bill at the output rate.
    /// Overrides persisted before this field existed deserialize without it.
    #[serde(default)]
    pub image_output_cost_per_million_tokens: Option<Money4>,
    /// Flat rates for other tiers callers may request on this route. A request billed at
    /// a tier with no rates here is estimated at the base rates. Sorted by tier, tiers
    /// unique.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub service_tiers: Vec<RouteServiceTierPricing>,
}

/// One tier's flat rates in a route pricing override.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RouteServiceTierPricing {
    pub service_tier: ServiceTier,
    pub input_cost_per_million_tokens: Money4,
    pub output_cost_per_million_tokens: Money4,
    pub cache_read_cost_per_million_tokens: Option<Money4>,
    pub cache_write_cost_per_million_tokens: Option<Money4>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write_1h_cost_per_million_tokens: Option<Money4>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PricingLimits {
    pub context: Option<i64>,
    pub input: Option<i64>,
    pub output: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PricingModalities {
    pub input: Vec<String>,
    pub output: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PricingProvenance {
    pub source: String,
    pub etag: Option<String>,
    pub fetched_at: OffsetDateTime,
}

/// Catalog rates that replace the base schedule for a whole request whose
/// normalized prompt tokens (cache included) exceed `above_input_tokens`.
/// A `None` rate inherits the base rate for that bucket.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextPricingTier {
    pub above_input_tokens: i64,
    pub input: Option<Money4>,
    pub output: Option<Money4>,
    pub cache_read: Option<Money4>,
    pub cache_write: Option<Money4>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write_1h: Option<Money4>,
}

/// Catalog rates for one non-default service tier. They replace the base schedule for a
/// request billed at that tier. Unlike a context tier, a `None` rate does not inherit the
/// base: the tier has no rate for that bucket, and a request that uses it is estimated.
/// `context_tiers` apply within the service tier the same way base context tiers do.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServiceTierPricing {
    pub service_tier: ServiceTier,
    pub input: Option<Money4>,
    pub output: Option<Money4>,
    pub cache_read: Option<Money4>,
    pub cache_write: Option<Money4>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write_1h: Option<Money4>,
    /// Sorted ascending by `above_input_tokens`, thresholds unique.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub context_tiers: Vec<ContextPricingTier>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResolvedModelPricing {
    pub model_pricing_id: Uuid,
    pub pricing_provider_id: String,
    pub model_id: String,
    pub display_name: String,
    pub input_cost_per_million_tokens: Option<Money4>,
    pub output_cost_per_million_tokens: Option<Money4>,
    pub cache_read_cost_per_million_tokens: Option<Money4>,
    pub cache_write_cost_per_million_tokens: Option<Money4>,
    /// Rate for 1-hour cache writes; `None` bills them at twice the input rate.
    #[serde(default)]
    pub cache_write_1h_cost_per_million_tokens: Option<Money4>,
    pub input_audio_cost_per_million_tokens: Option<Money4>,
    pub output_audio_cost_per_million_tokens: Option<Money4>,
    #[serde(default)]
    pub output_image_usd_per_million: Option<Money4>,
    /// Sorted ascending by `above_input_tokens`, thresholds unique.
    #[serde(default)]
    pub context_tiers: Vec<ContextPricingTier>,
    /// Non-default service tier schedules, sorted by tier, tiers unique.
    #[serde(default)]
    pub service_tiers: Vec<ServiceTierPricing>,
    pub release_date: String,
    pub last_updated: String,
    pub effective_start_at: OffsetDateTime,
    pub effective_end_at: Option<OffsetDateTime>,
    pub limits: PricingLimits,
    pub modalities: PricingModalities,
    pub provenance: PricingProvenance,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelPricingRecord {
    pub model_pricing_id: Uuid,
    pub pricing_provider_id: String,
    pub pricing_model_id: String,
    pub display_name: String,
    pub input_cost_per_million_tokens: Option<Money4>,
    pub output_cost_per_million_tokens: Option<Money4>,
    pub cache_read_cost_per_million_tokens: Option<Money4>,
    pub cache_write_cost_per_million_tokens: Option<Money4>,
    #[serde(default)]
    pub cache_write_1h_cost_per_million_tokens: Option<Money4>,
    pub input_audio_cost_per_million_tokens: Option<Money4>,
    pub output_audio_cost_per_million_tokens: Option<Money4>,
    #[serde(default)]
    pub output_image_usd_per_million: Option<Money4>,
    /// Sorted ascending by `above_input_tokens`, thresholds unique.
    #[serde(default)]
    pub context_tiers: Vec<ContextPricingTier>,
    /// Non-default service tier schedules, sorted by tier, tiers unique.
    #[serde(default)]
    pub service_tiers: Vec<ServiceTierPricing>,
    pub release_date: String,
    pub last_updated: String,
    pub effective_start_at: OffsetDateTime,
    pub effective_end_at: Option<OffsetDateTime>,
    pub limits: PricingLimits,
    pub modalities: PricingModalities,
    pub provenance: PricingProvenance,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelPricingProvenanceUpdate {
    pub model_pricing_id: Uuid,
    pub provenance: PricingProvenance,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelPricingSyncChanges {
    pub close_model_pricing_ids: Vec<Uuid>,
    pub update_provenance: Vec<ModelPricingProvenanceUpdate>,
    pub insert_model_pricing: Vec<ModelPricingRecord>,
    /// The `fetched_at` of each `pricing_catalog_cache` row the changes were computed
    /// from, keyed by `catalog_key`. The store applies the changes only while each row is
    /// absent (the source used its vendored snapshot) or still has this `fetched_at`.
    pub catalog_cache_fetched_at: BTreeMap<String, OffsetDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum PricingUnpricedReason {
    ProviderPricingSourceMissing,
    UnsupportedPricingProviderId(String),
    UnsupportedVertexPublisher(String),
    UnsupportedVertexLocation(String),
    ModelNotFound,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PricingResolution {
    Exact { pricing: Box<ResolvedModelPricing> },
    ConfiguredOverride { pricing: RoutePricingOverride },
    Unpriced { reason: PricingUnpricedReason },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum ReasoningEffort {
    /// No reasoning. As a ceiling, only `none` and `off` requests pass.
    None,
    Minimal,
    Low,
    Medium,
    High,
    XHigh,
    Max,
}

impl ReasoningEffort {
    /// Every effort, weakest first.
    pub const ALL: [Self; 7] = [
        Self::None,
        Self::Minimal,
        Self::Low,
        Self::Medium,
        Self::High,
        Self::XHigh,
        Self::Max,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Minimal => "minimal",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::XHigh => "xhigh",
            Self::Max => "max",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|effort| effort.as_str() == value)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GatewayModel {
    pub id: Uuid,
    pub model_key: String,
    #[serde(default)]
    pub alias_target_model_key: Option<String>,
    #[serde(default)]
    pub max_reasoning_effort: Option<ReasoningEffort>,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub rank: i32,
    #[serde(default)]
    pub routing: Option<ModelRoutingPolicy>,
    /// Non-default tiers callers may request; `None` allows every tier.
    #[serde(default)]
    pub service_tiers: Option<Vec<ServiceTier>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelAllowlistPolicy {
    pub users: Vec<String>,
    pub teams: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelRoute {
    pub id: Uuid,
    pub model_id: Uuid,
    pub provider_key: String,
    pub upstream_model: String,
    pub priority: i32,
    pub weight: f64,
    pub enabled: bool,
    #[serde(default)]
    pub context_window_tokens: Option<i64>,
    #[serde(default)]
    pub pricing_override: Option<RoutePricingOverride>,
    #[serde(default)]
    pub extra_headers: Map<String, Value>,
    #[serde(default)]
    pub extra_body: Map<String, Value>,
    /// Tier every request on this route uses, whatever the caller asks for.
    #[serde(default)]
    pub service_tier: Option<ServiceTier>,
    /// Explicit route settings only. Use `effective_route_capabilities` to read what the
    /// route serves.
    #[serde(default)]
    pub capabilities: PartialCapabilities,
    #[serde(default)]
    pub compatibility: RouteCompatibility,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderConnection {
    pub provider_key: String,
    pub provider_type: String,
    pub config: Value,
    pub secrets: Option<Value>,
}

#[derive(Clone)]
pub struct ProviderUserCredentialRecord {
    pub credential_id: Uuid,
    pub provider_key: String,
    pub user_id: Uuid,
    pub secret_ciphertext: String,
    pub secret_nonce: String,
    pub secret_key_id: String,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub last_used_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone)]
pub struct ProviderUserCredentialStatusRecord {
    pub provider_key: String,
    pub user_id: Uuid,
    pub updated_at: OffsetDateTime,
    pub last_used_at: Option<OffsetDateTime>,
}

#[derive(Clone)]
pub struct UpsertProviderUserCredentialRecord {
    pub provider_key: String,
    pub user_id: Uuid,
    pub secret_ciphertext: String,
    pub secret_nonce: String,
    pub secret_key_id: String,
    pub updated_at: OffsetDateTime,
}

pub const VERTEX_TEXT_EMBEDDING_MODEL_IDS: &[&str] = &[
    "gemini-embedding-001",
    "gemini-embedding-2",
    "text-embedding-005",
    "text-multilingual-embedding-002",
];

#[must_use]
pub fn is_supported_vertex_text_embedding_model_id(model_id: &str) -> bool {
    VERTEX_TEXT_EMBEDDING_MODEL_IDS.contains(&model_id)
}

#[must_use]
pub fn is_supported_vertex_text_embedding_upstream_model(upstream_model: &str) -> bool {
    upstream_model
        .strip_prefix("google/")
        .is_some_and(is_supported_vertex_text_embedding_model_id)
}

#[must_use]
pub fn is_supported_vertex_google_chat_upstream_model(upstream_model: &str) -> bool {
    upstream_model.starts_with("google/gemini-")
        && !is_supported_vertex_text_embedding_upstream_model(upstream_model)
}

#[must_use]
pub const fn vertex_text_embedding_capabilities() -> ProviderCapabilities {
    ProviderCapabilities {
        chat_completions: false,
        responses: false,
        stream: false,
        embeddings: true,
        images: false,
        decisions: false,
        tools: false,
        vision: false,
        json_schema: false,
        developer_role: false,
    }
}

#[must_use]
pub fn vertex_route_capabilities_for_upstream_model(
    upstream_model: Option<&str>,
) -> ProviderCapabilities {
    let Some(upstream_model) = upstream_model else {
        return ProviderCapabilities::chat_only_streaming();
    };

    if is_supported_vertex_text_embedding_upstream_model(upstream_model) {
        return vertex_text_embedding_capabilities();
    }

    if upstream_model.starts_with("anthropic/") {
        return ProviderCapabilities::with_dimensions(true, true, false, true, true, false, true);
    }

    if is_supported_vertex_google_chat_upstream_model(upstream_model) {
        return ProviderCapabilities::with_dimensions(true, true, false, true, true, true, true);
    }

    ProviderCapabilities::chat_only_streaming()
}
/// Narrows a provider's capabilities to what one route's upstream model and compatibility
/// profile can serve. Request routing passes the live provider client's capabilities as `base`;
/// model metadata passes [`ProviderCapabilities::for_provider_type`].
#[must_use]
pub fn route_provider_capabilities(
    provider_type: &str,
    base: ProviderCapabilities,
    route: Option<&ModelRoute>,
) -> ProviderCapabilities {
    narrow_for_route_profile(
        provider_type,
        base,
        route.map(|route| route.upstream_model.as_str()),
        route.map(|route| &route.compatibility),
    )
}

/// The most a configured route can serve: the provider-type baseline narrowed by the route's
/// upstream model and compatibility profile. Config validation rejects an explicit `true` above
/// it, and request routing caps routes at the same narrowing through
/// [`route_provider_capabilities`], so both read one policy. Unset flags are resolved separately,
/// by [`crate::effective_route_capabilities`].
#[must_use]
pub fn route_capability_ceiling(
    provider_type: &str,
    upstream_model: &str,
    compatibility: &RouteCompatibility,
) -> ProviderCapabilities {
    // TypeSafe's baseline is already decisions-only; Decisions profiles narrow below.
    narrow_for_route_profile(
        provider_type,
        ProviderCapabilities::for_provider_type(provider_type),
        Some(upstream_model),
        Some(compatibility),
    )
}

fn narrow_for_route_profile(
    provider_type: &str,
    base: ProviderCapabilities,
    upstream_model: Option<&str>,
    compatibility: Option<&RouteCompatibility>,
) -> ProviderCapabilities {
    match provider_type {
        "gcp_vertex" => vertex_route_capabilities_for_upstream_model(upstream_model),
        "github_copilot" => github_copilot_route_capabilities(
            compatibility.and_then(|compatibility| compatibility.github_copilot.as_ref()),
        ),
        // A Decisions profile (OpenRouter `api: decisions` or `openai_compat.decisions_api`)
        // serves only Decisions, whatever the provider's baseline. Only `openai_compat` takes
        // these profiles, matching `infer_compatibility_capabilities`; config validation rejects
        // them on every other provider type.
        "openai_compat" if compatibility.is_some_and(RouteCompatibility::selects_decisions_api) => {
            ProviderCapabilities::decisions_only()
        }
        // Only Bedrock providers use api_style; other providers ignore the block.
        "aws_bedrock" => {
            let mut capabilities = base;
            if let Some(bedrock) =
                compatibility.and_then(|compatibility| compatibility.aws_bedrock.as_ref())
            {
                if bedrock.api_style == AwsBedrockApiStyle::MantleOpenaiResponses {
                    capabilities.chat_completions = false;
                } else {
                    capabilities.responses = false;
                    capabilities.json_schema = false;
                }
                if bedrock.api_style == AwsBedrockApiStyle::RuntimeAnthropicInvoke {
                    capabilities.stream = false;
                }
            }
            capabilities
        }
        // Types without a rule serve their baseline on every route. The gateway config test
        // `every_provider_type_has_a_capability_baseline_and_route_policy` makes each type
        // declare which applies, and checks the ones marked baseline.
        _ => base,
    }
}

#[must_use]
pub fn github_copilot_route_capabilities(
    compatibility: Option<&GitHubCopilotRouteCompatibility>,
) -> ProviderCapabilities {
    let Some(compatibility) = compatibility else {
        return ProviderCapabilities::none();
    };

    let supports_inference = compatibility.chat_api.is_some() || compatibility.supports_responses;
    let upstream_supports = compatibility.upstream_supports;
    ProviderCapabilities {
        chat_completions: compatibility.chat_api.is_some(),
        responses: compatibility.supports_responses,
        stream: supports_inference && upstream_supports.streaming,
        embeddings: compatibility.supports_embeddings,
        images: false,
        decisions: false,
        tools: supports_inference && upstream_supports.tool_calls,
        vision: supports_inference && upstream_supports.vision,
        json_schema: upstream_supports.structured_outputs
            && (compatibility.supports_responses
                || compatibility.chat_api == Some(GitHubCopilotChatApi::ChatCompletions)),
        developer_role: false,
    }
}

const fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct RouteCompatibility {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openai_compat: Option<OpenAiCompatRouteCompatibility>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openrouter: Option<OpenRouterRouteCompatibility>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aws_bedrock: Option<AwsBedrockRouteCompatibility>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github_copilot: Option<GitHubCopilotRouteCompatibility>,
}

impl RouteCompatibility {
    /// True when an `openai_compat` route targets a Decisions upstream: the
    /// OpenAI Decisions API (`openai_compat.decisions_api`) or the System One
    /// alpha route (`openrouter.api: decisions`).
    #[must_use]
    pub fn selects_decisions_api(&self) -> bool {
        self.openai_compat
            .as_ref()
            .is_some_and(|compat| compat.decisions_api.is_some())
            || self
                .openrouter
                .as_ref()
                .is_some_and(|routing| routing.api.is_decisions())
    }

    /// Wire format this route's Decisions upstream speaks: OpenAI when
    /// `openai_compat.decisions_api` is set, System One otherwise (TypeSafe
    /// and the alpha route).
    #[must_use]
    pub fn decisions_wire_format(&self) -> DecisionsWireFormat {
        if self
            .openai_compat
            .as_ref()
            .is_some_and(|compat| compat.decisions_api == Some(OpenAiCompatDecisionsApi::OpenAi))
        {
            DecisionsWireFormat::OpenAi
        } else {
            DecisionsWireFormat::SystemOne
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct GitHubCopilotRouteCompatibility {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_api: Option<GitHubCopilotChatApi>,
    #[serde(default)]
    pub supports_responses: bool,
    #[serde(default)]
    pub supports_embeddings: bool,
    /// Provider support verified from `/models` or a canary. Route capabilities are policy.
    #[serde(default)]
    pub upstream_supports: GitHubCopilotUpstreamSupports,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct GitHubCopilotUpstreamSupports {
    #[serde(default)]
    pub streaming: bool,
    #[serde(default)]
    pub tool_calls: bool,
    #[serde(default)]
    pub vision: bool,
    #[serde(default)]
    pub structured_outputs: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GitHubCopilotChatApi {
    ChatCompletions,
    AnthropicMessages,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct OpenRouterRouteCompatibility {
    #[serde(default)]
    pub provider: OpenRouterProviderRouting,
    #[serde(default)]
    pub api: OpenRouterRouteApi,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum OpenRouterRouteApi {
    /// Default OpenAI-compatible Chat/Responses/Embeddings transport.
    #[default]
    OpenAiCompat,
    /// OpenRouter alpha Decisions transport (`POST /api/alpha/decisions`).
    Decisions,
}

impl OpenRouterRouteApi {
    #[must_use]
    pub const fn is_decisions(self) -> bool {
        matches!(self, Self::Decisions)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct OpenRouterProviderRouting {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zdr: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub only: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ignore: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub order: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preferred_max_latency: Option<OpenRouterPercentilePreference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_price: Option<OpenRouterMaxPrice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort: Option<OpenRouterSort>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_collection: Option<OpenRouterDataCollection>,
}

impl OpenRouterProviderRouting {
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.zdr.is_none()
            && self.only.is_empty()
            && self.ignore.is_empty()
            && self.order.is_empty()
            && self.preferred_max_latency.is_none()
            && self.max_price.is_none()
            && self.sort.is_none()
            && self.data_collection.is_none()
    }
}

/// OpenRouter `provider.sort`: a bare sort key, or an object that also sets the partition.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum OpenRouterSort {
    By(OpenRouterSortBy),
    Options(OpenRouterSortOptions),
}

impl<'de> Deserialize<'de> for OpenRouterSort {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            By(OpenRouterSortBy),
            Options(OpenRouterSortOptions),
        }
        // serde's untagged error names no accepted values, so replace it with one that does.
        match Raw::deserialize(deserializer) {
            Ok(Raw::By(by)) => Ok(Self::By(by)),
            Ok(Raw::Options(options)) => Ok(Self::Options(options)),
            Err(_) => Err(serde::de::Error::custom(
                "expected `price`, `throughput`, `latency`, or an object with `by` \
                 (`price`, `throughput`, `latency`) and optional `partition` (`model`, `none`)",
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OpenRouterSortBy {
    Price,
    Throughput,
    Latency,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct OpenRouterSortOptions {
    pub by: OpenRouterSortBy,
    /// OpenRouter defaults to `model` when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partition: Option<OpenRouterSortPartition>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OpenRouterSortPartition {
    Model,
    None,
}

/// OpenRouter `provider.data_collection`. OpenRouter defaults to `allow` when unset.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OpenRouterDataCollection {
    Allow,
    Deny,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum OpenRouterPercentilePreference {
    Number(f64),
    Percentiles(OpenRouterPercentileCutoffs),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct OpenRouterPercentileCutoffs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p50: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p75: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p90: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p99: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct OpenRouterMaxPrice {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completion: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AwsBedrockRouteCompatibility {
    pub api_style: AwsBedrockApiStyle,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub openai_base_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supports_strict_tools: Option<bool>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AwsBedrockApiStyle {
    RuntimeConverse,
    RuntimeAnthropicInvoke,
    RuntimeOpenaiChat,
    MantleOpenaiResponses,
    MantleOpenaiChat,
    MantleAnthropicMessages,
}

impl AwsBedrockApiStyle {
    #[must_use]
    pub const fn is_runtime(self) -> bool {
        matches!(
            self,
            Self::RuntimeConverse | Self::RuntimeAnthropicInvoke | Self::RuntimeOpenaiChat
        )
    }

    #[must_use]
    pub const fn is_mantle(self) -> bool {
        matches!(
            self,
            Self::MantleOpenaiResponses | Self::MantleOpenaiChat | Self::MantleAnthropicMessages
        )
    }

    #[must_use]
    pub const fn is_openai_shaped(self) -> bool {
        matches!(
            self,
            Self::RuntimeOpenaiChat | Self::MantleOpenaiResponses | Self::MantleOpenaiChat
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OpenAiCompatRouteCompatibility {
    #[serde(default = "default_true")]
    pub supports_store: bool,
    #[serde(default)]
    pub max_tokens_field: OpenAiCompatMaxTokensField,
    #[serde(default)]
    pub developer_role: OpenAiCompatDeveloperRole,
    #[serde(default)]
    pub reasoning_effort: OpenAiCompatReasoningEffort,
    /// Streaming Chat Completions request `stream_options.include_usage`. `false` opts out
    /// for upstreams that reject `stream_options`.
    #[serde(default = "default_true")]
    pub supports_stream_usage: bool,
    #[serde(default)]
    pub empty_tools: OpenAiCompatEmptyTools,
    /// Decisions wire format the upstream speaks. `openai` sends OpenAI
    /// Decisions requests to `<base_url>/decisions`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decisions_api: Option<OpenAiCompatDecisionsApi>,
}

impl Default for OpenAiCompatRouteCompatibility {
    fn default() -> Self {
        Self {
            supports_store: true,
            max_tokens_field: OpenAiCompatMaxTokensField::default(),
            developer_role: OpenAiCompatDeveloperRole::default(),
            reasoning_effort: OpenAiCompatReasoningEffort::default(),
            supports_stream_usage: true,
            empty_tools: OpenAiCompatEmptyTools::default(),
            decisions_api: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum OpenAiCompatDecisionsApi {
    #[serde(rename = "openai")]
    OpenAi,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum OpenAiCompatMaxTokensField {
    #[default]
    MaxCompletionTokens,
    MaxTokens,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum OpenAiCompatDeveloperRole {
    #[default]
    Developer,
    System,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum OpenAiCompatReasoningEffort {
    #[default]
    Passthrough,
    Omit,
    ReasoningObject,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum OpenAiCompatEmptyTools {
    #[default]
    Preserve,
    Omit,
    PreserveWithToolHistory,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeedProvider {
    pub provider_key: String,
    pub provider_type: String,
    pub config: Value,
    pub secrets: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeedModelRoute {
    #[serde(default)]
    pub route_key: Option<String>,
    pub provider_key: String,
    pub upstream_model: String,
    pub priority: i32,
    pub weight: f64,
    pub enabled: bool,
    #[serde(default)]
    pub context_window_tokens: Option<i64>,
    #[serde(default)]
    pub pricing_override: Option<RoutePricingOverride>,
    #[serde(default)]
    pub extra_headers: Map<String, Value>,
    #[serde(default)]
    pub extra_body: Map<String, Value>,
    #[serde(default)]
    pub service_tier: Option<ServiceTier>,
    /// Explicit route settings only; unset fields are inferred at read time.
    #[serde(default)]
    pub capabilities: PartialCapabilities,
    #[serde(default)]
    pub compatibility: RouteCompatibility,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeedModel {
    pub model_key: String,
    #[serde(default)]
    pub alias_target_model_key: Option<String>,
    #[serde(default)]
    pub max_reasoning_effort: Option<ReasoningEffort>,
    pub description: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub rank: i32,
    #[serde(default)]
    pub routing: Option<ModelRoutingPolicy>,
    #[serde(default)]
    pub service_tiers: Option<Vec<ServiceTier>>,
    #[serde(default)]
    pub routes: Vec<SeedModelRoute>,
    pub allowlist: Option<ModelAllowlistPolicy>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeedApiKey {
    pub name: String,
    pub public_id: String,
    pub secret_hash: String,
    pub service_account_key: String,
    #[serde(default)]
    pub allowed_models: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeedServiceAccount {
    pub service_account_key: String,
    pub service_account_name: String,
    pub team_key: String,
    #[serde(default)]
    pub tags: Option<Vec<RequestTag>>,
    pub budget: SeedBudget,
    #[serde(default)]
    pub managed_api_keys: Vec<SeedManagedServiceAccountApiKey>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeedManagedServiceAccountApiKey {
    pub config_key: String,
    pub name: String,
    pub auto_create: bool,
    pub source: ManagedApiKeySource,
    pub public_id: Option<String>,
    pub secret_hash: Option<String>,
    pub secret_material: Option<SeedApiKeySecretMaterial>,
    #[serde(default)]
    pub allowed_models: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ManagedApiKeySource {
    Generated,
    ConfiguredValue,
}

impl ManagedApiKeySource {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Generated => "generated",
            Self::ConfiguredValue => "configured_value",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeedApiKeySecretMaterial {
    pub storage_kind: ApiKeySecretStorageKind,
    pub secret_ciphertext: String,
    pub secret_nonce: String,
    pub secret_key_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApiKeySecretStorageKind {
    EncryptedBlob,
}

impl ApiKeySecretStorageKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::EncryptedBlob => "encrypted_blob",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "encrypted_blob" => Some(Self::EncryptedBlob),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiKeySecretMaterialRecord {
    pub api_key_id: Uuid,
    pub storage_kind: ApiKeySecretStorageKind,
    pub secret_ciphertext: String,
    pub secret_nonce: String,
    pub secret_key_id: String,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub last_retrieved_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeedOidcProvider {
    pub provider_key: String,
    pub provider_type: String,
    pub label: String,
    pub issuer_url: String,
    pub client_id: String,
    pub client_secret_ref: String,
    pub scopes: Vec<String>,
    pub enabled: bool,
    pub jit: OidcJitPolicy,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeedOauthProvider {
    pub provider_key: String,
    pub provider_type: String,
    pub label: String,
    pub client_id: String,
    pub client_secret_ref: String,
    pub scopes: Vec<String>,
    pub allowed_email_domains: Vec<String>,
    pub sso_email_verification_enabled: bool,
    pub enabled: bool,
    pub jit: OauthJitPolicy,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeedBudget {
    pub cadence: BudgetCadence,
    pub amount_usd: Money4,
    pub hard_limit: bool,
    pub timezone: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SeedHumanBudgetDefaults {
    #[serde(default)]
    pub default_user_budget: Option<SeedBudget>,
    #[serde(default)]
    pub model_defaults: Vec<SeedUserModelBudgetDefault>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeedUserModelBudgetDefault {
    pub model_key: String,
    pub model_id: Uuid,
    pub budget: SeedBudget,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeedTeam {
    pub team_key: String,
    pub team_name: String,
    #[serde(default)]
    pub tags: Option<Vec<RequestTag>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeedUserMembership {
    pub team_key: String,
    pub role: MembershipRole,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeedUser {
    pub name: String,
    pub email: String,
    pub email_normalized: String,
    pub global_role: GlobalRole,
    pub auth_mode: AuthMode,
    pub request_logging_enabled: bool,
    #[serde(default)]
    pub tags: Option<Vec<RequestTag>>,
    #[serde(default)]
    pub oidc_provider_key: Option<String>,
    #[serde(default)]
    pub oauth_provider_key: Option<String>,
    #[serde(default)]
    pub membership: Option<SeedUserMembership>,
    #[serde(default)]
    pub budget: Option<SeedBudget>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewAgentProvider {
    Github,
}

impl ReviewAgentProvider {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Github => "github",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "github" => Some(Self::Github),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewAgentRepositoryStatus {
    Active,
    Disabled,
    Archived,
}

impl ReviewAgentRepositoryStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Disabled => "disabled",
            Self::Archived => "archived",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "active" => Some(Self::Active),
            "disabled" => Some(Self::Disabled),
            "archived" => Some(Self::Archived),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewAgentPullRequestState {
    Open,
    Closed,
    Merged,
    Unknown,
}

impl ReviewAgentPullRequestState {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Closed => "closed",
            Self::Merged => "merged",
            Self::Unknown => "unknown",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "open" => Some(Self::Open),
            "closed" => Some(Self::Closed),
            "merged" => Some(Self::Merged),
            "unknown" => Some(Self::Unknown),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewAgentRunStatus {
    Queued,
    InProgress,
    Succeeded,
    Failed,
    Cancelled,
    Skipped,
}

impl ReviewAgentRunStatus {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::InProgress => "in_progress",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Skipped => "skipped",
        }
    }

    #[must_use]
    pub fn from_db(value: &str) -> Option<Self> {
        match value {
            "queued" => Some(Self::Queued),
            "in_progress" => Some(Self::InProgress),
            "succeeded" => Some(Self::Succeeded),
            "failed" => Some(Self::Failed),
            "cancelled" => Some(Self::Cancelled),
            "skipped" => Some(Self::Skipped),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReviewAgentSettings {
    pub inline_review_enabled: bool,
    pub pr_summary_enabled: bool,
    pub diagrams_enabled: bool,
    pub linked_issue_detection_enabled: bool,
    pub linked_issue_assessment_enabled: bool,
    pub default_model_key: Option<String>,
    pub max_inline_comments: Option<i64>,
    pub request_changes_on_high_severity: bool,
}

impl Default for ReviewAgentSettings {
    fn default() -> Self {
        Self {
            inline_review_enabled: true,
            pr_summary_enabled: true,
            diagrams_enabled: false,
            linked_issue_detection_enabled: true,
            linked_issue_assessment_enabled: false,
            default_model_key: None,
            max_inline_comments: None,
            request_changes_on_high_severity: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReviewAgentRepositoryRecord {
    pub repository_id: Uuid,
    pub provider: ReviewAgentProvider,
    pub external_repository_id: Option<String>,
    pub owner: String,
    pub name: String,
    pub full_name: String,
    pub service_account_id: Uuid,
    pub status: ReviewAgentRepositoryStatus,
    pub settings: ReviewAgentSettings,
    pub settings_json: Value,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NewReviewAgentRepositoryRecord {
    pub provider: ReviewAgentProvider,
    pub external_repository_id: Option<String>,
    pub owner: String,
    pub name: String,
    pub full_name: String,
    pub service_account_id: Uuid,
    pub settings: ReviewAgentSettings,
    pub settings_json: Value,
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UpdateReviewAgentRepositoryRecord {
    pub repository_id: Uuid,
    pub external_repository_id: Option<String>,
    pub owner: String,
    pub name: String,
    pub full_name: String,
    pub service_account_id: Uuid,
    pub status: ReviewAgentRepositoryStatus,
    pub settings: ReviewAgentSettings,
    pub settings_json: Value,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReviewAgentPullRequestRecord {
    pub pull_request_id: Uuid,
    pub repository_id: Uuid,
    pub provider_pr_id: Option<String>,
    pub pr_number: i64,
    pub title: Option<String>,
    pub author_login: Option<String>,
    pub state: ReviewAgentPullRequestState,
    pub head_sha: Option<String>,
    pub base_sha: Option<String>,
    pub head_repository_full_name: Option<String>,
    pub base_repository_full_name: Option<String>,
    pub is_draft: bool,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UpsertReviewAgentPullRequestRecord {
    pub repository_id: Uuid,
    pub provider_pr_id: Option<String>,
    pub pr_number: i64,
    pub title: Option<String>,
    pub author_login: Option<String>,
    pub state: ReviewAgentPullRequestState,
    pub head_sha: Option<String>,
    pub base_sha: Option<String>,
    pub head_repository_full_name: Option<String>,
    pub base_repository_full_name: Option<String>,
    pub is_draft: bool,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReviewAgentRunRecord {
    pub run_id: Uuid,
    pub repository_id: Uuid,
    pub pull_request_id: Option<Uuid>,
    pub head_sha: Option<String>,
    pub github_run_id: Option<String>,
    pub github_run_attempt: Option<i64>,
    pub status: ReviewAgentRunStatus,
    pub started_at: Option<OffsetDateTime>,
    pub heartbeat_at: Option<OffsetDateTime>,
    pub finished_at: Option<OffsetDateTime>,
    pub duration_ms: Option<i64>,
    pub files_changed: Option<i64>,
    pub additions: Option<i64>,
    pub deletions: Option<i64>,
    pub changed_loc: Option<i64>,
    pub inline_comments_created: Option<i64>,
    pub inline_comments_updated: Option<i64>,
    pub inline_comments_skipped: Option<i64>,
    pub inline_comments_failed: Option<i64>,
    pub stale_comments_deleted: Option<i64>,
    pub managed_comment_id: Option<String>,
    pub managed_comment_action: Option<String>,
    pub managed_comment_status: Option<String>,
    pub review_event_status: Option<String>,
    pub summary_status: Option<String>,
    pub diagram_status: Option<String>,
    pub linked_issue_count: Option<i64>,
    pub linked_issue_status: Option<String>,
    pub model_execution_mode: Option<String>,
    pub provider_key: Option<String>,
    pub model_key: Option<String>,
    pub effective_config_json: Value,
    pub degraded_features_json: Option<Value>,
    pub error_summary: Option<String>,
    pub created_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NewReviewAgentRunRecord {
    pub repository_id: Uuid,
    pub pull_request_id: Option<Uuid>,
    pub head_sha: Option<String>,
    pub github_run_id: Option<String>,
    pub github_run_attempt: Option<i64>,
    pub status: ReviewAgentRunStatus,
    pub started_at: Option<OffsetDateTime>,
    pub model_execution_mode: Option<String>,
    pub provider_key: Option<String>,
    pub model_key: Option<String>,
    pub effective_config_json: Value,
    pub created_at: OffsetDateTime,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UpdateReviewAgentRunRecord {
    pub run_id: Uuid,
    pub status: ReviewAgentRunStatus,
    pub heartbeat_at: Option<OffsetDateTime>,
    pub finished_at: Option<OffsetDateTime>,
    pub duration_ms: Option<i64>,
    pub files_changed: Option<i64>,
    pub additions: Option<i64>,
    pub deletions: Option<i64>,
    pub changed_loc: Option<i64>,
    pub inline_comments_created: Option<i64>,
    pub inline_comments_updated: Option<i64>,
    pub inline_comments_skipped: Option<i64>,
    pub inline_comments_failed: Option<i64>,
    pub stale_comments_deleted: Option<i64>,
    pub managed_comment_id: Option<String>,
    pub managed_comment_action: Option<String>,
    pub managed_comment_status: Option<String>,
    pub review_event_status: Option<String>,
    pub summary_status: Option<String>,
    pub diagram_status: Option<String>,
    pub linked_issue_count: Option<i64>,
    pub linked_issue_status: Option<String>,
    pub degraded_features_json: Option<Value>,
    pub error_summary: Option<String>,
    pub updated_at: OffsetDateTime,
}

#[cfg(test)]
mod tests {
    use super::{
        GitHubCopilotChatApi, GitHubCopilotRouteCompatibility, GitHubCopilotUpstreamSupports,
        ReasoningEffort, github_copilot_route_capabilities,
        is_supported_vertex_google_chat_upstream_model,
        vertex_route_capabilities_for_upstream_model,
    };

    #[test]
    fn runtime_and_seeded_bedrock_capabilities_apply_the_same_api_style_policy() {
        use super::{
            AwsBedrockApiStyle, AwsBedrockRouteCompatibility, ModelRoute, ProviderCapabilities,
            RouteCompatibility, route_capability_ceiling, route_provider_capabilities,
        };

        for api_style in [
            AwsBedrockApiStyle::RuntimeConverse,
            AwsBedrockApiStyle::RuntimeAnthropicInvoke,
            AwsBedrockApiStyle::RuntimeOpenaiChat,
            AwsBedrockApiStyle::MantleOpenaiResponses,
            AwsBedrockApiStyle::MantleOpenaiChat,
            AwsBedrockApiStyle::MantleAnthropicMessages,
        ] {
            let compatibility = RouteCompatibility {
                aws_bedrock: Some(AwsBedrockRouteCompatibility {
                    api_style,
                    openai_base_path: None,
                    supports_strict_tools: None,
                }),
                ..Default::default()
            };
            let seeded = route_capability_ceiling("aws_bedrock", "model", &compatibility);
            // A route stored with every flag enabled, as an admin-created or older row may be.
            let route = ModelRoute {
                id: uuid::Uuid::nil(),
                model_id: uuid::Uuid::nil(),
                provider_key: "bedrock".to_string(),
                upstream_model: "model".to_string(),
                priority: 100,
                weight: 1.0,
                enabled: true,
                context_window_tokens: None,
                pricing_override: None,
                extra_headers: serde_json::Map::new(),
                extra_body: serde_json::Map::new(),
                capabilities: crate::PartialCapabilities::default(),
                compatibility,
                service_tier: None,
            };
            let runtime = route_provider_capabilities(
                "aws_bedrock",
                ProviderCapabilities::aws_bedrock_baseline(),
                Some(&route),
            );
            assert_eq!(runtime, seeded, "{api_style:?}");
        }

        let invoke = route_capability_ceiling(
            "aws_bedrock",
            "model",
            &RouteCompatibility {
                aws_bedrock: Some(AwsBedrockRouteCompatibility {
                    api_style: AwsBedrockApiStyle::RuntimeAnthropicInvoke,
                    openai_base_path: None,
                    supports_strict_tools: None,
                }),
                ..Default::default()
            },
        );
        assert!(!invoke.stream && !invoke.responses && !invoke.json_schema && !invoke.embeddings);
    }

    #[test]
    fn runtime_and_seeded_decisions_profiles_are_decisions_only() {
        use super::{
            ModelRoute, ProviderCapabilities, RouteCompatibility, route_capability_ceiling,
            route_provider_capabilities,
        };

        let profile = |value: serde_json::Value| {
            serde_json::from_value::<RouteCompatibility>(value).expect("compatibility profile")
        };
        let openai_decisions = profile(serde_json::json!({
            "openai_compat": { "decisions_api": "openai" }
        }));
        let openrouter_decisions = profile(serde_json::json!({
            "openrouter": { "api": "decisions" }
        }));
        for compatibility in [openai_decisions, openrouter_decisions] {
            let seeded = route_capability_ceiling("openai_compat", "model", &compatibility);
            let route = ModelRoute {
                id: uuid::Uuid::nil(),
                model_id: uuid::Uuid::nil(),
                provider_key: "openai".to_string(),
                upstream_model: "model".to_string(),
                priority: 100,
                weight: 1.0,
                enabled: true,
                context_window_tokens: None,
                pricing_override: None,
                extra_headers: serde_json::Map::new(),
                extra_body: serde_json::Map::new(),
                capabilities: crate::PartialCapabilities::default(),
                compatibility,
                service_tier: None,
            };
            let runtime = route_provider_capabilities(
                "openai_compat",
                ProviderCapabilities::openai_compat_baseline(),
                Some(&route),
            );
            assert_eq!(seeded, ProviderCapabilities::decisions_only());
            assert_eq!(runtime, seeded);
            // The ceiling and inference agree that Cloud Run is not a Decisions transport.
            assert_eq!(
                route_capability_ceiling(
                    "gcp_cloud_run_openai_compat",
                    "model",
                    &route.compatibility
                ),
                ProviderCapabilities::openai_compat_baseline()
            );
            assert_eq!(
                crate::infer_compatibility_capabilities(
                    &route.compatibility,
                    "gcp_cloud_run_openai_compat"
                ),
                crate::PartialCapabilities::default()
            );
        }
        assert_eq!(
            route_capability_ceiling("typesafe", "jev", &RouteCompatibility::default()),
            ProviderCapabilities::decisions_only()
        );
    }

    #[test]
    fn openrouter_sort_round_trips_both_wire_shapes() {
        use super::{OpenRouterSort, OpenRouterSortBy, OpenRouterSortOptions};
        use serde_json::json;

        for (wire, sort) in [
            (
                json!("throughput"),
                OpenRouterSort::By(OpenRouterSortBy::Throughput),
            ),
            (
                json!({"by": "latency"}),
                OpenRouterSort::Options(OpenRouterSortOptions {
                    by: OpenRouterSortBy::Latency,
                    partition: None,
                }),
            ),
        ] {
            assert_eq!(
                serde_json::from_value::<OpenRouterSort>(wire.clone()).unwrap(),
                sort
            );
            assert_eq!(serde_json::to_value(sort).unwrap(), wire);
        }
    }

    #[test]
    fn reported_cost_keeps_nano_dollars_and_rounds_only_at_the_edge() {
        let parse = super::Money9::from_reported_cost_str;
        for (text, scaled) in [
            ("0.000423", 423_000),
            ("0.0000028", 2_800),
            ("0.00005", 50_000),
            ("0.000049", 49_000),
            ("0.00015", 150_000),
            ("1.23456789", 1_234_567_890),
            ("0.0125", 12_500_000),
            ("2", 2_000_000_000),
            ("4.23e-4", 423_000),
            ("5E-5", 50_000),
            ("1.5e2", 150_000_000_000),
            ("0e9999", 0),
            ("1e-60", 0),
            (" 0.0042 ", 4_200_000),
            ("0.9999999999999999999999999999999999999999", 1_000_000_000),
            ("0.0000499999999999999999999999999999999999999", 50_000),
            ("0.000049999999999999999999999999999999999999e1", 500_000),
            ("0.0000000005", 1),
            ("0.00000000049", 0),
        ] {
            assert_eq!(parse(text), Ok(super::Money9::from_nanos(scaled)), "{text}");
        }
        for text in ["-0.0001", "", ".5", "1.", "abc", "1e", "1.2.3"] {
            assert!(parse(text).is_err(), "{text}");
        }
        // Config amounts stay strict about extra places.
        assert!(super::Money4::from_decimal_str("0.000423").is_err());
    }

    #[test]
    fn nano_dollar_totals_round_half_up_once_and_check_overflow() {
        use super::{Money4, Money9};
        let charge = Money9::from_nanos(2_800);
        let total = (0..1_000)
            .try_fold(Money9::ZERO, |sum, _| sum.checked_add(charge))
            .expect("test total fits nano-dollars");
        assert_eq!(total.as_nanos(), 2_800_000);
        assert_eq!(total.round_half_up_to_money4(), Money4::from_scaled(28));
        assert_eq!(
            Money9::from_nanos(49_999).round_half_up_to_money4(),
            Money4::ZERO
        );
        assert_eq!(
            Money9::from_nanos(50_000).round_half_up_to_money4(),
            Money4::from_scaled(1)
        );
        assert_eq!(
            Money9::from_nanos(-50_000).round_half_up_to_money4(),
            Money4::from_scaled(-1)
        );
        assert_eq!(Money9::from_money4(Money4::from_scaled(28)), Some(total));
        assert!(Money9::from_money4(Money4::from_scaled(i64::MAX)).is_none());
        assert!(Money9::from_nanos(i64::MAX).checked_add(charge).is_none());
        assert!(Money9::from_nanos(i64::MIN).checked_sub(charge).is_none());
        assert_eq!(
            Money9::from_nanos(i64::MAX)
                .saturating_add(charge)
                .as_nanos(),
            i64::MAX
        );
    }

    #[test]
    fn reasoning_effort_order_and_wire_values_match_policy_order() {
        let efforts = [
            (ReasoningEffort::None, "none"),
            (ReasoningEffort::Minimal, "minimal"),
            (ReasoningEffort::Low, "low"),
            (ReasoningEffort::Medium, "medium"),
            (ReasoningEffort::High, "high"),
            (ReasoningEffort::XHigh, "xhigh"),
            (ReasoningEffort::Max, "max"),
        ];

        for (effort, wire_value) in efforts {
            assert_eq!(effort.as_str(), wire_value);
            assert_eq!(ReasoningEffort::from_db(wire_value), Some(effort));
            assert_eq!(
                serde_json::to_value(effort).expect("serialize reasoning effort"),
                serde_json::Value::String(wire_value.to_string())
            );
        }

        assert!(ReasoningEffort::ALL.is_sorted());
        assert!(ReasoningEffort::None < ReasoningEffort::Minimal);
        assert!(ReasoningEffort::Minimal < ReasoningEffort::Low);
        assert!(ReasoningEffort::Low < ReasoningEffort::Medium);
        assert!(ReasoningEffort::Medium < ReasoningEffort::High);
        assert!(ReasoningEffort::High < ReasoningEffort::XHigh);
        assert!(ReasoningEffort::XHigh < ReasoningEffort::Max);
    }

    #[test]
    fn identifies_supported_vertex_google_chat_upstream_models() {
        assert!(is_supported_vertex_google_chat_upstream_model(
            "google/gemini-2.0-flash"
        ));
        assert!(is_supported_vertex_google_chat_upstream_model(
            "google/gemini-1.5-pro"
        ));
        assert!(!is_supported_vertex_google_chat_upstream_model(
            "google/text-embedding-005"
        ));
        assert!(!is_supported_vertex_google_chat_upstream_model(
            "google/gemini-embedding-001"
        ));
        assert!(!is_supported_vertex_google_chat_upstream_model(
            "google/gemini-embedding-2"
        ));
        assert!(!is_supported_vertex_google_chat_upstream_model(
            "google/text-bison"
        ));
        assert!(!is_supported_vertex_google_chat_upstream_model(
            "anthropic/claude-sonnet-4-6"
        ));
    }

    #[test]
    fn vertex_route_capabilities_enable_tools_for_gemini_and_anthropic() {
        let gemini_caps =
            vertex_route_capabilities_for_upstream_model(Some("google/gemini-2.0-flash"));
        assert!(gemini_caps.chat_completions);
        assert!(gemini_caps.stream);
        assert!(gemini_caps.tools);
        assert!(gemini_caps.vision);
        assert!(gemini_caps.developer_role);
        assert!(!gemini_caps.embeddings);

        let anthropic_caps =
            vertex_route_capabilities_for_upstream_model(Some("anthropic/claude-sonnet-4-6"));
        assert!(anthropic_caps.chat_completions);
        assert!(anthropic_caps.stream);
        assert!(anthropic_caps.tools);
        assert!(!anthropic_caps.embeddings);

        let embedding_caps =
            vertex_route_capabilities_for_upstream_model(Some("google/gemini-embedding-001"));
        assert!(embedding_caps.embeddings);
        assert!(!embedding_caps.chat_completions);
        assert!(!embedding_caps.stream);
        assert!(!embedding_caps.tools);

        let unconfigured = vertex_route_capabilities_for_upstream_model(None);
        assert!(unconfigured.chat_completions);
        assert!(unconfigured.stream);
        assert!(!unconfigured.tools);
    }

    #[test]
    fn copilot_route_capabilities_are_conservative_without_metadata() {
        let capabilities = github_copilot_route_capabilities(None);

        assert!(!capabilities.chat_completions);
        assert!(!capabilities.stream);
        assert!(!capabilities.responses);
        assert!(!capabilities.embeddings);
        assert!(!capabilities.tools);
        assert!(!capabilities.vision);
        assert!(!capabilities.json_schema);
        assert!(!capabilities.developer_role);
    }

    #[test]
    fn copilot_route_capabilities_follow_configured_chat_api() {
        let minimal_chat =
            github_copilot_route_capabilities(Some(&GitHubCopilotRouteCompatibility {
                chat_api: Some(GitHubCopilotChatApi::ChatCompletions),
                supports_responses: false,
                supports_embeddings: false,
                upstream_supports: GitHubCopilotUpstreamSupports::default(),
            }));
        assert!(minimal_chat.chat_completions);
        assert!(!minimal_chat.stream);
        assert!(!minimal_chat.tools);
        assert!(!minimal_chat.vision);
        assert!(!minimal_chat.json_schema);
        assert!(!minimal_chat.developer_role);

        let chat = github_copilot_route_capabilities(Some(&GitHubCopilotRouteCompatibility {
            chat_api: Some(GitHubCopilotChatApi::ChatCompletions),
            supports_responses: true,
            supports_embeddings: false,
            upstream_supports: GitHubCopilotUpstreamSupports {
                streaming: true,
                tool_calls: true,
                vision: true,
                structured_outputs: true,
            },
        }));
        assert!(chat.chat_completions);
        assert!(chat.responses);
        assert!(chat.stream);
        assert!(!chat.embeddings);
        assert!(chat.tools);
        assert!(chat.vision);
        assert!(chat.json_schema);
        assert!(!chat.developer_role);

        let messages = github_copilot_route_capabilities(Some(&GitHubCopilotRouteCompatibility {
            chat_api: Some(GitHubCopilotChatApi::AnthropicMessages),
            supports_responses: false,
            supports_embeddings: true,
            upstream_supports: GitHubCopilotUpstreamSupports {
                streaming: true,
                tool_calls: true,
                vision: true,
                structured_outputs: true,
            },
        }));
        assert!(messages.chat_completions);
        assert!(!messages.responses);
        assert!(messages.embeddings);
        assert!(messages.tools);
        assert!(messages.vision);
        assert!(!messages.json_schema);
        assert!(!messages.developer_role);

        let messages_and_responses =
            github_copilot_route_capabilities(Some(&GitHubCopilotRouteCompatibility {
                chat_api: Some(GitHubCopilotChatApi::AnthropicMessages),
                supports_responses: true,
                supports_embeddings: false,
                upstream_supports: GitHubCopilotUpstreamSupports {
                    structured_outputs: true,
                    ..Default::default()
                },
            }));
        assert!(messages_and_responses.json_schema);

        let responses = github_copilot_route_capabilities(Some(&GitHubCopilotRouteCompatibility {
            chat_api: None,
            supports_responses: true,
            supports_embeddings: false,
            upstream_supports: GitHubCopilotUpstreamSupports {
                streaming: true,
                ..Default::default()
            },
        }));
        assert!(!responses.chat_completions);
        assert!(responses.responses);
        assert!(responses.stream);

        let embeddings =
            github_copilot_route_capabilities(Some(&GitHubCopilotRouteCompatibility {
                chat_api: None,
                supports_responses: false,
                supports_embeddings: true,
                upstream_supports: GitHubCopilotUpstreamSupports::default(),
            }));
        assert!(!embeddings.chat_completions);
        assert!(!embeddings.responses);
        assert!(!embeddings.stream);
        assert!(embeddings.embeddings);
    }
}
