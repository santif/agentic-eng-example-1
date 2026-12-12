import { formatMinorUnitsToDecimal, parseDecimalToMinorUnits } from '@kit/ui';

export type SellingMethod = 'weighed' | 'unit';
export type OfferStatus = 'on-offer' | 'withdrawn';

/**
 * Formats integer price cents into an exact two-decimal amount string (`201` -> `"2.01"`),
 * guarding `Number.isSafeInteger` without throwing unhandled exceptions on out-of-range inputs.
 */
export function formatCentsDecimal(priceCents: number): string {
  if (!Number.isSafeInteger(priceCents) || priceCents < 0) {
    return '—';
  }
  return formatMinorUnitsToDecimal(priceCents, 2);
}

/**
 * Formats integer price cents together with the product's permanent selling method unit
 * (`"2.01 / kg"` for `weighed`, `"8.90 / unit"` for `unit`).
 */
export function formatProductPriceLabel(priceCents: number, sellingMethod: SellingMethod): string {
  const unitSuffix = sellingMethod === 'weighed' ? 'kg' : 'unit';
  return `${formatCentsDecimal(priceCents)} / ${unitSuffix}`;
}

export function formatSellingMethodLabel(sellingMethod: SellingMethod): string {
  return sellingMethod === 'weighed' ? 'Weighed (per kg)' : 'Unit (per item)';
}

export function formatOfferStatusLabel(offerStatus: OfferStatus): string {
  return offerStatus === 'on-offer' ? 'On offer' : 'Withdrawn';
}

/**
 * Parses a decimal string into exact integer cents (`"3.45"` -> `345`) without float multiplication.
 */
export function parsePriceInputToCents(raw: string): number | null {
  return parseDecimalToMinorUnits(raw, 2);
}
