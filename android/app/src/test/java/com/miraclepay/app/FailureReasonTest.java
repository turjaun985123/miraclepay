// MiraclePay v0.0.8 (W6) — FailureReasonTest.java
// JVM unit tests for the pure-Java failure-code encode/decode and
// legacy localised-string migration mapping. Run in CI by the
// Android job's unit-test step.
package com.miraclepay.app;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class FailureReasonTest {

    @Test
    public void encodeDecodeRoundTripSimpleCodes() {
        String[] codes = {
                FailureReason.CODE_MISSING_SENDER_OR_BODY,
                FailureReason.CODE_APP_NOT_CONFIGURED,
                FailureReason.CODE_NETWORK_ERROR};
        for (String code : codes) {
            String stored = FailureReason.encode(code);
            assertTrue(FailureReason.isEncoded(stored));
            assertEquals(code, FailureReason.decode(stored).code);
        }
    }

    @Test
    public void encodeDecodeRoundTripHttp() {
        FailureReason.Decoded decoded = FailureReason.decode(
                FailureReason.encodeHttp(401, "unknown device key"));
        assertEquals(FailureReason.CODE_HTTP, decoded.code);
        assertEquals(401, decoded.httpStatus);
        assertEquals("unknown device key", decoded.detail);
    }

    @Test
    public void encodeDecodeRoundTripHttpDetailWithColons() {
        FailureReason.Decoded decoded = FailureReason.decode(
                FailureReason.encodeHttp(400, "bad: payload: x"));
        assertEquals(FailureReason.CODE_HTTP, decoded.code);
        assertEquals(400, decoded.httpStatus);
        assertEquals("bad: payload: x", decoded.detail);
    }

    @Test
    public void encodeDecodeRoundTripHttpStatus() {
        FailureReason.Decoded decoded = FailureReason.decode(
                FailureReason.encodeHttpStatus(503));
        assertEquals(FailureReason.CODE_HTTP_STATUS, decoded.code);
        assertEquals(503, decoded.httpStatus);
    }

    @Test
    public void legacyEnglishStringsMapToCodes() {
        assertEquals(FailureReason.CODE_MISSING_SENDER_OR_BODY,
                FailureReason.decode("missing sender or body").code);
        assertEquals(FailureReason.CODE_APP_NOT_CONFIGURED,
                FailureReason.decode("app not configured").code);
        assertEquals(FailureReason.CODE_NETWORK_ERROR,
                FailureReason.decode("network error").code);
    }

    @Test
    public void legacyBanglaStringsMapToCodes() {
        assertEquals(FailureReason.CODE_MISSING_SENDER_OR_BODY,
                FailureReason.decode("প্রেরক বা বার্তা নেই").code);
        assertEquals(FailureReason.CODE_APP_NOT_CONFIGURED,
                FailureReason.decode("অ্যাপ কনফিগার করা হয়নি").code);
        assertEquals(FailureReason.CODE_NETWORK_ERROR,
                FailureReason.decode("নেটওয়ার্ক ত্রুটি").code);
    }

    @Test
    public void legacyHttpStringsMapToCodes() {
        FailureReason.Decoded withDetail =
                FailureReason.decode("HTTP 422: unprocessable");
        assertEquals(FailureReason.CODE_HTTP, withDetail.code);
        assertEquals(422, withDetail.httpStatus);
        assertEquals("unprocessable", withDetail.detail);

        FailureReason.Decoded statusOnly = FailureReason.decode("HTTP 500");
        assertEquals(FailureReason.CODE_HTTP_STATUS, statusOnly.code);
        assertEquals(500, statusOnly.httpStatus);
    }

    @Test
    public void unknownLegacyStringsStayUnknown() {
        assertNull(FailureReason.decode("some free-form server text").code);
        assertFalse(FailureReason.isEncoded("some free-form server text"));
        assertNull(FailureReason.decode("").code);
        assertNull(FailureReason.decode(null).code);
    }
}
