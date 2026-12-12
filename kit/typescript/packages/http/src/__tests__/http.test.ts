import { describe, expect, it } from 'vitest';

import {
  ProblemError,
  buildRequestUrl,
  createHttpClient,
  isProblemError,
  normalizeProblemPayload,
} from '../index.js';

describe('@kit/http structured refusal/problem client', () => {
  it('normalizes structured refusal envelopes with violations, problems, and extra metadata', () => {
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
      new Headers({ 'Retry-After': '12' }),
    );

    expect(problem.code).toBe('submission-invalid');
    expect(problem.status).toBe(422);
    expect(problem.title).toBe('Submission invalid');
    expect(problem.retryAfterSeconds).toBe(12);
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
    expect(problem.raw.minimum_minor_units).toBe(1500);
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

  it('builds URLs with query parameters while omitting null and undefined values', () => {
    expect(
      buildRequestUrl('/api', '/records', {
        page: 2,
        active: true,
        empty: null,
        omitted: undefined,
      }),
    ).toBe('/api/records?page=2&active=true');
  });

  it('injects CSRF and Idempotency-Key headers only on mutating requests and throws ProblemError on non-2xx', async () => {
    const recorded: Array<{ url: string; method: string; headers: Headers; body: unknown }> = [];

    const fakeFetch: typeof globalThis.fetch = async (input, init) => {
      const url = String(input);
      const method = init?.method ?? 'GET';
      const headers = new Headers(init?.headers);
      const body = init?.body ? JSON.parse(String(init.body)) : undefined;
      recorded.push({ url, method, headers, body });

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

      return new Response(JSON.stringify({ ok: true, echo: body ?? null }), {
        status: 200,
        headers: { 'Content-Type': 'application/json' },
      });
    };

    const client = createHttpClient({
      baseUrl: '/bff',
      getCsrfToken: () => 'csrf-secret-token',
      fetchImpl: fakeFetch,
    });

    const getRes = await client.get<{ ok: boolean }>('/items', { query: { limit: 10 } });
    expect(getRes.ok).toBe(true);
    expect(recorded[0]?.headers.get('X-CSRF-Token')).toBeNull();

    const postRes = await client.post<{ ok: boolean; echo: { title: string } }>(
      '/items',
      { title: 'Sample' },
      { idempotencyKey: 'idem-001' },
    );
    expect(postRes.echo).toEqual({ title: 'Sample' });
    expect(recorded[1]?.headers.get('X-CSRF-Token')).toBe('csrf-secret-token');
    expect(recorded[1]?.headers.get('Idempotency-Key')).toBe('idem-001');

    const delRes = await client.delete<undefined>('/items/1');
    expect(delRes).toBeUndefined();
    expect(recorded[2]?.headers.get('X-CSRF-Token')).toBe('csrf-secret-token');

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
});
