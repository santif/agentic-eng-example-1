import { describe, expect, it } from 'vitest';

import {
  ProblemError,
  buildRequestUrl,
  createHttpClient,
  isProblemError,
  isSameOriginRequestUrl,
  normalizeProblemPayload,
  parseRetryAfterSeconds,
} from '../index.js';

describe('@kit/http structured refusal/problem client', () => {
  it('normalizes structured refusal envelopes with violations, problems, HTTP-date Retry-After, and immutable HTTP status', () => {
    const fixedNow = Date.parse('2026-12-11T22:00:00Z');
    const problem = normalizeProblemPayload(
      422,
      {
        refusal: 'submission-invalid',
        minimum_minor_units: 1500,
        violations: [
          {
            violation: 'quantity-out-of-bounds',
            field: 'quantity',
            upper_bound: 5000,
          },
        ],
        problems: [
          {
            problem: 'identifier-blank',
            line_position: 2,
          },
        ],
      },
      new Headers({ 'Retry-After': 'Fri, 11 Dec 2026 22:00:45 GMT' }),
      fixedNow,
    );

    expect(problem.code).toBe('submission-invalid');
    expect(problem.status).toBe(422);
    expect(problem.title).toBe('Submission invalid');
    expect(problem.retryAfterSeconds).toBe(45);
    expect(problem.items).toHaveLength(2);
    expect(problem.items[0]).toEqual({
      code: 'quantity-out-of-bounds',
      field: 'quantity',
      attributes: { upper_bound: 5000 },
    });
    expect(problem.items[1]).toEqual({
      code: 'identifier-blank',
      position: 2,
      attributes: {},
    });

    // Body `{ status: 200 }` on an HTTP 500 transport failure MUST NOT spoof status 200 (L5)
    const spoofAttempt = normalizeProblemPayload(500, {
      code: 'internal-fault',
      status: 200,
      detail: 'Downstream fault',
    });
    expect(spoofAttempt.status).toBe(500);
    expect(new ProblemError(spoofAttempt).status).toBe(500);
    expect(parseRetryAfterSeconds('12')).toBe(12);
  });

  it('normalizes RFC 9457 application/problem+json payloads and non-JSON gateway fallbacks', () => {
    const rfc = normalizeProblemPayload(403, {
      type: 'urn:problem:access-denied',
      title: 'Insufficient permissions',
      status: 403,
      detail: 'Required role missing on active session.',
    });
    expect(rfc.code).toBe('urn:problem:access-denied');
    expect(rfc.title).toBe('Insufficient permissions');
    expect(rfc.detail).toBe('Required role missing on active session.');

    const plain = normalizeProblemPayload(502, 'Bad Gateway upstream');
    expect(plain.code).toBe('http-502');
    expect(plain.detail).toBe('Bad Gateway upstream');
  });

  it('builds URLs with query parameters and enforces same-origin check for CSRF headers', () => {
    expect(
      buildRequestUrl('/api', '/records', {
        page: 2,
        active: true,
        empty: null,
        omitted: undefined,
      }),
    ).toBe('/api/records?page=2&active=true');
    expect(buildRequestUrl('/api', '//external.example/hook')).toBe('//external.example/hook');

    expect(isSameOriginRequestUrl('/bff/items', '/bff', 'https://app.example')).toBe(true);
    expect(
      isSameOriginRequestUrl('https://app.example/bff/items', 'https://app.example', undefined),
    ).toBe(true);
    expect(
      isSameOriginRequestUrl('https://evil.example/steal', 'https://app.example', 'https://app.example'),
    ).toBe(false);
    expect(
      isSameOriginRequestUrl('//evil.example/steal', '/bff', 'https://app.example'),
    ).toBe(false);
    expect(
      isSameOriginRequestUrl('/\\evil.example/c', undefined, 'https://app.example'),
    ).toBe(false);
    expect(
      isSameOriginRequestUrl('/\\evil.example/c', '/bff', 'https://app.example'),
    ).toBe(false);
  });

  it('injects CSRF only on same-origin mutations, preserves native FormData/Blob bodies, and rejects malformed 2xx JSON', async () => {
    const recorded: Array<{ url: string; method: string; headers: Headers; rawBody: unknown }> = [];

    const fakeFetch: typeof globalThis.fetch = async (input, init) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      const headers = new Headers(init?.headers);
      recorded.push({ url, method, headers, rawBody: init?.body });

      if (url.endsWith('/bad-200-json')) {
        return new Response('{corrupt-json', {
          status: 200,
          headers: { 'Content-Type': 'application/json' },
        });
      }

      if (url.endsWith('/refuse')) {
        return new Response(
          JSON.stringify({
            refusal: 'rate-limited',
            detail: 'Sliding window exceeded.',
          }),
          {
            status: 429,
            headers: {
              'Content-Type': 'application/json',
              'Retry-After': '30',
            },
          },
        );
      }

      if (method === 'DELETE') {
        return new Response(null, { status: 204 });
      }

      return new Response(JSON.stringify({ ok: true }), {
        status: 200,
        headers: { 'Content-Type': 'application/json' },
      });
    };

    const client = createHttpClient({
      baseUrl: '/bff',
      getCsrfToken: () => 'csrf-secret-token',
      fetchImpl: fakeFetch,
    });

    await client.get('/items', { query: { limit: 10 } });
    expect(recorded[0]?.headers.get('X-CSRF-Token')).toBeNull();

    // Same-origin mutation receives X-CSRF-Token and Idempotency-Key
    await client.post('/items', { title: 'Sample' }, { idempotencyKey: 'idem-001' });
    expect(recorded[1]?.headers.get('X-CSRF-Token')).toBe('csrf-secret-token');
    expect(recorded[1]?.headers.get('Idempotency-Key')).toBe('idem-001');
    expect(recorded[1]?.headers.get('Content-Type')).toBe('application/json');

    // Cross-origin absolute, protocol-relative, and backslash-smuggled mutations MUST NOT receive X-CSRF-Token (L1, L2)
    await client.post('https://external.example/webhook', { ping: true });
    expect(recorded[2]?.headers.get('X-CSRF-Token')).toBeNull();
    await client.post('//external.example/webhook', { ping: true });
    expect(recorded[3]?.headers.get('X-CSRF-Token')).toBeNull();
    await client.post('/\\evil.example/c', { ping: true });
    expect(recorded[4]?.headers.get('X-CSRF-Token')).toBeNull();

    // Native FormData / URLSearchParams bodies MUST pass through without JSON.stringify (L3)
    const form = new FormData();
    form.set('filename', 'report.csv');
    await client.post('/upload', form);
    expect(recorded[5]?.rawBody).toBe(form);
    expect(recorded[5]?.headers.get('Content-Type')).toBeNull();

    const delRes = await client.delete<undefined>('/items/1');
    expect(delRes).toBeUndefined();

    // Malformed JSON on a 200 application/json response MUST throw ProblemError (L4)
    await expect(client.get('/bad-200-json')).rejects.toThrow(ProblemError);

    await expect(client.post('/refuse', {})).rejects.toThrow(ProblemError);
    try {
      await client.post('/refuse', {});
    } catch (err) {
      expect(isProblemError(err)).toBe(true);
      if (isProblemError(err)) {
        expect(err.status).toBe(429);
        expect(err.problem.code).toBe('rate-limited');
        expect(err.problem.retryAfterSeconds).toBe(30);
      }
    }
  });

  it('resolves globalThis.fetch lazily at request time when instantiated before MSW / fetch interception (L10)', async () => {
    const originalFetch = globalThis.fetch;
    // Instantiate client BEFORE replacing globalThis.fetch
    const preCreatedClient = createHttpClient({ baseUrl: 'http://localhost' });

    try {
      globalThis.fetch = (async () =>
        new Response(JSON.stringify({ intercepted: true }), {
          status: 200,
          headers: { 'Content-Type': 'application/json' },
        })) as typeof globalThis.fetch;

      const res = await preCreatedClient.get<{ intercepted: boolean }>('/lazy-probe');
      expect(res.intercepted).toBe(true);
    } finally {
      globalThis.fetch = originalFetch;
    }
  });
});
