import {
  ProblemError,
  createHttpClient,
  isProblemError,
  normalizeProblemPayload,
  type HttpClient,
  type StructuredProblem,
} from '@kit/http';

import type { OfferStatus, SellingMethod } from './money.js';

export type PortalActorRole = 'customer' | 'merchandiser' | 'picker' | 'carrier';

export type CatalogueSortOrder = 'name_asc' | 'code_asc' | 'price_asc' | 'price_desc';

export interface BffSessionResponse {
  readonly authenticated: true;
  readonly sub: string;
  readonly role: PortalActorRole;
  readonly email: string | null;
  readonly csrf_token: string;
  readonly expires_at: string;
}

export interface CatalogueProductItem {
  readonly code: string;
  readonly name: string;
  readonly selling_method: SellingMethod;
  readonly price_cents: number;
  readonly offer_status: OfferStatus;
}

export interface CatalogueProductListResponse {
  readonly products: ReadonlyArray<CatalogueProductItem>;
  readonly next_cursor: string | null;
}

export interface ListCatalogueProductsParams {
  readonly q?: string;
  readonly offer_status?: OfferStatus;
  readonly selling_method?: SellingMethod;
  readonly sort?: CatalogueSortOrder;
  readonly limit?: number;
  readonly cursor?: string;
  readonly signal?: AbortSignal;
}

export interface AddProductRequest {
  readonly code: string;
  readonly name: string;
  readonly selling_method: SellingMethod;
  readonly price_cents: number;
}

export interface ProductPriceRequest {
  readonly price_cents: number;
}

export interface OfferStatusRequest {
  readonly offer_status: OfferStatus;
}

export interface ProductConfirmationResponse {
  readonly product_code: string;
}

export type PortalProblemUiKind = 'default' | 'session-expired' | 'csrf-resynced';

export interface PortalUiProblem extends StructuredProblem {
  readonly uiKind?: PortalProblemUiKind;
}

const REFUSAL_DESCRIPTIONS: Readonly<Record<string, string>> = {
  'not-authenticated': 'Your session is not authenticated or the supplied credential could not be verified.',
  'not-authorised': 'This credential does not hold the merchandiser role required for catalogue administration.',
  'csrf-rejected': 'Session security token check failed. Refresh your session and try again.',
  'route-not-found': 'The requested gateway route does not exist.',
  'method-not-allowed': 'The HTTP method is not supported on this gateway route.',
  'unsupported-media-type': 'Request payload must be encoded as JSON.',
  'request-unreadable': 'The request payload or query parameters could not be decoded.',
  'request-identifier-blank': 'A non-empty request identifier is required for mutating commands.',
  'requester-not-identified': 'Authenticated requester identity could not be verified by the service.',
  'request-identifier-conflict': 'This request identifier was already committed with different product details.',
  'product-code-blank': 'Product code cannot be blank and must contain at least one visible character.',
  'product-name-blank': 'Product name cannot be blank and must contain at least one visible character.',
  'selling-method-unknown': 'Selling method must be either weighed or unit.',
  'product-price-below-one-cent': 'Product price must be at least one cent (0.01).',
  'product-code-taken': 'This product code is already registered in the catalogue.',
  'product-not-found': 'The requested product code is not registered in the catalogue.',
  'offer-status-unknown': 'Offer status must be either on-offer or withdrawn.',
  'page-limit-out-of-bounds': 'Page size must be between 1 and 100 rows.',
  'sort-order-unknown': 'Selected catalogue sort order is not recognized.',
  'cursor-invalid': 'Pagination cursor no longer matches the active search, filter, or sort criteria.',
  'rate-limited': 'Too many requests in a short window. Wait briefly before retrying.',
  'ordering-unavailable': 'Ordering service is temporarily unavailable. Retry safely with the same request key.',
  'upstream-unavailable': 'Catalogue upstream service could not be reached. Retry shortly.',
  'upstream-timeout': 'Catalogue upstream service timed out before responding.',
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
        detail: error instanceof Error ? error.message : 'Unable to reach the merchandising gateway.',
      });

  const knownDetail = REFUSAL_DESCRIPTIONS[base.code];
  if (!base.detail && knownDetail) {
    return {
      ...base,
      detail: knownDetail,
    };
  }
  return base;
}

export interface MerchandisingApiClient {
  readonly http: HttpClient;
  setCsrfToken(token: string | null): void;
  getCsrfToken(): string | null;
  /** operationId: getBffSession */
  getBffSession(signal?: AbortSignal): Promise<BffSessionResponse>;
  /** operationId: exchangeDevBffSession */
  exchangeDevBffSession(token: string): Promise<BffSessionResponse>;
  /** operationId: deleteBffSession */
  deleteBffSession(): Promise<void>;
  /** operationId: listCatalogueProducts (UC-015) */
  listCatalogueProducts(params?: ListCatalogueProductsParams): Promise<CatalogueProductListResponse>;
  /** operationId: addProduct (UC-011) */
  addProduct(payload: AddProductRequest, idempotencyKey: string): Promise<ProductConfirmationResponse>;
  /** operationId: setProductPrice (UC-012) */
  setProductPrice(
    code: string,
    payload: ProductPriceRequest,
    idempotencyKey: string,
  ): Promise<ProductConfirmationResponse>;
  /** operationId: changeOfferStatus (UC-013) */
  changeOfferStatus(
    code: string,
    payload: OfferStatusRequest,
    idempotencyKey: string,
  ): Promise<ProductConfirmationResponse>;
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

export function createMerchandisingApiClient(baseUrl?: string): MerchandisingApiClient {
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
    async listCatalogueProducts(
      params?: ListCatalogueProductsParams,
    ): Promise<CatalogueProductListResponse> {
      const trimmedQ = params?.q?.trim();
      return http.get<CatalogueProductListResponse>('/api/ordering/products', {
        query: {
          ...(trimmedQ ? { q: trimmedQ } : {}),
          ...(params?.offer_status ? { offer_status: params.offer_status } : {}),
          ...(params?.selling_method ? { selling_method: params.selling_method } : {}),
          ...(params?.sort ? { sort: params.sort } : {}),
          ...(params?.limit !== undefined ? { limit: params.limit } : {}),
          ...(params?.cursor ? { cursor: params.cursor } : {}),
        },
        ...(params?.signal ? { signal: params.signal } : {}),
      });
    },
    async addProduct(
      payload: AddProductRequest,
      idempotencyKey: string,
    ): Promise<ProductConfirmationResponse> {
      if (!idempotencyKey.trim()) {
        throw new ProblemError(
          normalizeProblemPayload(400, { refusal: 'request-identifier-blank' }),
        );
      }
      return http.post<ProductConfirmationResponse>('/api/ordering/products', payload, {
        idempotencyKey,
      });
    },
    async setProductPrice(
      code: string,
      payload: ProductPriceRequest,
      idempotencyKey: string,
    ): Promise<ProductConfirmationResponse> {
      if (!idempotencyKey.trim()) {
        throw new ProblemError(
          normalizeProblemPayload(400, { refusal: 'request-identifier-blank' }),
        );
      }
      return http.put<ProductConfirmationResponse>(
        `/api/ordering/products/${encodeURIComponent(code)}/price`,
        payload,
        { idempotencyKey },
      );
    },
    async changeOfferStatus(
      code: string,
      payload: OfferStatusRequest,
      idempotencyKey: string,
    ): Promise<ProductConfirmationResponse> {
      if (!idempotencyKey.trim()) {
        throw new ProblemError(
          normalizeProblemPayload(400, { refusal: 'request-identifier-blank' }),
        );
      }
      return http.put<ProductConfirmationResponse>(
        `/api/ordering/products/${encodeURIComponent(code)}/offer-status`,
        payload,
        { idempotencyKey },
      );
    },
  };
}
