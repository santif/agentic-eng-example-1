import { ProblemError, normalizeProblemPayload } from '@kit/http';
import { describe, expect, it } from 'vitest';

import { createPickingApiClient, toStructuredProblem } from '../lib/api.js';
import {
  createIdempotencyKeyTracker,
  generateIdempotencyKey,
  isTransientRetryableStatus,
} from '../lib/idempotency.js';
import {
  buildWireQuantity,
  classifyDraftPickingOutcome,
  formatAllowedPickingRangeLabel,
  formatPickingStageLabel,
  formatPickingViolationMessage,
  formatRequestedQuantityLabel,
  getLineUnitKind,
  getRequestedIntegerAmount,
  parsePickedIntegerDraft,
} from '../lib/quantities.js';

describe('picking quantity parsing, outcome classification, idempotency, and problem normalization', () => {
  it('strictly validates whole non-negative 32-bit integer picked quantities without truncation or clamping', () => {
    expect(parsePickedIntegerDraft('0', 'grams')).toEqual({
      valid: true,
      value: 0,
      error: null,
    });
    expect(parsePickedIntegerDraft('540', 'grams')).toEqual({
      valid: true,
      value: 540,
      error: null,
    });
    expect(parsePickedIntegerDraft('2147483647', 'pieces')).toEqual({
      valid: true,
      value: 2_147_483_647,
      error: null,
    });

    for (const invalidRaw of ['', '   ', '-1', '+5', '1.5', '2,5', '1e2', 'abc', '12g']) {
      const res = parsePickedIntegerDraft(invalidRaw, 'grams');
      expect(res.valid, `expected "${invalidRaw}" to be invalid`).toBe(false);
      expect(res.value).toBeNull();
      expect(res.error).toBeTruthy();
    }

    const overflow = parsePickedIntegerDraft('2147483648', 'pieces');
    expect(overflow.valid).toBe(false);
    expect(overflow.value).toBeNull();
    expect(overflow.error).toContain('2147483647');
  });

  it('classifies draft picking outcomes into incomplete, picked, and unfulfillable (BR-SHP-007)', () => {
    expect(classifyDraftPickingOutcome([])).toBe('incomplete');
    expect(classifyDraftPickingOutcome([500, null, 2])).toBe('incomplete');
    expect(classifyDraftPickingOutcome([0, 0, 0])).toBe('unfulfillable');
    expect(classifyDraftPickingOutcome([0, 0, 1])).toBe('picked');
    expect(classifyDraftPickingOutcome([540, 0, 2])).toBe('picked');
  });

  it('formats quantities, allowed ranges, stages, and violation items cleanly', () => {
    expect(getLineUnitKind({ grams: 500 })).toBe('grams');
    expect(getLineUnitKind({ pieces: 2 })).toBe('pieces');
    expect(getRequestedIntegerAmount({ grams: 500 })).toBe(500);
    expect(getRequestedIntegerAmount({ pieces: 2 })).toBe(2);
    expect(buildWireQuantity('grams', 480)).toEqual({ grams: 480 });
    expect(buildWireQuantity('pieces', 1)).toEqual({ pieces: 1 });

    expect(formatRequestedQuantityLabel({ grams: 500 })).toBe('500 g');
    expect(formatRequestedQuantityLabel({ pieces: 1 })).toBe('1 piece');
    expect(formatRequestedQuantityLabel({ pieces: 2 })).toBe('2 pieces');
    expect(formatAllowedPickingRangeLabel({ grams: 500 }, 550)).toBe('0 – 550 g (+10% tolerance)');
    expect(formatAllowedPickingRangeLabel({ grams: 500 }, null)).toBe('0 – 550 g (+10% tolerance)');
    expect(formatAllowedPickingRangeLabel({ pieces: 1 }, null)).toBe('0 – 1 piece');
    expect(formatAllowedPickingRangeLabel({ pieces: 2 }, null)).toBe('0 – 2 pieces');

    expect(formatPickingStageLabel('awaiting-picking')).toBe('Awaiting picking');
    expect(formatPickingStageLabel('picked')).toBe('Picked');
    expect(formatPickingStageLabel('unfulfillable')).toBe('Unfulfillable');
    expect(formatPickingStageLabel('cancelled')).toBe('Cancelled');
    expect(formatPickingStageLabel('custom')).toBe('custom');

    expect(
      formatPickingViolationMessage({
        code: 'weight-out-of-bounds',
        attributes: { product_code: 'PEAR-CONF', upper_weight_limit_grams: 550 },
      }),
    ).toContain('550 g');
    expect(
      formatPickingViolationMessage({
        code: 'piece-count-out-of-bounds',
        attributes: { product_code: 'OIL-OLIV-1L', requested_pieces: 2 },
      }),
    ).toContain('0 and 2');
    expect(
      formatPickingViolationMessage({
        code: 'line-not-covered',
        attributes: { product_code: 'APPL-GALA' },
      }),
    ).toContain('APPL-GALA');
  });

  it('tracks idempotency keys per logical intent and enriches refusal problems', async () => {
    expect(generateIdempotencyKey().length).toBeGreaterThan(8);
    let seq = 0;
    const tracker = createIdempotencyKeyTracker(() => `pick-key-${String(++seq)}`);

    const k1 = tracker.acquire('O-1001:540|0|2');
    expect(k1).toBe('pick-key-1');
    tracker.markTransientFailure();
    expect(tracker.acquire('O-1001:540|0|2')).toBe('pick-key-1');
    expect(tracker.acquire('O-1001:500|0|2')).toBe('pick-key-2');
    tracker.markSettled();
    expect(tracker.currentKey()).toBeNull();
    expect(tracker.acquire('O-1001:500|0|2')).toBe('pick-key-3');

    expect(isTransientRetryableStatus(undefined)).toBe(true);
    expect(isTransientRetryableStatus(0)).toBe(true);
    expect(isTransientRetryableStatus(429)).toBe(true);
    expect(isTransientRetryableStatus(503)).toBe(true);
    expect(isTransientRetryableStatus(422)).toBe(false);
    expect(isTransientRetryableStatus(409)).toBe(false);

    const cancelledProb = toStructuredProblem(
      new ProblemError(
        normalizeProblemPayload(409, {
          refusal: 'shipment-not-awaiting-picking',
          shipment_stage: 'cancelled',
        }),
      ),
    );
    expect(cancelledProb.detail).toContain('Return any gathered produce to warehouse stock');

    const cutoffProb = toStructuredProblem(
      new ProblemError(
        normalizeProblemPayload(409, {
          refusal: 'order-cut-off-not-reached',
          order_cut_off: '2026-03-03T20:00:00Z',
        }),
      ),
    );
    expect(cutoffProb.detail).toContain('2026-03-03T20:00:00Z');

    const client = createPickingApiClient('http://localhost');
    await expect(client.pickShipment('O-1001', { lines: [] }, '   ')).rejects.toMatchObject({
      problem: { code: 'request-identifier-blank', status: 400 },
    });
  });
});
