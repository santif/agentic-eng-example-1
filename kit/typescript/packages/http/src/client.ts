import { ProblemError, normalizeProblemPayload } from './problem.js';

export type HttpMethod = 'GET' | 'HEAD' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';

export type QueryValue = string | number | boolean | null | undefined;

export interface HttpRequestOptions {
  readonly query?: Readonly<Record<string, QueryValue>>;
  readonly headers?: Readonly<Record<string, string>>;
  readonly idempotencyKey?: string;
  readonly signal?: AbortSignal;
}

export interface HttpClientConfig {
  readonly baseUrl?: string;
  readonly credentials?: RequestCredentials;
  readonly csrfHeaderName?: string;
  readonly getCsrfToken?: () => string | null | undefined;
  readonly defaultHeaders?: Readonly<Record<string, string>>;
  readonly fetchImpl?: typeof globalThis.fetch;
}

export interface HttpClient {
  request<TResponse>(
    method: HttpMethod,
    path: string,
    body?: unknown,
    options?: HttpRequestOptions,
  ): Promise<TResponse>;
  get<TResponse>(path: string, options?: HttpRequestOptions): Promise<TResponse>;
  post<TResponse>(path: string, body?: unknown, options?: HttpRequestOptions): Promise<TResponse>;
  put<TResponse>(path: string, body?: unknown, options?: HttpRequestOptions): Promise<TResponse>;
  patch<TResponse>(path: string, body?: unknown, options?: HttpRequestOptions): Promise<TResponse>;
  delete<TResponse>(path: string, options?: HttpRequestOptions): Promise<TResponse>;
}

const MUTATING_METHODS = new Set<HttpMethod>(['POST', 'PUT', 'PATCH', 'DELETE']);

export function buildRequestUrl(
  baseUrl: string | undefined,
  path: string,
  query?: Readonly<Record<string, QueryValue>>,
): string {
  const trimmedBase = (baseUrl ?? '').replace(/\/+$/, '');
  const normalizedPath =
    /^https?:\/\//i.test(path) || trimmedBase.length === 0
      ? path
      : `${trimmedBase}${path.startsWith('/') ? path : `/${path}`}`;

  if (!query) {
    return normalizedPath;
  }

  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(query)) {
    if (value !== undefined && value !== null) {
      params.append(key, String(value));
    }
  }
  const qs = params.toString();
  if (!qs) {
    return normalizedPath;
  }
  return normalizedPath.includes('?') ? `${normalizedPath}&${qs}` : `${normalizedPath}?${qs}`;
}

/**
 * Creates a cookie-session & CSRF-aware JSON HTTP client that resolves `globalThis.fetch` lazily
 * at call time (ensuring MSW interception always takes effect) and normalizes non-2xx responses
 * into `ProblemError`.
 */
export function createHttpClient(config: HttpClientConfig = {}): HttpClient {
  const csrfHeader = config.csrfHeaderName ?? 'X-CSRF-Token';
  const credentials = config.credentials ?? 'same-origin';

  async function request<TResponse>(
    method: HttpMethod,
    path: string,
    body?: unknown,
    options?: HttpRequestOptions,
  ): Promise<TResponse> {
    const url = buildRequestUrl(config.baseUrl, path, options?.query);
    const headers = new Headers(config.defaultHeaders);
    headers.set('Accept', 'application/json');

    if (options?.headers) {
      for (const [k, v] of Object.entries(options.headers)) {
        headers.set(k, v);
      }
    }

    if (MUTATING_METHODS.has(method)) {
      const csrfToken = config.getCsrfToken?.();
      if (csrfToken && csrfToken.trim().length > 0 && !headers.has(csrfHeader)) {
        headers.set(csrfHeader, csrfToken.trim());
      }
      if (options?.idempotencyKey && options.idempotencyKey.trim().length > 0) {
        headers.set('Idempotency-Key', options.idempotencyKey.trim());
      }
    }

    let serializedBody: BodyInit | undefined;
    if (body !== undefined) {
      if (!headers.has('Content-Type')) {
        headers.set('Content-Type', 'application/json');
      }
      serializedBody = typeof body === 'string' ? body : JSON.stringify(body);
    }

    const activeFetch = config.fetchImpl ?? globalThis.fetch;
    const response = await activeFetch(url, {
      method,
      credentials,
      headers,
      ...(serializedBody !== undefined ? { body: serializedBody } : {}),
      ...(options?.signal !== undefined ? { signal: options.signal } : {}),
    });

    if (response.status === 204 || method === 'HEAD') {
      if (!response.ok) {
        throw new ProblemError(normalizeProblemPayload(response.status, undefined, response.headers));
      }
      return undefined as TResponse;
    }

    const contentType = response.headers.get('content-type') ?? '';
    const isJson =
      contentType.includes('application/json') || contentType.includes('+json');
    const rawText = await response.text();
    let parsedPayload: unknown = rawText;
    if (rawText.trim().length > 0 && isJson) {
      try {
        parsedPayload = JSON.parse(rawText);
      } catch {
        parsedPayload = rawText;
      }
    } else if (rawText.trim().length === 0) {
      parsedPayload = undefined;
    }

    if (!response.ok) {
      throw new ProblemError(
        normalizeProblemPayload(response.status, parsedPayload, response.headers),
      );
    }

    return parsedPayload as TResponse;
  }

  return {
    request,
    get: (path, options) => request('GET', path, undefined, options),
    post: (path, body, options) => request('POST', path, body, options),
    put: (path, body, options) => request('PUT', path, body, options),
    patch: (path, body, options) => request('PATCH', path, body, options),
    delete: (path, options) => request('DELETE', path, undefined, options),
  };
}
