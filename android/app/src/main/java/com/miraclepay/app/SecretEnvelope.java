// MiraclePay Wave D — SecretEnvelope.java
// Clean-room implementation. Original code written for MiraclePay.
package com.miraclepay.app;

import java.util.Arrays;

/**
 * Pure-Java envelope format for credentials encrypted at rest
 * (matrix C-15.11 / E-A12).
 *
 * <p>An encrypted credential is stored in SharedPreferences as one
 * string:</p>
 *
 * <pre>mpenc1:&lt;base64(iv)&gt;:&lt;base64(ciphertext+tag)&gt;</pre>
 *
 * <p>The cipher itself (AES-GCM with an Android Keystore key) lives
 * in {@link KeystoreSecretCipher}; this class only knows the wire
 * format, so it can be covered by JVM unit tests. Base64 is
 * implemented here instead of using {@code java.util.Base64}
 * (API 26+, above this app's minSdk 23) or
 * {@code android.util.Base64} (not callable from JVM tests).</p>
 *
 * <p>It also owns the migration decision logic: given whatever is
 * currently stored under the legacy plaintext key, decide whether
 * to migrate it, leave it, or defer because the Keystore is
 * unavailable. Keeping the decision pure makes the failure modes
 * testable without the Android framework.</p>
 */
public final class SecretEnvelope {

    /** Versioned prefix marking an encrypted envelope. */
    public static final String PREFIX = "mpenc1:";

    /** AES-GCM IV length this app writes (96 bits, the GCM standard). */
    public static final int IV_LENGTH_BYTES = 12;

    /** GCM authentication tag length in bytes (128 bits). */
    public static final int TAG_LENGTH_BYTES = 16;

    private static final String BASE64_ALPHABET =
            "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    /** What a stored credential string currently is. */
    public enum StoredKind {
        /** Nothing stored (null / empty / whitespace only). */
        EMPTY,
        /** A well-formed {@code mpenc1:} envelope. */
        ENCRYPTED,
        /** A legacy plaintext credential from before Wave D. */
        LEGACY_PLAINTEXT,
        /** Starts with the envelope prefix but does not decode. */
        MALFORMED_ENCRYPTED
    }

    /** What migration should do with a stored credential. */
    public enum MigrationAction {
        /** Nothing to do: empty, or already encrypted. */
        NONE,
        /** Encrypt the legacy plaintext now and delete the plaintext. */
        MIGRATE_PLAINTEXT,
        /**
         * Keystore unavailable: keep the pre-existing plaintext for
         * now (deleting it would lose the credential), surface the
         * error state, and retry on the next access. No new
         * plaintext is ever written in this state.
         */
        DEFER_KEEP_PLAINTEXT,
        /**
         * The stored value claims to be an envelope but is corrupt.
         * Keep it untouched, surface the error state, and treat the
         * credential as unset until the user re-enters it.
         */
        REPORT_MALFORMED
    }

    /** Decoded envelope parts. */
    public static final class Decoded {
        public final byte[] iv;
        public final byte[] ciphertext;

        Decoded(byte[] iv, byte[] ciphertext) {
            this.iv = iv;
            this.ciphertext = ciphertext;
        }
    }

    private SecretEnvelope() {
    }

    /** Classifies a stored credential string. Never throws. */
    public static StoredKind classify(String stored) {
        if (stored == null || stored.trim().isEmpty()) {
            return StoredKind.EMPTY;
        }
        if (!stored.startsWith(PREFIX)) {
            return StoredKind.LEGACY_PLAINTEXT;
        }
        return decode(stored) != null
                ? StoredKind.ENCRYPTED
                : StoredKind.MALFORMED_ENCRYPTED;
    }

    public static boolean isEnvelope(String stored) {
        return classify(stored) == StoredKind.ENCRYPTED;
    }

    /**
     * Decides the migration action for a value found under the
     * legacy plaintext key.
     *
     * @param stored            the raw stored value (may be null)
     * @param keystoreAvailable whether an encryption key could be
     *                          obtained from the Android Keystore
     */
    public static MigrationAction migrationAction(String stored,
                                                  boolean keystoreAvailable) {
        switch (classify(stored)) {
            case EMPTY:
            case ENCRYPTED:
                return MigrationAction.NONE;
            case MALFORMED_ENCRYPTED:
                return MigrationAction.REPORT_MALFORMED;
            case LEGACY_PLAINTEXT:
            default:
                return keystoreAvailable
                        ? MigrationAction.MIGRATE_PLAINTEXT
                        : MigrationAction.DEFER_KEEP_PLAINTEXT;
        }
    }

    /**
     * Encodes IV + ciphertext into the stored envelope string.
     *
     * @throws IllegalArgumentException on a wrong-length IV or a
     *                                  ciphertext too short to hold
     *                                  the GCM tag
     */
    public static String encode(byte[] iv, byte[] ciphertext) {
        if (iv == null || iv.length != IV_LENGTH_BYTES) {
            throw new IllegalArgumentException(
                    "iv must be " + IV_LENGTH_BYTES + " bytes");
        }
        if (ciphertext == null || ciphertext.length < TAG_LENGTH_BYTES) {
            throw new IllegalArgumentException(
                    "ciphertext must hold at least the GCM tag");
        }
        return PREFIX + base64Encode(iv) + ":" + base64Encode(ciphertext);
    }

    /**
     * Decodes an envelope string, or returns {@code null} when the
     * value is not a well-formed envelope. Never throws.
     */
    public static Decoded decode(String stored) {
        if (stored == null || !stored.startsWith(PREFIX)) {
            return null;
        }
        String rest = stored.substring(PREFIX.length());
        int separator = rest.indexOf(':');
        if (separator <= 0 || separator != rest.lastIndexOf(':')) {
            return null;
        }
        byte[] iv = base64Decode(rest.substring(0, separator));
        byte[] ciphertext = base64Decode(rest.substring(separator + 1));
        if (iv == null || iv.length != IV_LENGTH_BYTES
                || ciphertext == null
                || ciphertext.length < TAG_LENGTH_BYTES) {
            return null;
        }
        return new Decoded(iv, ciphertext);
    }

    // ------------------------------------------------------------------
    // Base64 (RFC 4648, standard alphabet, padded, strict decoding)
    // ------------------------------------------------------------------

    public static String base64Encode(byte[] data) {
        if (data == null) {
            return "";
        }
        StringBuilder out = new StringBuilder(((data.length + 2) / 3) * 4);
        for (int i = 0; i < data.length; i += 3) {
            int remaining = data.length - i;
            int b0 = data[i] & 0xFF;
            int b1 = remaining > 1 ? data[i + 1] & 0xFF : 0;
            int b2 = remaining > 2 ? data[i + 2] & 0xFF : 0;
            out.append(BASE64_ALPHABET.charAt(b0 >>> 2));
            out.append(BASE64_ALPHABET.charAt(((b0 & 0x03) << 4) | (b1 >>> 4)));
            out.append(remaining > 1
                    ? BASE64_ALPHABET.charAt(((b1 & 0x0F) << 2) | (b2 >>> 6))
                    : '=');
            out.append(remaining > 2
                    ? BASE64_ALPHABET.charAt(b2 & 0x3F)
                    : '=');
        }
        return out.toString();
    }

    /**
     * Strict Base64 decode: returns {@code null} for null/empty
     * input, a length that is not a multiple of 4, characters
     * outside the alphabet, or misplaced padding.
     */
    public static byte[] base64Decode(String text) {
        if (text == null || text.isEmpty() || text.length() % 4 != 0) {
            return null;
        }
        int padding = 0;
        if (text.endsWith("==")) {
            padding = 2;
        } else if (text.endsWith("=")) {
            padding = 1;
        }
        int dataLength = text.length() - padding;
        byte[] out = new byte[(text.length() / 4) * 3 - padding];
        int outIndex = 0;
        int accumulator = 0;
        int accumulatorBits = 0;
        for (int i = 0; i < dataLength; i++) {
            int value = BASE64_ALPHABET.indexOf(text.charAt(i));
            if (value < 0) {
                return null;
            }
            accumulator = (accumulator << 6) | value;
            accumulatorBits += 6;
            if (accumulatorBits >= 8) {
                accumulatorBits -= 8;
                if (outIndex >= out.length) {
                    return null;
                }
                out[outIndex++] = (byte) (accumulator >>> accumulatorBits);
            }
        }
        if (outIndex != out.length) {
            return null;
        }
        return out;
    }

    /** Constant-shape equality helper for tests and callers. */
    static boolean bytesEqual(byte[] a, byte[] b) {
        return Arrays.equals(a, b);
    }
}
