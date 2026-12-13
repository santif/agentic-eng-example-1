import {
  ProblemError,
  createHttpClient,
  isProblemError,
  normalizeProblemPayload,
  type HttpClient,
  type StructuredProblem,
} from '@kit/http';

import {
  formatPickingStageLabel,
  formatPickingViolationMessage,
  type WireQuantity,
} from './quantities.js';

export type PortalActorRole = 'customer' | 'merchandiser' | 'picker' | 'carrier';

export interface BffSessionResponse {
  readonly authenticated: true;
  readonly sub: string;
  readonly role: PortalActorRole;
  readonly email: string | null;
  readonly csrf_token: string;
  readonly expires_at: string;
}

export interface PickingListLineItem {
  readonly product_code: string;
  readonly product_name: string;
  readonly requested_quantity: WireQuantity;
  readonly upper_weight_limit_grams: number | null;
}

export interface PickingListShipmentItem {
  readonly order_number: string;
  readonly delivery_date: string;
  readonly delivery_note?: string;
  readonly lines: ReadonlyArray<PickingListLineItem>;
}

export interface PickingListResponse {
  readonly shipments: ReadonlyArray<PickingListShipmentItem>;
}

export interface PickingResultLinePayload {
  readonly product_code: string;
  readonly picked_quantity: WireQuantity;
}

export interface PickingResultRequest {
  readonly lines: ReadonlyArray<PickingResultLinePayload>;
}

export interface PickingConfirmationResponse {
  readonly order_number: string;
  readonly shipment_stage: 'picked' | 'unfulfillable';
}

export type PortalProblemUiKind = 'default' | 'session-expired' | 'csrf-resynced';

export interface PortalUiProblem extends StructuredProblem {
  readonly uiKind?: PortalProblemUiKind;
}

const REFUSAL_DESCRIPTIONS: Readonly<Record<string, string>> = {
  'not-authenticated':
    'Your session is not authenticated or the supplied credential could not be verified.',
  'not-authorised':
    'This credential does not hold the picker role required for warehouse picking operations.',
  'csrf-rejected': 'Session security token check failed. Refresh your session and try again.',
  'route-not-found': 'The requested gateway route does not exist.',
  'method-not-allowed': 'The HTTP method is not supported on this gateway route.',
  'unsupported-media-type': 'Request payload must be encoded as JSON.',
  'request-unreadable': 'The request payload could not be decoded.',
  'request-identifier-blank': 'A non-empty request identifier is required for mutating commands.',
  'requester-not-identified': 'Authenticated picker identity could not be verified by the service.',
  'request-identifier-conflict':
    'This request identifier was already committed with different picking quantities.',
  'picking-result-unreadable':
    'One or more line entries in the picking result contained a blank product code.',
  'picking-result-invalid':
    'One or more picked quantities violate line coverage or upper picking bounds. Adjust the highlighted lines and resubmit.',
  'picking-conflict':
    'A different picking result has already been recorded for this shipment, so it is no longer awaiting picking.',
  'shipment-not-found': 'No shipment exists for the requested order number.',
  'shipment-cancelled':
    'This shipment was cancelled and is no longer awaiting picking. Return any gathered produce to warehouse stock.',
  'shipment-not-awaiting-picking':
    'This shipment is no longer awaiting picking. Return gathered items to stock if cancelled.',
  'order-cut-off-not-reached':
    'This shipment cannot be picked until its order cut-off time is reached.',
  'rate-limited': 'Too many requests in a short window. Wait briefly before retrying.',
  'shipping-unavailable':
    'Shipping service is temporarily unavailable. Retry safely with the same request key.',
  'upstream-unavailable': 'Shipping upstream service could not be reached. Retry shortly.',
  'upstream-timeout': 'Shipping upstream service timed out before responding.',
  'authentication-unavailable': 'Authentication verification service is temporarily unavailable.',
  'session-unavailable': 'Session store is temporarily unavailable.',
  'rate-limit-unavailable': 'Gateway rate-limiting store is temporarily unavailable.',
};

export function toStructuredProblem(error: unknown): StructuredProblem {
  const base: StructuredProblem = isProblemError(error)
    ? error.problem
    : normalizeProblemPayload(0, {
        code: 'network-error',
        title: 'Network request failed',
        detail:
          error instanceof Error ? error.message : 'Unable to reach the warehouse picking gateway.',
      });

  const enrichedItems = base.items.map((item) => ({
    ...item,
    message: formatPickingViolationMessage(item),
  }));

  let detail = base.detail ?? REFUSAL_DESCRIPTIONS[base.code];
  if (
    base.code === 'shipment-not-awaiting-picking' &&
    typeof base.raw.shipment_stage === 'string'
  ) {
    const stageLabel = formatPickingStageLabel(base.raw.shipment_stage);
    detail =
      base.raw.shipment_stage === 'cancelled'
        ? `This shipment stands in stage "${stageLabel}" and is no longer awaiting picking. Return any gathered produce to warehouse stock.`
        : `This shipment already stands in stage "${stageLabel}" and is no longer awaiting picking.`;
  } else if (
    base.code === 'order-cut-off-not-reached' &&
    typeof base.raw.order_cut_off === 'string'
  ) {
    detail = `Picking opens once order cut-off (${base.raw.order_cut_off}) is reached.`;
  }

  return {
    ...base,
    ...(detail !== undefined ? { detail } : {}),
    items: enrichedItems,
  };
}

export interface PickingApiClient {
  readonly http: HttpClient;
  setCsrfToken(token: string | null): void;
  getCsrfToken(): string | null;
  /** operationId: getBffSession */
  getBffSession(signal?: AbortSignal): Promise<BffSessionResponse>;
  /** operationId: exchangeDevBffSession */
  exchangeDevBffSession(token: string): Promise<BffSessionResponse>;
  /** operationId: deleteBffSession */
  deleteBffSession(): Promise<void>;
  /** operationId: viewPickingList (UC-005) */
  viewPickingList(signal?: AbortSignal): Promise<PickingListResponse>;
  /** operationId: pickShipment (UC-006) */
  pickShipment(
    orderNumber: string,
    payload: PickingResultRequest,
    idempotencyKey: string,
  ): Promise<PickingConfirmationResponse>;
}

function resolveDefaultSameOriginBaseUrl(): string | undefined {
  if (
    typeof globalThis.location === 'object' &&
    globalThis.location !== null &&
    typeof globalThis.location.origin === 'string' &&
    (globalThis.location.origin.startsWith('http://') ||
      globalThis.location.origin.startsWith('https://'))
  ) {
    return globalThis.location.origin;
  }
  return undefined;
}

export function createPickingApiClient(baseUrl?: string): PickingApiClient {
  let csrfToken: string | null = null;
  const effectiveBaseUrl = baseUrl ?? resolveDefaultSameOriginBaseUrl();

  const http = createHttpClient({
    ...(effectiveBaseUrl !== undefined ? { baseUrl: effectiveBaseUrl } : {}),
    credentials: 'same-origin',
    csrfHeaderName: 'X-CSRF-Token',
    getCsrfToken: () => csrfToken,
  });

  return {
    http,
    setCsrfToken(token: string | null): void {
      csrfToken = token;
    },
    getCsrfToken(): string | null {
      return csrfToken;
    },
    async getBffSession(signal?: AbortSignal): Promise<BffSessionResponse> {
      const session = await http.get<BffSessionResponse>(
        '/auth/session',
        signal ? { signal } : undefined,
      );
      csrfToken = session.csrf_token;
      return session;
    },
    async exchangeDevBffSession(token: string): Promise<BffSessionResponse> {
      const session = await http.post<BffSessionResponse>('/auth/session', { token });
      csrfToken = session.csrf_token;
      return session;
    },
    async deleteBffSession(): Promise<void> {
      try {
        await http.delete<void>('/auth/session');
        csrfToken = null;
      } catch (err) {
        if (isProblemError(err) && err.problem.status === 401) {
          csrfToken = null;
        }
        throw err;
      }
    },
    async viewPickingList(signal?: AbortSignal): Promise<PickingListResponse> {
      return http.get<PickingListResponse>(
        '/api/shipping/picking-list',
        signal ? { signal } : undefined,
      );
    },
    async pickShipment(
      orderNumber: string,
      payload: PickingResultRequest,
      idempotencyKey: string,
    ): Promise<PickingConfirmationResponse> {
      if (!idempotencyKey.trim()) {
        throw new ProblemError(
          normalizeProblemPayload(400, { refusal: 'request-identifier-blank' }),
        );
      }
      return http.put<PickingConfirmationResponse>(
        `/api/shipping/shipments/${encodeURIComponent(orderNumber)}/picking-result`,
        payload,
        { idempotencyKey },
      );
    },
  };
}
