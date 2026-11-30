// MiraclePay v0.0.8 (W6) — FailureReason.java
// Clean-room implementation. Original code written for MiraclePay.
package com.miraclepay.app;

import android.content.Context;

import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * Language-neutral failure reasons (v0.0.8 W6).
 *
 * <p>Before this wave, {@code SmsForwardWorker} persisted the
 * <em>localised</em> {@code failure_*} strings into the outbox, the
 * stats store and the history store. Switching the device locale
 * afterwards left the user's failure history mixing languages: old
 * entries stayed in the language they happened to fail in.
 *
 * <p>Now only a stable code is persisted, in the form
 * {@code mpf1:<code>} or, for HTTP failures,
 * {@code mpf1:http:<status>:<server detail>} /
 * {@code mpf1:http_status:<status>}. The text is produced at display
 * time by {@link #localize(Context, String)} from the current
 * locale's resources.
 *
 * <p><b>Migration:</b> values written by older versions are the raw
 * localised strings. {@link #decode(String)} recognises the known
 * English and Bangla variants of every {@code failure_*} string
 * (including the parameterised {@code HTTP <status>[: <detail>]}
 * forms, which are identical in both locales) and maps them back to
 * their code, so existing histories re-localise correctly with no
 * data loss and no store rewrite. Unrecognised legacy strings are
 * kept and displayed exactly as stored.
 *
 * <p>All encode/decode logic is pure Java (no Android types) so it
 * is covered by JVM unit tests; only {@link #localize} touches the
 * Android resource system.
 */
public final class FailureReason {

    /** Code: the SMS had no usable sender or body. */
    public static final String CODE_MISSING_SENDER_OR_BODY = "missing_sender_or_body";
    /** Code: no backend URL / device key configured yet. */
    public static final String CODE_APP_NOT_CONFIGURED = "app_not_configured";
    /** Code: the request never got an answer (network error). */
    public static final String CODE_NETWORK_ERROR = "network_error";
    /** Code: backend answered with an HTTP status and a detail message. */
    public static final String CODE_HTTP = "http";
    /** Code: backend answered with an HTTP status only. */
    public static final String CODE_HTTP_STATUS = "http_status";

    private static final String PREFIX = "mpf1:";

    // Legacy localised strings, exactly as shipped in
    // values/strings.xml and values-bn/strings.xml before v0.0.8.
    // The HTTP forms carry format specifiers and are identical in
    // both locales, so they are matched by pattern instead.
    private static final String[] LEGACY_MISSING_SENDER_OR_BODY = {
            "missing sender or body", "প্রেরক বা বার্তা নেই"};
    private static final String[] LEGACY_APP_NOT_CONFIGURED = {
            "app not configured", "অ্যাপ কনফিগার করা হয়নি"};
    private static final String[] LEGACY_NETWORK_ERROR = {
            "network error", "নেটওয়ার্ক ত্রুটি"};
    private static final Pattern LEGACY_HTTP =
            Pattern.compile("^HTTP (\\d+): (.*)$", Pattern.DOTALL);
    private static final Pattern LEGACY_HTTP_STATUS =
            Pattern.compile("^HTTP (\\d+)$");

    /** A decoded failure: a stable code plus its parameters. */
    public static final class Decoded {
        /** One of the {@code CODE_*} constants, or null when unknown. */
        public final String code;
        /** HTTP status for {@link #CODE_HTTP}/{@link #CODE_HTTP_STATUS}, else 0. */
        public final int httpStatus;
        /** Server detail for {@link #CODE_HTTP}, else null. */
        public final String detail;

        Decoded(String code, int httpStatus, String detail) {
            this.code = code;
            this.httpStatus = httpStatus;
            this.detail = detail;
        }
    }

    private FailureReason() {
    }

    /** Encode a parameterless failure code for persistence. */
    public static String encode(String code) {
        return PREFIX + code;
    }

    /** Encode an HTTP failure (status + server detail) for persistence. */
    public static String encodeHttp(int status, String detail) {
        return PREFIX + CODE_HTTP + ":" + status + ":"
                + (detail == null ? "" : detail);
    }

    /** Encode an HTTP-status-only failure for persistence. */
    public static String encodeHttpStatus(int status) {
        return PREFIX + CODE_HTTP_STATUS + ":" + status;
    }

    /** True when {@code stored} is already in the coded format. */
    public static boolean isEncoded(String stored) {
        return stored != null && stored.startsWith(PREFIX);
    }

    /**
     * Decode a stored value — coded or legacy localised — into its
     * code and parameters. Returns a {@link Decoded} with a null code
     * for null/empty input and for unrecognised legacy strings.
     */
    public static Decoded decode(String stored) {
        if (stored == null || stored.isEmpty()) {
            return new Decoded(null, 0, null);
        }
        if (isEncoded(stored)) {
            String rest = stored.substring(PREFIX.length());
            if (rest.startsWith(CODE_HTTP + ":")) {
                String tail = rest.substring(CODE_HTTP.length() + 1);
                int sep = tail.indexOf(':');
                if (sep > 0) {
                    Integer status = parseStatus(tail.substring(0, sep));
                    if (status != null) {
                        return new Decoded(CODE_HTTP, status, tail.substring(sep + 1));
                    }
                }
                return new Decoded(null, 0, null);
            }
            if (rest.startsWith(CODE_HTTP_STATUS + ":")) {
                Integer status = parseStatus(rest.substring(CODE_HTTP_STATUS.length() + 1));
                if (status != null) {
                    return new Decoded(CODE_HTTP_STATUS, status, null);
                }
                return new Decoded(null, 0, null);
            }
            if (CODE_MISSING_SENDER_OR_BODY.equals(rest)
                    || CODE_APP_NOT_CONFIGURED.equals(rest)
                    || CODE_NETWORK_ERROR.equals(rest)) {
                return new Decoded(rest, 0, null);
            }
            return new Decoded(null, 0, null);
        }
        // Legacy localised values written before v0.0.8.
        if (matchesAny(stored, LEGACY_MISSING_SENDER_OR_BODY)) {
            return new Decoded(CODE_MISSING_SENDER_OR_BODY, 0, null);
        }
        if (matchesAny(stored, LEGACY_APP_NOT_CONFIGURED)) {
            return new Decoded(CODE_APP_NOT_CONFIGURED, 0, null);
        }
        if (matchesAny(stored, LEGACY_NETWORK_ERROR)) {
            return new Decoded(CODE_NETWORK_ERROR, 0, null);
        }
        Matcher http = LEGACY_HTTP.matcher(stored);
        if (http.matches()) {
            Integer status = parseStatus(http.group(1));
            if (status != null) {
                return new Decoded(CODE_HTTP, status, http.group(2));
            }
        }
        Matcher httpStatus = LEGACY_HTTP_STATUS.matcher(stored);
        if (httpStatus.matches()) {
            Integer status = parseStatus(httpStatus.group(1));
            if (status != null) {
                return new Decoded(CODE_HTTP_STATUS, status, null);
            }
        }
        return new Decoded(null, 0, null);
    }

    /**
     * Render a stored value (coded or legacy) in the current locale.
     * Unrecognised legacy strings are returned exactly as stored.
     */
    public static String localize(Context context, String stored) {
        if (stored == null || stored.isEmpty()) {
            return "";
        }
        Decoded decoded = decode(stored);
        if (decoded.code == null) {
            return stored;
        }
        switch (decoded.code) {
            case CODE_MISSING_SENDER_OR_BODY:
                return context.getString(R.string.failure_missing_sender_or_body);
            case CODE_APP_NOT_CONFIGURED:
                return context.getString(R.string.failure_app_not_configured);
            case CODE_NETWORK_ERROR:
                return context.getString(R.string.failure_network_error);
            case CODE_HTTP:
                return context.getString(R.string.failure_http,
                        decoded.httpStatus,
                        decoded.detail == null ? "" : decoded.detail);
            case CODE_HTTP_STATUS:
                return context.getString(R.string.failure_http_status, decoded.httpStatus);
            default:
                return stored;
        }
    }

    private static boolean matchesAny(String value, String[] candidates) {
        for (String candidate : candidates) {
            if (candidate.equals(value)) {
                return true;
            }
        }
        return false;
    }

    private static Integer parseStatus(String text) {
        try {
            return Integer.valueOf(text);
        } catch (NumberFormatException e) {
            return null;
        }
    }
}
