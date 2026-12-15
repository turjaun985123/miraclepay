// MiraclePay Wave D — KeystoreSecretCipher.java
// Clean-room implementation. Original code written for MiraclePay.
package com.miraclepay.app;

import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Log;

import java.nio.charset.StandardCharsets;
import java.security.KeyStore;

import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

/**
 * AES-GCM encryption of stored credentials with a key held in the
 * Android Keystore (matrix C-15.11 / E-A12), implemented directly
 * on {@code javax.crypto} + {@code android.security.keystore} —
 * no androidx.security dependency.
 *
 * <p>The key never leaves the Keystore (on devices with a TEE /
 * StrongBox it never leaves the hardware). It is not bound to user
 * authentication: the SMS forwarder must read the device key in the
 * background after reboot, when no unlock prompt is possible. The
 * protection this buys is against extraction of the app's
 * SharedPreferences file (backup, rooted-device file copy, forensic
 * image) — the envelope alone is useless without this device's
 * Keystore.</p>
 *
 * <p>Every operation returns {@code null} / {@code false} on
 * failure instead of throwing or falling back to plaintext. The
 * caller ({@link ConfigStore}) turns that into an honest,
 * UI-visible error state; nothing here ever stores or logs a
 * credential value.</p>
 *
 * <p>API level: KeyGenParameterSpec and Keystore AES keys are
 * API 23+, which is this app's minSdk.</p>
 */
public final class KeystoreSecretCipher {

    private static final String TAG = "MiraclePaySecrets";

    /**
     * Process-wide lock for key creation. ConfigStore instances are
     * created per caller (SMS receiver, worker, activities), so
     * per-instance synchronization cannot stop two threads racing
     * the first {@code generateKey()} for the same alias — the
     * second would overwrite the first and orphan every envelope
     * encrypted under it. All key reads/creation go through here.
     */
    private static final Object KEY_LOCK = new Object();

    private static final String KEYSTORE_PROVIDER = "AndroidKeyStore";
    private static final String KEY_ALIAS = "miraclepay_secret_key_v1";
    private static final String TRANSFORMATION = "AES/GCM/NoPadding";
    private static final int KEY_SIZE_BITS = 256;
    private static final int GCM_TAG_BITS = SecretEnvelope.TAG_LENGTH_BYTES * 8;

    private KeystoreSecretCipher() {
    }

    /**
     * Whether a usable Keystore key exists (creating it on first
     * use). Creating the key here means a later encrypt does not
     * fail halfway through a settings save for a reason that could
     * have been known up front.
     */
    public static boolean isAvailable() {
        return getOrCreateKey() != null;
    }

    /**
     * Encrypts {@code plaintext} and returns the
     * {@link SecretEnvelope} string to persist, or {@code null} if
     * encryption failed for any reason. An empty plaintext is never
     * encrypted — callers clear the stored value instead.
     */
    public static String encrypt(String plaintext) {
        if (plaintext == null || plaintext.isEmpty()) {
            return null;
        }
        SecretKey key = getOrCreateKey();
        if (key == null) {
            return null;
        }
        try {
            Cipher cipher = Cipher.getInstance(TRANSFORMATION);
            cipher.init(Cipher.ENCRYPT_MODE, key);
            byte[] iv = cipher.getIV();
            byte[] ciphertext = cipher.doFinal(
                    plaintext.getBytes(StandardCharsets.UTF_8));
            return SecretEnvelope.encode(iv, ciphertext);
        } catch (Exception e) {
            // Never log the value; the exception type is enough.
            Log.w(TAG, "credential encryption failed: "
                    + e.getClass().getSimpleName());
            return null;
        }
    }

    /**
     * Decrypts an envelope produced by {@link #encrypt(String)}.
     * Returns {@code null} when the envelope is malformed, the key
     * is gone/invalidated, or the GCM tag does not verify (tampered
     * or foreign-device value).
     */
    public static String decrypt(String envelope) {
        SecretEnvelope.Decoded decoded = SecretEnvelope.decode(envelope);
        if (decoded == null) {
            return null;
        }
        SecretKey key = getExistingKey();
        if (key == null) {
            return null;
        }
        try {
            Cipher cipher = Cipher.getInstance(TRANSFORMATION);
            cipher.init(Cipher.DECRYPT_MODE, key,
                    new GCMParameterSpec(GCM_TAG_BITS, decoded.iv));
            byte[] plaintext = cipher.doFinal(decoded.ciphertext);
            return new String(plaintext, StandardCharsets.UTF_8);
        } catch (Exception e) {
            Log.w(TAG, "credential decryption failed: "
                    + e.getClass().getSimpleName());
            return null;
        }
    }

    private static SecretKey getExistingKey() {
        synchronized (KEY_LOCK) {
            return getExistingKeyLocked();
        }
    }

    private static SecretKey getExistingKeyLocked() {
        try {
            KeyStore keyStore = KeyStore.getInstance(KEYSTORE_PROVIDER);
            keyStore.load(null);
            java.security.Key key = keyStore.getKey(KEY_ALIAS, null);
            return key instanceof SecretKey ? (SecretKey) key : null;
        } catch (Exception e) {
            Log.w(TAG, "keystore read failed: "
                    + e.getClass().getSimpleName());
            return null;
        }
    }

    private static SecretKey getOrCreateKey() {
        // Check-and-create must be atomic process-wide (see KEY_LOCK).
        synchronized (KEY_LOCK) {
            SecretKey existing = getExistingKeyLocked();
            if (existing != null) {
                return existing;
            }
            return createKeyLocked();
        }
    }

    private static SecretKey createKeyLocked() {
        try {
            KeyGenerator generator = KeyGenerator.getInstance(
                    KeyProperties.KEY_ALGORITHM_AES, KEYSTORE_PROVIDER);
            generator.init(new KeyGenParameterSpec.Builder(
                    KEY_ALIAS,
                    KeyProperties.PURPOSE_ENCRYPT
                            | KeyProperties.PURPOSE_DECRYPT)
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                    .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                    .setKeySize(KEY_SIZE_BITS)
                    // Randomized encryption is the default and is
                    // required for GCM IV uniqueness; stated
                    // explicitly so a future edit cannot weaken it
                    // by accident.
                    .setRandomizedEncryptionRequired(true)
                    .build());
            return generator.generateKey();
        } catch (Exception e) {
            Log.w(TAG, "keystore key creation failed: "
                    + e.getClass().getSimpleName());
            return null;
        }
    }
}
