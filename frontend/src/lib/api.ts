/**
 * MiraclePay v0.0.1 — API client
 *
 * Clean-room, framework-free TypeScript client for the MiraclePay Rust
 * backend (Axum). All endpoints live under `/api/v1/...` on `API_URL`.
 *
 * No framework imports: this module only relies on the standard
 * `fetch`, `localStorage`, and `import.meta.env` facilities, so it can
 * be used from Astro pages, plain scripts, or any other frontend code.
 */

// ---------------------------------------------------------------------------
// Configuration
// ---------------------------------------------------------------------------

export const API_URL: string =
  import.meta.env.PUBLIC_API_URL ?? 'http://localhost:8080';

// ---------------------------------------------------------------------------
// Token storage
// ---------------------------------------------------------------------------

const TOKEN_KEY = 'mp_token';

/**
 * Read the stored auth token, or `null` when there is none.
 * Safe to call at build / SSR time, where `localStorage` does not exist.
 */
export function getToken(): string | null {
  if (typeof localStorage === 'undefined') return null;
  try {
    return localStorage.getItem(TOKEN_KEY);
  } catch {
    return null;
  }
}

/** Persist the auth token. No-op when `localStorage` is unavailable. */
export function setToken(token: string): void {
  if (typeof localStorage === 'undefined') return;
  try {
    localStorage.setItem(TOKEN_KEY, token);
  } catch {
    // Storage may be unavailable (private mode, quota, SSR); ignore.
  }
}

/** Remove the stored auth token. No-op when `localStorage` is unavailable. */
export function clearToken(): void {
  if (typeof localStorage === 'undefined') return;
  try {
    localStorage.removeItem(TOKEN_KEY);
    localStorage.removeItem(REFRESH_KEY);
  } catch {
    // Ignore unavailable storage.
  }
}

// Refresh tokens (Wave 25): stored beside the access token; on a
// 401 the client exchanges the refresh token once for a fresh pair
// (the server rotates it — see POST /api/v1/auth/refresh).
const REFRESH_KEY = 'mp_refresh_token';

export function getRefreshToken(): string | null {
  if (typeof localStorage === 'undefined') return null;
  try {
    return localStorage.getItem(REFRESH_KEY);
  } catch {
    return null;
  }
}

export function setRefreshToken(token: string): void {
  if (typeof localStorage === 'undefined') return;
  try {
    localStorage.setItem(REFRESH_KEY, token);
  } catch {
    // Ignore unavailable storage.
  }
}

// ---------------------------------------------------------------------------
// Core fetch helper
// ---------------------------------------------------------------------------

export interface ApiFetchOptions extends RequestInit {
  /**
   * Whether to attach the stored Bearer token. Defaults to `true`;
   * pass `auth: false` for public endpoints (login, register, public
   * checkout / payment-link pages, ...).
   */
  auth?: boolean;
  /** Internal: set on the single retry after a token refresh. */
  __retried?: boolean;
}

interface ApiErrorBody {
  error?: string;
  message?: string;
  [key: string]: unknown;
}

/**
 * Perform a JSON request against the MiraclePay API and return the
 * parsed response body typed as `T`.
 *
 * - Sends `Accept: application/json` always, and
 *   `Content-Type: application/json` when a body is present.
 * - Attaches `Authorization: Bearer <token>` when `auth !== false`
 *   and a token is stored.
 * - On a non-2xx response, throws an `Error` whose message is the
 *   server's `{ error }` field when present, otherwise a generic
 *   status-based message.
 * - Returns `undefined` (as `T`) for empty / 204 responses.
 */
export async function apiFetch<T>(
  path: string,
  options: ApiFetchOptions = {},
): Promise<T> {
  const { auth, headers, ...rest } = options;

  const finalHeaders = new Headers(headers ?? {});
  if (!finalHeaders.has('Accept')) {
    finalHeaders.set('Accept', 'application/json');
  }
  if (rest.body != null && !finalHeaders.has('Content-Type')) {
    finalHeaders.set('Content-Type', 'application/json');
  }

  if (auth !== false) {
    const token = getToken();
    if (token) {
      finalHeaders.set('Authorization', `Bearer ${token}`);
    }
  }

  const url = path.startsWith('http')
    ? path
    : `${API_URL}${path.startsWith('/') ? '' : '/'}${path}`;

  const response = await fetch(url, { ...rest, headers: finalHeaders });

  // Wave 25: an expired access token triggers exactly one refresh
  // exchange and one retry; auth endpoints themselves never loop.
  if (
    response.status === 401 &&
    auth !== false &&
    !options.__retried &&
    !path.includes('/auth/') &&
    getRefreshToken()
  ) {
    if (await tryRefresh()) {
      return apiFetch<T>(path, { ...options, __retried: true });
    }
  }

  if (!response.ok) {
    let message = `Request failed with status ${response.status}`;
    try {
      const body = (await response.json()) as ApiErrorBody;
      if (typeof body?.error === 'string' && body.error.length > 0) {
        message = body.error;
      } else if (typeof body?.message === 'string' && body.message.length > 0) {
        message = body.message;
      }
    } catch {
      // Non-JSON error body; keep the generic status message.
    }
    // Attach the HTTP status so callers can map e.g. a login 401
    // to a human message instead of showing raw "Unauthorized"
    // (Wave D1 F7).
    const error = new Error(message) as Error & { status?: number };
    error.status = response.status;
    throw error;
  }

  if (response.status === 204) {
    return undefined as T;
  }

  const text = await response.text();
  if (!text) {
    return undefined as T;
  }
  return JSON.parse(text) as T;
}

/** Serialise a plain object as a JSON request body. */
function jsonBody(data: unknown): string {
  return JSON.stringify(data ?? {});
}

/** Build a query string from defined, non-empty values. */
function queryString(params: Record<string, unknown>): string {
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value !== undefined && value !== null && value !== '') {
      search.set(key, String(value));
    }
  }
  const qs = search.toString();
  return qs ? `?${qs}` : '';
}

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

export interface User {
  id: string;
  name: string;
  email: string;
  role?: string;
  is_admin?: boolean;
  created_at?: string;
  updated_at?: string;
  [key: string]: unknown;
}

export interface AuthResponse {
  token: string;
  /** Rotating refresh token (Wave 25); present on login/refresh. */
  refresh_token?: string;
  user: User;
  [key: string]: unknown;
}

export interface Merchant {
  id: string;
  user_id?: string;
  name: string;
  slug?: string;
  email?: string;
  phone?: string;
  website?: string;
  logo_url?: string;
  currency?: string;
  status?: string;
  custom_domain?: string | null;
  created_at?: string;
  updated_at?: string;
  [key: string]: unknown;
}

export interface CreateMerchantData {
  // Backend contract (crates/domain/src/merchant.rs CreateMerchant):
  // business_name + email + country are required; there is no
  // name/currency field on create.
  business_name: string;
  email: string;
  country: string;
  phone?: string;
  webhook_url?: string;
  [key: string]: unknown;
}

export interface MerchantBalance {
  merchant_id: string;
  currency: string;
  /** Balance in the currency's minor unit (e.g. poisha / cents). */
  available_minor: number;
  pending_minor?: number;
  total_minor?: number;
  [key: string]: unknown;
}

export interface Transaction {
  id: string;
  merchant_id?: string;
  type?: string;
  status: string;
  /** Amount in the currency's minor unit. */
  amount_minor: number;
  currency: string;
  fee_minor?: number;
  net_minor?: number;
  gateway?: string;
  method?: string;
  customer_name?: string;
  customer_email?: string;
  customer_phone?: string;
  reference?: string;
  description?: string;
  metadata?: Record<string, unknown>;
  created_at?: string;
  updated_at?: string;
  [key: string]: unknown;
}

export interface CreatePaymentData {
  merchant_id: string;
  amount_minor: number;
  currency?: string;
  customer_name?: string;
  customer_email?: string;
  customer_phone?: string;
  description?: string;
  reference?: string;
  redirect_url?: string;
  cancel_url?: string;
  metadata?: Record<string, unknown>;
  [key: string]: unknown;
}

export interface CheckoutDetails {
  id: string;
  merchant_id?: string;
  merchant_name?: string;
  merchant_logo_url?: string;
  amount_minor: number;
  currency: string;
  status: string;
  description?: string;
  gateways?: string[];
  methods?: string[];
  expires_at?: string;
  /** Merchant instructions from the selected gateway's config (Wave 4). */
  instructions?: string | null;
  /** Platform support email for the trust/recourse block (Wave 4). */
  support_email?: string;
  has_proof?: boolean;
  proof_file_names?: string[];
  proof_submitted_at?: string | null;
  /** Crypto assets the merchant accepts (v0.0.8 W2): tickers only. */
  crypto_assets?: string[];
  /** The crypto asset selected for this checkout view, when any. */
  crypto_asset?: string | null;
  /** Receiving address of the selected crypto asset ONLY. */
  crypto_address?: string | null;
  /** Fee breakdown (v0.0.9): amount_minor/total is payable. */
  base_amount_minor?: number;
  fee_minor?: number;
  discount_minor?: number;
  total_minor?: number;
  has_return_url?: boolean;
  has_cancel_url?: boolean;
  /** Signed merchant redirect for the current terminal state. */
  return_redirect_url?: string | null;
  cancel_redirect_url?: string | null;
  [key: string]: unknown;
}

export interface SubmitCheckoutData {
  gateway: string;
  method?: string;
  customer_name?: string;
  customer_email?: string;
  customer_phone?: string;
  sender_number?: string;
  transaction_id?: string;
  [key: string]: unknown;
}

export interface PaymentLink {
  id: string;
  merchant_id?: string;
  slug: string;
  title: string;
  description?: string;
  /** Fixed amount in minor units, when the link is not open-amount. */
  amount_minor?: number | null;
  currency: string;
  status?: string;
  url?: string;
  expires_at?: string | null;
  created_at?: string;
  updated_at?: string;
  [key: string]: unknown;
}

export interface CreateLinkData {
  merchant_id: string;
  title: string;
  description?: string;
  amount_minor?: number | null;
  currency?: string;
  slug?: string;
  /** Wave 15: cap on uses; 1 = one-time link. */
  max_uses?: number | null;
  /** Wave 15: absolute expiry (RFC 3339, future)… */
  expires_at?: string | null;
  /** …or relative expiry in hours from creation. */
  expires_in_hours?: number | null;
  [key: string]: unknown;
}

export interface PayLinkData {
  amount_minor?: number;
  gateway?: string;
  method?: string;
  customer_name?: string;
  customer_email?: string;
  customer_phone?: string;
  sender_number?: string;
  transaction_id?: string;
  [key: string]: unknown;
}

export interface InvoiceItem {
  description: string;
  quantity?: number;
  unit_amount_minor: number;
  [key: string]: unknown;
}

export interface Invoice {
  id: string;
  merchant_id?: string;
  number?: string;
  status: string;
  amount_minor: number;
  currency: string;
  customer_name?: string;
  customer_email?: string;
  customer_phone?: string;
  items?: InvoiceItem[];
  due_at?: string | null;
  issued_at?: string;
  paid_at?: string | null;
  created_at?: string;
  updated_at?: string;
  [key: string]: unknown;
}

export interface CreateInvoiceData {
  merchant_id: string;
  amount_minor?: number;
  currency?: string;
  customer_name?: string;
  customer_email?: string;
  customer_phone?: string;
  items?: InvoiceItem[];
  due_at?: string | null;
  [key: string]: unknown;
}

export interface GatewayConfigView {
  id?: string;
  merchant_id?: string;
  gateway: string;
  enabled: boolean;
  /** Non-secret, display-safe configuration values. */
  config?: Record<string, unknown>;
  has_credentials?: boolean;
  created_at?: string;
  updated_at?: string;
  [key: string]: unknown;
}

export interface GatewayInfo {
  id: string;
  name: string;
  methods?: string[];
  currencies?: string[];
  [key: string]: unknown;
}

export interface UpsertGatewayData {
  gateway: string;
  enabled?: boolean;
  config?: Record<string, unknown>;
  credentials?: Record<string, unknown>;
  [key: string]: unknown;
}

export interface ApiKey {
  id: string;
  merchant_id?: string;
  name?: string;
  /** Public, non-secret prefix (backend `ApiKeyView.key_prefix`). */
  key_prefix?: string;
  scopes?: string[];
  test_mode?: boolean;
  revoked?: boolean;
  last_used_at?: string | null;
  created_at?: string;
  /** Device presence (Wave 36): revoked | never_connected | online | idle | offline. */
  device_status?: string;
  [key: string]: unknown;
}

/** Returned once, at creation time — `key` is the full secret. */
export interface ApiKeyCreated extends ApiKey {
  key: string;
  secret?: string;
}

export interface CreateApiKeyData {
  merchant_id: string;
  name?: string;
  scopes?: string[];
  [key: string]: unknown;
}

export interface RefundData {
  amount_minor?: number;
  reason?: string;
  [key: string]: unknown;
}

export interface ListTransactionsParams {
  merchant_id?: string;
  status?: string;
  type?: string;
  gateway?: string;
  /** Challenge Wave 2: free-text search (id / customer / trx). */
  q?: string;
  from?: string;
  to?: string;
  limit?: number;
  offset?: number;
  page?: number;
  [key: string]: unknown;
}

/** Loose dashboard / admin statistics shape. */
export interface DashboardStats {
  total_merchants?: number;
  total_users?: number;
  total_transactions?: number;
  total_volume_minor?: number;
  successful_transactions?: number;
  pending_transactions?: number;
  failed_transactions?: number;
  refunded_transactions?: number;
  currency?: string;
  today_volume_minor?: number;
  today_transactions?: number;
  [key: string]: unknown;
}

// ---------------------------------------------------------------------------
// Auth
// ---------------------------------------------------------------------------

export async function login(
  email: string,
  password: string,
  totpCode?: string,
  recoveryCode?: string,
): Promise<AuthResponse> {
  const result = await apiFetch<AuthResponse>('/api/v1/auth/login', {
    method: 'POST',
    auth: false,
    body: jsonBody({ email, password, totp_code: totpCode, recovery_code: recoveryCode }),
  });
  // Store the pair centrally (Wave 25); pages may still call
  // setToken themselves — it writes the same value.
  if (result.token) setToken(result.token);
  if (result.refresh_token) setRefreshToken(result.refresh_token);
  return result;
}

/**
 * Exchange the stored refresh token for a fresh pair (Wave 25).
 * Returns false — and clears the stored pair — when the refresh
 * token is unknown, revoked, or expired.
 */
export async function tryRefresh(): Promise<boolean> {
  const refreshToken = getRefreshToken();
  if (!refreshToken) return false;
  try {
    const result = await apiFetch<AuthResponse>('/api/v1/auth/refresh', {
      method: 'POST',
      auth: false,
      body: jsonBody({ refresh_token: refreshToken }),
    });
    if (result.token) setToken(result.token);
    if (result.refresh_token) setRefreshToken(result.refresh_token);
    return Boolean(result.token);
  } catch {
    clearToken();
    return false;
  }
}

/** Revoke the stored refresh token server-side and clear the pair. */
export async function logout(): Promise<void> {
  const refreshToken = getRefreshToken();
  if (refreshToken) {
    try {
      await apiFetch('/api/v1/auth/logout', {
        method: 'POST',
        auth: false,
        body: jsonBody({ refresh_token: refreshToken }),
      });
    } catch {
      // Server unreachable: local sign-out still proceeds.
    }
  }
  clearToken();
}

export function register(
  name: string,
  email: string,
  password: string,
): Promise<AuthResponse> {
  return apiFetch<AuthResponse>('/api/v1/auth/register', {
    method: 'POST',
    auth: false,
    body: jsonBody({ name, email, password }),
  });
}

export function me(): Promise<User> {
  return apiFetch<User>('/api/v1/auth/me');
}

// Merchant KYC (Wave 33)

export interface KycProfile {
  merchant_id: string;
  business_type?: string;
  trade_license_no?: string | null;
  nid_no?: string;
  address?: string;
  status: string;
  decision_note?: string | null;
  submitted_at?: string;
  decided_at?: string | null;
  [key: string]: unknown;
}

/** Merchant settings incl. checkout branding (Wave 37). */
export interface MerchantSettings {
  merchant_id: string;
  fee_bps?: number | null;
  auto_settle: boolean;
  settle_threshold_minor: number;
  notify_on_payment: boolean;
  notify_on_refund: boolean;
  brand_name?: string | null;
  brand_color?: string | null;
  logo_url?: string | null;
  checkout_message?: string | null;
  /** Payout schedule (Wave 101): manual | daily | weekly | monthly. */
  payout_schedule?: string | null;
  /** Day for weekly (1..=7) or monthly (1..=28) payout schedules. */
  payout_day?: number | null;
  /** Domain whitelist for return/cancel/webhook URLs (v0.0.9). */
  allowed_domains?: string[];
  [key: string]: unknown;
}

/** One day of merchant analytics (Wave 41). */
export interface AnalyticsDay {
  date: string;
  count: number;
  completed: number;
  volume_minor: number;
}

export interface MerchantAnalytics {
  days: number;
  daily: AnalyticsDay[];
  total_volume_minor: number;
  total_completed: number;
}

export function getMerchantAnalytics(
  merchantId: string,
  days = 14,
): Promise<MerchantAnalytics> {
  return apiFetch<MerchantAnalytics>(
    `/api/v1/merchants/${encodeURIComponent(merchantId)}/analytics?days=${days}`,
  );
}

export function getMerchantSettings(merchantId: string): Promise<MerchantSettings> {
  return apiFetch<MerchantSettings>(
    `/api/v1/merchants/${encodeURIComponent(merchantId)}/settings`,
  );
}

export function updateMerchantSettings(
  settings: MerchantSettings,
): Promise<MerchantSettings> {
  return apiFetch<MerchantSettings>(
    `/api/v1/merchants/${encodeURIComponent(settings.merchant_id)}/settings`,
    { method: 'PUT', body: JSON.stringify(settings) },
  );
}

export function getKyc(merchantId: string): Promise<KycProfile> {
  return apiFetch<KycProfile>(`/api/v1/merchants/${encodeURIComponent(merchantId)}/kyc`);
}

export function submitKyc(
  merchantId: string,
  data: { business_type: string; trade_license_no?: string; nid_no: string; address: string },
): Promise<KycProfile> {
  return apiFetch<KycProfile>(`/api/v1/merchants/${encodeURIComponent(merchantId)}/kyc`, {
    method: 'PUT',
    body: jsonBody(data),
  });
}

export function listPendingKyc(): Promise<KycProfile[]> {
  return apiFetch<KycProfile[]>('/api/v1/admin/kyc/pending');
}

export function decideKyc(
  merchantId: string,
  decision: 'verified' | 'rejected',
  note?: string,
): Promise<KycProfile> {
  return apiFetch<KycProfile>(
    `/api/v1/admin/merchants/${encodeURIComponent(merchantId)}/kyc/decision`,
    { method: 'POST', body: jsonBody({ decision, note }) },
  );
}

// Two-factor authentication (Wave 26)

/** Start TOTP setup: returns the one-time secret + otpauth URI. */
export function totpSetup(): Promise<{ secret: string; otpauth_uri: string; enabled: boolean }> {
  return apiFetch('/api/v1/auth/2fa/setup', { method: 'POST', body: jsonBody({}) });
}

/** Enable TOTP by proving possession with a current code.
 * Returns the one-time recovery codes (shown once, v0.0.9 Wave B). */
export function totpEnable(
  code: string,
): Promise<{ enabled: boolean; recovery_codes?: string[] }> {
  return apiFetch('/api/v1/auth/2fa/enable', { method: 'POST', body: jsonBody({ code }) });
}

/** Disable TOTP with a current code; clears the server-side secret. */
export function totpDisable(code: string): Promise<{ enabled: boolean }> {
  return apiFetch('/api/v1/auth/2fa/disable', { method: 'POST', body: jsonBody({ code }) });
}

// ---------------------------------------------------------------------------
// Merchants
// ---------------------------------------------------------------------------

export function listMerchants(): Promise<Merchant[]> {
  return apiFetch<Merchant[]>('/api/v1/merchants');
}

export function createMerchant(data: CreateMerchantData): Promise<Merchant> {
  return apiFetch<Merchant>('/api/v1/merchants', {
    method: 'POST',
    body: jsonBody(data),
  });
}

/** Register or clear (null) the merchant's custom domain (PUT). */
export function setCustomDomain(
  merchantId: string,
  customDomain: string | null,
): Promise<Merchant> {
  return apiFetch<Merchant>(
    `/api/v1/merchants/${encodeURIComponent(merchantId)}/custom-domain`,
    { method: 'PUT', body: jsonBody({ custom_domain: customDomain }) },
  );
}

export function merchantBalance(id: string): Promise<MerchantBalance> {
  return apiFetch<MerchantBalance>(
    `/api/v1/merchants/${encodeURIComponent(id)}/balance`,
  );
}

// ---------------------------------------------------------------------------
// Payments / checkout
// ---------------------------------------------------------------------------

export function listPayments(merchantId?: string): Promise<Transaction[]> {
  const qs = queryString({ merchant_id: merchantId });
  return apiFetch<Transaction[]>(`/api/v1/payments${qs}`);
}

export function createPayment(data: CreatePaymentData): Promise<Transaction> {
  return apiFetch<Transaction>('/api/v1/payments', {
    method: 'POST',
    body: jsonBody(data),
  });
}

export function checkoutDetails(
  id: string,
  asset?: string,
): Promise<CheckoutDetails> {
  const query = asset ? `?asset=${encodeURIComponent(asset)}` : '';
  return apiFetch<CheckoutDetails>(
    `/api/v1/checkout/${encodeURIComponent(id)}${query}`,
    { auth: false },
  );
}

export function submitCheckout(
  id: string,
  data: SubmitCheckoutData,
): Promise<Transaction> {
  return apiFetch<Transaction>(
    `/api/v1/checkout/${encodeURIComponent(id)}/submit`,
    {
      method: 'POST',
      auth: false,
      body: jsonBody(data),
    },
  );
}

/** Attach a payment-proof file reference to a checkout
 *  (Challenge Wave 4). Same payload shape as dispute evidence
 *  files: `{name, url}` — an HTTPS link to a hosted slip /
 *  screenshot; the platform stores the reference, not the bytes.
 *  Public, like the other checkout calls; the transaction must
 *  still be pending or processing. */
/** Cancel a pending/processing checkout (v0.0.9 Wave A). */
export function cancelCheckout(
  id: string,
): Promise<{ status: string; cancel_redirect_url?: string | null }> {
  return apiFetch(`/api/v1/checkout/${encodeURIComponent(id)}/cancel`, {
    method: 'POST',
    auth: false,
    body: jsonBody({}),
  });
}

export function submitProof(
  id: string,
  data: { name: string; url: string },
): Promise<unknown> {
  return apiFetch<unknown>(
    `/api/v1/checkout/${encodeURIComponent(id)}/proof`,
    {
      method: 'POST',
      auth: false,
      body: jsonBody(data),
    },
  );
}

// ---------------------------------------------------------------------------
// Payment links
// ---------------------------------------------------------------------------

export function listLinks(merchantId?: string): Promise<PaymentLink[]> {
  const qs = queryString({ merchant_id: merchantId });
  return apiFetch<PaymentLink[]>(`/api/v1/payment-links${qs}`);
}

export function createLink(data: CreateLinkData): Promise<PaymentLink> {
  return apiFetch<PaymentLink>('/api/v1/payment-links', {
    method: 'POST',
    body: jsonBody(data),
  });
}

/** Deactivate a payment link (Challenge Wave 2). The record is
 *  kept; the public pay page stops working immediately. */
export function deactivateLink(id: string): Promise<PaymentLink> {
  return apiFetch<PaymentLink>(
    `/api/v1/payment-links/${encodeURIComponent(id)}/deactivate`,
    { method: 'POST', body: jsonBody({}) },
  );
}

/**
 * Authenticated binary download (Challenge Wave 2): fetch `path`
 * with the stored Bearer token and return the response as a Blob.
 * Used for the QR SVG, invoice PDFs and the transactions CSV —
 * none of which a plain `<a href>` could fetch with auth.
 */
export async function apiDownload(path: string): Promise<Blob> {
  const token = getToken();
  const url = path.startsWith('http')
    ? path
    : `${API_URL}${path.startsWith('/') ? '' : '/'}${path}`;
  const response = await fetch(url, {
    headers: token ? { Authorization: `Bearer ${token}` } : {},
  });
  if (!response.ok) {
    throw new Error(`Download failed with status ${response.status}`);
  }
  return response.blob();
}

/** Save a Blob as a file download in the browser. */
export function downloadBlob(blob: Blob, filename: string): void {
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement('a');
  anchor.href = url;
  anchor.download = filename;
  document.body.appendChild(anchor);
  anchor.click();
  anchor.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 5000);
}

/** Change the signed-in user's password (Challenge Wave 2). The
 *  stored refresh token is sent as `keep_refresh_token` so this
 *  session survives while all other sessions are revoked. */
export function changePassword(
  currentPassword: string,
  newPassword: string,
): Promise<{ ok: boolean; other_sessions_revoked: number }> {
  return apiFetch('/api/v1/auth/change-password', {
    method: 'POST',
    body: jsonBody({
      current_password: currentPassword,
      new_password: newPassword,
      keep_refresh_token: getRefreshToken(),
    }),
  });
}

/** Test a configured gateway's connection (Challenge Wave 2;
 *  backend endpoint from Wave 108). Resolves with the provider's
 *  detail message; rejects with the server's error when the check
 *  fails or the gateway is not configured. */
export function testGatewayConnection(
  provider: string,
  merchantId: string,
): Promise<{ ok: boolean; provider: string; detail: string }> {
  return apiFetch(`/api/v1/gateways/${encodeURIComponent(provider)}/test`, {
    method: 'POST',
    body: jsonBody({ merchant_id: merchantId }),
  });
}

// ---------------------------------------------------------------------------
// Customers & reports (Challenge Wave 2)
// ---------------------------------------------------------------------------

export interface CustomerSummary {
  identity: string;
  identity_kind: string;
  email?: string | null;
  phone?: string | null;
  transaction_count: number;
  completed_count: number;
  completed_minor_by_currency: Record<string, number>;
  last_seen: string;
  [key: string]: unknown;
}

export function listCustomers(
  merchantId?: string,
): Promise<{ customers: CustomerSummary[]; total_customers: number }> {
  const qs = queryString({ merchant_id: merchantId });
  return apiFetch(`/api/v1/customers${qs}`);
}

export interface ReportDay {
  date: string;
  count: number;
  completed: number;
  volume_minor: number;
}

export interface ReportSummary {
  days: number;
  totals: {
    total_transactions: number;
    completed_transactions: number;
    pending_transactions: number;
    failed_transactions: number;
    gross_volume_minor: number;
    refunded_minor: number;
    success_rate_bps: number;
    currency: string;
    [key: string]: unknown;
  };
  by_status: { status: string; count: number }[];
  by_gateway: {
    gateway: string;
    count: number;
    completed: number;
    volume_minor: number;
  }[];
  daily: ReportDay[];
  [key: string]: unknown;
}

export function getReportSummary(
  merchantId?: string,
  days = 30,
): Promise<ReportSummary> {
  const qs = queryString({ merchant_id: merchantId, days });
  return apiFetch<ReportSummary>(`/api/v1/reports/summary${qs}`);
}

export function publicLink(slug: string): Promise<PaymentLink> {
  return apiFetch<PaymentLink>(
    `/api/v1/payment-links/public/${encodeURIComponent(slug)}`,
    { auth: false },
  );
}

export function payLink(slug: string, data: PayLinkData): Promise<Transaction> {
  return apiFetch<Transaction>(
    `/api/v1/payment-links/public/${encodeURIComponent(slug)}/pay`,
    {
      method: 'POST',
      auth: false,
      body: jsonBody(data),
    },
  );
}

// ---------------------------------------------------------------------------
// Invoices
// ---------------------------------------------------------------------------

export function listInvoices(merchantId?: string): Promise<Invoice[]> {
  const qs = queryString({ merchant_id: merchantId });
  return apiFetch<Invoice[]>(`/api/v1/invoices${qs}`);
}

export function createInvoice(data: CreateInvoiceData): Promise<Invoice> {
  return apiFetch<Invoice>('/api/v1/invoices', {
    method: 'POST',
    body: jsonBody(data),
  });
}

export function sendInvoice(id: string): Promise<Invoice> {
  return apiFetch<Invoice>(
    `/api/v1/invoices/${encodeURIComponent(id)}/send`,
    { method: 'POST', body: jsonBody({}) },
  );
}

// ---------------------------------------------------------------------------
// Transactions
// ---------------------------------------------------------------------------

export function listTransactions(
  params: ListTransactionsParams = {},
): Promise<Transaction[]> {
  const qs = queryString(params);
  return apiFetch<Transaction[]>(`/api/v1/transactions${qs}`);
}

export function refund(txId: string, data: RefundData = {}): Promise<Transaction> {
  return apiFetch<Transaction>(
    `/api/v1/transactions/${encodeURIComponent(txId)}/refunds`,
    { method: 'POST', body: jsonBody(data) },
  );
}

// ---------------------------------------------------------------------------
// Gateways
// ---------------------------------------------------------------------------

export function listGateways(): Promise<GatewayInfo[]> {
  return apiFetch<GatewayInfo[]>('/api/v1/gateways', { auth: false });
}

/** One gateway's latest SMS-parsed balance (Challenge Wave 5). */
export interface SmsLastBalance {
  balance_minor: number;
  received_at: string;
}

/** `GET /api/v1/sms/recent` response shape (Challenge Wave 5). */
export interface RecentSms {
  items: unknown[];
  last_balance_by_gateway: Record<string, SmsLastBalance>;
}

/**
 * The caller's recent SMS log + last parsed balance per gateway.
 * Used by the dashboard gateways page to show "Last balance from
 * SMS" on each gateway card.
 */
export function recentSms(): Promise<RecentSms> {
  return apiFetch<RecentSms>('/api/v1/sms/recent');
}

export function merchantGateways(
  merchantId: string,
): Promise<GatewayConfigView[]> {
  return apiFetch<GatewayConfigView[]>(
    `/api/v1/merchants/${encodeURIComponent(merchantId)}/gateways`,
  );
}

export function upsertGateway(
  merchantId: string,
  data: UpsertGatewayData,
): Promise<GatewayConfigView> {
  return apiFetch<GatewayConfigView>(
    `/api/v1/merchants/${encodeURIComponent(merchantId)}/gateways`,
    { method: 'PUT', body: jsonBody(data) },
  );
}

// ---------------------------------------------------------------------------
// API keys
// ---------------------------------------------------------------------------

// Backend contract (crates/api/src/handlers/api_keys.rs): keys live
// under /api/v1/api-keys — list takes ?merchant_id=, create takes
// {merchant_id, name, scopes} in the body. (Wave D fix: these helpers
// previously pointed at a non-existent /merchants/:id/api-keys route.)
export function listApiKeys(merchantId: string): Promise<ApiKey[]> {
  return apiFetch<ApiKey[]>(
    `/api/v1/api-keys?merchant_id=${encodeURIComponent(merchantId)}`,
  );
}

export function createApiKey(data: CreateApiKeyData): Promise<ApiKeyCreated> {
  return apiFetch<ApiKeyCreated>('/api/v1/api-keys', {
    method: 'POST',
    body: jsonBody(data),
  });
}

export function revokeApiKey(id: string): Promise<void> {
  return apiFetch<void>(`/api/v1/api-keys/${encodeURIComponent(id)}/revoke`, {
    method: 'POST',
  });
}

// ---------------------------------------------------------------------------
// Admin
// ---------------------------------------------------------------------------

export function adminStats(): Promise<DashboardStats> {
  return apiFetch<DashboardStats>('/api/v1/admin/stats');
}

/** One audit-log entry, mirroring the domain `AuditEntry` shape. */
export interface AuditEntry {
  id: string;
  actor_user_id: string | null;
  merchant_id: string | null;
  action: string;
  entity_type: string;
  entity_id: string | null;
  ip_address: string | null;
  user_agent: string | null;
  details: unknown;
  created_at: string;
}

export interface ListAuditParams {
  limit?: number;
  action?: string;
  entity_type?: string;
  actor_user_id?: string;
  page?: number;
  per_page?: number;
}

/** Admin audit log (Wave 13): newest first, filterable + pageable. */
export function listAudit(params: ListAuditParams = {}): Promise<AuditEntry[]> {
  const qs = queryString(params);
  return apiFetch<AuditEntry[]>(`/api/v1/admin/audit${qs}`);
}

// ---------------------------------------------------------------------------
// Formatting helpers
// ---------------------------------------------------------------------------

/**
 * Format an amount given in minor units (e.g. poisha / cents) as a
 * human-readable string with a currency code, thousands separators,
 * and exactly two decimal places.
 *
 * @example formatMoney(123456, 'BDT') // "BDT 1,234.56"
 */
export function formatMoney(amountMinor: number, currency: string): string {
  const value = (Number(amountMinor) || 0) / 100;
  const formatted = value.toLocaleString('en-US', {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  });
  const code = (currency ?? '').trim().toUpperCase();
  return code ? `${code} ${formatted}` : formatted;
}

/** Password reset (Wave 166; backend Wave 88). The request always
 *  resolves identically whether or not the account exists. */
export function passwordResetRequest(email: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>('/api/v1/auth/password-reset/request', {
    method: 'POST',
    auth: false,
    body: jsonBody({ email }),
  });
}

export function passwordResetConfirm(token: string, newPassword: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>('/api/v1/auth/password-reset/confirm', {
    method: 'POST',
    auth: false,
    body: jsonBody({ token, new_password: newPassword }),
  });
}
