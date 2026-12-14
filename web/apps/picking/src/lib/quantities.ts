import type { StructuredProblemItem } from '@kit/http';

export interface GramsWireQuantity {
  readonly grams: number;
}

export interface PiecesWireQuantity {
  readonly pieces: number;
}

export type WireQuantity = GramsWireQuantity | PiecesWireQuantity;

export type LineUnitKind = 'grams' | 'pieces';

export function isGramsQuantity(quantity: WireQuantity): quantity is GramsWireQuantity {
  return 'grams' in quantity && typeof quantity.grams === 'number';
}

export function getLineUnitKind(quantity: WireQuantity): LineUnitKind {
  return isGramsQuantity(quantity) ? 'grams' : 'pieces';
}

export function getRequestedIntegerAmount(quantity: WireQuantity): number {
  return isGramsQuantity(quantity) ? quantity.grams : quantity.pieces;
}

export function buildWireQuantity(unitKind: LineUnitKind, amount: number): WireQuantity {
  return unitKind === 'grams' ? { grams: amount } : { pieces: amount };
}

export function formatRequestedQuantityLabel(quantity: WireQuantity): string {
  if (isGramsQuantity(quantity)) {
    return `${String(quantity.grams)} g`;
  }
  return quantity.pieces === 1 ? '1 piece' : `${String(quantity.pieces)} pieces`;
}

export function formatAllowedPickingRangeLabel(
  requestedQuantity: WireQuantity,
  upperWeightLimitGrams: number | null,
): string {
  if (isGramsQuantity(requestedQuantity)) {
    const upper = upperWeightLimitGrams ?? requestedQuantity.grams + Math.floor(requestedQuantity.grams / 10);
    return `0 – ${String(upper)} g (+10% tolerance)`;
  }
  const reqPieces = requestedQuantity.pieces;
  return reqPieces === 1 ? '0 – 1 piece' : `0 – ${String(reqPieces)} pieces`;
}

export interface ParsedPickedIntegerResult {
  readonly valid: boolean;
  readonly value: number | null;
  readonly error: string | null;
}

const MAX_DOMAIN_I32 = 2_147_483_647;
const STRICT_NON_NEGATIVE_INT_RE = /^\d+$/;

/**
 * Strictly parses a picker-entered quantity draft as a non-negative 32-bit integer
 * without decimal truncation, scientific notation, sign prefixes, or silent clamping.
 */
export function parsePickedIntegerDraft(
  rawInput: string,
  unitKind: LineUnitKind,
): ParsedPickedIntegerResult {
  const unitNoun = unitKind === 'grams' ? 'grams' : 'pieces';
  const exampleVal = unitKind === 'grams' ? '500' : '2';
  const trimmed = rawInput.trim();

  if (trimmed.length === 0) {
    return {
      valid: false,
      value: null,
      error: `Enter a whole non-negative integer in ${unitNoun} (0 or greater).`,
    };
  }

  if (!STRICT_NON_NEGATIVE_INT_RE.test(trimmed)) {
    return {
      valid: false,
      value: null,
      error: `Enter a whole non-negative number in ${unitNoun} using digits only (for example ${exampleVal}).`,
    };
  }

  const parsed = Number(trimmed);
  if (!Number.isSafeInteger(parsed) || parsed < 0 || parsed > MAX_DOMAIN_I32) {
    return {
      valid: false,
      value: null,
      error: `Picked quantity in ${unitNoun} exceeds the maximum supported integer (${String(MAX_DOMAIN_I32)}).`,
    };
  }

  return {
    valid: true,
    value: parsed,
    error: null,
  };
}

export type DraftPickingOutcome = 'incomplete' | 'picked' | 'unfulfillable';

/**
 * Classifies a complete draft picking result according to BR-SHP-007:
 * - `'incomplete'` when any line does not yet have a valid non-negative integer.
 * - `'unfulfillable'` when every line has a valid integer equal to `0`.
 * - `'picked'` when all lines have valid integers and at least one line is `> 0`.
 */
export function classifyDraftPickingOutcome(
  parsedLineAmounts: ReadonlyArray<number | null>,
): DraftPickingOutcome {
  if (parsedLineAmounts.length === 0) {
    return 'incomplete';
  }
  let anyPositive = false;
  for (const val of parsedLineAmounts) {
    if (val === null) {
      return 'incomplete';
    }
    if (val > 0) {
      anyPositive = true;
    }
  }
  return anyPositive ? 'picked' : 'unfulfillable';
}

export function formatPickingStageLabel(stage: string): string {
  switch (stage) {
    case 'awaiting-picking':
      return 'Awaiting picking';
    case 'picked':
      return 'Picked';
    case 'unfulfillable':
      return 'Unfulfillable';
    case 'dispatched':
      return 'Dispatched';
    case 'delivered':
      return 'Delivered';
    case 'delivery-failed':
      return 'Delivery failed';
    case 'cancelled':
      return 'Cancelled';
    default:
      return stage;
  }
}

export function formatPickingViolationMessage(item: StructuredProblemItem): string {
  if (item.message && item.message.trim().length > 0) {
    return item.message;
  }
  const code =
    typeof item.attributes.product_code === 'string' ? item.attributes.product_code : 'line';
  const upperGrams =
    typeof item.attributes.upper_weight_limit_grams === 'number'
      ? item.attributes.upper_weight_limit_grams
      : null;
  const reqPieces =
    typeof item.attributes.requested_pieces === 'number' ? item.attributes.requested_pieces : null;

  switch (item.code) {
    case 'weight-out-of-bounds':
      return upperGrams !== null
        ? `${code}: picked weight must be between 0 g and ${String(upperGrams)} g.`
        : `${code}: picked weight exceeds the allowed upper weight limit.`;
    case 'weight-required':
      return upperGrams !== null
        ? `${code}: weighed product requires picked quantity in grams (0 – ${String(upperGrams)} g).`
        : `${code}: weighed product requires picked quantity in grams.`;
    case 'piece-count-out-of-bounds':
      return reqPieces !== null
        ? `${code}: picked piece count must be between 0 and ${String(reqPieces)}.`
        : `${code}: picked piece count exceeds the requested quantity.`;
    case 'piece-count-required':
      return reqPieces !== null
        ? `${code}: unit product requires picked quantity in pieces (0 – ${String(reqPieces)}).`
        : `${code}: unit product requires picked quantity in pieces.`;
    case 'line-not-covered':
      return `${code}: every shipment line must be included in the picking result.`;
    case 'line-repeated':
      return `${code}: duplicate product line entry in picking result.`;
    case 'line-not-on-shipment':
      return `${code}: product is not part of this shipment.`;
    case 'product-code-blank':
      return item.position !== undefined
        ? `Line #${String(item.position)}: product code cannot be blank.`
        : 'Product code cannot be blank.';
    default:
      return `${code}: ${item.code}`;
  }
}
