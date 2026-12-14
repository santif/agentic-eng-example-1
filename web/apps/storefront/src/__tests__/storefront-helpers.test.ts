import { normalizeProblemPayload } from '@kit/http';
import { afterEach, describe, expect, it } from 'vitest';

import {
  isRetryableMutationProblem,
  isTransientHttpStatus,
} from '../lib/api.js';
import { createRequestIdempotencyKey } from '../lib/idempotency.js';
import {
  allocateLineAmounts,
  computeBasketPricingSummary,
  computeDeliveryFeeCents,
  formatCancellationReasonLabel,
  formatEuroCents,
  formatProductPriceLabel,
  parseStrictBasketQuantityDraft,
  parseStrictDeliveryDate,
} from '../lib/pricing.js';
import {
  clearPersistedThemeMode,
  readPersistedThemeMode,
  writePersistedThemeMode,
} from '../lib/theme.js';

describe('storefront pure pricing, strict integer validation, and theme helpers', () => {
  afterEach(() => {
    clearPersistedThemeMode();
  });

  it('matches ordering-domain Hamilton largest-remainder allocation, delivery fee threshold, and +10% weighed ceiling', () => {
    const summary = computeBasketPricingSummary([
      {
        productCode: 'PEAR-CONF',
        productName: 'Conference pears',
        sellingMethod: 'weighed',
        agreedPriceCents: 201,
        quantity: 500,
      },
      {
        productCode: 'APPL-GALA',
        productName: 'Gala apples',
        sellingMethod: 'weighed',
        agreedPriceCents: 201,
        quantity: 500,
      },
      {
        productCode: 'OIL-OLIV-1L',
        productName: 'Olive oil, 1 litre',
        sellingMethod: 'unit',
        agreedPriceCents: 890,
        quantity: 2,
      },
    ]);

    expect(summary.lines.map((l) => l.estimatedAmountCents)).toEqual([101, 100, 1780]);
    expect(summary.lines.map((l) => l.upperWeightLimitGrams)).toEqual([550, 550, null]);
    expect(summary.estimatedMerchandiseTotalCents).toBe(1981);
    expect(summary.deliveryFeeCents).toBe(490);
    expect(summary.estimatedTotalCents).toBe(2471);
    expect(summary.maximumMerchandiseTotalCents).toBe(2001);
    expect(summary.maximumTotalCents).toBe(2491);
    expect(summary.meetsMinimumOrderValue).toBe(true);

    // Three-way equal-remainder tie breaks by ascending line position (BR-ORD-012)
    expect(allocateLineAmounts([33_400, 33_400, 33_400])).toEqual({
      totalCents: 100,
      lineAmountsCents: [34, 33, 33],
    });

    // Exact free-delivery threshold boundary (BR-ORD-014)
    expect(computeDeliveryFeeCents(3999)).toBe(490);
    expect(computeDeliveryFeeCents(4000)).toBe(0);

    // Below minimum order value (< 1500 cents)
    const smallBasket = computeBasketPricingSummary([
      {
        productCode: 'PEAR-CONF',
        productName: 'Conference pears',
        sellingMethod: 'weighed',
        agreedPriceCents: 201,
        quantity: 500,
      },
    ]);
    expect(smallBasket.estimatedMerchandiseTotalCents).toBe(101);
    expect(smallBasket.meetsMinimumOrderValue).toBe(false);
    expect(smallBasket.remainingForMinimumCents).toBe(1399);

    // Exact €15.00 minimum order boundary: 1499 cents vs 1500 cents (S-P3 / BR-ORD-013)
    const boundaryBelow = computeBasketPricingSummary([
      {
        productCode: 'TEST-1499',
        productName: 'Boundary below minimum',
        sellingMethod: 'unit',
        agreedPriceCents: 1499,
        quantity: 1,
      },
    ]);
    expect(boundaryBelow.estimatedMerchandiseTotalCents).toBe(1499);
    expect(boundaryBelow.meetsMinimumOrderValue).toBe(false);
    expect(boundaryBelow.remainingForMinimumCents).toBe(1);

    const boundaryExact = computeBasketPricingSummary([
      {
        productCode: 'TEST-1500',
        productName: 'Boundary exact minimum',
        sellingMethod: 'unit',
        agreedPriceCents: 500,
        quantity: 3,
      },
    ]);
    expect(boundaryExact.estimatedMerchandiseTotalCents).toBe(1500);
    expect(boundaryExact.meetsMinimumOrderValue).toBe(true);
    expect(boundaryExact.remainingForMinimumCents).toBe(0);
  });

  it('rejects malformed decimal, trailing-dot, scientific, negative, and out-of-step quantities without silent truncation', () => {
    for (const bad of ['500.', '2.0', '2.5', '1,5', '1e2', '-1', '-50', 'abc', '']) {
      const weighed = parseStrictBasketQuantityDraft(bad, 'weighed');
      expect(weighed.valid).toBe(false);
      expect(weighed.value).toBeNull();
      expect(weighed.error).toMatch(/using digits only/i);

      const unit = parseStrictBasketQuantityDraft(bad, 'unit');
      expect(unit.valid).toBe(false);
      expect(unit.value).toBeNull();
      expect(unit.error).toMatch(/using digits only/i);
    }

    expect(parseStrictBasketQuantityDraft('0', 'weighed').valid).toBe(false);
    expect(parseStrictBasketQuantityDraft('49', 'weighed').valid).toBe(false);
    expect(parseStrictBasketQuantityDraft('75', 'weighed').error).toMatch(/multiple of 50 g/i);
    expect(parseStrictBasketQuantityDraft('10050', 'weighed').valid).toBe(false);
    expect(parseStrictBasketQuantityDraft('50', 'weighed')).toEqual({
      valid: true,
      value: 50,
      error: null,
    });
    expect(parseStrictBasketQuantityDraft('10000', 'weighed')).toEqual({
      valid: true,
      value: 10000,
      error: null,
    });

    expect(parseStrictBasketQuantityDraft('0', 'unit').valid).toBe(false);
    expect(parseStrictBasketQuantityDraft('51', 'unit').valid).toBe(false);
    expect(parseStrictBasketQuantityDraft('1', 'unit')).toEqual({
      valid: true,
      value: 1,
      error: null,
    });
    expect(parseStrictBasketQuantityDraft('50', 'unit')).toEqual({
      valid: true,
      value: 50,
      error: null,
    });
  });

  it('validates strict calendar delivery dates, formats prices, generates unique keys, and persists theme preference', () => {
    expect(parseStrictDeliveryDate('').valid).toBe(false);
    expect(parseStrictDeliveryDate('2026/03/04').valid).toBe(false);
    expect(parseStrictDeliveryDate('2026-02-30').valid).toBe(false);
    expect(parseStrictDeliveryDate('2026-03-04')).toEqual({
      valid: true,
      value: '2026-03-04',
      error: null,
    });

    expect(formatEuroCents(2471)).toBe('€24.71');
    expect(formatProductPriceLabel(201, 'weighed')).toBe('€2.01 / kg');
    expect(formatProductPriceLabel(890, 'unit')).toBe('€8.90 / piece');

    const k1 = createRequestIdempotencyKey('place');
    const k2 = createRequestIdempotencyKey('place');
    expect(k1).not.toBe(k2);
    expect(k1.startsWith('place-')).toBe(true);

    expect(readPersistedThemeMode()).toBe('system');
    writePersistedThemeMode('dark');
    expect(readPersistedThemeMode()).toBe('dark');
    writePersistedThemeMode('light');
    expect(readPersistedThemeMode()).toBe('light');
    clearPersistedThemeMode();
    expect(readPersistedThemeMode()).toBe('system');

    expect(formatCancellationReasonLabel('customer-request')).toBe('Customer request');
    expect(formatCancellationReasonLabel('payment-lapsed')).toBe('Payment window lapsed');
    expect(formatCancellationReasonLabel('shipment-unfulfillable')).toBe(
      'Warehouse shortage (unfulfillable)',
    );

    for (const retryStatus of [0, 429, 500, 502, 503, 504]) {
      expect(isTransientHttpStatus(retryStatus)).toBe(true);
      expect(
        isRetryableMutationProblem(
          normalizeProblemPayload(retryStatus, {
            code: 'transient-test',
            title: 'Transient error',
          }),
        ),
      ).toBe(true);
    }

    for (const nonRetryStatus of [400, 401, 403, 404, 409, 422, 499]) {
      expect(isTransientHttpStatus(nonRetryStatus)).toBe(false);
      expect(
        isRetryableMutationProblem(
          normalizeProblemPayload(nonRetryStatus, {
            code: 'domain-refusal',
            title: 'Domain refusal',
          }),
        ),
      ).toBe(false);
    }

    expect(
      isRetryableMutationProblem({
        ...normalizeProblemPayload(403, { code: 'csrf-rejected', title: 'CSRF rejected' }),
        uiKind: 'csrf-resynced',
      }),
    ).toBe(true);
    expect(
      isRetryableMutationProblem({
        ...normalizeProblemPayload(202, {
          code: 'payment-attempt-processing',
          title: 'Processing',
        }),
        uiKind: 'payment-processing',
      }),
    ).toBe(true);
    expect(
      isRetryableMutationProblem(
        normalizeProblemPayload(404, { code: 'payment-pending', title: 'Pending' }),
      ),
    ).toBe(true);
  });
});
