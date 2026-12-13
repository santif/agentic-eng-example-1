import { ProblemError, normalizeProblemPayload } from '@kit/http';
import { describe, expect, it } from 'vitest';

import {
  isCsrfRejectionProblem,
  isNotDispatchingCarrierProblem,
  toStructuredProblem,
} from '../lib/api.js';
import {
  carrierStageBadgeTone,
  formatCarrierStageLabel,
  formatDeliveryAddressLines,
  formatFailureReasonLabel,
  formatUtcRfc3339Seconds,
  isTransientRetryableStatus,
  parseStrictIsoDateFilter,
  parseUtcRfc3339SecondsDraft,
} from '../lib/timestamps.js';

describe('carrier UTC RFC 3339 timestamp validation, calendar date validation, and HTTP 403 problem discriminators', () => {
  it('validates optional YYYY-MM-DD calendar date filters and rejects impossible calendar dates without rollover', () => {
    expect(parseStrictIsoDateFilter('')).toEqual({
      valid: true,
      value: undefined,
      error: null,
    });
    expect(parseStrictIsoDateFilter('   ')).toEqual({
      valid: true,
      value: undefined,
      error: null,
    });
    expect(parseStrictIsoDateFilter('2026-03-04')).toEqual({
      valid: true,
      value: '2026-03-04',
      error: null,
    });
    // Leap-year Feb 29 valid on 2028, invalid on 2026
    expect(parseStrictIsoDateFilter('2028-02-29').valid).toBe(true);
    expect(parseStrictIsoDateFilter('2026-02-29').valid).toBe(false);

    for (const badDate of ['2026-02-30', '2026-04-31', '2026-13-01', '2026-00-10', '04/03/2026', '2026-3-4']) {
      const res = parseStrictIsoDateFilter(badDate);
      expect(res.valid, `expected "${badDate}" to be invalid`).toBe(false);
      expect(res.value).toBeUndefined();
      expect(res.error).toBeTruthy();
    }
  });

  it('strictly validates whole-second UTC RFC 3339 timestamps without silent fractional truncation or offset conversion', () => {
    expect(parseUtcRfc3339SecondsDraft('2026-03-05T08:15:00Z', 'Handover timestamp')).toEqual({
      valid: true,
      value: '2026-03-05T08:15:00Z',
      error: null,
    });

    for (const badTs of [
      '',
      '   ',
      '2026-03-05T08:15:00+01:00',
      '2026-03-05T08:15:00-03:00',
      '2026-03-05T08:15:00.123Z',
      '2026-03-05 08:15:00Z',
      '2026-02-30T08:15:00Z',
      '2026-03-05T24:00:00Z',
      '2026-03-05T08:60:00Z',
      '2026-03-05T08:15:60Z',
    ]) {
      const res = parseUtcRfc3339SecondsDraft(badTs, 'Handover timestamp');
      expect(res.valid, `expected "${badTs}" to be rejected`).toBe(false);
      expect(res.value).toBeNull();
      expect(res.error).toBeTruthy();
    }

    const formatted = formatUtcRfc3339Seconds(new Date(Date.UTC(2026, 2, 5, 8, 9, 4)));
    expect(formatted).toBe('2026-03-05T08:09:04Z');
  });

  it('formats stages, badge tones, failure reasons, addresses, and retryable statuses', () => {
    expect(formatCarrierStageLabel('picked')).toBe('Picked (ready)');
    expect(formatCarrierStageLabel('dispatched')).toBe('Dispatched');
    expect(formatCarrierStageLabel('delivered')).toBe('Delivered');
    expect(formatCarrierStageLabel('delivery-failed')).toBe('Delivery failed');
    expect(formatCarrierStageLabel('awaiting-picking')).toBe('Awaiting picking');
    expect(formatCarrierStageLabel('cancelled')).toBe('Cancelled');
    expect(formatCarrierStageLabel('unfulfillable')).toBe('Unfulfillable');
    expect(formatCarrierStageLabel('custom-stage')).toBe('custom-stage');

    expect(carrierStageBadgeTone('picked')).toBe('warning');
    expect(carrierStageBadgeTone('dispatched')).toBe('info');
    expect(carrierStageBadgeTone('delivered')).toBe('success');
    expect(carrierStageBadgeTone('delivery-failed')).toBe('danger');
    expect(carrierStageBadgeTone('other')).toBe('neutral');

    expect(formatFailureReasonLabel('recipient-absent')).toBe('Recipient absent');
    expect(formatFailureReasonLabel('parcel-damaged')).toBe('Parcel damaged');
    expect(formatFailureReasonLabel('parcel-lost')).toBe('Parcel lost');
    expect(formatFailureReasonLabel('other')).toBe('other');

    expect(
      formatDeliveryAddressLines({
        recipient_name: 'Ada Lovelace',
        street_and_number: '12 High St',
        city: 'London',
        postcode: 'SW1A 1AA',
      }),
    ).toEqual({
      recipient: 'Ada Lovelace',
      locality: '12 High St, London SW1A 1AA',
    });

    expect(isTransientRetryableStatus(undefined)).toBe(true);
    expect(isTransientRetryableStatus(0)).toBe(true);
    expect(isTransientRetryableStatus(429)).toBe(true);
    expect(isTransientRetryableStatus(503)).toBe(true);
    expect(isTransientRetryableStatus(403)).toBe(false);
    expect(isTransientRetryableStatus(422)).toBe(false);
  });

  it('strictly separates 403 csrf-rejected from 403 not-the-dispatching-carrier and enriches timestamp bounds problems', () => {
    const csrfProb = toStructuredProblem(
      new ProblemError(normalizeProblemPayload(403, { refusal: 'csrf-rejected' })),
    );
    const notDispatchingProb = toStructuredProblem(
      new ProblemError(normalizeProblemPayload(403, { refusal: 'not-the-dispatching-carrier' })),
    );

    expect(isCsrfRejectionProblem(csrfProb)).toBe(true);
    expect(isNotDispatchingCarrierProblem(csrfProb)).toBe(false);

    expect(isCsrfRejectionProblem(notDispatchingProb)).toBe(false);
    expect(isNotDispatchingCarrierProblem(notDispatchingProb)).toBe(true);
    expect(notDispatchingProb.detail).toContain('Only the carrier who recorded physical collection');

    const handoverBounds = toStructuredProblem(
      new ProblemError(
        normalizeProblemPayload(422, {
          refusal: 'handover-timestamp-out-of-bounds',
          earliest: '2026-03-04T21:00:00Z',
          latest: '2026-03-05T09:00:00Z',
        }),
      ),
    );
    expect(handoverBounds.detail).toContain('2026-03-04T21:00:00Z');
    expect(handoverBounds.detail).toContain('2026-03-05T09:00:00Z');

    const deliveryBounds = toStructuredProblem(
      new ProblemError(
        normalizeProblemPayload(422, {
          refusal: 'delivery-timestamp-out-of-bounds',
          earliest: '2026-03-04T07:30:00Z',
          latest: '2026-03-04T12:00:00Z',
        }),
      ),
    );
    expect(deliveryBounds.detail).toContain('2026-03-04T07:30:00Z');
    expect(deliveryBounds.detail).toContain('2026-03-04T12:00:00Z');

    const notPicked = toStructuredProblem(
      new ProblemError(
        normalizeProblemPayload(409, {
          refusal: 'shipment-not-picked',
          shipment_stage: 'awaiting-picking',
        }),
      ),
    );
    expect(notPicked.detail).toContain('Awaiting picking');
  });
});
