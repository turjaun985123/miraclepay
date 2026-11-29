/** Type definitions for @miraclepay/sdk 0.0.1. */

export class MiraclePayError extends Error {
  status: number;
  body: unknown;
  /** Stable error code from the API error envelope (Wave 45). */
  code?: string;
  constructor(status: number, message: string, body?: unknown);
}

export interface ClientOptions {
  baseUrl: string;
  token?: string;
  apiKey?: string;
  fetch?: typeof fetch;
}

export interface Money {
  amount_minor: number;
  currency: string;
}

export interface CreatePaymentInput {
  merchant_id: string;
  gateway: string;
  amount_minor: number;
  currency?: string;
  customer_email?: string;
  customer_phone?: string;
}

/** Input for POST /api/v1/charges (Challenge Wave 6). */
export interface CreateChargeInput {
  merchant_id: string;
  gateway: string;
  amount_minor: number;
  currency?: string;
  customer_email?: string;
  customer_phone?: string;
  reference?: string;
}

/** A charge as returned by the charges façade (Challenge Wave 6). */
export interface Charge {
  id: string;
  status: string;
  /** Hosted checkout path for this charge, e.g. "/checkout/<id>". */
  checkout_url: string;
  amount_minor: number;
  currency: string;
  gateway: string;
  merchant_id: string;
  reference: string | null;
  provider_trx_id: string | null;
  created_at: string;
}

/** Input for POST /api/v1/charges/:id/refund. */
export interface RefundChargeInput {
  amount_minor?: number;
  reason?: string;
}

/** A refund record as returned by the refund endpoints. */
export interface Refund {
  id: string;
  transaction_id: string;
  merchant_id: string;
  amount: Money;
  status: string;
  reason: string | null;
  provider_refund_id: string | null;
  created_at: string;
  /** Present when the refund must be settled manually. */
  note?: string;
}

export class MiraclePayClient {
  constructor(options: ClientOptions);
  baseUrl: string;
  token: string | null;
  apiKey: string | null;

  request(method: string, path: string, body?: object): Promise<any>;

  health(): Promise<any>;
  openApiSpec(): Promise<any>;
  login(email: string, password: string): Promise<any>;
  me(): Promise<any>;

  createPayment(input: CreatePaymentInput): Promise<any>;
  listPayments(): Promise<any[]>;
  getPayment(id: string): Promise<any>;

  createCharge(input: CreateChargeInput): Promise<Charge>;
  getCharge(id: string): Promise<Charge>;
  refundCharge(id: string, input?: RefundChargeInput): Promise<Refund>;

  listTransactions(query?: Record<string, string | number>): Promise<any[]>;
  createRefund(transactionId: string, input: { amount_minor?: number }): Promise<any>;
  settleRefund(refundId: string, outcome: 'succeeded' | 'failed'): Promise<any>;

  createPaymentLink(input: Record<string, unknown>): Promise<any>;
  listPaymentLinks(query?: Record<string, string | number>): Promise<any[]>;

  createInvoice(input: Record<string, unknown>): Promise<any>;
  getInvoice(id: string): Promise<any>;
  invoicePdfUrl(id: string): string;

  listSettlements(query?: Record<string, string | number>): Promise<any[]>;

  // v0.0.2 additions
  requestPasswordReset(email: string): Promise<any>;
  confirmPasswordReset(token: string, newPassword: string): Promise<any>;
  listSessions(): Promise<any>;
  revokeSession(id: string): Promise<any>;
  onboarding(merchantId: string): Promise<any>;
  search(merchantId: string, q: string): Promise<any>;
  verifyTransaction(id: string): Promise<any>;
  paymentLinkStats(id: string): Promise<any>;
  transactionsCsvUrl(merchantId: string): string;
  receiptPdfUrl(transactionId: string): string;
  testGateway(provider: string, merchantId: string): Promise<any>;
  listPlugins(): Promise<any>;
  invokePlugin(id: string, operation: string, args?: Record<string, unknown>): Promise<any>;
}

export default MiraclePayClient;
