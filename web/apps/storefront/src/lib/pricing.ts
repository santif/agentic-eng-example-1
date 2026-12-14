import type { StructuredProblemItem } from '@kit/http';
import { formatMinorUnitsToDecimal } from '@kit/ui';

export type SellingMethod = 'weighed' | 'unit';

export type CatalogueSortOrder = 'name_asc' | 'code_asc' | 'price_asc' | 'price_desc';

export type OrderStageValue =
  | 'awaiting-payment'
  | 'confirmed'
  | 'finalized'
  | 'dispatched'
  | 'delivered'
  | 'undelivered'
  | 'cancelled';

export type CustomerOrderSortOrder = 'placed_at_desc' | 'delivery_date_asc';

export type LineRefundReason = 'damaged' | 'poor-quality' | 'wrong-product';

export interface GramsWireQuantity {
  readonly grams: number;
}

export interface PiecesWireQuantity {
  readonly pieces: number;
}

export type WireQuantity = GramsWireQuantity | PiecesWireQuantity;

export const MINIMUM_ORDER_VALUE_CENTS = 1_500;
export const FREE_DELIVERY_THRESHOLD_CENTS = 4_000;
export const STANDARD_DELIVERY_FEE_CENTS = 490;

export const WEIGHED_MIN_GRAMS = 50;
export const WEIGHED_MAX_GRAMS = 10_000;
export const WEIGHED_STEP_GRAMS = 50;

export const UNIT_MIN_PIECES = 1;
export const UNIT_MAX_PIECES = 50;

export function isGramsQuantity(quantity: WireQuantity): quantity is GramsWireQuantity {
  return 'grams' in quantity && typeof quantity.grams === 'number';
}

export function formatWireQuantityLabel(quantity: WireQuantity): string {
  if (isGramsQuantity(quantity)) {
    return `${String(quantity.grams)} g`;
  }
  return quantity.pieces === 1 ? '1 piece' : `${String(quantity.pieces)} pieces`;
}

export function formatEuroCents(cents: number): string {
  const negative = cents < 0;
  const abs = Math.abs(cents);
  return `${negative ? '-' : ''}€${formatMinorUnitsToDecimal(abs, 2)}`;
}

export function formatProductPriceLabel(priceCents: number, sellingMethod: SellingMethod): string {
  const amount = formatEuroCents(priceCents);
  return sellingMethod === 'weighed' ? `${amount} / kg` : `${amount} / piece`;
}

export interface BasketLineItem {
  readonly productCode: string;
  readonly productName: string;
  readonly sellingMethod: SellingMethod;
  readonly agreedPriceCents: number;
  readonly quantity: number;
  readonly externalRevision?: number;
}

export interface PricedBasketLine extends BasketLineItem {
  readonly estimatedAmountCents: number;
  readonly upperWeightLimitGrams: number | null;
}

export interface BasketPricingSummary {
  readonly lines: ReadonlyArray<PricedBasketLine>;
  readonly estimatedMerchandiseTotalCents: number;
  readonly deliveryFeeCents: number;
  readonly estimatedTotalCents: number;
  readonly maximumMerchandiseTotalCents: number;
  readonly maximumTotalCents: number;
  readonly meetsMinimumOrderValue: boolean;
  readonly remainingForMinimumCents: number;
  readonly remainingForFreeDeliveryCents: number;
}

export function exactRequestedMillicents(
  agreedPriceCents: number,
  sellingMethod: SellingMethod,
  quantity: number,
): number {
  return sellingMethod === 'weighed'
    ? agreedPriceCents * quantity
    : agreedPriceCents * quantity * 1_000;
}

export function exactMaximumMillicents(
  agreedPriceCents: number,
  sellingMethod: SellingMethod,
  quantity: number,
): number {
  if (sellingMethod === 'weighed') {
    const upperGrams = quantity + Math.floor(quantity / 10);
    return agreedPriceCents * upperGrams;
  }
  return agreedPriceCents * quantity * 1_000;
}

export function roundHalfUpCents(millicents: number): number {
  return Math.floor((millicents + 500) / 1_000);
}

/**
 * Allocates rounded merchandise total across lines via Hamilton / largest-remainder method,
 * breaking equal remainder ties by ascending line position (`BR-ORD-012`).
 */
export function allocateLineAmounts(
  exactLinesMillicents: ReadonlyArray<number>,
): { readonly totalCents: number; readonly lineAmountsCents: ReadonlyArray<number> } {
  if (exactLinesMillicents.length === 0) {
    return { totalCents: 0, lineAmountsCents: [] };
  }
  const totalMc = exactLinesMillicents.reduce((acc, mc) => acc + mc, 0);
  const totalCents = roundHalfUpCents(totalMc);
  const floors = exactLinesMillicents.map((mc) => Math.floor(mc / 1_000));
  const floorSum = floors.reduce((acc, c) => acc + c, 0);
  const remainderCents = Math.max(0, totalCents - floorSum);

  const ranked = exactLinesMillicents
    .map((mc, idx) => ({ idx, remainder: mc % 1_000 }))
    .sort((a, b) => (b.remainder !== a.remainder ? b.remainder - a.remainder : a.idx - b.idx));

  for (let i = 0; i < remainderCents && i < ranked.length; i += 1) {
    const target = ranked[i]!;
    floors[target.idx] = (floors[target.idx] ?? 0) + 1;
  }

  return { totalCents, lineAmountsCents: floors };
}

export function computeDeliveryFeeCents(estimatedMerchandiseTotalCents: number): number {
  return estimatedMerchandiseTotalCents >= FREE_DELIVERY_THRESHOLD_CENTS
    ? 0
    : STANDARD_DELIVERY_FEE_CENTS;
}

export function computeBasketPricingSummary(
  lines: ReadonlyArray<BasketLineItem>,
): BasketPricingSummary {
  if (lines.length === 0) {
    return {
      lines: [],
      estimatedMerchandiseTotalCents: 0,
      deliveryFeeCents: 0,
      estimatedTotalCents: 0,
      maximumMerchandiseTotalCents: 0,
      maximumTotalCents: 0,
      meetsMinimumOrderValue: false,
      remainingForMinimumCents: MINIMUM_ORDER_VALUE_CENTS,
      remainingForFreeDeliveryCents: FREE_DELIVERY_THRESHOLD_CENTS,
    };
  }

  const exactEst = lines.map((line) =>
    exactRequestedMillicents(line.agreedPriceCents, line.sellingMethod, line.quantity),
  );
  const { totalCents: estimatedMerchandiseTotalCents, lineAmountsCents } =
    allocateLineAmounts(exactEst);
  const deliveryFeeCents = computeDeliveryFeeCents(estimatedMerchandiseTotalCents);
  const estimatedTotalCents = estimatedMerchandiseTotalCents + deliveryFeeCents;

  const exactMaxSum = lines.reduce(
    (acc, line) =>
      acc + exactMaximumMillicents(line.agreedPriceCents, line.sellingMethod, line.quantity),
    0,
  );
  const maximumMerchandiseTotalCents = roundHalfUpCents(exactMaxSum);
  const maximumTotalCents = maximumMerchandiseTotalCents + deliveryFeeCents;

  const pricedLines: PricedBasketLine[] = lines.map((line, idx) => ({
    ...line,
    estimatedAmountCents: lineAmountsCents[idx] ?? 0,
    upperWeightLimitGrams:
      line.sellingMethod === 'weighed' ? line.quantity + Math.floor(line.quantity / 10) : null,
  }));

  return {
    lines: pricedLines,
    estimatedMerchandiseTotalCents,
    deliveryFeeCents,
    estimatedTotalCents,
    maximumMerchandiseTotalCents,
    maximumTotalCents,
    meetsMinimumOrderValue: estimatedMerchandiseTotalCents >= MINIMUM_ORDER_VALUE_CENTS,
    remainingForMinimumCents: Math.max(
      0,
      MINIMUM_ORDER_VALUE_CENTS - estimatedMerchandiseTotalCents,
    ),
    remainingForFreeDeliveryCents: Math.max(
      0,
      FREE_DELIVERY_THRESHOLD_CENTS - estimatedMerchandiseTotalCents,
    ),
  };
}

export interface ParsedQuantityDraftResult {
  readonly valid: boolean;
  readonly value: number | null;
  readonly error: string | null;
}

const STRICT_POSITIVE_DIGITS_RE = /^\d+$/;

/**
 * Strictly parses a customer-entered quantity draft without decimal truncation, scientific notation,
 * or silent clamping, and enforces `BR-ORD-005` (`50..=10,000 g` in `50 g` increments) for weighed
 * products and `BR-ORD-006` (`1..=50` pieces) for unit products.
 */
export function parseStrictBasketQuantityDraft(
  rawInput: string,
  sellingMethod: SellingMethod,
): ParsedQuantityDraftResult {
  const unitNoun = sellingMethod === 'weighed' ? 'grams' : 'pieces';
  const exampleVal = sellingMethod === 'weighed' ? '500' : '2';
  const trimmed = rawInput.trim();

  if (trimmed.length === 0) {
    return {
      valid: false,
      value: null,
      error: `Enter a whole number of ${unitNoun} using digits only (for example ${exampleVal}).`,
    };
  }

  if (!STRICT_POSITIVE_DIGITS_RE.test(trimmed)) {
    return {
      valid: false,
      value: null,
      error: `Enter a whole number of ${unitNoun} using digits only (for example ${exampleVal}).`,
    };
  }

  const parsed = Number(trimmed);
  if (!Number.isSafeInteger(parsed)) {
    return {
      valid: false,
      value: null,
      error: `Quantity in ${unitNoun} is out of bounds.`,
    };
  }

  if (sellingMethod === 'weighed') {
    if (parsed < WEIGHED_MIN_GRAMS || parsed > WEIGHED_MAX_GRAMS) {
      return {
        valid: false,
        value: null,
        error: `Weighed quantity must be between ${String(WEIGHED_MIN_GRAMS)} g and ${String(WEIGHED_MAX_GRAMS)} g in 50 g steps.`,
      };
    }
    if (parsed % WEIGHED_STEP_GRAMS !== 0) {
      return {
        valid: false,
        value: null,
        error: 'Weighed quantity must be a multiple of 50 g (for example 250 g or 500 g).',
      };
    }
  } else if (parsed < UNIT_MIN_PIECES || parsed > UNIT_MAX_PIECES) {
    return {
      valid: false,
      value: null,
      error: `Unit quantity must be between ${String(UNIT_MIN_PIECES)} and ${String(UNIT_MAX_PIECES)} pieces.`,
    };
  }

  return {
    valid: true,
    value: parsed,
    error: null,
  };
}

export function buildWireRequestedQuantity(
  sellingMethod: SellingMethod,
  quantity: number,
): WireQuantity {
  return sellingMethod === 'weighed' ? { grams: quantity } : { pieces: quantity };
}

export interface ParsedIsoDateResult {
  readonly valid: boolean;
  readonly value: string | null;
  readonly error: string | null;
}

const STRICT_ISO_DATE_RE = /^(\d{4})-(\d{2})-(\d{2})$/;

export function parseStrictDeliveryDate(rawInput: string): ParsedIsoDateResult {
  const trimmed = rawInput.trim();
  if (trimmed.length === 0) {
    return {
      valid: false,
      value: null,
      error: 'Enter a scheduled delivery date in YYYY-MM-DD format.',
    };
  }
  const match = STRICT_ISO_DATE_RE.exec(trimmed);
  if (!match) {
    return {
      valid: false,
      value: null,
      error: 'Delivery date must use strict YYYY-MM-DD format (for example 2026-03-06).',
    };
  }
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const utc = new Date(Date.UTC(year, month - 1, day));
  if (
    year < 1 ||
    month < 1 ||
    month > 12 ||
    day < 1 ||
    utc.getUTCFullYear() !== year ||
    utc.getUTCMonth() + 1 !== month ||
    utc.getUTCDate() !== day
  ) {
    return {
      valid: false,
      value: null,
      error: 'Delivery date must be a real calendar date in YYYY-MM-DD format.',
    };
  }
  return {
    valid: true,
    value: trimmed,
    error: null,
  };
}

export function hasVisibleUnicodeChars(raw: string): boolean {
  for (const ch of raw) {
    const cp = ch.codePointAt(0) ?? 0;
    const isControl = (cp >= 0x00 && cp <= 0x1f) || cp === 0x7f || (cp >= 0x80 && cp <= 0x9f);
    if (!isControl && ch.trim().length > 0) {
      return true;
    }
  }
  return false;
}

export function formatOrderStageLabel(stage: string): string {
  switch (stage) {
    case 'awaiting-payment':
      return 'Awaiting payment';
    case 'confirmed':
      return 'Confirmed';
    case 'finalized':
      return 'Finalized';
    case 'dispatched':
      return 'Dispatched';
    case 'delivered':
      return 'Delivered';
    case 'undelivered':
      return 'Undelivered';
    case 'cancelled':
      return 'Cancelled';
    default:
      return stage;
  }
}

export function orderStageBadgeTone(
  stage: string,
): 'neutral' | 'info' | 'success' | 'warning' | 'danger' {
  switch (stage) {
    case 'awaiting-payment':
      return 'warning';
    case 'confirmed':
    case 'finalized':
    case 'dispatched':
      return 'info';
    case 'delivered':
      return 'success';
    case 'undelivered':
    case 'cancelled':
      return 'danger';
    default:
      return 'neutral';
  }
}

export function formatPaymentStatusLabel(status: string): string {
  switch (status) {
    case 'open':
      return 'Open (unpaid)';
    case 'authorized':
      return 'Authorized';
    case 'captured':
      return 'Captured';
    case 'voided':
      return 'Voided (released)';
    case 'closed-at-zero':
      return 'Closed at €0.00';
    default:
      return status;
  }
}

export function formatCancellationReasonLabel(reason: string): string {
  switch (reason) {
    case 'customer-request':
      return 'Customer request';
    case 'payment-lapsed':
      return 'Payment window lapsed';
    case 'shipment-unfulfillable':
      return 'Warehouse shortage (unfulfillable)';
    default:
      return reason;
  }
}

export function formatRefundReasonLabel(reason: string): string {
  switch (reason) {
    case 'damaged':
      return 'Damaged item';
    case 'poor-quality':
      return 'Poor quality';
    case 'wrong-product':
      return 'Wrong product';
    default:
      return reason;
  }
}

export function formatShipmentFailureReasonLabel(reason: string): string {
  switch (reason) {
    case 'recipient-absent':
      return 'Recipient absent';
    case 'parcel-damaged':
      return 'Parcel damaged in transit';
    case 'parcel-lost':
      return 'Parcel lost in transit';
    default:
      return reason;
  }
}

export function formatPlacementViolationMessage(item: StructuredProblemItem): string {
  if (item.message && item.message.trim().length > 0) {
    return item.message;
  }
  const productCode =
    typeof item.attributes.product_code === 'string' ? item.attributes.product_code : null;
  const field =
    item.field ?? (typeof item.attributes.field === 'string' ? item.attributes.field : null);
  const cutOff =
    typeof item.attributes.order_cut_off === 'string' ? item.attributes.order_cut_off : null;

  switch (item.code) {
    case 'no-order-line':
      return 'Add at least one product line to your basket before placing an order.';
    case 'product-repeated':
      return productCode
        ? `${productCode}: combine repeated entries into a single basket line.`
        : 'Each product may appear on at most one order line.';
    case 'product-not-on-offer':
      return productCode
        ? `${productCode}: this product is no longer on offer — remove it from your basket to continue.`
        : 'One or more products in your basket are no longer on offer.';
    case 'weight-out-of-bounds':
      return productCode
        ? `${productCode}: weighed quantity must be between 50 g and 10,000 g in 50 g increments.`
        : 'Weighed quantity must be between 50 g and 10,000 g in 50 g increments.';
    case 'piece-count-out-of-bounds':
      return productCode
        ? `${productCode}: unit quantity must be between 1 and 50 pieces.`
        : 'Unit quantity must be between 1 and 50 pieces.';
    case 'measure-mismatch':
      return productCode
        ? `${productCode}: requested quantity unit does not match the product selling method.`
        : 'Requested quantity unit does not match the product selling method.';
    case 'address-field-blank':
      return field
        ? `Delivery address field "${field.replace(/_/g, ' ')}" cannot be blank.`
        : 'All four delivery address fields are required.';
    case 'delivery-note-invalid':
      return 'Delivery note must be 1 to 200 characters, without leading or trailing spaces or control characters.';
    case 'order-cut-off-reached':
      return cutOff
        ? `Order cut-off (${cutOff}) has already passed for the selected delivery date. Choose a later delivery date.`
        : 'Order cut-off has already passed for the selected delivery date.';
    default:
      return productCode ? `${productCode}: ${item.code}` : item.code;
  }
}
