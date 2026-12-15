package com.miraclepay.app;

import android.content.Context;
import android.content.SharedPreferences;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.UUID;

/**
 * MiraclePay v0.0.1 — persistent configuration for the Android companion app.
 *
 * <p>Thin wrapper around a single {@link SharedPreferences} file. All values
 * the app needs to reach a MiraclePay server and identify itself live here:
 * the server base URL, the device API key issued from the dashboard, a
 * stable device identifier generated on first use, an optional human-readable
 * merchant label, and a master on/off switch for background work.</p>
 *
 * <p><b>Wave D (C-15.11 / E-A12) — encrypted credentials.</b> The device key
 * and the manager-panel session tokens (JWT + refresh token) are credentials
 * and are stored only as AES-GCM envelopes ({@link SecretEnvelope}) under an
 * Android Keystore key ({@link KeystoreSecretCipher}). The server URL, the
 * manager server URL, the manager email/role, the merchant label and the
 * device ID are not credentials and stay plaintext — encrypting the URL too
 * would buy nothing (it is shown on the main screen) and would make every
 * "where does this phone forward to?" diagnostic depend on the Keystore.</p>
 *
 * <p><b>Migration.</b> Older versions stored the device key in plaintext
 * under {@code device_key}. The first credential access after upgrade reads
 * that value once, re-stores it encrypted under {@code device_key_enc}, and
 * removes the plaintext in the same committed edit. If the Keystore is
 * unavailable at that moment, the pre-existing plaintext is kept (deleting
 * it would lose the credential), {@link #hasCredentialStorageError()} turns
 * true so the UI can say so, and migration is retried on the next access.
 * No code path in this class ever writes a new plaintext credential: when
 * encryption fails, the previous stored value is left untouched and the
 * write reports {@code false}.</p>
 *
 * <p><b>Failure honesty.</b> A credential that cannot be decrypted (key
 * invalidated, value tampered with, prefs copied from another device) reads
 * as empty — the app behaves as unconfigured rather than sending garbage —
 * and sets the persisted error flag until a credential operation succeeds
 * again. The envelope is kept so re-entering the credential overwrites it
 * cleanly.</p>
 *
 * <p>All credential accessors lock on one process-wide monitor: the SMS
 * receiver, the forwarder worker and the activities each create their
 * own ConfigStore instance on different threads, so per-instance
 * synchronization would not make migration (or Keystore key creation)
 * happen exactly once.</p>
 */
public final class ConfigStore {

    /** Name of the underlying SharedPreferences file. */
    public static final String PREFS_NAME = "miraclepay_config";

    /** Placeholder base URL shipped as the default; not a real server. */
    public static final String DEFAULT_SERVER_URL = "https://your-server.example.com";

    private static final String KEY_SERVER_URL = "server_url";
    /** Legacy plaintext device key (pre-Wave D); migrated away on sight. */
    private static final String KEY_DEVICE_KEY = "device_key";
    private static final String KEY_DEVICE_KEY_ENC = "device_key_enc";
    private static final String KEY_MANAGER_TOKEN_ENC = "manager_token_enc";
    private static final String KEY_MANAGER_REFRESH_TOKEN_ENC =
            "manager_refresh_token_enc";
    private static final String KEY_MANAGER_SERVER_URL = "manager_server_url";
    private static final String KEY_MANAGER_EMAIL = "manager_email";
    private static final String KEY_MANAGER_ROLE = "manager_role";
    private static final String KEY_CREDENTIAL_MIGRATION_DONE =
            "credential_migration_v1_done";
    private static final String KEY_CREDENTIAL_STORAGE_ERROR =
            "credential_storage_error";
    private static final String KEY_DEVICE_ID = "device_id";
    private static final String KEY_MERCHANT_LABEL = "merchant_label";
    private static final String KEY_ENABLED = "enabled";
    private static final String KEY_ALLOWED_SENDERS = "allowed_senders";

    private static final String DEVICE_ID_PREFIX = "android-";

    /**
     * Process-wide monitor for every credential accessor. Static,
     * not per-instance: callers create separate ConfigStore objects
     * (SmsReceiver, SmsForwardWorker, activities), and migration /
     * key creation must still happen exactly once.
     */
    private static final Object CREDENTIAL_LOCK = new Object();

    private final SharedPreferences prefs;

    /**
     * Creates a store backed by the application's SharedPreferences.
     *
     * @param context any context; the application context is used internally
     *                so no activity reference is retained.
     */
    public ConfigStore(Context context) {
        if (context == null) {
            throw new IllegalArgumentException("context must not be null");
        }
        this.prefs = context.getApplicationContext()
                .getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE);
    }

    // ------------------------------------------------------------------
    // Server URL (not a credential: plaintext, see class doc)
    // ------------------------------------------------------------------

    /**
     * Returns the configured server base URL with any trailing slashes
     * removed, so callers can safely append paths such as {@code "/api/..."}.
     * Falls back to {@link #DEFAULT_SERVER_URL} when nothing is stored.
     */
    public String getServerUrl() {
        String stored = prefs.getString(KEY_SERVER_URL, DEFAULT_SERVER_URL);
        return trimTrailingSlashes(stored);
    }

    /** Stores the server base URL (trailing slashes are trimmed on read). */
    public void setServerUrl(String serverUrl) {
        prefs.edit()
                .putString(KEY_SERVER_URL, serverUrl == null ? "" : serverUrl.trim())
                .apply();
    }

    // ------------------------------------------------------------------
    // Device key (credential: encrypted at rest)
    // ------------------------------------------------------------------

    /**
     * Returns the device API key, or an empty string when unset or when the
     * stored envelope cannot be decrypted (see class doc). Runs the
     * one-time plaintext migration first when a legacy value is present.
     */
    public String getDeviceKey() {
        synchronized (CREDENTIAL_LOCK) {
            return getDeviceKeyLocked();
        }
    }

    private String getDeviceKeyLocked() {
        ensureMigratedLocked();
        String envelope = prefs.getString(KEY_DEVICE_KEY_ENC, null);
        if (envelope != null && !envelope.isEmpty()) {
            return decryptOrEmptyLocked(envelope);
        }
        // No envelope: either nothing is configured, or migration was
        // deferred because the Keystore was unavailable and the legacy
        // plaintext is still the only copy. Returning it keeps forwarding
        // alive while the error flag tells the UI the truth.
        String legacy = prefs.getString(KEY_DEVICE_KEY, "");
        return legacy == null ? "" : legacy;
    }

    /**
     * Stores the device API key issued from the MiraclePay dashboard,
     * encrypted. An empty value clears the stored key.
     *
     * @return {@code true} when the new value (or the clear) was stored;
     *         {@code false} when encryption/storage failed, in which case
     *         the previously stored key is left untouched and
     *         {@link #hasCredentialStorageError()} is true. Existing
     *         callers may ignore the result, as before.
     */
    public boolean setDeviceKey(String deviceKey) {
        synchronized (CREDENTIAL_LOCK) {
            return setDeviceKeyLocked(deviceKey);
        }
    }

    private boolean setDeviceKeyLocked(String deviceKey) {
        String value = deviceKey == null ? "" : deviceKey.trim();
        if (value.isEmpty()) {
            boolean ok = prefs.edit()
                    .remove(KEY_DEVICE_KEY_ENC)
                    .remove(KEY_DEVICE_KEY)
                    .putBoolean(KEY_CREDENTIAL_MIGRATION_DONE, true)
                    .commit();
            setCredentialStorageErrorLocked(!ok);
            return ok;
        }
        String envelope = KeystoreSecretCipher.encrypt(value);
        if (envelope == null) {
            setCredentialStorageErrorLocked(true);
            return false;
        }
        boolean ok = prefs.edit()
                .putString(KEY_DEVICE_KEY_ENC, envelope)
                .remove(KEY_DEVICE_KEY)
                .putBoolean(KEY_CREDENTIAL_MIGRATION_DONE, true)
                .putBoolean(KEY_CREDENTIAL_STORAGE_ERROR, false)
                .commit();
        if (!ok) {
            setCredentialStorageErrorLocked(true);
        }
        return ok;
    }

    /**
     * Applies a validated pairing payload (server URL + device key) as one
     * atomic edit: the key is encrypted first, and if that fails nothing
     * changes — a failed pairing never clobbers a working setup.
     *
     * @return {@code true} when both values were stored
     */
    public boolean applyPairing(String serverUrl, String deviceKey) {
        synchronized (CREDENTIAL_LOCK) {
            return applyPairingLocked(serverUrl, deviceKey);
        }
    }

    private boolean applyPairingLocked(String serverUrl, String deviceKey) {
        String url = serverUrl == null ? "" : serverUrl.trim();
        String key = deviceKey == null ? "" : deviceKey.trim();
        if (url.isEmpty() || key.isEmpty()) {
            return false;
        }
        String envelope = KeystoreSecretCipher.encrypt(key);
        if (envelope == null) {
            setCredentialStorageErrorLocked(true);
            return false;
        }
        boolean ok = prefs.edit()
                .putString(KEY_SERVER_URL, url)
                .putString(KEY_DEVICE_KEY_ENC, envelope)
                .remove(KEY_DEVICE_KEY)
                .putBoolean(KEY_CREDENTIAL_MIGRATION_DONE, true)
                .putBoolean(KEY_CREDENTIAL_STORAGE_ERROR, false)
                .commit();
        if (!ok) {
            setCredentialStorageErrorLocked(true);
        }
        return ok;
    }

    // ------------------------------------------------------------------
    // Manager-panel session (Wave D: tokens encrypted, profile plaintext)
    // ------------------------------------------------------------------

    /** Returns the manager JWT, or "" when signed out / undecryptable. */
    public String getManagerToken() {
        synchronized (CREDENTIAL_LOCK) {
            ensureMigratedLocked();
            return decryptOrEmptyLocked(
                    prefs.getString(KEY_MANAGER_TOKEN_ENC, null));
        }
    }

    /** Returns the manager refresh token, or "" when none is stored. */
    public String getManagerRefreshToken() {
        synchronized (CREDENTIAL_LOCK) {
            ensureMigratedLocked();
            return decryptOrEmptyLocked(
                    prefs.getString(KEY_MANAGER_REFRESH_TOKEN_ENC, null));
        }
    }

    /**
     * Stores a manager session after login/refresh: both tokens encrypted,
     * email/role/server URL plaintext for display and prefill. The manager
     * server URL is kept separate from the SMS-forwarder server URL so
     * signing in to a panel never silently repoints forwarding.
     *
     * @return {@code true} when the session was stored; on {@code false}
     *         nothing was changed and the caller must not pretend the
     *         user is signed in persistently
     */
    public boolean saveManagerSession(String serverUrl, String token,
                                      String refreshToken, String email,
                                      String role) {
        synchronized (CREDENTIAL_LOCK) {
            return saveManagerSessionLocked(
                    serverUrl, token, refreshToken, email, role);
        }
    }

    private boolean saveManagerSessionLocked(String serverUrl,
                                             String token,
                                             String refreshToken,
                                             String email,
                                             String role) {
        // Attempt any deferred migration first, so the error-flag
        // decision below reflects the real outstanding state.
        ensureMigratedLocked();
        String cleanToken = token == null ? "" : token.trim();
        if (cleanToken.isEmpty()) {
            return false;
        }
        String tokenEnvelope = KeystoreSecretCipher.encrypt(cleanToken);
        if (tokenEnvelope == null) {
            setCredentialStorageErrorLocked(true);
            return false;
        }
        String refreshEnvelope = null;
        String cleanRefresh = refreshToken == null ? "" : refreshToken.trim();
        if (!cleanRefresh.isEmpty()) {
            refreshEnvelope = KeystoreSecretCipher.encrypt(cleanRefresh);
            if (refreshEnvelope == null) {
                setCredentialStorageErrorLocked(true);
                return false;
            }
        }
        SharedPreferences.Editor editor = prefs.edit()
                .putString(KEY_MANAGER_TOKEN_ENC, tokenEnvelope)
                .putString(KEY_MANAGER_SERVER_URL,
                        serverUrl == null ? "" : serverUrl.trim())
                .putString(KEY_MANAGER_EMAIL,
                        email == null ? "" : email.trim())
                .putString(KEY_MANAGER_ROLE, role == null ? "" : role.trim())
                // Worst outstanding state wins: a successful manager
                // login must not hide the warning while a deferred
                // legacy plaintext device key is still unencrypted.
                .putBoolean(KEY_CREDENTIAL_STORAGE_ERROR,
                        hasLegacyPlaintextLocked());
        if (refreshEnvelope != null) {
            editor.putString(KEY_MANAGER_REFRESH_TOKEN_ENC, refreshEnvelope);
        } else {
            editor.remove(KEY_MANAGER_REFRESH_TOKEN_ENC);
        }
        boolean ok = editor.commit();
        if (!ok) {
            setCredentialStorageErrorLocked(true);
        }
        return ok;
    }

    /**
     * Clears the manager session (logout / expired session). The manager
     * server URL is kept so the login form can prefill it next time.
     */
    public void clearManagerSession() {
        synchronized (CREDENTIAL_LOCK) {
            clearManagerSessionLocked();
        }
    }

    private void clearManagerSessionLocked() {
        prefs.edit()
                .remove(KEY_MANAGER_TOKEN_ENC)
                .remove(KEY_MANAGER_REFRESH_TOKEN_ENC)
                .remove(KEY_MANAGER_EMAIL)
                .remove(KEY_MANAGER_ROLE)
                .apply();
    }

    /** Manager-panel server URL, or "" when never signed in. */
    public String getManagerServerUrl() {
        return trimTrailingSlashes(prefs.getString(KEY_MANAGER_SERVER_URL, ""));
    }

    /** Signed-in manager email for display, or "" when signed out. */
    public String getManagerEmail() {
        String stored = prefs.getString(KEY_MANAGER_EMAIL, "");
        return stored == null ? "" : stored;
    }

    /** Signed-in manager role ("admin"/"merchant"/…), or "". */
    public String getManagerRole() {
        String stored = prefs.getString(KEY_MANAGER_ROLE, "");
        return stored == null ? "" : stored;
    }

    // ------------------------------------------------------------------
    // Credential-storage health (for the UI to surface honestly)
    // ------------------------------------------------------------------

    /**
     * {@code true} when the last credential operation failed: the Keystore
     * was unavailable during migration/write, or a stored envelope could
     * not be decrypted. Persisted, so the warning survives process death.
     * It reflects the worst outstanding state: it clears only on a
     * successful credential operation when no legacy plaintext credential
     * remains unencrypted.
     */
    public boolean hasCredentialStorageError() {
        return prefs.getBoolean(KEY_CREDENTIAL_STORAGE_ERROR, false);
    }

    /**
     * Whether encrypted credential storage is usable right now: a Keystore
     * key exists (or can be created) and no credential error is pending.
     * The UI uses this to show/hide the storage warning.
     */
    public boolean isCredentialEncryptionAvailable() {
        synchronized (CREDENTIAL_LOCK) {
            ensureMigratedLocked();
            return !hasCredentialStorageError()
                    && KeystoreSecretCipher.isAvailable();
        }
    }

    /** Whether the legacy plaintext device key has been migrated away. */
    public boolean isCredentialMigrationComplete() {
        return prefs.getBoolean(KEY_CREDENTIAL_MIGRATION_DONE, false)
                && !prefs.contains(KEY_DEVICE_KEY);
    }

    // ------------------------------------------------------------------
    // Device ID
    // ------------------------------------------------------------------

    /**
     * Returns this device's stable identifier. On the first call a new ID of
     * the form {@code "android-" + UUID} is generated and persisted; every
     * later call (including after process restarts) returns the same value.
     */
    public String getDeviceId() {
        String stored = prefs.getString(KEY_DEVICE_ID, null);
        if (stored != null && !stored.trim().isEmpty()) {
            return stored;
        }
        String generated = DEVICE_ID_PREFIX + UUID.randomUUID().toString();
        // commit() rather than apply(): the ID must survive an immediate
        // process death, otherwise a second ID could be minted.
        prefs.edit().putString(KEY_DEVICE_ID, generated).commit();
        return generated;
    }

    // ------------------------------------------------------------------
    // Merchant label
    // ------------------------------------------------------------------

    /** Returns the optional merchant label, or an empty string when unset. */
    public String getMerchantLabel() {
        String stored = prefs.getString(KEY_MERCHANT_LABEL, "");
        return stored == null ? "" : stored;
    }

    /** Stores a human-readable label identifying the merchant or shop. */
    public void setMerchantLabel(String merchantLabel) {
        prefs.edit()
                .putString(KEY_MERCHANT_LABEL,
                        merchantLabel == null ? "" : merchantLabel.trim())
                .apply();
    }

    // ------------------------------------------------------------------
    // Enabled flag
    // ------------------------------------------------------------------

    /** Returns whether the app's background features are enabled (default {@code true}). */
    public boolean isEnabled() {
        return prefs.getBoolean(KEY_ENABLED, true);
    }

    /** Enables or disables the app's background features. */
    public void setEnabled(boolean enabled) {
        prefs.edit().putBoolean(KEY_ENABLED, enabled).apply();
    }

    // ------------------------------------------------------------------
    // Allowed senders (Wave 109)
    // ------------------------------------------------------------------

    /**
     * Returns the raw allowed-senders setting exactly as stored: sender
     * IDs / numbers separated by commas and/or newlines. An empty string
     * means no restriction — every sender is allowed (the default).
     */
    public String getAllowedSenders() {
        String stored = prefs.getString(KEY_ALLOWED_SENDERS, "");
        return stored == null ? "" : stored;
    }

    /**
     * Stores the allowed-senders setting. The value is kept as entered
     * (trimmed at the ends); entries may be separated by commas and/or
     * newlines. {@code null} or an empty value clears the restriction.
     */
    public void setAllowedSenders(String allowedSenders) {
        prefs.edit()
                .putString(KEY_ALLOWED_SENDERS,
                        allowedSenders == null ? "" : allowedSenders.trim())
                .apply();
    }

    /**
     * Returns the parsed allowed-senders list: the raw setting split on
     * commas and newlines, with blank entries dropped and surrounding
     * whitespace trimmed. Empty when no restriction is configured.
     */
    public List<String> getAllowedSenderList() {
        List<String> out = new ArrayList<>();
        String raw = getAllowedSenders();
        if (raw.trim().isEmpty()) {
            return out;
        }
        for (String part : raw.split("[,\\n\\r]+")) {
            String entry = part.trim();
            if (!entry.isEmpty()) {
                out.add(entry);
            }
        }
        return out;
    }

    /**
     * Wave 109 sender filter: returns {@code true} when a message from
     * {@code sender} may be forwarded. An empty allowed-senders list
     * allows every sender. Otherwise the sender matches when it equals
     * an entry or ends with it (case-insensitive), so both alphanumeric
     * IDs such as {@code "bKash"} and full or partial numbers such as
     * {@code "+8801..."} work as entries.
     */
    public boolean isSenderAllowed(String sender) {
        List<String> allowed = getAllowedSenderList();
        if (allowed.isEmpty()) {
            return true;
        }
        if (sender == null || sender.trim().isEmpty()) {
            return false;
        }
        String candidate = sender.trim().toLowerCase(Locale.US);
        for (String entry : allowed) {
            String rule = entry.trim().toLowerCase(Locale.US);
            if (!rule.isEmpty()
                    && (candidate.equals(rule) || candidate.endsWith(rule))) {
                return true;
            }
        }
        return false;
    }

    // ------------------------------------------------------------------
    // Bulk save helpers
    // ------------------------------------------------------------------

    /**
     * Saves the core connection settings in a single edit. The device key
     * is encrypted first; if encryption fails nothing is saved and
     * {@code false} is returned (the settings screen shows the storage
     * warning instead of a false "Saved").
     *
     * @param serverUrl    server base URL (trailing slashes trimmed on read)
     * @param deviceKey    device API key from the dashboard
     * @param merchantLabel optional human-readable merchant label
     * @return {@code true} when everything was stored
     */
    public boolean save(String serverUrl, String deviceKey,
                        String merchantLabel) {
        synchronized (CREDENTIAL_LOCK) {
            return saveLocked(serverUrl, deviceKey, merchantLabel, null);
        }
    }

    /**
     * Saves all editable settings, including the enabled flag, in a single
     * edit. The device ID is intentionally not part of this helper: it is
     * generated once by {@link #getDeviceId()} and never overwritten here.
     *
     * @return {@code true} when everything was stored
     */
    public boolean save(String serverUrl, String deviceKey,
                        String merchantLabel, boolean enabled) {
        synchronized (CREDENTIAL_LOCK) {
            return saveLocked(serverUrl, deviceKey, merchantLabel, enabled);
        }
    }

    private boolean saveLocked(String serverUrl, String deviceKey,
                               String merchantLabel, Boolean enabled) {
        String key = deviceKey == null ? "" : deviceKey.trim();
        String envelope = null;
        if (!key.isEmpty()) {
            envelope = KeystoreSecretCipher.encrypt(key);
            if (envelope == null) {
                setCredentialStorageErrorLocked(true);
                return false;
            }
        }
        SharedPreferences.Editor editor = prefs.edit()
                .putString(KEY_SERVER_URL,
                        serverUrl == null ? "" : serverUrl.trim())
                .putString(KEY_MERCHANT_LABEL,
                        merchantLabel == null ? "" : merchantLabel.trim())
                .remove(KEY_DEVICE_KEY)
                .putBoolean(KEY_CREDENTIAL_MIGRATION_DONE, true)
                .putBoolean(KEY_CREDENTIAL_STORAGE_ERROR, false);
        if (envelope != null) {
            editor.putString(KEY_DEVICE_KEY_ENC, envelope);
        } else {
            editor.remove(KEY_DEVICE_KEY_ENC);
        }
        if (enabled != null) {
            editor.putBoolean(KEY_ENABLED, enabled);
        }
        boolean ok = editor.commit();
        if (!ok) {
            setCredentialStorageErrorLocked(true);
        }
        return ok;
    }

    /** Removes every stored value, returning the store to its defaults. */
    public void clear() {
        prefs.edit().clear().apply();
    }

    // ------------------------------------------------------------------
    // Readiness check
    // ------------------------------------------------------------------

    /**
     * Returns {@code true} when the app has enough configuration to talk to a
     * real server: a non-empty server URL that is not just the shipped
     * placeholder default, and a non-empty device key.
     */
    public boolean isConfigured() {
        String url = getServerUrl();
        if (url.isEmpty()) {
            return false;
        }
        if (url.equals(trimTrailingSlashes(DEFAULT_SERVER_URL))) {
            return false;
        }
        return !getDeviceKey().trim().isEmpty();
    }

    // ------------------------------------------------------------------
    // Internal credential helpers (callers hold this object's monitor)
    // ------------------------------------------------------------------

    /**
     * One-time migration of the legacy plaintext device key. Runs whenever
     * a legacy value is present (not only until the done-flag is set), so a
     * deferred migration retries on the next credential access and a stray
     * plaintext value can never linger unnoticed.
     */
    private void ensureMigratedLocked() {
        if (!prefs.contains(KEY_DEVICE_KEY)) {
            return;
        }
        String legacy = prefs.getString(KEY_DEVICE_KEY, null);
        boolean hasEnvelope = prefs.contains(KEY_DEVICE_KEY_ENC)
                && !isEmpty(prefs.getString(KEY_DEVICE_KEY_ENC, null));
        if (hasEnvelope) {
            // An envelope already exists (e.g. a crash between writing it
            // and removing the plaintext in an older build): the envelope
            // wins and the plaintext is deleted, never read again.
            prefs.edit()
                    .remove(KEY_DEVICE_KEY)
                    .putBoolean(KEY_CREDENTIAL_MIGRATION_DONE, true)
                    .commit();
            return;
        }
        SecretEnvelope.MigrationAction action = SecretEnvelope.migrationAction(
                legacy, KeystoreSecretCipher.isAvailable());
        switch (action) {
            case NONE:
                // Empty legacy value: drop the key so it cannot be
                // mistaken for a configured credential later.
                prefs.edit()
                        .remove(KEY_DEVICE_KEY)
                        .putBoolean(KEY_CREDENTIAL_MIGRATION_DONE, true)
                        .commit();
                break;
            case MIGRATE_PLAINTEXT: {
                String envelope = KeystoreSecretCipher.encrypt(legacy.trim());
                if (envelope == null) {
                    // Keystore raced us: keep plaintext, surface, retry.
                    setCredentialStorageErrorLocked(true);
                    break;
                }
                boolean ok = prefs.edit()
                        .putString(KEY_DEVICE_KEY_ENC, envelope)
                        .remove(KEY_DEVICE_KEY)
                        .putBoolean(KEY_CREDENTIAL_MIGRATION_DONE, true)
                        .putBoolean(KEY_CREDENTIAL_STORAGE_ERROR, false)
                        .commit();
                if (!ok) {
                    setCredentialStorageErrorLocked(true);
                }
                break;
            }
            case DEFER_KEEP_PLAINTEXT:
            case REPORT_MALFORMED:
            default:
                // Keep the stored value untouched, surface the state,
                // retry next access. Never write new plaintext.
                setCredentialStorageErrorLocked(true);
                break;
        }
    }

    /** Decrypts an envelope; "" (plus the error flag) on any failure. */
    private String decryptOrEmptyLocked(String envelope) {
        if (envelope == null || envelope.isEmpty()) {
            return "";
        }
        String plaintext = KeystoreSecretCipher.decrypt(envelope);
        if (plaintext == null) {
            setCredentialStorageErrorLocked(true);
            return "";
        }
        if (hasCredentialStorageError() && !hasLegacyPlaintextLocked()) {
            // Only a success with nothing worse outstanding clears
            // the warning; a deferred legacy plaintext device key
            // keeps it up no matter what else decrypts fine.
            setCredentialStorageErrorLocked(false);
        }
        return plaintext;
    }

    /**
     * Whether an unencrypted legacy credential still sits in prefs
     * (migration deferred or malformed). While this is true the
     * storage-error warning must stay up regardless of other
     * credential successes.
     */
    private boolean hasLegacyPlaintextLocked() {
        return prefs.contains(KEY_DEVICE_KEY)
                && SecretEnvelope.classify(
                        prefs.getString(KEY_DEVICE_KEY, null))
                        != SecretEnvelope.StoredKind.EMPTY;
    }

    private void setCredentialStorageErrorLocked(boolean error) {
        if (prefs.getBoolean(KEY_CREDENTIAL_STORAGE_ERROR, false) != error) {
            prefs.edit()
                    .putBoolean(KEY_CREDENTIAL_STORAGE_ERROR, error)
                    .apply();
        }
    }

    private static boolean isEmpty(String value) {
        return value == null || value.trim().isEmpty();
    }

    /** Removes every trailing {@code '/'} character; {@code null} becomes "". */
    private static String trimTrailingSlashes(String value) {
        if (value == null) {
            return "";
        }
        String result = value.trim();
        while (result.endsWith("/")) {
            result = result.substring(0, result.length() - 1);
        }
        return result;
    }
}
