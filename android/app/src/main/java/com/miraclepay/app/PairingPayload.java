// MiraclePay Wave D — PairingPayload.java
// Clean-room implementation. Original code written for MiraclePay.
package com.miraclepay.app;

/**
 * Parser/validator for the dashboard Connect Device pairing payload
 * (deliverable 3). The dashboard shows a QR code and a JSON payload
 * of exactly this shape for the user to paste into
 * Settings → Pairing payload:
 *
 * <pre>{"type":"miraclepay-device","version":1,
 *  "server_url":"https://…","device_key":"mp_live_…",
 *  "merchant_id":"…"}</pre>
 *
 * <p>Pure Java on purpose — no {@code org.json} — so the
 * accept/reject rules are covered by JVM unit tests. Only the flat
 * object shape above is accepted: string keys, and string / number
 * / boolean / null values. Nested objects or arrays make the
 * payload malformed, as does trailing content after the closing
 * brace. Unknown extra fields are ignored so a future dashboard can
 * add fields without breaking older apps, but {@code type} and
 * {@code version} are checked strictly.</p>
 *
 * <p>Parsing never mutates stored configuration; the caller applies
 * a {@link Result} only when {@link Result#ok} is true, so a
 * malformed paste cannot clobber a working setup.</p>
 */
public final class PairingPayload {

    public static final String EXPECTED_TYPE = "miraclepay-device";
    public static final int SUPPORTED_VERSION = 1;

    /** Why a payload was rejected; {@link #NONE} when accepted. */
    public enum Error {
        NONE,
        EMPTY,
        MALFORMED,
        WRONG_TYPE,
        UNSUPPORTED_VERSION,
        MISSING_SERVER_URL,
        INVALID_SERVER_URL,
        MISSING_DEVICE_KEY
    }

    /** Parse outcome: either the validated fields or one error. */
    public static final class Result {
        public final boolean ok;
        public final Error error;
        /** Validated server URL (trimmed); null unless ok. */
        public final String serverUrl;
        /** Validated device key (trimmed); null unless ok. */
        public final String deviceKey;
        /** Merchant id when present; may be null even when ok. */
        public final String merchantId;

        private Result(boolean ok, Error error, String serverUrl,
                       String deviceKey, String merchantId) {
            this.ok = ok;
            this.error = error;
            this.serverUrl = serverUrl;
            this.deviceKey = deviceKey;
            this.merchantId = merchantId;
        }

        static Result success(String serverUrl, String deviceKey,
                              String merchantId) {
            return new Result(true, Error.NONE, serverUrl, deviceKey, merchantId);
        }

        static Result failure(Error error) {
            return new Result(false, error, null, null, null);
        }
    }

    private PairingPayload() {
    }

    /** Parses and validates a pasted payload. Never throws. */
    public static Result parse(String raw) {
        if (raw == null || raw.trim().isEmpty()) {
            return Result.failure(Error.EMPTY);
        }
        Fields fields;
        try {
            fields = new Parser(raw.trim()).parseObject();
        } catch (ParseException e) {
            return Result.failure(Error.MALFORMED);
        }

        if (!EXPECTED_TYPE.equals(fields.type)) {
            return Result.failure(Error.WRONG_TYPE);
        }
        if (fields.version == null
                || fields.version.intValue() != SUPPORTED_VERSION) {
            return Result.failure(Error.UNSUPPORTED_VERSION);
        }
        String serverUrl = trimOrNull(fields.serverUrl);
        if (serverUrl == null) {
            return Result.failure(Error.MISSING_SERVER_URL);
        }
        if (!isValidServerUrl(serverUrl)) {
            return Result.failure(Error.INVALID_SERVER_URL);
        }
        String deviceKey = trimOrNull(fields.deviceKey);
        if (deviceKey == null) {
            return Result.failure(Error.MISSING_DEVICE_KEY);
        }
        return Result.success(serverUrl, deviceKey, trimOrNull(fields.merchantId));
    }

    /**
     * The one server-URL rule for the whole app (pairing import,
     * manager login, manual Settings save): {@code https://} is
     * required, with {@code http://} allowed only for a loopback
     * host ({@code localhost}, {@code 127.0.0.1}, {@code [::1]})
     * for local dev/sandbox servers.
     *
     * <p>Why: at targetSdk 34 with no cleartext config Android
     * blocks plain http, so accepting it would "succeed" here and
     * then fail every forward; and if cleartext were ever enabled,
     * the device key / session token would travel in clear. A
     * loopback http URL never leaves the device/emulator host, so
     * neither problem applies.</p>
     *
     * <p>Also a sanity gate: absolute URL, non-empty host, no
     * whitespace. Not a full URL parser.</p>
     */
    public static boolean isValidServerUrl(String url) {
        if (url == null) {
            return false;
        }
        boolean secure;
        String rest;
        if (url.startsWith("https://")) {
            secure = true;
            rest = url.substring("https://".length());
        } else if (url.startsWith("http://")) {
            secure = false;
            rest = url.substring("http://".length());
        } else {
            return false;
        }
        if (rest.isEmpty()) {
            return false;
        }
        for (int i = 0; i < url.length(); i++) {
            if (Character.isWhitespace(url.charAt(i))) {
                return false;
            }
        }
        String host = hostOf(rest);
        if (host.isEmpty()) {
            return false;
        }
        return secure || isLoopbackHost(host);
    }

    /** Host part of an authority: strips path, userinfo and port. */
    private static String hostOf(String rest) {
        int end = rest.length();
        for (char mark : new char[] {'/', '?', '#'}) {
            int idx = rest.indexOf(mark);
            if (idx >= 0 && idx < end) {
                end = idx;
            }
        }
        String authority = rest.substring(0, end);
        int userinfo = authority.lastIndexOf('@');
        if (userinfo >= 0) {
            authority = authority.substring(userinfo + 1);
        }
        if (authority.startsWith("[")) {
            int close = authority.indexOf(']');
            return close > 0 ? authority.substring(1, close) : "";
        }
        int port = authority.indexOf(':');
        return port >= 0 ? authority.substring(0, port) : authority;
    }

    private static boolean isLoopbackHost(String host) {
        return "localhost".equalsIgnoreCase(host)
                || "127.0.0.1".equals(host)
                || "::1".equals(host);
    }

    private static String trimOrNull(String value) {
        if (value == null) {
            return null;
        }
        String trimmed = value.trim();
        return trimmed.isEmpty() ? null : trimmed;
    }

    /** The fields this app cares about; everything else is skipped. */
    private static final class Fields {
        String type;
        Integer version;
        String serverUrl;
        String deviceKey;
        String merchantId;
    }

    private static final class ParseException extends Exception {
    }

    /**
     * Minimal strict parser for one flat JSON object. Deliberately
     * small: it accepts exactly the dashboard's payload shape plus
     * ignorable scalar extras, and rejects everything else.
     */
    private static final class Parser {
        private final String text;
        private int pos;

        Parser(String text) {
            this.text = text;
        }

        Fields parseObject() throws ParseException {
            Fields fields = new Fields();
            skipWhitespace();
            expect('{');
            skipWhitespace();
            if (consume('}')) {
                expectEnd();
                return fields;
            }
            while (true) {
                skipWhitespace();
                String key = parseString();
                skipWhitespace();
                expect(':');
                skipWhitespace();
                readValue(fields, key);
                skipWhitespace();
                if (consume(',')) {
                    continue;
                }
                expect('}');
                break;
            }
            expectEnd();
            return fields;
        }

        private void readValue(Fields fields, String key)
                throws ParseException {
            if (peek() == '"') {
                String value = parseString();
                switch (key) {
                    case "type":
                        fields.type = value;
                        break;
                    case "server_url":
                        fields.serverUrl = value;
                        break;
                    case "device_key":
                        fields.deviceKey = value;
                        break;
                    case "merchant_id":
                        fields.merchantId = value;
                        break;
                    case "version":
                        // A quoted version is not the dashboard shape.
                        throw new ParseException();
                    default:
                        break;
                }
                return;
            }
            // Non-string scalar: number, true, false, or null.
            String token = parseScalarToken();
            if ("version".equals(key)) {
                try {
                    // Integer only: "1.0" or "1e0" is not version 1
                    // as the dashboard emits it.
                    fields.version = Integer.valueOf(token);
                } catch (NumberFormatException e) {
                    throw new ParseException();
                }
            } else if ("type".equals(key) || "server_url".equals(key)
                    || "device_key".equals(key)
                    || "merchant_id".equals(key)) {
                // Known string field with a non-string value.
                throw new ParseException();
            }
            // Unknown scalar fields are ignored.
        }

        private String parseScalarToken() throws ParseException {
            int start = pos;
            while (pos < text.length()) {
                char c = text.charAt(pos);
                if (c == ',' || c == '}' || Character.isWhitespace(c)) {
                    break;
                }
                pos++;
            }
            if (start == pos) {
                throw new ParseException();
            }
            String token = text.substring(start, pos);
            if ("true".equals(token) || "false".equals(token)
                    || "null".equals(token)) {
                return token;
            }
            // JSON number grammar, kept strict and simple.
            if (!token.matches("-?(0|[1-9][0-9]*)(\\.[0-9]+)?([eE][+-]?[0-9]+)?")) {
                throw new ParseException();
            }
            return token;
        }

        private String parseString() throws ParseException {
            expect('"');
            StringBuilder out = new StringBuilder();
            while (pos < text.length()) {
                char c = text.charAt(pos++);
                if (c == '"') {
                    return out.toString();
                }
                if (c == '\\') {
                    if (pos >= text.length()) {
                        throw new ParseException();
                    }
                    char esc = text.charAt(pos++);
                    switch (esc) {
                        case '"': out.append('"'); break;
                        case '\\': out.append('\\'); break;
                        case '/': out.append('/'); break;
                        case 'b': out.append('\b'); break;
                        case 'f': out.append('\f'); break;
                        case 'n': out.append('\n'); break;
                        case 'r': out.append('\r'); break;
                        case 't': out.append('\t'); break;
                        case 'u':
                            if (pos + 4 > text.length()) {
                                throw new ParseException();
                            }
                            try {
                                out.append((char) Integer.parseInt(
                                        text.substring(pos, pos + 4), 16));
                            } catch (NumberFormatException e) {
                                throw new ParseException();
                            }
                            pos += 4;
                            break;
                        default:
                            throw new ParseException();
                    }
                } else if (c < 0x20) {
                    // Raw control characters are not valid JSON.
                    throw new ParseException();
                } else {
                    out.append(c);
                }
            }
            throw new ParseException();
        }

        private char peek() throws ParseException {
            if (pos >= text.length()) {
                throw new ParseException();
            }
            return text.charAt(pos);
        }

        private boolean consume(char c) {
            if (pos < text.length() && text.charAt(pos) == c) {
                pos++;
                return true;
            }
            return false;
        }

        private void expect(char c) throws ParseException {
            if (!consume(c)) {
                throw new ParseException();
            }
        }

        private void expectEnd() throws ParseException {
            skipWhitespace();
            if (pos != text.length()) {
                throw new ParseException();
            }
        }

        private void skipWhitespace() {
            while (pos < text.length()
                    && Character.isWhitespace(text.charAt(pos))) {
                pos++;
            }
        }
    }
}
