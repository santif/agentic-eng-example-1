export type CarrierVisibleStage = 'picked' | 'dispatched' | 'delivered' | 'delivery-failed';

export type DeliveryOutcomeChoice = 'delivered' | 'failed';

export type DeliveryFailureReason = 'recipient-absent' | 'parcel-damaged' | 'parcel-lost';

export type CarrierSortOrder = 'delivery_date_asc' | 'order_number_asc';

export interface ShipmentAddress {
  readonly recipient_name: string;
  readonly street_and_number: string;
  readonly city: string;
  readonly postcode: string;
}

export interface ParsedIsoDateResult {
  readonly valid: boolean;
  readonly value: string | undefined;
  readonly error: string | null;
}

export interface ParsedUtcTimestampResult {
  readonly valid: boolean;
  readonly value: string | null;
  readonly error: string | null;
}

const STRICT_ISO_DATE_RE = /^(\d{4})-(\d{2})-(\d{2})$/;
const STRICT_UTC_RFC3339_SECONDS_RE = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})Z$/;

function isValidCalendarDate(year: number, month: number, day: number): boolean {
  if (year < 1 || year > 9999 || month < 1 || month > 12 || day < 1 || day > 31) {
    return false;
  }
  const dt = new Date(Date.UTC(year, month - 1, day));
  dt.setUTCFullYear(year);
  return (
    dt.getUTCFullYear() === year && dt.getUTCMonth() === month - 1 && dt.getUTCDate() === day
  );
}

/**
 * Strictly validates an optional `YYYY-MM-DD` calendar date filter without silent rollover.
 */
export function parseStrictIsoDateFilter(rawInput: string): ParsedIsoDateResult {
  const trimmed = rawInput.trim();
  if (trimmed.length === 0) {
    return {
      valid: true,
      value: undefined,
      error: null,
    };
  }

  const m = STRICT_ISO_DATE_RE.exec(trimmed);
  if (!m) {
    return {
      valid: false,
      value: undefined,
      error: 'Enter a valid calendar date as YYYY-MM-DD (for example 2026-03-04).',
    };
  }

  const year = Number.parseInt(m[1]!, 10);
  const month = Number.parseInt(m[2]!, 10);
  const day = Number.parseInt(m[3]!, 10);
  if (!isValidCalendarDate(year, month, day)) {
    return {
      valid: false,
      value: undefined,
      error: `"${trimmed}" is not a real calendar date. Use YYYY-MM-DD.`,
    };
  }

  return {
    valid: true,
    value: trimmed,
    error: null,
  };
}

/**
 * Strictly validates a whole-second UTC RFC 3339 timestamp (`YYYY-MM-DDTHH:MM:SSZ`, ADR-0011)
 * without silent fractional-second truncation or offset conversion.
 */
export function parseUtcRfc3339SecondsDraft(
  rawInput: string,
  fieldLabel: string,
): ParsedUtcTimestampResult {
  const trimmed = rawInput.trim();
  if (trimmed.length === 0) {
    return {
      valid: false,
      value: null,
      error: `Enter ${fieldLabel} in UTC format YYYY-MM-DDTHH:MM:SSZ.`,
    };
  }

  const m = STRICT_UTC_RFC3339_SECONDS_RE.exec(trimmed);
  if (!m) {
    return {
      valid: false,
      value: null,
      error: `${fieldLabel} must use whole-second UTC format YYYY-MM-DDTHH:MM:SSZ (ending with Z).`,
    };
  }

  const year = Number.parseInt(m[1]!, 10);
  const month = Number.parseInt(m[2]!, 10);
  const day = Number.parseInt(m[3]!, 10);
  const hour = Number.parseInt(m[4]!, 10);
  const minute = Number.parseInt(m[5]!, 10);
  const second = Number.parseInt(m[6]!, 10);

  if (
    !isValidCalendarDate(year, month, day) ||
    hour > 23 ||
    minute > 59 ||
    second > 59
  ) {
    return {
      valid: false,
      value: null,
      error: `"${trimmed}" is not a valid UTC calendar timestamp. Use YYYY-MM-DDTHH:MM:SSZ.`,
    };
  }

  return {
    valid: true,
    value: trimmed,
    error: null,
  };
}

export function formatUtcRfc3339Seconds(date: Date = new Date()): string {
  const pad2 = (n: number) => String(n).padStart(2, '0');
  const pad4 = (n: number) => String(n).padStart(4, '0');
  return `${pad4(date.getUTCFullYear())}-${pad2(date.getUTCMonth() + 1)}-${pad2(date.getUTCDate())}T${pad2(date.getUTCHours())}:${pad2(date.getUTCMinutes())}:${pad2(date.getUTCSeconds())}Z`;
}

export function formatCarrierStageLabel(stage: CarrierVisibleStage | string): string {
  switch (stage) {
    case 'picked':
      return 'Picked (ready)';
    case 'dispatched':
      return 'Dispatched';
    case 'delivered':
      return 'Delivered';
    case 'delivery-failed':
      return 'Delivery failed';
    case 'awaiting-picking':
      return 'Awaiting picking';
    case 'cancelled':
      return 'Cancelled';
    case 'unfulfillable':
      return 'Unfulfillable';
    default:
      return stage;
  }
}

export function carrierStageBadgeTone(
  stage: CarrierVisibleStage | string,
): 'info' | 'warning' | 'success' | 'danger' | 'neutral' {
  switch (stage) {
    case 'picked':
      return 'warning';
    case 'dispatched':
      return 'info';
    case 'delivered':
      return 'success';
    case 'delivery-failed':
      return 'danger';
    default:
      return 'neutral';
  }
}

export function formatFailureReasonLabel(reason: DeliveryFailureReason | string): string {
  switch (reason) {
    case 'recipient-absent':
      return 'Recipient absent';
    case 'parcel-damaged':
      return 'Parcel damaged';
    case 'parcel-lost':
      return 'Parcel lost';
    default:
      return reason;
  }
}

export function formatDeliveryAddressLines(address: ShipmentAddress): {
  readonly recipient: string;
  readonly locality: string;
} {
  return {
    recipient: address.recipient_name,
    locality: `${address.street_and_number}, ${address.city} ${address.postcode}`,
  };
}

export function isTransientRetryableStatus(status: number | undefined): boolean {
  if (status === undefined || status === 0) {
    return true;
  }
  return status === 408 || status === 429 || status >= 500;
}
