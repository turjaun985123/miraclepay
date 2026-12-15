// MiraclePay Wave D — SecretEnvelopeTest.java
// JVM unit tests for the encrypted-credential envelope format and
// the plaintext-migration decision logic (C-15.11 / E-A12). The
// Keystore cipher itself needs the Android framework and is not
// exercised here.
package com.miraclepay.app;

import static org.junit.Assert.assertArrayEquals;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import org.junit.Test;

public class SecretEnvelopeTest {

    private static byte[] bytes(int length, int seed) {
        byte[] out = new byte[length];
        for (int i = 0; i < length; i++) {
            out[i] = (byte) (seed + i * 31);
        }
        return out;
    }

    @Test
    public void envelopeRoundTrip() {
        byte[] iv = bytes(SecretEnvelope.IV_LENGTH_BYTES, 7);
        byte[] ciphertext = bytes(48, 13);
        String stored = SecretEnvelope.encode(iv, ciphertext);
        assertTrue(stored.startsWith(SecretEnvelope.PREFIX));
        assertTrue(SecretEnvelope.isEnvelope(stored));
        SecretEnvelope.Decoded decoded = SecretEnvelope.decode(stored);
        assertArrayEquals(iv, decoded.iv);
        assertArrayEquals(ciphertext, decoded.ciphertext);
    }

    @Test
    public void base64RoundTripAllLengths() {
        for (int length = 1; length <= 64; length++) {
            byte[] data = bytes(length, length);
            assertArrayEquals(data, SecretEnvelope.base64Decode(
                    SecretEnvelope.base64Encode(data)));
        }
        // Known vectors (RFC 4648).
        assertEquals("TWFu", SecretEnvelope.base64Encode(
                new byte[] {'M', 'a', 'n'}));
        assertEquals("TWE=", SecretEnvelope.base64Encode(
                new byte[] {'M', 'a'}));
        assertEquals("TQ==", SecretEnvelope.base64Encode(
                new byte[] {'M'}));
    }

    @Test
    public void base64DecodeRejectsGarbage() {
        assertNull(SecretEnvelope.base64Decode(null));
        assertNull(SecretEnvelope.base64Decode(""));
        assertNull(SecretEnvelope.base64Decode("abc"));      // bad length
        assertNull(SecretEnvelope.base64Decode("ab$="));     // bad char
        assertNull(SecretEnvelope.base64Decode("a==="));     // bad padding
        assertNull(SecretEnvelope.base64Decode("===="));
    }

    @Test
    public void encodeRejectsBadShapes() {
        try {
            SecretEnvelope.encode(bytes(8, 1), bytes(32, 1));
            fail("short IV must be rejected");
        } catch (IllegalArgumentException expected) {
            // expected
        }
        try {
            SecretEnvelope.encode(
                    bytes(SecretEnvelope.IV_LENGTH_BYTES, 1), bytes(8, 1));
            fail("ciphertext shorter than the GCM tag must be rejected");
        } catch (IllegalArgumentException expected) {
            // expected
        }
    }

    @Test
    public void classifyStoredValues() {
        assertEquals(SecretEnvelope.StoredKind.EMPTY,
                SecretEnvelope.classify(null));
        assertEquals(SecretEnvelope.StoredKind.EMPTY,
                SecretEnvelope.classify("  "));
        assertEquals(SecretEnvelope.StoredKind.LEGACY_PLAINTEXT,
                SecretEnvelope.classify("mp_live_abc123"));
        assertEquals(SecretEnvelope.StoredKind.MALFORMED_ENCRYPTED,
                SecretEnvelope.classify("mpenc1:not-base64!:nope"));
        assertEquals(SecretEnvelope.StoredKind.MALFORMED_ENCRYPTED,
                SecretEnvelope.classify("mpenc1:onlyonepart"));
        String good = SecretEnvelope.encode(
                bytes(SecretEnvelope.IV_LENGTH_BYTES, 3), bytes(32, 5));
        assertEquals(SecretEnvelope.StoredKind.ENCRYPTED,
                SecretEnvelope.classify(good));
        assertFalse(SecretEnvelope.isEnvelope("mp_live_abc123"));
    }

    @Test
    public void migrationDecisionMatrix() {
        // Nothing stored / already encrypted: nothing to do,
        // regardless of Keystore state.
        assertEquals(SecretEnvelope.MigrationAction.NONE,
                SecretEnvelope.migrationAction(null, true));
        assertEquals(SecretEnvelope.MigrationAction.NONE,
                SecretEnvelope.migrationAction("", false));
        String good = SecretEnvelope.encode(
                bytes(SecretEnvelope.IV_LENGTH_BYTES, 3), bytes(32, 5));
        assertEquals(SecretEnvelope.MigrationAction.NONE,
                SecretEnvelope.migrationAction(good, true));
        assertEquals(SecretEnvelope.MigrationAction.NONE,
                SecretEnvelope.migrationAction(good, false));

        // Legacy plaintext migrates when the Keystore works...
        assertEquals(SecretEnvelope.MigrationAction.MIGRATE_PLAINTEXT,
                SecretEnvelope.migrationAction("mp_live_abc123", true));
        // ...and is deferred (kept, surfaced, retried) when it does
        // not — never deleted, never re-written as plaintext.
        assertEquals(SecretEnvelope.MigrationAction.DEFER_KEEP_PLAINTEXT,
                SecretEnvelope.migrationAction("mp_live_abc123", false));

        // Corrupt envelope: report, never guess.
        assertEquals(SecretEnvelope.MigrationAction.REPORT_MALFORMED,
                SecretEnvelope.migrationAction("mpenc1:bad:bad", true));
        assertEquals(SecretEnvelope.MigrationAction.REPORT_MALFORMED,
                SecretEnvelope.migrationAction("mpenc1:bad:bad", false));
    }
}
