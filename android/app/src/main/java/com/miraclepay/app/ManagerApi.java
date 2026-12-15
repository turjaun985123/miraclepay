// MiraclePay Wave D — ManagerApi.java
// Clean-room implementation. Original code written for MiraclePay.
package com.miraclepay.app;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;

/**
 * HTTP client for the manager panel (matrix E-A7..E-A11, C-3.21),
 * over plain {@link HttpURLConnection} like {@link ApiClient}.
 *
 * <p>Endpoints and shapes are read from the server source, not
 * invented:</p>
 * <ul>
 *   <li>{@code POST /api/v1/auth/login}
 *       {@code {email, password, totp_code, recovery_code}} →
 *       {@code {token, refresh_token, user: {id, email, role}}}
 *       ({@code handlers/auth.rs}). Failures are 401 with the
 *       standard error envelope {@code {error, code, status}}
 *       ({@code dto.rs}); the codes that matter here are
 *       {@code unauthorized}, {@code totp_required} and
 *       {@code totp_invalid}, plus 403 {@code forbidden} with a
 *       human message for a suspended account.</li>
 *   <li>{@code GET /api/v1/transactions?limit=50} with
 *       {@code Authorization: Bearer <jwt>} → a bare JSON array of
 *       transactions, newest first
 *       ({@code handlers/transactions.rs}).</li>
 *   <li>{@code GET /api/v1/admin/users?limit=100} → a bare JSON
 *       array of users; non-admins get 403
 *       ({@code handlers/admin.rs}). Read-only from the app.</li>
 *   <li>{@code POST /api/v1/auth/refresh} / {@code /auth/logout}
 *       with {@code {refresh_token}}; refresh rotates the pair.</li>
 * </ul>
 *
 * <p>Every method performs network I/O, must be called off the UI
 * thread, and never throws: outcomes are folded into {@link Result}
 * holders carrying the HTTP status and the server's stable error
 * {@code code} when one was sent.</p>
 */
public final class ManagerApi {

    private static final String LOGIN_PATH = "/api/v1/auth/login";
    private static final String REFRESH_PATH = "/api/v1/auth/refresh";
    private static final String LOGOUT_PATH = "/api/v1/auth/logout";
    private static final String TRANSACTIONS_PATH =
            "/api/v1/transactions?limit=50";
    private static final String ADMIN_USERS_PATH =
            "/api/v1/admin/users?limit=100";

    private static final int CONNECT_TIMEOUT_MS = 15_000;
    private static final int READ_TIMEOUT_MS = 20_000;

    /** Status code used when no HTTP response was ever received. */
    public static final int NO_STATUS = -1;

    /** Immutable outcome of one manager API call. */
    public static final class Result {
        public final boolean success;
        public final int statusCode;
        /** Stable server error code (dto.rs), or "" when none arrived. */
        public final String errorCode;
        /** Human-readable failure text; null on success. */
        public final String errorMessage;
        /** Raw response body; never null. */
        public final String responseBody;

        Result(boolean success, int statusCode, String errorCode,
               String errorMessage, String responseBody) {
            this.success = success;
            this.statusCode = statusCode;
            this.errorCode = errorCode == null ? "" : errorCode;
            this.errorMessage = errorMessage;
            this.responseBody = responseBody == null ? "" : responseBody;
        }

        static Result failure(int statusCode, String errorCode,
                              String errorMessage, String body) {
            return new Result(false, statusCode, errorCode, errorMessage, body);
        }
    }

    /** Login/refresh outcome: a {@link Result} plus the session. */
    public static final class SessionResult {
        public final Result result;
        public final String token;
        public final String refreshToken;
        public final String email;
        public final String role;

        SessionResult(Result result, String token, String refreshToken,
                      String email, String role) {
            this.result = result;
            this.token = token == null ? "" : token;
            this.refreshToken = refreshToken == null ? "" : refreshToken;
            this.email = email == null ? "" : email;
            this.role = role == null ? "" : role;
        }
    }

    /** Transactions outcome: a {@link Result} plus the parsed page. */
    public static final class TransactionsResult {
        public final Result result;
        public final List<ManagerData.TransactionItem> transactions;

        TransactionsResult(Result result,
                           List<ManagerData.TransactionItem> transactions) {
            this.result = result;
            this.transactions = transactions == null
                    ? new ArrayList<>() : transactions;
        }
    }

    /** Admin-users outcome: a {@link Result} plus the parsed list. */
    public static final class UsersResult {
        public final Result result;
        public final List<ManagerData.UserItem> users;

        UsersResult(Result result, List<ManagerData.UserItem> users) {
            this.result = result;
            this.users = users == null ? new ArrayList<>() : users;
        }
    }

    private ManagerApi() {
    }

    /**
     * {@code POST /api/v1/auth/login}. {@code secondFactorCode} is
     * the single optional code field: six digits are sent as
     * {@code totp_code}, anything else as {@code recovery_code}
     * (see {@link ManagerData#classifySecondFactor(String)}).
     */
    public static SessionResult login(String baseUrl, String email,
                                      String password,
                                      String secondFactorCode) {
        String base = normalizeBaseUrl(baseUrl);
        if (base == null) {
            return new SessionResult(
                    Result.failure(NO_STATUS, "", "Server URL is not set", ""),
                    "", "", "", "");
        }
        final String payload;
        try {
            JSONObject json = new JSONObject();
            json.put("email", email == null ? "" : email.trim());
            json.put("password", password == null ? "" : password);
            String code = secondFactorCode == null
                    ? "" : secondFactorCode.trim();
            switch (ManagerData.classifySecondFactor(code)) {
                case TOTP:
                    json.put("totp_code", code);
                    json.put("recovery_code", JSONObject.NULL);
                    break;
                case RECOVERY:
                    json.put("totp_code", JSONObject.NULL);
                    json.put("recovery_code", code);
                    break;
                case NONE:
                default:
                    json.put("totp_code", JSONObject.NULL);
                    json.put("recovery_code", JSONObject.NULL);
                    break;
            }
            payload = json.toString();
        } catch (JSONException e) {
            return new SessionResult(
                    Result.failure(NO_STATUS, "",
                            "Could not build request: " + describe(e), ""),
                    "", "", "", "");
        }
        return parseSession(postJson(base + LOGIN_PATH, payload, null));
    }

    /** {@code POST /api/v1/auth/refresh} — rotates the token pair. */
    public static SessionResult refresh(String baseUrl, String refreshToken) {
        String base = normalizeBaseUrl(baseUrl);
        if (base == null || refreshToken == null
                || refreshToken.trim().isEmpty()) {
            return new SessionResult(
                    Result.failure(NO_STATUS, "", "No refresh token", ""),
                    "", "", "", "");
        }
        return parseSession(postJson(base + REFRESH_PATH,
                refreshPayload(refreshToken), null));
    }

    /**
     * {@code POST /api/v1/auth/logout} — revokes the refresh token
     * server-side. Best-effort: the caller clears local storage
     * regardless of the outcome.
     */
    public static Result logout(String baseUrl, String refreshToken) {
        String base = normalizeBaseUrl(baseUrl);
        if (base == null || refreshToken == null
                || refreshToken.trim().isEmpty()) {
            return Result.failure(NO_STATUS, "", "No refresh token", "");
        }
        return postJson(base + LOGOUT_PATH, refreshPayload(refreshToken), null);
    }

    /** {@code GET /api/v1/transactions?limit=50} with the JWT. */
    public static TransactionsResult fetchTransactions(String baseUrl,
                                                       String token) {
        String base = normalizeBaseUrl(baseUrl);
        if (base == null) {
            return new TransactionsResult(
                    Result.failure(NO_STATUS, "", "Server URL is not set", ""),
                    null);
        }
        Result result = getJson(base + TRANSACTIONS_PATH, token);
        if (!result.success) {
            return new TransactionsResult(result, null);
        }
        try {
            JSONArray array = new JSONArray(result.responseBody);
            List<ManagerData.TransactionItem> items = new ArrayList<>();
            for (int i = 0; i < array.length(); i++) {
                JSONObject tx = array.optJSONObject(i);
                if (tx == null) {
                    continue;
                }
                JSONObject amount = tx.optJSONObject("amount");
                long amountMinor = amount == null
                        ? 0L : amount.optLong("amount_minor", 0L);
                String currency = amount == null
                        ? "" : amount.optString("currency", "");
                items.add(new ManagerData.TransactionItem(
                        tx.optString("id", ""),
                        tx.optString("gateway", ""),
                        tx.optString("status", ""),
                        amountMinor,
                        currency,
                        tx.optString("created_at", "")));
            }
            return new TransactionsResult(result, items);
        } catch (JSONException e) {
            return new TransactionsResult(
                    Result.failure(result.statusCode, "",
                            "Could not read transactions: " + describe(e),
                            result.responseBody),
                    null);
        }
    }

    /** {@code GET /api/v1/admin/users?limit=100} with the JWT. */
    public static UsersResult fetchUsers(String baseUrl, String token) {
        String base = normalizeBaseUrl(baseUrl);
        if (base == null) {
            return new UsersResult(
                    Result.failure(NO_STATUS, "", "Server URL is not set", ""),
                    null);
        }
        Result result = getJson(base + ADMIN_USERS_PATH, token);
        if (!result.success) {
            return new UsersResult(result, null);
        }
        try {
            JSONArray array = new JSONArray(result.responseBody);
            List<ManagerData.UserItem> items = new ArrayList<>();
            for (int i = 0; i < array.length(); i++) {
                JSONObject user = array.optJSONObject(i);
                if (user == null) {
                    continue;
                }
                items.add(new ManagerData.UserItem(
                        user.optString("id", ""),
                        user.optString("name", ""),
                        user.optString("email", ""),
                        user.optString("role", ""),
                        user.optBoolean("suspended", false)));
            }
            return new UsersResult(result, items);
        } catch (JSONException e) {
            return new UsersResult(
                    Result.failure(result.statusCode, "",
                            "Could not read users: " + describe(e),
                            result.responseBody),
                    null);
        }
    }

    // ------------------------------------------------------------------
    // Internals
    // ------------------------------------------------------------------

    private static SessionResult parseSession(Result result) {
        if (!result.success) {
            return new SessionResult(result, "", "", "", "");
        }
        try {
            JSONObject json = new JSONObject(result.responseBody);
            JSONObject user = json.optJSONObject("user");
            String token = json.optString("token", "");
            if (token.isEmpty()) {
                return new SessionResult(
                        Result.failure(result.statusCode, "",
                                "Server did not return a token",
                                result.responseBody),
                        "", "", "", "");
            }
            return new SessionResult(
                    result,
                    token,
                    json.optString("refresh_token", ""),
                    user == null ? "" : user.optString("email", ""),
                    user == null ? "" : user.optString("role", ""));
        } catch (JSONException e) {
            return new SessionResult(
                    Result.failure(result.statusCode, "",
                            "Could not read login response: " + describe(e),
                            result.responseBody),
                    "", "", "", "");
        }
    }

    private static String refreshPayload(String refreshToken) {
        try {
            JSONObject json = new JSONObject();
            json.put("refresh_token", refreshToken.trim());
            return json.toString();
        } catch (JSONException e) {
            return "{}";
        }
    }

    private static Result postJson(String url, String payload, String token) {
        HttpURLConnection connection = null;
        try {
            connection = openConnection(url, "POST", token);
            connection.setRequestProperty("Content-Type", "application/json");
            connection.setDoOutput(true);
            byte[] bytes = payload.getBytes(StandardCharsets.UTF_8);
            connection.setFixedLengthStreamingMode(bytes.length);
            OutputStream out = connection.getOutputStream();
            try {
                out.write(bytes);
                out.flush();
            } finally {
                closeQuietly(out);
            }
            return readResult(connection);
        } catch (IOException e) {
            return Result.failure(NO_STATUS, "",
                    "Network error: " + describe(e), "");
        } finally {
            if (connection != null) {
                connection.disconnect();
            }
        }
    }

    private static Result getJson(String url, String token) {
        HttpURLConnection connection = null;
        try {
            connection = openConnection(url, "GET", token);
            return readResult(connection);
        } catch (IOException e) {
            return Result.failure(NO_STATUS, "",
                    "Network error: " + describe(e), "");
        } finally {
            if (connection != null) {
                connection.disconnect();
            }
        }
    }

    private static HttpURLConnection openConnection(String url, String method,
                                                    String token)
            throws IOException {
        HttpURLConnection connection =
                (HttpURLConnection) new URL(url).openConnection();
        connection.setRequestMethod(method);
        connection.setConnectTimeout(CONNECT_TIMEOUT_MS);
        connection.setReadTimeout(READ_TIMEOUT_MS);
        connection.setUseCaches(false);
        connection.setInstanceFollowRedirects(false);
        connection.setRequestProperty("Accept", "application/json");
        if (token != null && !token.trim().isEmpty()) {
            connection.setRequestProperty(
                    "Authorization", "Bearer " + token.trim());
        }
        return connection;
    }

    private static Result readResult(HttpURLConnection connection)
            throws IOException {
        int status = connection.getResponseCode();
        boolean ok = status >= 200 && status < 300;
        InputStream stream = ok
                ? safeInputStream(connection)
                : connection.getErrorStream();
        String body = readFully(stream);
        if (ok) {
            return new Result(true, status, "", null, body);
        }
        // Standard error envelope: {"error": "...", "code": "...",
        // "status": n}. Fall back to the raw body / status line.
        String errorCode = "";
        String errorMessage = "";
        try {
            JSONObject json = new JSONObject(body);
            errorCode = json.optString("code", "");
            errorMessage = json.optString("error", "");
        } catch (JSONException ignored) {
            // Non-JSON error body: handled by the fallback below.
        }
        if (errorMessage.isEmpty()) {
            errorMessage = body.isEmpty()
                    ? "Server returned HTTP " + status
                    : "Server returned HTTP " + status + ": " + body;
        }
        return Result.failure(status, errorCode, errorMessage, body);
    }

    private static InputStream safeInputStream(HttpURLConnection connection) {
        try {
            return connection.getInputStream();
        } catch (IOException e) {
            return connection.getErrorStream();
        }
    }

    private static String readFully(InputStream stream) throws IOException {
        if (stream == null) {
            return "";
        }
        StringBuilder builder = new StringBuilder();
        BufferedReader reader = new BufferedReader(
                new InputStreamReader(stream, StandardCharsets.UTF_8));
        try {
            String line;
            while ((line = reader.readLine()) != null) {
                builder.append(line).append('\n');
            }
        } finally {
            closeQuietly(reader);
        }
        int length = builder.length();
        if (length > 0 && builder.charAt(length - 1) == '\n') {
            builder.setLength(length - 1);
        }
        return builder.toString();
    }

    private static String normalizeBaseUrl(String serverUrl) {
        if (serverUrl == null) {
            return null;
        }
        String trimmed = serverUrl.trim();
        while (trimmed.endsWith("/")) {
            trimmed = trimmed.substring(0, trimmed.length() - 1);
        }
        return trimmed.isEmpty() ? null : trimmed;
    }

    private static String describe(Exception e) {
        String message = e.getMessage();
        return message != null && !message.isEmpty()
                ? message
                : e.getClass().getSimpleName();
    }

    private static void closeQuietly(java.io.Closeable closeable) {
        if (closeable != null) {
            try {
                closeable.close();
            } catch (IOException ignored) {
                // Closing must never mask the real outcome of the call.
            }
        }
    }
}
