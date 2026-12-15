// MiraclePay Wave D — PairingPayloadTest.java
// JVM unit tests for the dashboard Connect Device pairing-payload
// parser/validator. Pure Java; no Android framework involved.
package com.miraclepay.app;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class PairingPayloadTest {

    private static final String VALID =
            "{\"type\":\"miraclepay-device\",\"version\":1,"
                    + "\"server_url\":\"https://pay.example.com\","
                    + "\"device_key\":\"mp_live_abc123\","
                    + "\"merchant_id\":\"mer_42\"}";

    @Test
    public void acceptsDashboardPayload() {
        PairingPayload.Result result = PairingPayload.parse(VALID);
        assertTrue(result.ok);
        assertEquals(PairingPayload.Error.NONE, result.error);
        assertEquals("https://pay.example.com", result.serverUrl);
        assertEquals("mp_live_abc123", result.deviceKey);
        assertEquals("mer_42", result.merchantId);
    }

    @Test
    public void acceptsWhitespaceUnknownFieldsAndEscapes() {
        PairingPayload.Result result = PairingPayload.parse(
                "  { \"device_key\" : \"mp_live_a\\\"b\","
                        + " \"future_field\": true, \"count\": 3,"
                        + " \"server_url\": \"https://pay.example.com/\","
                        + " \"version\": 1, \"type\": \"miraclepay-device\" }  ");
        assertTrue(result.ok);
        assertEquals("mp_live_a\"b", result.deviceKey);
        assertNull(result.merchantId);
    }

    @Test
    public void rejectsEmptyAndMalformed() {
        assertEquals(PairingPayload.Error.EMPTY,
                PairingPayload.parse(null).error);
        assertEquals(PairingPayload.Error.EMPTY,
                PairingPayload.parse("   ").error);
        assertEquals(PairingPayload.Error.MALFORMED,
                PairingPayload.parse("not json").error);
        assertEquals(PairingPayload.Error.MALFORMED,
                PairingPayload.parse("{\"type\":").error);
        assertEquals(PairingPayload.Error.MALFORMED,
                PairingPayload.parse(VALID + " trailing").error);
        assertEquals(PairingPayload.Error.MALFORMED,
                PairingPayload.parse(
                        "{\"type\":\"miraclepay-device\","
                                + "\"version\":1,\"nested\":{\"a\":1}}").error);
        assertEquals(PairingPayload.Error.MALFORMED,
                PairingPayload.parse(
                        "{\"type\":\"miraclepay-device\","
                                + "\"version\":\"1\"}").error);
    }

    @Test
    public void rejectsWrongTypeAndVersion() {
        assertEquals(PairingPayload.Error.WRONG_TYPE,
                PairingPayload.parse(VALID.replace(
                        "miraclepay-device", "something-else")).error);
        assertEquals(PairingPayload.Error.UNSUPPORTED_VERSION,
                PairingPayload.parse(VALID.replace(
                        "\"version\":1", "\"version\":2")).error);
        assertEquals(PairingPayload.Error.UNSUPPORTED_VERSION,
                PairingPayload.parse(
                        "{\"type\":\"miraclepay-device\"}").error);
    }

    @Test
    public void rejectsMissingOrInvalidFields() {
        assertEquals(PairingPayload.Error.MISSING_SERVER_URL,
                PairingPayload.parse(
                        "{\"type\":\"miraclepay-device\",\"version\":1,"
                                + "\"device_key\":\"mp_live_x\"}").error);
        assertEquals(PairingPayload.Error.INVALID_SERVER_URL,
                PairingPayload.parse(VALID.replace(
                        "https://pay.example.com", "pay.example.com")).error);
        assertEquals(PairingPayload.Error.INVALID_SERVER_URL,
                PairingPayload.parse(VALID.replace(
                        "https://pay.example.com", "https://")).error);
        assertEquals(PairingPayload.Error.MISSING_DEVICE_KEY,
                PairingPayload.parse(VALID.replace(
                        "\"mp_live_abc123\"", "\"  \"")).error);
        assertFalse(PairingPayload.parse(
                VALID.replace("\"mp_live_abc123\"", "\"\"")).ok);
    }

    @Test
    public void httpsRequiredExceptLoopback() {
        // Plain http to a real host is rejected: Android blocks
        // cleartext at targetSdk 34, and credentials must not
        // travel in clear.
        assertEquals(PairingPayload.Error.INVALID_SERVER_URL,
                PairingPayload.parse(VALID.replace(
                        "https://pay.example.com",
                        "http://pay.example.com")).error);
        assertFalse(PairingPayload.isValidServerUrl(
                "http://192.168.1.10:8080"));
        assertFalse(PairingPayload.isValidServerUrl(
                "http://localhost.evil.example.com"));
        assertFalse(PairingPayload.isValidServerUrl(
                "http://user@localhost.evil.example.com"));

        // Loopback http stays allowed for local dev/sandbox.
        assertTrue(PairingPayload.parse(VALID.replace(
                "https://pay.example.com",
                "http://localhost:8080")).ok);
        assertTrue(PairingPayload.isValidServerUrl(
                "http://127.0.0.1:8080"));
        assertTrue(PairingPayload.isValidServerUrl(
                "http://[::1]:8080"));
        assertTrue(PairingPayload.isValidServerUrl(
                "http://LOCALHOST"));

        // https is fine for any host, loopback included.
        assertTrue(PairingPayload.isValidServerUrl(
                "https://pay.example.com"));
        assertTrue(PairingPayload.isValidServerUrl(
                "https://localhost:8443"));
        assertFalse(PairingPayload.isValidServerUrl("ftp://pay.example.com"));
        assertFalse(PairingPayload.isValidServerUrl("https://"));
        assertFalse(PairingPayload.isValidServerUrl(null));
    }
}
