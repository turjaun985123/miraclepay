//! Admin plugin management (Wave 118) and the generic
//! transaction verify endpoint used by plugin/manual gateways.
//!
//! - `GET /admin/plugins` — every scanned plugin: manifest
//!   summary, enabled flag, and the load error when one failed.
//! - `POST /admin/plugins/:id/enable` / `/disable` — persisted.
//! - `GET|PUT /admin/plugins/:id/config` — the plugin's own
//!   configuration (visible to that plugin's `config.get` only).
//! - `POST /admin/plugins/:id/invoke` — call any operation on a
//!   JS plugin (e.g. a manual gateway's `confirm_payment`).
//! - `GET /admin/plugins/:id/logs` — drain the plugin's log lines.
//! - `POST /transactions/:id/verify` — ask the gateway (native or
//!   plugin lane) to verify the transaction's provider reference
//!   and settle on a confirmed, amount-matching result.

use axum::extract::{Path, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use miraclepay_domain::transaction::TxStatus;
use miraclepay_domain::webhook::WebhookEvent;
use miraclepay_gateways::types::GatewayId;

use crate::auth_middleware::AuthUser;
use crate::dto::{ApiError, ApiJson};
use crate::plugins;
use crate::state::AppState;

fn require_admin(auth: &AuthUser) -> Result<(), ApiError> {
    if auth.role == "admin" {
        Ok(())
    } else {
        Err(ApiError::Forbidden("admin only".to_string()))
    }
}

/// `GET /admin/plugins`
pub async fn list_plugins(
    auth: AuthUser,
    State(state): State<AppState>,
) -> Result<Json<Value>, ApiError> {
    require_admin(&auth)?;
    let plugins = state.plugins.read().await;
    // Stream D (spec §1.1): additive per-plugin dispatch counters;
    // all-zero object when the plugin has no stats entry yet.
    let dispatch_stats = state.plugin_dispatch_stats.read().await;
    let mut list: Vec<Value> = plugins
        .values()
        .map(|p| {
            json!({
                "id": p.id(),
                "name": p.manifest.as_ref().map(|m| m.name.clone()),
                "version": p.manifest.as_ref().map(|m| m.version.clone()),
                "kind": p.manifest.as_ref().map(|m| m.kind.as_str()),
                "provides": p.provides(),
                "enabled": p.enabled,
                "load_error": p.load_error,
                "dispatch_stats": dispatch_stats
                    .get(p.id())
                    .copied()
                    .unwrap_or_default(),
                "config_schema": p
                    .manifest
                    .as_ref()
                    .map(|m| m.config_schema_json())
                    .unwrap_or(Value::Null),
            })
        })
        .collect();
    list.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    Ok(Json(json!({"plugins": list})))
}

async fn set_enabled(
    auth: &AuthUser,
    state: &AppState,
    id: &str,
    enabled: bool,
) -> Result<Json<Value>, ApiError> {
    require_admin(auth)?;
    {
        let mut plugins = state.plugins.write().await;
        let plugin = plugins
            .get_mut(id)
            .ok_or_else(|| ApiError::NotFound("plugin".to_string()))?;
        if plugin.load_error.is_some() && enabled {
            return Err(ApiError::BadRequest(format!(
                "plugin cannot be enabled: {}",
                plugin.load_error.clone().unwrap_or_default()
            )));
        }
        plugin.enabled = enabled;
    }
    state
        .plugin_enabled
        .write()
        .await
        .insert(id.to_string(), enabled);
    state.audit(
        Some(auth.user_id.clone()),
        None,
        if enabled {
            "plugin.enabled"
        } else {
            "plugin.disabled"
        },
        "plugin",
        Some(id.to_string()),
    );
    Ok(Json(json!({"ok": true, "enabled": enabled})))
}

/// `POST /admin/plugins/:id/enable`
pub async fn enable_plugin(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    set_enabled(&auth, &state, &id, true).await
}

/// `POST /admin/plugins/:id/disable`
pub async fn disable_plugin(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    set_enabled(&auth, &state, &id, false).await
}

/// `GET /admin/plugins/:id/config`
pub async fn get_plugin_config(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    require_admin(&auth)?;
    if !state.plugins.read().await.contains_key(&id) {
        return Err(ApiError::NotFound("plugin".to_string()));
    }
    let config = state
        .plugin_configs
        .read()
        .await
        .get(&id)
        .cloned()
        .unwrap_or_else(|| json!({}));
    Ok(Json(json!({"plugin_id": id, "config": config})))
}

/// `PUT /admin/plugins/:id/config`
pub async fn put_plugin_config(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ApiJson(config): ApiJson<Value>,
) -> Result<Json<Value>, ApiError> {
    require_admin(&auth)?;
    if !config.is_object() {
        return Err(ApiError::BadRequest(
            "config must be a JSON object".to_string(),
        ));
    }
    {
        let plugins = state.plugins.read().await;
        let plugin = plugins
            .get(&id)
            .ok_or_else(|| ApiError::NotFound("plugin".to_string()))?;
        if let Some(engine) = &plugin.engine {
            engine.set_config(config.clone());
        }
    }
    state
        .plugin_configs
        .write()
        .await
        .insert(id.clone(), config);
    state.audit(
        Some(auth.user_id.clone()),
        None,
        "plugin.config_updated",
        "plugin",
        Some(id),
    );
    Ok(Json(json!({"ok": true})))
}

#[derive(Debug, Deserialize)]
pub struct InvokeReq {
    pub operation: String,
    #[serde(default)]
    pub args: Value,
}

// ---------------------------------------------------------------------------
// Plugin zip install (Challenge Wave 6)
// ---------------------------------------------------------------------------

/// Body of `POST /admin/plugins/install` — the platform's JSON-file
/// pattern (the same shape family as the dispute evidence-file and
/// checkout proof endpoints): no multipart, the file travels as
/// base64 inside a JSON body.
#[derive(Debug, Deserialize)]
pub struct InstallPluginReq {
    /// Original file name; must end in `.zip`.
    pub filename: String,
    /// Base64 (standard alphabet) of the zip archive bytes.
    pub content_base64: String,
}

/// Maximum total uncompressed size of an installed plugin archive.
const MAX_PLUGIN_UNCOMPRESSED_BYTES: u64 = 25 * 1024 * 1024;

/// `POST /admin/plugins/install` — install a plugin from a zip
/// archive (admin only).
///
/// Safety contract: every archive entry is validated *before*
/// anything is written — absolute paths, `..` components and
/// symlinks are rejected with `400`, so an entry can never escape
/// the destination. The destination directory is
/// `PLUGINS_DIR/<id>/` where `<id>` comes from the archive's own
/// `plugin.toml`, parsed and API-version-checked with the plugin
/// SPI's own parser ([`miraclepay_plugin_spi::PluginManifest`]) —
/// a bad or incompatible manifest is a `400` and nothing is
/// extracted. On success the plugin is hot-loaded into the runtime
/// registry **disabled by default** (`plugin_enabled` is set to
/// `false` before loading), so installation never activates code
/// an admin has not explicitly enabled.
pub async fn install_plugin(
    auth: AuthUser,
    State(state): State<AppState>,
    ApiJson(req): ApiJson<InstallPluginReq>,
) -> Result<Json<Value>, ApiError> {
    require_admin(&auth)?;
    if !req.filename.to_ascii_lowercase().ends_with(".zip") {
        return Err(ApiError::BadRequest(
            "filename must end with .zip".to_string(),
        ));
    }
    let bytes = base64::Engine::decode(
        &base64::engine::general_purpose::STANDARD,
        req.content_base64.trim(),
    )
    .map_err(|error| {
        ApiError::BadRequest(format!("content_base64 is not valid base64: {error}"))
    })?;

    let plugins_dir = std::env::var("PLUGINS_DIR").unwrap_or_else(|_| "plugins".to_string());
    let plan = plan_plugin_extract(&bytes).map_err(ApiError::BadRequest)?;
    let manifest = plan.manifest.clone();
    let dest = std::path::Path::new(&plugins_dir).join(&manifest.id);

    // Reinstall = replace: the destination is derived from the
    // validated manifest id (lowercase letters, digits, dashes —
    // enforced by the SPI parser), so it cannot escape plugins_dir.
    if dest.exists() {
        std::fs::remove_dir_all(&dest)
            .map_err(|error| ApiError::Internal(format!("clearing previous install: {error}")))?;
    }
    write_plugin_extract(&bytes, &plan, &dest)
        .map_err(|error| ApiError::Internal(format!("extracting plugin: {error}")))?;

    // Disabled by default: record the flag BEFORE loading so the
    // loader picks it up, then hot-load into the runtime registry.
    state
        .plugin_enabled
        .write()
        .await
        .insert(manifest.id.clone(), false);
    let id = plugins::load_plugin_dir(&state, &dest).await;
    let (enabled, load_error) = {
        let plugins = state.plugins.read().await;
        match plugins.get(&id) {
            Some(plugin) => (plugin.enabled, plugin.load_error.clone()),
            None => (false, Some("plugin did not load".to_string())),
        }
    };
    state.audit(
        Some(auth.user_id.clone()),
        None,
        "plugin.installed",
        "plugin",
        Some(id.clone()),
    );
    Ok(Json(json!({
        "installed": true,
        "id": id,
        "name": manifest.name,
        "version": manifest.version,
        "kind": manifest.kind.as_str(),
        "enabled": enabled,
        "hot_loaded": true,
        "restart_required": false,
        "load_error": load_error,
    })))
}

/// A validated extraction plan: the parsed manifest plus, per
/// archive entry, the path it lands at relative to the plugin
/// directory. Built by [`plan_plugin_extract`] without touching
/// the filesystem.
struct ExtractPlan {
    manifest: miraclepay_plugin_spi::PluginManifest,
    /// `(archive index, relative path)` for file entries.
    files: Vec<(usize, std::path::PathBuf)>,
}

/// Validate an archive and plan its extraction (Challenge Wave 6).
///
/// Rejects (as `Err(String)`, surfaced as `400`): unreadable zips,
/// absolute paths, `..` components, symlink entries, archives
/// without a `plugin.toml` at the root or under a single top-level
/// folder, entries outside that folder, uncompressed totals over
/// [`MAX_PLUGIN_UNCOMPRESSED_BYTES`], and manifests the SPI parser
/// rejects or whose API version is incompatible.
fn plan_plugin_extract(bytes: &[u8]) -> Result<ExtractPlan, String> {
    use std::io::Read as _;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|error| format!("not a readable zip archive: {error}"))?;

    // Pass 1: path + entry-kind safety for every entry, before
    // anything is read out or written anywhere.
    let mut names: Vec<String> = Vec::with_capacity(archive.len());
    let mut total_uncompressed: u64 = 0;
    for i in 0..archive.len() {
        let file = archive
            .by_index(i)
            .map_err(|error| format!("reading zip entry {i}: {error}"))?;
        // zip 9: the entry name is fallible (local/central header
        // consistency is validated while reading it).
        let raw_name = file
            .name()
            .map_err(|error| format!("reading zip entry {i} name: {error}"))?
            .into_owned();
        if raw_name.starts_with('/') || raw_name.starts_with('\\') {
            return Err(format!("zip entry has an absolute path: {raw_name}"));
        }
        if file
            .unix_mode()
            .map(|mode| mode & 0o170_000 == 0o120_000)
            .unwrap_or(false)
        {
            return Err(format!("zip entry is a symlink: {raw_name}"));
        }
        if file.enclosed_name().is_none() {
            return Err(format!("zip entry escapes its destination: {raw_name}"));
        }
        total_uncompressed = total_uncompressed.saturating_add(file.size());
        if total_uncompressed > MAX_PLUGIN_UNCOMPRESSED_BYTES {
            return Err("plugin archive is too large when uncompressed".to_string());
        }
        names.push(raw_name);
    }

    // Locate plugin.toml: at the archive root, or under a single
    // top-level folder (the shape a zipped plugin directory has).
    let prefix = if names.iter().any(|name| name == "plugin.toml") {
        String::new()
    } else if let Some(found) = names
        .iter()
        .find(|name| name.matches('/').count() == 1 && name.ends_with("/plugin.toml"))
    {
        found[..found.len() - "plugin.toml".len()].to_string()
    } else {
        return Err("archive has no plugin.toml at its root".to_string());
    };

    // Pass 2: read and parse the manifest with the SPI's own
    // parser, including its API-version compatibility gate.
    let manifest = {
        let mut file = archive
            .by_name(&format!("{prefix}plugin.toml"))
            .map_err(|error| format!("reading plugin.toml: {error}"))?;
        let mut text = String::new();
        file.read_to_string(&mut text)
            .map_err(|error| format!("reading plugin.toml: {error}"))?;
        let manifest = miraclepay_plugin_spi::PluginManifest::from_toml_str(&text)
            .map_err(|error| format!("invalid plugin.toml: {error}"))?;
        manifest
            .check_api_version()
            .map_err(|error| format!("incompatible plugin: {error}"))?;
        manifest
    };

    // Every file entry must live under the manifest's prefix; its
    // destination is the enclosed path relative to that prefix.
    let mut files = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let file = archive
            .by_index(i)
            .map_err(|error| format!("reading zip entry {i}: {error}"))?;
        if file.is_dir() {
            continue;
        }
        let Some(stripped) = name.strip_prefix(&prefix) else {
            return Err(format!("zip entry sits outside the plugin folder: {name}"));
        };
        if stripped.is_empty() {
            continue;
        }
        let relative = std::path::Path::new(stripped).to_path_buf();
        if relative
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            return Err(format!("zip entry escapes its destination: {name}"));
        }
        files.push((i, relative));
    }
    Ok(ExtractPlan { manifest, files })
}

/// Execute a validated [`ExtractPlan`]: write every planned file
/// under `dest`, creating directories as needed.
fn write_plugin_extract(
    bytes: &[u8],
    plan: &ExtractPlan,
    dest: &std::path::Path,
) -> Result<(), String> {
    use std::io::Read as _;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|error| format!("not a readable zip archive: {error}"))?;
    std::fs::create_dir_all(dest).map_err(|error| error.to_string())?;
    for (index, relative) in &plan.files {
        let mut file = archive
            .by_index(*index)
            .map_err(|error| format!("reading zip entry {index}: {error}"))?;
        let target = dest.join(relative);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let mut content = Vec::with_capacity(file.size() as usize);
        file.read_to_end(&mut content)
            .map_err(|error| format!("reading zip entry {index}: {error}"))?;
        std::fs::write(&target, content).map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// `POST /admin/plugins/:id/invoke`
pub async fn invoke_plugin(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
    ApiJson(req): ApiJson<InvokeReq>,
) -> Result<Json<Value>, ApiError> {
    require_admin(&auth)?;
    let plugins = state.plugins.read().await;
    let plugin = plugins
        .get(&id)
        .ok_or_else(|| ApiError::NotFound("plugin".to_string()))?;
    if !plugin.enabled {
        return Err(ApiError::BadRequest("plugin is disabled".to_string()));
    }
    let engine = plugin
        .engine
        .clone()
        .ok_or_else(|| ApiError::BadRequest("plugin has no JS engine (http lane)".to_string()))?;
    let operation = req.operation.clone();
    let args = req.args.clone();
    let result = tokio::task::spawn_blocking(move || engine.call(&operation, &args))
        .await
        .map_err(|e| ApiError::BadRequest(format!("plugin task failed: {e}")))?
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;
    Ok(Json(json!({"result": result})))
}

/// `GET /admin/plugins/:id/logs`
pub async fn plugin_logs(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    require_admin(&auth)?;
    let plugins = state.plugins.read().await;
    let plugin = plugins
        .get(&id)
        .ok_or_else(|| ApiError::NotFound("plugin".to_string()))?;
    let logs = plugin
        .engine
        .as_ref()
        .map(|e| e.drain_logs())
        .unwrap_or_default();
    Ok(Json(json!({"logs": logs})))
}

/// `POST /transactions/:id/confirm` — merchant-facing confirm for
/// plugin-lane gateways (v0.0.7, audit F5): the merchant who owns
/// the transaction confirms receipt through the plugin gateway's
/// `confirm_payment` operation, then the normal verify path
/// settles the transaction. Previously confirm existed only as an
/// admin plugin invoke, so plugin-gateway payments could never
/// settle through the merchant flow. Admin invoke is unchanged.
pub async fn confirm_transaction(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(tx_id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let tx = state
        .transactions
        .read()
        .await
        .get(&tx_id)
        .cloned()
        .ok_or_else(|| ApiError::NotFound("transaction".to_string()))?;
    let is_owner = auth.role == "admin"
        || auth.merchant_id.as_deref() == Some(tx.merchant_id.as_str())
        || state
            .merchants
            .read()
            .await
            .get(&tx.merchant_id)
            .map(|m| m.owner_user_id == auth.user_id)
            .unwrap_or(false);
    if !is_owner {
        return Err(ApiError::Forbidden("forbidden".to_string()));
    }
    if !plugins::plugin_provides_gateway(&state, &tx.gateway).await {
        // Native merchant-confirmed gateways (v0.0.8 W2): the
        // crypto gateway is native, not a plugin, and has no
        // provider to ask — the merchant's confirm IS the
        // settlement signal, exactly as the merchant's
        // `confirm_payment` invoke is for the manual-bank-transfer
        // plugin. See `confirm_crypto_transaction`.
        if GatewayId::from_str(&tx.gateway) == Some(GatewayId::Crypto) {
            return confirm_crypto_transaction(&state, &auth, &tx).await;
        }
        return Err(ApiError::BadRequest(format!(
            "gateway {} is not a plugin gateway; use the verify path",
            tx.gateway
        )));
    }
    let provider_ref = tx
        .provider_trx_id
        .clone()
        .ok_or_else(|| ApiError::BadRequest("transaction has no provider reference".to_string()))?;
    plugins::plugin_confirm(&state, &tx.gateway, &provider_ref)
        .await
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;
    // Confirm recorded by the plugin: settle through the same
    // verify path the native gateways use.
    verify_transaction(auth, State(state), Path(tx_id)).await
}

/// Merchant confirm for a native crypto transaction (v0.0.8 W2).
///
/// The crypto gateway performs NO on-chain verification (see
/// `crates/gateways/src/crypto.rs`): the payer submitted a
/// transaction hash at checkout, the merchant checked their own
/// wallet, and this confirm is their attestation that the payment
/// arrived. It is the native counterpart of the
/// manual-bank-transfer plugin's `confirm_payment` + verify flow:
/// the confirmation is recorded on the transaction
/// (`metadata.settlement = "merchant_confirmed"`, with the
/// confirming user and time) and the transaction settles through
/// the same completion path as a provider-verified payment, with
/// the webhook event's `via` honestly recorded as
/// `"merchant_confirm"`.
///
/// Only a `Processing` transaction — one the payer has actually
/// submitted a transaction hash for — can be confirmed; confirming
/// a still-`Pending` transaction is a 400, so a crypto payment can
/// never settle without a submitted hash on record.
async fn confirm_crypto_transaction(
    state: &AppState,
    auth: &AuthUser,
    tx: &miraclepay_domain::transaction::Transaction,
) -> Result<Json<Value>, ApiError> {
    if tx.status == TxStatus::Completed {
        return Ok(Json(
            json!({"ok": true, "status": "completed", "already": true}),
        ));
    }
    if tx.status != TxStatus::Processing {
        return Err(ApiError::BadRequest(
            "transaction has not been submitted yet; there is no payment to confirm".to_string(),
        ));
    }
    let provider_ref = tx
        .provider_trx_id
        .clone()
        .filter(|hash| !hash.trim().is_empty())
        .ok_or_else(|| {
            ApiError::BadRequest(
                "transaction has no submitted transaction hash to confirm".to_string(),
            )
        })?;

    // Record the merchant's attestation on the transaction itself
    // before settling, so the settled record shows HOW it settled.
    {
        let mut transactions = state.transactions.write().await;
        if let Some(stored) = transactions.get_mut(&tx.id) {
            if !stored.metadata.is_object() {
                stored.metadata = json!({});
            }
            stored.metadata["settlement"] = json!("merchant_confirmed");
            stored.metadata["confirmed_by"] = json!(auth.user_id);
            stored.metadata["confirmed_at"] = json!(chrono::Utc::now().to_rfc3339());
        }
    }

    settle_completed(
        state,
        auth,
        &tx.id,
        &provider_ref,
        tx.sender_number.as_deref(),
        "merchant_confirm",
    )
    .await
}

/// `POST /transactions/:id/verify` — merchant-triggered
/// re-verification. Works for native gateways (registry) and for
/// plugin-lane gateways; settles only on a confirmed result whose
/// amount matches the transaction.
pub async fn verify_transaction(
    auth: AuthUser,
    State(state): State<AppState>,
    Path(tx_id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let tx = state
        .transactions
        .read()
        .await
        .get(&tx_id)
        .cloned()
        .ok_or_else(|| ApiError::NotFound("transaction".to_string()))?;
    let is_owner = auth.role == "admin"
        || auth.merchant_id.as_deref() == Some(tx.merchant_id.as_str())
        || state
            .merchants
            .read()
            .await
            .get(&tx.merchant_id)
            .map(|m| m.owner_user_id == auth.user_id)
            .unwrap_or(false);
    if !is_owner {
        return Err(ApiError::Forbidden("forbidden".to_string()));
    }
    if tx.status == TxStatus::Completed {
        return Ok(Json(
            json!({"ok": true, "status": "completed", "already": true}),
        ));
    }
    let provider_ref = tx
        .provider_trx_id
        .clone()
        .ok_or_else(|| ApiError::BadRequest("transaction has no provider reference".to_string()))?;
    let registry = state.registry_for(&tx.merchant_id);
    let result = match registry.get_by_str(&tx.gateway) {
        Some(gateway) => gateway
            .verify(&provider_ref)
            .await
            .map_err(|e| ApiError::BadRequest(e.to_string()))?,
        None if plugins::plugin_provides_gateway(&state, &tx.gateway).await => {
            plugins::plugin_verify(&state, &tx.gateway, &provider_ref)
                .await
                .map_err(|e| ApiError::BadRequest(e.to_string()))?
        }
        None => {
            return Err(ApiError::BadRequest(format!(
                "unknown gateway: {}",
                tx.gateway
            )))
        }
    };
    if !result.verified {
        // v0.0.4 Stream D (site F1): the platform's one genuine
        // payment-failure signal — the provider says this payment
        // did not happen. Notification plugins hear about it
        // (fire-and-forget); the transaction's status is NOT
        // mutated (Stream D creates no lifecycle transitions).
        let event_id = miraclepay_domain::ids::webhook_event_id();
        plugins::dispatch_notification(
            &state,
            plugins::notification_arg(
                "payment.failed",
                &event_id,
                &tx,
                Some("provider_unverified"),
            ),
        )
        .await;
        return Ok(Json(
            json!({"ok": true, "status": "unverified", "verified": false}),
        ));
    }
    if result.amount_minor != tx.amount.amount_minor {
        return Err(ApiError::BadRequest(format!(
            "provider amount {} does not match transaction amount {}",
            result.amount_minor, tx.amount.amount_minor
        )));
    }
    settle_completed(
        &state,
        &auth,
        &tx_id,
        &result.provider_trx_id,
        result.sender.as_deref(),
        "verify_endpoint",
    )
    .await
}

/// Settle a transaction to `Completed` and run the standard
/// completion side effects (webhook event, notification plugins,
/// audit). Shared by the verify path (provider-confirmed) and the
/// crypto merchant-confirm path (merchant-confirmed): the
/// settlement bookkeeping is identical, only the confirmation
/// source — recorded in the event payload's `via` — differs.
async fn settle_completed(
    state: &AppState,
    auth: &AuthUser,
    tx_id: &str,
    provider_trx_id: &str,
    sender: Option<&str>,
    via: &str,
) -> Result<Json<Value>, ApiError> {
    let completed = {
        let mut transactions = state.transactions.write().await;
        match transactions.get_mut(tx_id) {
            Some(stored) => {
                stored.status = TxStatus::Completed;
                stored.provider_trx_id = Some(provider_trx_id.to_string());
                if let Some(sender) = sender {
                    stored.sender_number = Some(sender.to_string());
                }
                stored.updated_at = chrono::Utc::now();
                Some(stored.clone())
            }
            None => None,
        }
    };
    if let Some(completed) = completed {
        // v0.0.4 Stream D (site S4): opted-in webhook transformer
        // first (bounded, original on failure), then the event is
        // stored, then notification plugins fire (fire-and-forget).
        // The notification arg is built from the transaction, never
        // from the transformed payload.
        let event_id = miraclepay_domain::ids::webhook_event_id();
        let payload = plugins::apply_webhook_transformer(
            state,
            &completed.merchant_id,
            "payment.completed",
            json!({
                "transaction_id": completed.id,
                "merchant_id": completed.merchant_id,
                "gateway": completed.gateway,
                "amount_minor": completed.amount.amount_minor,
                "currency": completed.amount.currency.code(),
                "status": completed.status,
                "provider_trx_id": completed.provider_trx_id,
                "reference": completed.reference,
                "via": via,
            }),
        )
        .await;
        state
            .record_webhook_event(WebhookEvent {
                id: event_id.clone(),
                merchant_id: completed.merchant_id.clone(),
                event_type: "payment.completed".to_string(),
                payload,
                created_at: chrono::Utc::now(),
            })
            .await;
        plugins::dispatch_notification(
            state,
            plugins::notification_arg("payment.completed", &event_id, &completed, None),
        )
        .await;
        crate::notify::queue_payment_completed(state, &completed).await;
        state.audit(
            Some(auth.user_id.clone()),
            Some(completed.merchant_id.clone()),
            "transaction.verified",
            "transaction",
            Some(completed.id.clone()),
        );
        return Ok(Json(
            json!({"ok": true, "status": "completed", "verified": true}),
        ));
    }
    Err(ApiError::NotFound("transaction".to_string()))
}
