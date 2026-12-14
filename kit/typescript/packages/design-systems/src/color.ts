export interface OklchChannels {
  readonly l: number;
  readonly c: number;
  readonly h: number;
  readonly alpha: number;
}

export interface SrgbChannels {
  readonly r: number;
  readonly g: number;
  readonly b: number;
  readonly inGamut: boolean;
}

const OKLCH_RE =
  /^oklch\(\s*([0-9]*\.?[0-9]+%?)\s+([0-9]*\.?[0-9]+)\s+([0-9]*\.?[0-9]+)(?:\s*\/\s*([0-9]*\.?[0-9]+%?))?\s*\)$/i;

/**
 * Parses a canonical CSS `oklch(L C H)` or `oklch(L C H / A)` token string.
 */
export function parseOklch(value: string): OklchChannels {
  const match = OKLCH_RE.exec(value.trim());
  if (!match) {
    throw new Error(`Invalid OKLCH token value: "${value}"`);
  }
  const rawL = match[1]!;
  const rawC = match[2]!;
  const rawH = match[3]!;
  const rawA = match[4];

  const l = rawL.endsWith('%') ? Number.parseFloat(rawL) / 100 : Number.parseFloat(rawL);
  const c = Number.parseFloat(rawC);
  const h = Number.parseFloat(rawH);
  const alpha =
    rawA === undefined
      ? 1
      : rawA.endsWith('%')
        ? Number.parseFloat(rawA) / 100
        : Number.parseFloat(rawA);

  if (
    Number.isNaN(l) ||
    Number.isNaN(c) ||
    Number.isNaN(h) ||
    Number.isNaN(alpha) ||
    l < 0 ||
    l > 1 ||
    c < 0 ||
    alpha < 0 ||
    alpha > 1
  ) {
    throw new Error(`Out-of-range OKLCH channels in "${value}"`);
  }

  return { l, c, h: ((h % 360) + 360) % 360, alpha };
}

function linearToSrgbChannel(linear: number): number {
  const clamped = Math.min(1, Math.max(0, linear));
  return clamped <= 0.0031308 ? 12.92 * clamped : 1.055 * Math.pow(clamped, 1 / 2.4) - 0.055;
}

/**
 * Converts OKLCH channels to 0..1 gamma-encoded sRGB using Björn Ottosson's OKLab matrices,
 * reporting whether the un-clamped linear channels stayed within sRGB gamut tolerance.
 */
export function oklchToSrgb(oklch: OklchChannels): SrgbChannels {
  const rad = (oklch.h * Math.PI) / 180;
  const a = oklch.c * Math.cos(rad);
  const b = oklch.c * Math.sin(rad);

  const lPrime = oklch.l + 0.3963377774 * a + 0.2158037573 * b;
  const mPrime = oklch.l - 0.1055613458 * a - 0.0638541728 * b;
  const sPrime = oklch.l - 0.0894841775 * a - 1.291485548 * b;

  const lLin = lPrime * lPrime * lPrime;
  const mLin = mPrime * mPrime * mPrime;
  const sLin = sPrime * sPrime * sPrime;

  const rLin = +4.0767416621 * lLin - 3.3077115913 * mLin + 0.2309699292 * sLin;
  const gLin = -1.2684380046 * lLin + 2.6097574011 * mLin - 0.3413193965 * sLin;
  const bLin = -0.0041960863 * lLin - 0.7034186147 * mLin + 1.707614701 * sLin;

  const eps = 0.002;
  const inGamut =
    rLin >= -eps &&
    rLin <= 1 + eps &&
    gLin >= -eps &&
    gLin <= 1 + eps &&
    bLin >= -eps &&
    bLin <= 1 + eps;

  return {
    r: linearToSrgbChannel(rLin),
    g: linearToSrgbChannel(gLin),
    b: linearToSrgbChannel(bLin),
    inGamut,
  };
}

function srgbToWcagLuminanceChannel(channel: number): number {
  return channel <= 0.04045 ? channel / 12.92 : Math.pow((channel + 0.055) / 1.055, 2.4);
}

/**
 * Computes WCAG 2.1 relative luminance (0..1) for an OKLCH token string.
 */
export function oklchRelativeLuminance(oklchToken: string): number {
  const srgb = oklchToSrgb(parseOklch(oklchToken));
  const r = srgbToWcagLuminanceChannel(srgb.r);
  const g = srgbToWcagLuminanceChannel(srgb.g);
  const b = srgbToWcagLuminanceChannel(srgb.b);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/**
 * Computes the WCAG 2.1 contrast ratio (1..21) between two OKLCH token strings.
 */
export function oklchContrastRatio(foregroundOklch: string, backgroundOklch: string): number {
  const lumA = oklchRelativeLuminance(foregroundOklch);
  const lumB = oklchRelativeLuminance(backgroundOklch);
  const lighter = Math.max(lumA, lumB);
  const darker = Math.min(lumA, lumB);
  return (lighter + 0.05) / (darker + 0.05);
}
