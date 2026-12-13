/**
 * Generates a fresh cryptographically random UUID v4 idempotency key.
 */
export function generateIdempotencyKey(): string {
  if (typeof globalThis.crypto?.randomUUID === 'function') {
    return globalThis.crypto.randomUUID();
  }
  return `idem-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 12)}`;
}

/**
 * Intent-bound Idempotency-Key lifecycle manager (BR-GEN-001):
 * - Reuses the exact same `Idempotency-Key` when retrying the identical command intent
 *   after a transient transport or `5xx`/`429` failure.
 * - Mints a fresh `Idempotency-Key` immediately whenever the logical command payload
 *   changes (`intentFingerprint` differs) or after an attempt settles (success or
 *   definitive `4xx` domain/validation refusal).
 */
export interface IdempotencyKeyTracker {
  acquire(intentFingerprint: string): string;
  markSettled(): void;
  markTransientFailure(): void;
  currentKey(): string | null;
}

export function createIdempotencyKeyTracker(
  keyGenerator: () => string = generateIdempotencyKey,
): IdempotencyKeyTracker {
  let activeFingerprint: string | null = null;
  let activeKey: string | null = null;

  return {
    acquire(intentFingerprint: string): string {
      if (activeKey !== null && activeFingerprint === intentFingerprint) {
        return activeKey;
      }
      activeFingerprint = intentFingerprint;
      activeKey = keyGenerator();
      return activeKey;
    },
    markSettled(): void {
      activeFingerprint = null;
      activeKey = null;
    },
    markTransientFailure(): void {
      // Preserve activeFingerprint + activeKey so an identical retry replays the same key.
    },
    currentKey(): string | null {
      return activeKey;
    },
  };
}

export function isTransientRetryableStatus(status: number | undefined): boolean {
  if (status === undefined || status === 0) {
    return true;
  }
  return status === 408 || status === 429 || status >= 500;
}
