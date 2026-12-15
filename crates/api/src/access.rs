//! Merchant team RBAC (v0.0.9 Wave B).
//!
//! Before this wave `merchant_members` was a roster: rows were stored
//! but never read, so an invited "viewer" gained nothing and a
//! "staff" member could not operate. This module is the single
//! place that turns a caller + merchant into an access level:
//!
//! | Level | Who | May |
//! |-------|-----|-----|
//! | [`VIEWER`] (1) | team `viewer` | read merchant-scoped data |
//! | [`STAFF`] (2) | team `staff`, scoped API key | operate: create payments/invoices/links, refund, run settlements |
//! | [`ADMIN`] (3) | team `admin` | manage: settings, gateways, API keys, team, SMTP, KYC |
//! | [`OWNER`] (4) | merchant owner, platform admin | everything |
//!
//! Existing single-owner behaviour is unchanged: the owner (and a
//! platform admin) always resolves to [`OWNER`], and a caller with
//! no membership resolves to `None` exactly as the old owner-only
//! checks rejected them. Membership counts only when it is
//! `active` (invites are `invited` until accepted) and is matched
//! by linked `user_id`, falling back to the member email for
//! legacy roster rows that predate account linking.

use std::collections::HashSet;

use crate::auth_middleware::AuthUser;
use crate::dto::ApiError;
use crate::state::AppState;

/// Read-only team access.
pub const VIEWER: u8 = 1;
/// Operate (day-to-day merchant actions).
pub const STAFF: u8 = 2;
/// Manage (settings, credentials, team).
pub const ADMIN: u8 = 3;
/// Merchant owner / platform admin: full access.
pub const OWNER: u8 = 4;

/// Level for a stored team role string, if recognised.
pub fn role_level(role: &str) -> Option<u8> {
    match role {
        "viewer" => Some(VIEWER),
        "staff" => Some(STAFF),
        "admin" => Some(ADMIN),
        _ => None,
    }
}

/// The caller's access level on `merchant_id`, or `None` when the
/// caller has no relationship with the merchant.
pub async fn merchant_access(
    state: &AppState,
    auth: &AuthUser,
    merchant_id: &str,
) -> Option<u8> {
    if auth.is_admin() {
        return Some(OWNER);
    }
    // A scoped API key operates its own merchant; its scopes were
    // already checked by `key_auth` for the specific operation.
    if auth.role == "api_key" && auth.merchant_id.as_deref() == Some(merchant_id) {
        return Some(STAFF);
    }
    {
        let merchants = state.merchants.read().await;
        match merchants.get(merchant_id) {
            Some(merchant) if merchant.owner_user_id == auth.user_id => return Some(OWNER),
            Some(_) => {}
            None => return None,
        }
    }
    // Team membership: linked account first, legacy email match
    // second (only for active rows — an unaccepted invite grants
    // nothing).
    let email = {
        let users = state.users.read().await;
        users.get(&auth.user_id).map(|u| u.email.clone())
    };
    let members = state.merchant_members.read().await;
    members
        .values()
        .filter(|m| m.merchant_id == merchant_id && m.status == "active")
        .filter(|m| {
            m.user_id.as_deref() == Some(auth.user_id.as_str())
                || (m.user_id.is_none()
                    && email
                        .as_deref()
                        .is_some_and(|e| e.eq_ignore_ascii_case(&m.email)))
        })
        .filter_map(|m| role_level(&m.role))
        .max()
}

/// Synchronous variant for the handlers whose ownership helpers
/// predate async access checks (payment links, subscriptions).
/// Uses `try_read`; a contended lock resolves to `None` (the same
/// fail-closed behaviour those helpers always had).
pub fn merchant_access_sync(
    state: &AppState,
    auth: &AuthUser,
    merchant_id: &str,
) -> Option<u8> {
    if auth.is_admin() {
        return Some(OWNER);
    }
    if auth.role == "api_key" && auth.merchant_id.as_deref() == Some(merchant_id) {
        return Some(STAFF);
    }
    let merchants = state.merchants.try_read().ok()?;
    match merchants.get(merchant_id) {
        Some(merchant) if merchant.owner_user_id == auth.user_id => return Some(OWNER),
        Some(_) => {}
        None => return None,
    }
    drop(merchants);
    let email = state
        .users
        .try_read()
        .ok()
        .and_then(|users| users.get(&auth.user_id).map(|u| u.email.clone()));
    let members = state.merchant_members.try_read().ok()?;
    members
        .values()
        .filter(|m| m.merchant_id == merchant_id && m.status == "active")
        .filter(|m| {
            m.user_id.as_deref() == Some(auth.user_id.as_str())
                || (m.user_id.is_none()
                    && email
                        .as_deref()
                        .is_some_and(|e| e.eq_ignore_ascii_case(&m.email)))
        })
        .filter_map(|m| role_level(&m.role))
        .max()
}

/// Whether the caller has at least `min` access on the merchant.
pub async fn has_access(state: &AppState, auth: &AuthUser, merchant_id: &str, min: u8) -> bool {
    merchant_access(state, auth, merchant_id)
        .await
        .is_some_and(|level| level >= min)
}

/// Require at least `min` access, else `403 Forbidden`.
pub async fn require_access(
    state: &AppState,
    auth: &AuthUser,
    merchant_id: &str,
    min: u8,
) -> Result<u8, ApiError> {
    match merchant_access(state, auth, merchant_id).await {
        Some(level) if level >= min => Ok(level),
        _ => Err(ApiError::Forbidden("forbidden".to_string())),
    }
}

/// Every merchant id the caller can access at `min` or above.
/// Platform admins get every merchant; API keys get their scoped
/// merchant (at staff level, so a `min` above staff excludes it).
pub async fn accessible_merchant_ids(
    state: &AppState,
    auth: &AuthUser,
    min: u8,
) -> HashSet<String> {
    let merchant_ids: Vec<String> = state.merchants.read().await.keys().cloned().collect();
    let mut out = HashSet::new();
    for id in merchant_ids {
        if has_access(state, auth, &id, min).await {
            out.insert(id);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handlers::product::TeamMember;
    use chrono::Utc;
    use miraclepay_domain::merchant::{Merchant, MerchantStatus};
    use miraclepay_domain::user::{User, UserRole};

    fn user(id: &str, email: &str) -> User {
        User {
            id: id.to_string(),
            name: id.to_string(),
            email: email.to_string(),
            password_hash: "x".to_string(),
            role: UserRole::Merchant,
            email_verified: true,
            suspended: false,
            totp_secret: None,
            totp_enabled: false,
            totp_recovery_hashes: Vec::new(),
            created_at: Utc::now(),
        }
    }

    fn auth(id: &str) -> AuthUser {
        AuthUser {
            user_id: id.to_string(),
            role: "merchant".to_string(),
            merchant_id: None,
        }
    }

    async fn fixture() -> AppState {
        let state = AppState::new("s".to_string());
        state
            .users
            .write()
            .await
            .insert("usr_owner".into(), user("usr_owner", "owner@example.com"));
        state
            .users
            .write()
            .await
            .insert("usr_view".into(), user("usr_view", "view@example.com"));
        state.merchants.write().await.insert(
            "mch_1".into(),
            Merchant {
                id: "mch_1".into(),
                owner_user_id: "usr_owner".into(),
                business_name: "Shop".into(),
                email: "owner@example.com".into(),
                phone: None,
                country: "BD".into(),
                status: MerchantStatus::Active,
                webhook_url: None,
                custom_domain: None,
                created_at: Utc::now(),
            },
        );
        state.merchant_members.write().await.insert(
            "tmb_1".into(),
            TeamMember {
                id: "tmb_1".into(),
                merchant_id: "mch_1".into(),
                email: "view@example.com".into(),
                role: "viewer".into(),
                invited_by: "usr_owner".into(),
                created_at: Utc::now(),
                user_id: Some("usr_view".into()),
                status: "active".into(),
                invite_token_hash: None,
                invite_expires_at: None,
            },
        );
        state
    }

    #[tokio::test]
    async fn owner_full_viewer_read_only_stranger_none() {
        let state = fixture().await;
        assert_eq!(
            merchant_access(&state, &auth("usr_owner"), "mch_1").await,
            Some(OWNER)
        );
        assert_eq!(
            merchant_access(&state, &auth("usr_view"), "mch_1").await,
            Some(VIEWER)
        );
        assert!(has_access(&state, &auth("usr_view"), "mch_1", VIEWER).await);
        assert!(!has_access(&state, &auth("usr_view"), "mch_1", STAFF).await);
        assert_eq!(
            merchant_access(&state, &auth("usr_other"), "mch_1").await,
            None
        );
        assert_eq!(
            merchant_access(&state, &auth("usr_owner"), "mch_missing").await,
            None
        );
    }

    #[tokio::test]
    async fn unaccepted_invite_grants_nothing() {
        let state = fixture().await;
        state
            .merchant_members
            .write()
            .await
            .get_mut("tmb_1")
            .unwrap()
            .status = "invited".into();
        assert_eq!(
            merchant_access(&state, &auth("usr_view"), "mch_1").await,
            None
        );
    }
}
