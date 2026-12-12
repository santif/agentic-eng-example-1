import { describe, expect, it } from 'vitest';

import {
  createIdempotencyKeyTracker,
  generateIdempotencyKey,
  isTransientRetryableStatus,
} from '../lib/idempotency.js';
import {
  formatCentsDecimal,
  formatOfferStatusLabel,
  formatProductPriceLabel,
  formatSellingMethodLabel,
  parsePriceInputToCents,
} from '../lib/money.js';

describe('merchandising money conversion and Idempotency-Key lifecycle helpers', () => {
  it('converts integer cents and decimal inputs without IEEE-754 floating-point drift', () => {
    expect(formatCentsDecimal(1)).toBe('0.01');
    expect(formatCentsDecimal(201)).toBe('2.01');
    expect(formatCentsDecimal(1999)).toBe('19.99');
    expect(formatCentsDecimal(0)).toBe('0.00');

    expect(formatProductPriceLabel(201, 'weighed')).toBe('2.01 / kg');
    expect(formatProductPriceLabel(890, 'unit')).toBe('8.90 / unit');
    expect(formatSellingMethodLabel('weighed')).toBe('Weighed (per kg)');
    expect(formatSellingMethodLabel('unit')).toBe('Unit (per item)');
    expect(formatOfferStatusLabel('on-offer')).toBe('On offer');
    expect(formatOfferStatusLabel('withdrawn')).toBe('Withdrawn');

    expect(parsePriceInputToCents('0.01')).toBe(1);
    expect(parsePriceInputToCents('19.99')).toBe(1999);
    expect(parsePriceInputToCents('3.4')).toBe(340);
    expect(parsePriceInputToCents('12')).toBe(1200);
    expect(parsePriceInputToCents('0.00')).toBe(0);
    expect(parsePriceInputToCents('1.234')).toBeNull();
    expect(parsePriceInputToCents('abc')).toBeNull();

    expect(() => formatCentsDecimal(2.5)).toThrow(RangeError);
    expect(() => formatCentsDecimal(Number.NaN)).toThrow(RangeError);
  });

  it('reuses Idempotency-Key on identical transient retries and rotates on changed intent or settlement', () => {
    let seq = 0;
    const tracker = createIdempotencyKeyTracker(() => {
      seq += 1;
      return `idem-key-${String(seq)}`;
    });

    const firstKey = tracker.acquire('addProduct:{"code":"PEAR-CONF","price_cents":201}');
    expect(firstKey).toBe('idem-key-1');
    expect(tracker.currentKey()).toBe('idem-key-1');

    // Transient 503 failure keeps the key stable for identical retry
    expect(isTransientRetryableStatus(503)).toBe(true);
    expect(isTransientRetryableStatus(502)).toBe(true);
    expect(isTransientRetryableStatus(429)).toBe(true);
    expect(isTransientRetryableStatus(0)).toBe(true);
    tracker.markTransientFailure();

    const retryKey = tracker.acquire('addProduct:{"code":"PEAR-CONF","price_cents":201}');
    expect(retryKey).toBe('idem-key-1');

    // Changing any payload field mints a fresh key immediately
    const modifiedIntentKey = tracker.acquire('addProduct:{"code":"PEAR-CONF","price_cents":245}');
    expect(modifiedIntentKey).toBe('idem-key-2');

    // Settling (2xx or definitive 4xx refusal) clears the active key so subsequent commands rotate
    expect(isTransientRetryableStatus(409)).toBe(false);
    expect(isTransientRetryableStatus(422)).toBe(false);
    tracker.markSettled();
    expect(tracker.currentKey()).toBeNull();

    const postSettlementKey = tracker.acquire('addProduct:{"code":"PEAR-CONF","price_cents":245}');
    expect(postSettlementKey).toBe('idem-key-3');

    expect(generateIdempotencyKey().length).toBeGreaterThanOrEqual(16);
  });
});
