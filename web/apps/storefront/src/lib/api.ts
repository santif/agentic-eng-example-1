import {
  createHttpClient,
  isProblemError,
  normalizeProblemPayload,
  type HttpClientConfig,
  type StructuredProblem,
} from '@kit/http';

import {
  formatEuroCents,
  formatPlacementViolationMessage,
  type CatalogueSortOrder,
  type CustomerOrderSortOrder,
  type LineRefundReason,
  type OrderStageValue,
  type SellingMethod,
  type WireQuantity,
} from './pricing.js';

export type PortalProblemUiKind =
  | 'domain-refusal'
  | 'csrf-resynced'
  | 'session-expired'
  | 'payment-declined'
  | 'payment-processing';

export interface PortalUiProblem extends StructuredProblem {
  readonly uiKind?: PortalProblemUiKind;
}

export interface BffSessionResponse {
  readonly authenticated: boolean;
  readonly sub: string;
  readonly role: string;
  readonly email?: string | null;
  readonly csrf_token: string;
  readonly expires_at: string;
}

export interface OfferedProductItem {
  readonly code: string;
  readonly name: string;
  readonly selling_method: SellingMethod;
  readonly price_cents: number;
}

export interface OfferedCatalogueResponse {
  readonly products: ReadonlyArray<OfferedProductItem>;
  readonly next_cursor: string | null;
}

export interface BrowseCatalogueQueryParams {
  readonly q?: string;
  readonly selling_method?: SellingMethod;
  readonly sort?: CatalogueSortOrder;
  readonly limit?: number;
  readonly cursor?: string;
}

export interface DeliveryAddressWire {
  readonly recipient_name: string;
  readonly street_and_number: string;
  readonly city: string;
  readonly postcode: string;
}

export interface PlaceOrderLineWire {
  readonly product_code: string;
  readonly requested_quantity: WireQuantity;
}

export interface PlaceOrderRequestWire {
  readonly delivery_date: string;
  readonly delivery_address: DeliveryAddressWire;
  readonly delivery_note?: string | null;
  readonly lines: ReadonlyArray<PlaceOrderLineWire>;
}

export interface PlacedOrderLineResponse {
  readonly product_code: string;
  readonly product_name: string;
  readonly requested_quantity: WireQuantity;
  readonly agreed_price_cents: number;
  readonly estimated_amount_cents: number;
}

export interface PlacedOrderResponse {
  readonly order_number: string;
  readonly delivery_note?: string;
  readonly lines: ReadonlyArray<PlacedOrderLineResponse>;
  readonly delivery_fee_cents: number;
  readonly estimated_total_cents: number;
  readonly maximum_total_cents: number;
  readonly order_cut_off: string;
}

export interface PaymentAttemptRequestWire {
  readonly payment_method: string;
}

export interface AttemptStatusResponse {
  readonly order_number: string;
  readonly attempt_status: 'processing' | 'authorized' | 'declined';
  readonly authorized_cents?: number;
  readonly decline_reason?: string;
}

export interface CustomerOrderSummaryItem {
  readonly order_number: string;
  readonly stage: OrderStageValue;
  readonly placed_at: string;
  readonly delivery_date: string;
  readonly order_cut_off: string;
  readonly line_count: number;
  readonly delivery_fee_cents: number;
  readonly estimated_total_cents: number;
  readonly maximum_total_cents: number;
  readonly final_total_cents?: number;
  readonly payment_status: 'open' | 'authorized' | 'captured' | 'voided' | 'closed-at-zero';
  readonly cancellable: boolean;
}

export interface CustomerOrderListResponse {
  readonly orders: ReadonlyArray<CustomerOrderSummaryItem>;
  readonly next_cursor: string | null;
}

export interface ListCustomerOrdersQueryParams {
  readonly q?: string;
  readonly stage?: OrderStageValue;
  readonly sort?: CustomerOrderSortOrder;
  readonly limit?: number;
  readonly cursor?: string;
}

export interface OrderViewLineResponse {
  readonly product_code: string;
  readonly product_name: string;
  readonly requested_quantity: WireQuantity;
  readonly agreed_price_cents: number;
  readonly estimated_amount_cents: number;
  readonly picked_quantity?: WireQuantity;
  readonly final_amount_cents?: number;
}

export interface OrderViewTotalsResponse {
  readonly delivery_fee_cents: number;
  readonly estimated_total_cents: number;
  readonly maximum_total_cents: number;
  readonly final_total_cents?: number;
}

export interface OrderViewPaymentResponse {
  readonly status: 'open' | 'authorized' | 'captured' | 'voided' | 'closed-at-zero';
  readonly latest_decline_reason?: string;
  readonly authorized_cents?: number;
  readonly captured_cents?: number;
  readonly released_cents?: number;
  readonly refunded_cents: number;
}

export interface OrderViewShipmentResponse {
  readonly carrier_id: string;
  readonly tracking_number: string;
  readonly outcome?: 'delivered' | 'failed';
  readonly delivered_at?: string;
  readonly failure_reason?: 'recipient-absent' | 'parcel-damaged' | 'parcel-lost';
}

export interface RefundResponse {
  readonly reference: string;
  readonly amount_cents: number;
  readonly cause: 'delivery-refund' | 'line-refund';
  readonly product_code?: string;
  readonly reason?: LineRefundReason;
  readonly stage: 'granted' | 'paid';
}

export interface HistoryEntryResponse {
  readonly event: string;
  readonly occurred_at: string;
}

export interface OrderViewResponse {
  readonly order_number: string;
  readonly stage: OrderStageValue;
  readonly cancellation_reason?:
    | 'customer-request'
    | 'payment-lapsed'
    | 'shipment-unfulfillable';
  readonly delivery_date: string;
  readonly delivery_address: DeliveryAddressWire;
  readonly delivery_note?: string;
  readonly order_cut_off: string;
  readonly can_be_cancelled: boolean;
  readonly lines: ReadonlyArray<OrderViewLineResponse>;
  readonly totals: OrderViewTotalsResponse;
  readonly payment: OrderViewPaymentResponse;
  readonly shipment?: OrderViewShipmentResponse;
  readonly refunds: ReadonlyArray<RefundResponse>;
  readonly history: ReadonlyArray<HistoryEntryResponse>;
  readonly latest_event_at?: string;
}

export interface CancellationResponse {
  readonly order_number: string;
  readonly cancellation_reason: 'customer-request' | 'payment-lapsed' | 'shipment-unfulfillable';
  readonly charged_cents: number;
}

export interface LineRefundRequestWire {
  readonly product_code: string;
  readonly reason: LineRefundReason;
}

export interface StorefrontApiClient {
  getCsrfToken(): string | null;
  setCsrfToken(token: string | null): void;
  getBffSession(): Promise<BffSessionResponse>;
  exchangeDevBffSession(token: string): Promise<BffSessionResponse>;
  deleteBffSession(): Promise<void>;
  browseCatalogue(params?: BrowseCatalogueQueryParams): Promise<OfferedCatalogueResponse>;
  placeOrder(
    payload: PlaceOrderRequestWire,
    idempotencyKey: string,
  ): Promise<PlacedOrderResponse>;
  payForOrder(
    orderNumber: string,
    payload: PaymentAttemptRequestWire,
    idempotencyKey: string,
  ): Promise<AttemptStatusResponse>;
  listCustomerOrders(params?: ListCustomerOrdersQueryParams): Promise<CustomerOrderListResponse>;
  trackOrder(orderNumber: string): Promise<OrderViewResponse>;
  cancelOrder(orderNumber: string, idempotencyKey: string): Promise<CancellationResponse>;
  requestLineRefund(
    orderNumber: string,
    payload: LineRefundRequestWire,
    idempotencyKey: string,
  ): Promise<RefundResponse>;
}

const CUSTOMER_ROLE = 'customer';

function ensureCustomerRole(session: BffSessionResponse): BffSessionResponse {
  if (!session.authenticated || session.role !== CUSTOMER_ROLE) {
    throw normalizeProblemPayload(403, {
      code: 'not-authorised',
      title: 'Customer role required',
      detail: `Active credential carries role "${session.role}", which cannot access the customer storefront.`,
    });
  }
  return session;
}

export function isCsrfRejectionProblem(problem: StructuredProblem): boolean {
  return problem.status === 403 && problem.code === 'csrf-rejected';
}

export function isTransientHttpStatus(status: number): boolean {
  return status === 429 || status >= 500 || status === 0;
}

export function isRetryableMutationProblem(problem: PortalUiProblem): boolean {
  if (problem.uiKind === 'csrf-resynced') {
    return true;
  }
  if (problem.uiKind === 'payment-processing') {
    return true;
  }
  if (problem.code === 'payment-pending') {
    return true;
  }
  return isTransientHttpStatus(problem.status);
}

export function toStructuredProblem(err: unknown): StructuredProblem {
  const base = isProblemError(err)
    ? err.problem
    : typeof err === 'object' &&
        err !== null &&
        'code' in err &&
        'title' in err &&
        'status' in err &&
        typeof (err as StructuredProblem).code === 'string'
      ? (err as StructuredProblem)
      : normalizeProblemPayload(0, {
          code: 'network-unavailable',
          title: 'Network request failed',
          detail: err instanceof Error ? err.message : 'Unable to reach storefront gateway.',
        });

  if (base.code === 'not-authorised') {
    return {
      ...base,
      title: 'Customer role required',
      detail:
        base.detail ??
        'This account is not authorised for the customer storefront. Sign in with a customer credential.',
    };
  }

  if (base.code === 'below-minimum-order-value') {
    const est =
      typeof base.raw.estimated_merchandise_total_cents === 'number'
        ? base.raw.estimated_merchandise_total_cents
        : null;
    const min =
      typeof base.raw.minimum_cents === 'number' ? base.raw.minimum_cents : 1_500;
    return {
      ...base,
      title: 'Order below minimum merchandise value',
      detail:
        est !== null
          ? `Estimated merchandise total is ${formatEuroCents(est)}, which is below the required ${formatEuroCents(min)} minimum before delivery fee.`
          : `Estimated merchandise total must be at least ${formatEuroCents(min)} before delivery fee.`,
    };
  }

  if (base.code === 'order-request-invalid') {
    return {
      ...base,
      title: 'Order details require attention',
      detail: 'Correct the highlighted basket or delivery fields below and place the order again.',
      items: base.items.map((item) => ({
        ...item,
        message: formatPlacementViolationMessage(item),
      })),
    };
  }

  if (base.code === 'order-cut-off-reached') {
    const cutOff =
      typeof base.raw.order_cut_off === 'string' ? base.raw.order_cut_off : null;
    return {
      ...base,
      title: 'Order cut-off reached',
      detail: cutOff
        ? `Payment authorization is closed and pre-cut-off order changes are unavailable because the order cut-off (${cutOff}) has already passed.`
        : 'Payment authorization is closed and pre-cut-off order changes are unavailable because the order cut-off has already passed.',
    };
  }

  if (base.code === 'order-stage-too-late') {
    const stage =
      typeof base.raw.order_stage === 'string' ? base.raw.order_stage : null;
    return {
      ...base,
      title: 'Order can no longer be cancelled',
      detail: stage
        ? `Order is already in stage "${stage}" and can no longer be cancelled.`
        : 'Order has progressed past confirmation and can no longer be cancelled.',
    };
  }

  if (base.code === 'payment-method-blank') {
    return {
      ...base,
      title: 'Payment method required',
      detail: 'Provide a non-blank payment method identifier before authorizing payment.',
    };
  }

  if (base.code === 'payment-pending') {
    return {
      ...base,
      title: 'Payment record is still initializing',
      detail:
        'Billing is still registering your newly placed order. Retry safely using the same payment authorization request.',
    };
  }

  if (base.code === 'payment-closed-to-attempts') {
    const paymentStage =
      typeof base.raw.payment_stage === 'string' ? base.raw.payment_stage : null;
    return {
      ...base,
      title: 'Payment authorization is closed',
      detail: paymentStage
        ? `Payment authorization is closed because payment is already in stage "${paymentStage}" and does not accept further authorization attempts.`
        : 'Payment authorization is closed and does not accept further authorization attempts.',
    };
  }

  if (base.code === 'earlier-attempt-awaiting-reply') {
    return {
      ...base,
      title: 'Earlier payment attempt still in progress',
      detail:
        'An earlier authorization attempt for this order is still awaiting a reply from the payment provider.',
    };
  }

  if (base.code === 'order-not-found') {
    return {
      ...base,
      title: 'Order not found',
      detail:
        'No order matching this order number exists under your customer account.',
    };
  }

  if (base.code === 'order-not-delivered') {
    const stage =
      typeof base.raw.order_stage === 'string' ? base.raw.order_stage : null;
    return {
      ...base,
      title: 'Order has not been delivered yet',
      detail: stage
        ? `Partial line refunds are only available on delivered orders (current stage: "${stage}").`
        : 'Partial line refunds are only available after delivery.',
    };
  }

  if (base.code === 'outside-refund-window') {
    const windowObj =
      typeof base.raw.window === 'object' && base.raw.window !== null
        ? (base.raw.window as Record<string, unknown>)
        : null;
    const fromTs = typeof windowObj?.from === 'string' ? windowObj.from : null;
    const toTs = typeof windowObj?.to === 'string' ? windowObj.to : null;
    return {
      ...base,
      title: 'Refund window closed',
      detail:
        fromTs && toTs
          ? `Line refunds for this delivery were only open within the 48-hour post-delivery window from ${fromTs} to ${toTs}.`
          : 'The 48-hour post-delivery line refund window for this order has closed.',
    };
  }

  if (base.code === 'nothing-charged') {
    return {
      ...base,
      title: 'Nothing was charged for this line',
      detail: 'Lines with a €0.00 finalized amount cannot be refunded.',
    };
  }

  if (base.code === 'line-already-refunded') {
    return {
      ...base,
      title: 'Line already refunded',
      detail: 'A partial line refund has already been granted for this order line.',
    };
  }

  if (base.code === 'product-not-on-order') {
    return {
      ...base,
      title: 'Product is not on this order',
      detail: 'Select a product line belonging to this delivered order.',
    };
  }

  if (base.code === 'refund-reason-unknown') {
    return {
      ...base,
      title: 'Select a valid refund reason',
      detail: 'Choose Damaged item, Poor quality, or Wrong product.',
    };
  }

  if (base.code === 'request-identifier-conflict') {
    return {
      ...base,
      title: 'Conflicting duplicate request key',
      detail:
        'This request key was already used with different parameters. Submit again to generate a fresh request key.',
    };
  }

  if (base.code === 'ordering-unavailable' || base.code === 'billing-unavailable') {
    return {
      ...base,
      title: 'Storefront service temporarily unavailable',
      detail:
        'An upstream storefront service is temporarily unreachable. Your basket and form inputs are preserved; retry shortly.',
    };
  }

  return base;
}

export function createStorefrontApiClient(
  config: Omit<HttpClientConfig, 'getCsrfToken'> = {},
): StorefrontApiClient {
  let csrfToken: string | null = null;

  const http = createHttpClient({
    ...config,
    credentials: config.credentials ?? 'same-origin',
    getCsrfToken: () => csrfToken,
  });

  return {
    getCsrfToken() {
      return csrfToken;
    },
    setCsrfToken(token: string | null) {
      csrfToken = token;
    },
    async getBffSession() {
      const raw = await http.get<BffSessionResponse>('/auth/session');
      const verified = ensureCustomerRole(raw);
      csrfToken = verified.csrf_token;
      return verified;
    },
    async exchangeDevBffSession(token: string) {
      const raw = await http.post<BffSessionResponse>('/auth/session', { token });
      const verified = ensureCustomerRole(raw);
      csrfToken = verified.csrf_token;
      return verified;
    },
    async deleteBffSession() {
      await http.delete<void>('/auth/session');
      csrfToken = null;
    },
    browseCatalogue(params: BrowseCatalogueQueryParams = {}) {
      return http.get<OfferedCatalogueResponse>('/api/ordering/catalogue', {
        query: {
          q: params.q && params.q.trim().length > 0 ? params.q.trim() : undefined,
          selling_method: params.selling_method,
          sort: params.sort,
          limit: params.limit,
          cursor: params.cursor,
        },
      });
    },
    placeOrder(payload: PlaceOrderRequestWire, idempotencyKey: string) {
      return http.post<PlacedOrderResponse>('/api/ordering/orders', payload, {
        idempotencyKey,
      });
    },
    payForOrder(orderNumber: string, payload: PaymentAttemptRequestWire, idempotencyKey: string) {
      const encodedOrder = encodeURIComponent(orderNumber);
      return http.post<AttemptStatusResponse>(
        `/api/billing/payments/${encodedOrder}/attempts`,
        payload,
        { idempotencyKey },
      );
    },
    listCustomerOrders(params: ListCustomerOrdersQueryParams = {}) {
      return http.get<CustomerOrderListResponse>('/api/ordering/orders', {
        query: {
          q: params.q && params.q.trim().length > 0 ? params.q.trim() : undefined,
          stage: params.stage,
          sort: params.sort,
          limit: params.limit,
          cursor: params.cursor,
        },
      });
    },
    trackOrder(orderNumber: string) {
      const encodedOrder = encodeURIComponent(orderNumber);
      return http.get<OrderViewResponse>(`/api/ordering/orders/${encodedOrder}`);
    },
    cancelOrder(orderNumber: string, idempotencyKey: string) {
      const encodedOrder = encodeURIComponent(orderNumber);
      return http.put<CancellationResponse>(
        `/api/ordering/orders/${encodedOrder}/cancellation`,
        undefined,
        { idempotencyKey },
      );
    },
    requestLineRefund(
      orderNumber: string,
      payload: LineRefundRequestWire,
      idempotencyKey: string,
    ) {
      const encodedOrder = encodeURIComponent(orderNumber);
      return http.post<RefundResponse>(
        `/api/ordering/orders/${encodedOrder}/line-refunds`,
        payload,
        { idempotencyKey },
      );
    },
  };
}
