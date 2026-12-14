/**
 * Generates a unique `Idempotency-Key` for mutating Ordering and Billing requests.
 * Reused across transient `5xx`, `403 csrf-rejected`, `404 payment-pending`, and `202 processing`
 * retries for the exact same payload fingerprint, and rotated whenever the payload changes or
 * after a terminal domain refusal or declined payment attempt.
 */
export function createRequestIdempotencyKey(prefix: string): string {
  const cleanPrefix = prefix.trim().replace(/[^A-Za-z0-9_-]/g, '') || 'req';
  if (typeof globalThis.crypto?.randomUUID === 'function') {
    return `${cleanPrefix}-${globalThis.crypto.randomUUID()}`;
  }
  const rand = Math.random().toString(36).slice(2, 12);
  return `${cleanPrefix}-${Date.now().toString(36)}-${rand}`;
}
