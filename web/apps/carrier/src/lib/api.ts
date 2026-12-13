import {
  createHttpClient,
  isProblemError,
  normalizeProblemPayload,
  type HttpClient,
  type StructuredProblem,
} from '@kit/http';

import {
  formatCarrierStageLabel,
  type CarrierSortOrder,
  type CarrierVisibleStage,
  type DeliveryFailureReason,
  type ShipmentAddress,
} from './timestamps.js';

export type PortalActorRole = 'customer' | 'merchandiser' | 'picker' | 'carrier';

export interface BffSessionResponse {
  readonly authenticated: true;
  readonly sub: string;
  readonly role: PortalActorRole;
  readonly email: string | null;
  readonly csrf_token: string;
  readonly expires_at: string;
}

export interface CarrierShipmentSummaryItem {
  readonly order_number: string;
  readonly shipment_stage: CarrierVisibleStage;
  readonly delivery_date: string;
  readonly order_cut_off: string;
  readonly delivery_address: ShipmentAddress;
  readonly delivery_note?: string;
  readonly line_count: number;
  readonly carrier_id?: string;
  readonly tracking_number?: string;
  readonly handed_over_at?: string;
  readonly delivered_at?: string;
  readonly failure_reason?: DeliveryFailureReason;
}

export interface CarrierShipmentListResponse {
  readonly shipments: ReadonlyArray<CarrierShipmentSummaryItem>;
  readonly next_cursor: string | null;
}

export interface ListCarrierShipmentsParams {
  readonly q?: string;
  readonly stage?: CarrierVisibleStage;
  readonly delivery_date?: string;
  readonly sort?: CarrierSortOrder;
  readonly limit?: number;
  readonly cursor?: string;
}

export interface DispatchRequest {
  readonly tracking_number: string;
  readonly handed_over_at: string;
}

export interface DispatchConfirmationResponse {
  readonly order_number: string;
  readonly carrier_id: string;
  readonly tracking_number: string;
  readonly handed_over_at: string;
}

export type DeliveryOutcomeRequest =
  | {
      readonly outcome: 'delivered';
      readonly delivered_at: string;
    }
  | {
      readonly outcome: 'failed';
      readonly failure_reason: DeliveryFailureReason;
    };

export interface DeliveryConfirmationResponse {
  readonly order_number: string;
  readonly shipment_stage: 'delivered' | 'delivery-failed';
}

export type PortalProblemUiKind = 'default' | 'session-expired' | 'csrf-resynced';

export interface PortalUiProblem extends StructuredProblem {
  readonly uiKind?: PortalProblemUiKind;
}

export function isCsrfRejectionProblem(problem: StructuredProblem): boolean {
  return problem.status === 403 && problem.code === 'csrf-rejected';
}

export function isNotDispatchingCarrierProblem(problem: StructuredProblem): boolean {
  return problem.status === 403 && problem.code === 'not-the-dispatching-carrier';
}

const REFUSAL_DESCRIPTIONS: Readonly<Record<string, string>> = {
  'not-authenticated':
    'Your session is not authenticated or the supplied credential could not be verified.',
  'not-authorised':
    'This credential does not hold the carrier role required for parcel dispatch and delivery operations.',
  'csrf-rejected': 'Session security token check failed. Refresh your session and try again.',
  'not-the-dispatching-carrier':
    'Only the carrier who recorded physical collection (dispatch) for this shipment is authorized to report its delivery outcome.',
  'route-not-found': 'The requested gateway route does not exist.',
  'method-not-allowed': 'The HTTP method is not supported on this gateway route.',
  'unsupported-media-type': 'Request payload must be encoded as JSON.',
  'request-unreadable': 'The request payload or query parameters could not be decoded.',
  'requester-not-identified': 'Authenticated carrier identity could not be verified by the service.',
  'shipment-not-found': 'No shipment exists for the requested order number.',
  'tracking-number-malformed':
    'Tracking number must be 1 to 64 characters with visible start and end characters and no control characters.',
  'tracking-number-taken':
    'This tracking number is already permanently assigned to another shipment.',
  'dispatch-conflict':
    'This shipment was already dispatched with a different carrier, tracking number, or handover timestamp and is not in picked stage.',
  'shipment-cancelled':
    'This shipment was cancelled before dispatch confirmation. If the parcel was already collected, operational parcel recovery escalation has been recorded.',
  'shipment-not-picked':
    'Only picked shipments can be dispatched; this shipment is not in picked stage.',
  'handover-timestamp-out-of-bounds':
    'Handover timestamp must fall between the recorded picking timestamp and current Shop time.',
  'delivery-outcome-unknown': 'Delivery outcome must be either delivered or failed.',
  'delivery-timestamp-missing':
    'A UTC delivery timestamp is required when reporting a delivered outcome.',
  'failure-reason-unknown':
    'Failure reason must be recipient-absent, parcel-damaged, or parcel-lost.',
  'delivery-outcome-conflict':
    'A different terminal delivery outcome is already recorded for this shipment.',
  'shipment-not-dispatched':
    'Only dispatched shipments can receive a delivery outcome report.',
  'delivery-timestamp-out-of-bounds':
    'Delivery timestamp must fall between the recorded handover timestamp and current Shop time.',
  'page-limit-out-of-bounds': 'Page size must be between 1 and 100 rows.',
  'shipment-stage-unknown':
    'Stage filter must be picked, dispatched, delivered, or delivery-failed.',
  'delivery-date-invalid': 'Delivery date filter must be a valid YYYY-MM-DD calendar date.',
  'sort-order-unknown': 'Selected shipment sort order is not recognized.',
  'cursor-invalid':
    'Pagination cursor no longer matches the active search, stage, delivery date, or sort criteria.',
  'rate-limited': 'Too many requests in a short window. Wait briefly before retrying.',
  'shipping-unavailable': 'Shipping service is temporarily unavailable. Retry shortly.',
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
          error instanceof Error ? error.message : 'Unable to reach the carrier operations gateway.',
      });

  let detail = base.detail ?? REFUSAL_DESCRIPTIONS[base.code];

  if (
    (base.code === 'handover-timestamp-out-of-bounds' ||
      base.code === 'delivery-timestamp-out-of-bounds') &&
    typeof base.raw.earliest === 'string' &&
    typeof base.raw.latest === 'string'
  ) {
    const label =
      base.code === 'handover-timestamp-out-of-bounds' ? 'Handover timestamp' : 'Delivery timestamp';
    detail = `${label} must fall between ${base.raw.earliest} and ${base.raw.latest}.`;
  } else if (
    (base.code === 'shipment-not-picked' || base.code === 'shipment-not-dispatched') &&
    typeof base.raw.shipment_stage === 'string'
  ) {
    const stageLabel = formatCarrierStageLabel(base.raw.shipment_stage);
    detail =
      base.code === 'shipment-not-picked'
        ? `This shipment currently stands in stage "${stageLabel}" and is not in picked stage.`
        : `This shipment currently stands in stage "${stageLabel}" and cannot record a delivery outcome.`;
  }

  return {
    ...base,
    ...(detail !== undefined ? { detail } : {}),
  };
}

export interface CarrierApiClient {
  readonly http: HttpClient;
  setCsrfToken(token: string | null): void;
  getCsrfToken(): string | null;
  /** operationId: getBffSession */
  getBffSession(): Promise<BffSessionResponse>;
  /** operationId: exchangeDevBffSession */
  exchangeDevBffSession(token: string): Promise<BffSessionResponse>;
  /** operationId: deleteBffSession */
  deleteBffSession(): Promise<void>;
  /** operationId: listCarrierShipments (UC-017) */
  listCarrierShipments(params?: ListCarrierShipmentsParams): Promise<CarrierShipmentListResponse>;
  /** operationId: dispatchShipment (UC-007) */
  dispatchShipment(
    orderNumber: string,
    payload: DispatchRequest,
  ): Promise<DispatchConfirmationResponse>;
  /** operationId: reportDeliveryOutcome (UC-008) */
  reportDeliveryOutcome(
    orderNumber: string,
    payload: DeliveryOutcomeRequest,
  ): Promise<DeliveryConfirmationResponse>;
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

export function createCarrierApiClient(baseUrl?: string): CarrierApiClient {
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
    async getBffSession(): Promise<BffSessionResponse> {
      const session = await http.get<BffSessionResponse>('/auth/session');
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
    async listCarrierShipments(
      params?: ListCarrierShipmentsParams,
    ): Promise<CarrierShipmentListResponse> {
      const trimmedQ = params?.q?.trim();
      return http.get<CarrierShipmentListResponse>('/api/shipping/shipments', {
        query: {
          ...(trimmedQ ? { q: trimmedQ } : {}),
          ...(params?.stage ? { stage: params.stage } : {}),
          ...(params?.delivery_date ? { delivery_date: params.delivery_date } : {}),
          ...(params?.sort ? { sort: params.sort } : {}),
          ...(params?.limit !== undefined ? { limit: params.limit } : {}),
          ...(params?.cursor ? { cursor: params.cursor } : {}),
        },
      });
    },
    async dispatchShipment(
      orderNumber: string,
      payload: DispatchRequest,
    ): Promise<DispatchConfirmationResponse> {
      return http.put<DispatchConfirmationResponse>(
        `/api/shipping/shipments/${encodeURIComponent(orderNumber)}/dispatch`,
        payload,
      );
    },
    async reportDeliveryOutcome(
      orderNumber: string,
      payload: DeliveryOutcomeRequest,
    ): Promise<DeliveryConfirmationResponse> {
      return http.put<DeliveryConfirmationResponse>(
        `/api/shipping/shipments/${encodeURIComponent(orderNumber)}/delivery-outcome`,
        payload,
      );
    },
  };
}
