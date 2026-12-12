export const DESIGN_SYSTEM_IDS = ['atelier', 'ledger', 'tactile'] as const;
export type DesignSystemId = (typeof DESIGN_SYSTEM_IDS)[number];

export const COLOR_MODES = ['light', 'dark'] as const;
export type ColorMode = (typeof COLOR_MODES)[number];

export const SEMANTIC_COLOR_TOKEN_KEYS = [
  '--ds-background',
  '--ds-foreground',
  '--ds-surface',
  '--ds-surface-foreground',
  '--ds-surface-raised',
  '--ds-surface-raised-foreground',
  '--ds-surface-muted',
  '--ds-surface-muted-foreground',
  '--ds-primary',
  '--ds-primary-foreground',
  '--ds-secondary',
  '--ds-secondary-foreground',
  '--ds-accent',
  '--ds-accent-foreground',
  '--ds-success',
  '--ds-success-foreground',
  '--ds-warning',
  '--ds-warning-foreground',
  '--ds-danger',
  '--ds-danger-foreground',
  '--ds-info',
  '--ds-info-foreground',
  '--ds-border',
  '--ds-border-strong',
  '--ds-input',
  '--ds-ring',
] as const;

export const SEMANTIC_TYPOGRAPHY_TOKEN_KEYS = [
  '--ds-font-sans',
  '--ds-font-display',
  '--ds-font-mono',
  '--ds-text-base',
  '--ds-line-height-base',
  '--ds-tracking-display',
  '--ds-font-numeric',
] as const;

export const SEMANTIC_GEOMETRY_TOKEN_KEYS = [
  '--ds-radius-control',
  '--ds-radius-surface',
  '--ds-radius-pill',
  '--ds-border-width',
  '--ds-focus-ring-width',
  '--ds-focus-ring-offset',
] as const;

export const SEMANTIC_DENSITY_TOKEN_KEYS = [
  '--ds-control-height-sm',
  '--ds-control-height-md',
  '--ds-control-height-lg',
  '--ds-space-unit',
  '--ds-cell-pad-x',
  '--ds-cell-pad-y',
  '--ds-container-pad',
] as const;

export const SEMANTIC_ELEVATION_TOKEN_KEYS = [
  '--ds-shadow-surface',
  '--ds-shadow-raised',
  '--ds-duration-fast',
  '--ds-duration-normal',
  '--ds-easing-standard',
] as const;

export const ALL_SEMANTIC_TOKEN_KEYS = [
  ...SEMANTIC_COLOR_TOKEN_KEYS,
  ...SEMANTIC_TYPOGRAPHY_TOKEN_KEYS,
  ...SEMANTIC_GEOMETRY_TOKEN_KEYS,
  ...SEMANTIC_DENSITY_TOKEN_KEYS,
  ...SEMANTIC_ELEVATION_TOKEN_KEYS,
] as const;

export type SemanticColorTokenKey = (typeof SEMANTIC_COLOR_TOKEN_KEYS)[number];
export type SemanticTypographyTokenKey = (typeof SEMANTIC_TYPOGRAPHY_TOKEN_KEYS)[number];
export type SemanticGeometryTokenKey = (typeof SEMANTIC_GEOMETRY_TOKEN_KEYS)[number];
export type SemanticDensityTokenKey = (typeof SEMANTIC_DENSITY_TOKEN_KEYS)[number];
export type SemanticElevationTokenKey = (typeof SEMANTIC_ELEVATION_TOKEN_KEYS)[number];
export type SemanticTokenKey = (typeof ALL_SEMANTIC_TOKEN_KEYS)[number];

export type SemanticColorTokens = Readonly<Record<SemanticColorTokenKey, string>>;
export type SemanticStructuralTokens = Readonly<
  Record<
    | SemanticTypographyTokenKey
    | SemanticGeometryTokenKey
    | SemanticDensityTokenKey
    | SemanticElevationTokenKey,
    string
  >
>;
export type SemanticTokenMap = Readonly<Record<SemanticTokenKey, string>>;

export interface DesignSystemPreset {
  readonly id: DesignSystemId;
  readonly label: string;
  readonly summary: string;
  readonly structural: SemanticStructuralTokens;
  readonly modes: Readonly<Record<ColorMode, SemanticColorTokens>>;
}

const ATELIER_STRUCTURAL: SemanticStructuralTokens = {
  '--ds-font-sans': '"Plus Jakarta Sans", "Inter", system-ui, -apple-system, sans-serif',
  '--ds-font-display': '"Fraunces", "Iowan Old Style", "Georgia", serif',
  '--ds-font-mono': '"JetBrains Mono", "Fira Code", ui-monospace, monospace',
  '--ds-text-base': '1rem',
  '--ds-line-height-base': '1.6',
  '--ds-tracking-display': '-0.02em',
  '--ds-font-numeric': 'tabular-nums',
  '--ds-radius-control': '0.625rem',
  '--ds-radius-surface': '1rem',
  '--ds-radius-pill': '9999px',
  '--ds-border-width': '1px',
  '--ds-focus-ring-width': '2px',
  '--ds-focus-ring-offset': '2px',
  '--ds-control-height-sm': '2.25rem',
  '--ds-control-height-md': '2.625rem',
  '--ds-control-height-lg': '3.125rem',
  '--ds-space-unit': '0.25rem',
  '--ds-cell-pad-x': '1rem',
  '--ds-cell-pad-y': '0.875rem',
  '--ds-container-pad': '2rem',
  '--ds-shadow-surface': '0 2px 10px -2px oklch(0.2 0.02 65 / 0.08)',
  '--ds-shadow-raised': '0 14px 32px -6px oklch(0.18 0.02 65 / 0.16)',
  '--ds-duration-fast': '140ms',
  '--ds-duration-normal': '220ms',
  '--ds-easing-standard': 'cubic-bezier(0.22, 1, 0.36, 1)',
};

const LEDGER_STRUCTURAL: SemanticStructuralTokens = {
  '--ds-font-sans': '"IBM Plex Sans", "Inter", system-ui, -apple-system, sans-serif',
  '--ds-font-display': '"IBM Plex Sans", "Inter", system-ui, sans-serif',
  '--ds-font-mono': '"IBM Plex Mono", "JetBrains Mono", ui-monospace, monospace',
  '--ds-text-base': '0.875rem',
  '--ds-line-height-base': '1.42',
  '--ds-tracking-display': '-0.01em',
  '--ds-font-numeric': 'tabular-nums',
  '--ds-radius-control': '0.25rem',
  '--ds-radius-surface': '0.375rem',
  '--ds-radius-pill': '9999px',
  '--ds-border-width': '1px',
  '--ds-focus-ring-width': '2px',
  '--ds-focus-ring-offset': '1px',
  '--ds-control-height-sm': '1.75rem',
  '--ds-control-height-md': '2rem',
  '--ds-control-height-lg': '2.375rem',
  '--ds-space-unit': '0.1875rem',
  '--ds-cell-pad-x': '0.625rem',
  '--ds-cell-pad-y': '0.375rem',
  '--ds-container-pad': '1rem',
  '--ds-shadow-surface': '0 1px 2px 0 oklch(0.18 0.01 250 / 0.06)',
  '--ds-shadow-raised': '0 8px 20px -4px oklch(0.16 0.01 250 / 0.18)',
  '--ds-duration-fast': '80ms',
  '--ds-duration-normal': '130ms',
  '--ds-easing-standard': 'cubic-bezier(0.2, 0, 0, 1)',
};

const TACTILE_STRUCTURAL: SemanticStructuralTokens = {
  '--ds-font-sans': '"Atkinson Hyperlegible", "Public Sans", system-ui, sans-serif',
  '--ds-font-display': '"Atkinson Hyperlegible", "Public Sans", system-ui, sans-serif',
  '--ds-font-mono': '"JetBrains Mono", ui-monospace, monospace',
  '--ds-text-base': '1.0625rem',
  '--ds-line-height-base': '1.5',
  '--ds-tracking-display': '-0.005em',
  '--ds-font-numeric': 'tabular-nums',
  '--ds-radius-control': '0.5rem',
  '--ds-radius-surface': '0.75rem',
  '--ds-radius-pill': '9999px',
  '--ds-border-width': '2px',
  '--ds-focus-ring-width': '3px',
  '--ds-focus-ring-offset': '2px',
  '--ds-control-height-sm': '2.625rem',
  '--ds-control-height-md': '3rem',
  '--ds-control-height-lg': '3.5rem',
  '--ds-space-unit': '0.3125rem',
  '--ds-cell-pad-x': '1rem',
  '--ds-cell-pad-y': '0.75rem',
  '--ds-container-pad': '1.25rem',
  '--ds-shadow-surface': '0 2px 0 0 oklch(0.15 0.01 260 / 0.2)',
  '--ds-shadow-raised': '0 10px 24px -4px oklch(0.12 0.01 260 / 0.28)',
  '--ds-duration-fast': '70ms',
  '--ds-duration-normal': '110ms',
  '--ds-easing-standard': 'cubic-bezier(0.16, 1, 0.3, 1)',
};

export const DESIGN_SYSTEM_PRESETS: Readonly<Record<DesignSystemId, DesignSystemPreset>> = {
  atelier: {
    id: 'atelier',
    label: 'Atelier',
    summary: 'Spacious editorial hierarchy with warm botanical accents and soft tactile elevation.',
    structural: ATELIER_STRUCTURAL,
    modes: {
      light: {
        '--ds-background': 'oklch(0.985 0.008 85)',
        '--ds-foreground': 'oklch(0.22 0.02 65)',
        '--ds-surface': 'oklch(0.995 0.004 85)',
        '--ds-surface-foreground': 'oklch(0.22 0.02 65)',
        '--ds-surface-raised': 'oklch(0.998 0.002 85)',
        '--ds-surface-raised-foreground': 'oklch(0.2 0.02 65)',
        '--ds-surface-muted': 'oklch(0.945 0.012 82)',
        '--ds-surface-muted-foreground': 'oklch(0.42 0.02 65)',
        '--ds-primary': 'oklch(0.43 0.095 152)',
        '--ds-primary-foreground': 'oklch(0.985 0.006 150)',
        '--ds-secondary': 'oklch(0.925 0.018 80)',
        '--ds-secondary-foreground': 'oklch(0.24 0.02 65)',
        '--ds-accent': 'oklch(0.91 0.03 148)',
        '--ds-accent-foreground': 'oklch(0.24 0.045 152)',
        '--ds-success': 'oklch(0.44 0.11 148)',
        '--ds-success-foreground': 'oklch(0.985 0.005 148)',
        '--ds-warning': 'oklch(0.83 0.12 80)',
        '--ds-warning-foreground': 'oklch(0.22 0.04 65)',
        '--ds-danger': 'oklch(0.45 0.15 26)',
        '--ds-danger-foreground': 'oklch(0.985 0.005 26)',
        '--ds-info': 'oklch(0.44 0.1 245)',
        '--ds-info-foreground': 'oklch(0.985 0.005 245)',
        '--ds-border': 'oklch(0.87 0.014 80)',
        '--ds-border-strong': 'oklch(0.54 0.02 72)',
        '--ds-input': 'oklch(0.84 0.016 80)',
        '--ds-ring': 'oklch(0.43 0.095 152)',
      },
      dark: {
        '--ds-background': 'oklch(0.18 0.014 68)',
        '--ds-foreground': 'oklch(0.95 0.01 85)',
        '--ds-surface': 'oklch(0.22 0.015 68)',
        '--ds-surface-foreground': 'oklch(0.95 0.01 85)',
        '--ds-surface-raised': 'oklch(0.25 0.016 68)',
        '--ds-surface-raised-foreground': 'oklch(0.96 0.008 85)',
        '--ds-surface-muted': 'oklch(0.26 0.014 68)',
        '--ds-surface-muted-foreground': 'oklch(0.77 0.015 82)',
        '--ds-primary': 'oklch(0.77 0.11 152)',
        '--ds-primary-foreground': 'oklch(0.18 0.03 152)',
        '--ds-secondary': 'oklch(0.28 0.018 72)',
        '--ds-secondary-foreground': 'oklch(0.94 0.01 85)',
        '--ds-accent': 'oklch(0.3 0.035 150)',
        '--ds-accent-foreground': 'oklch(0.94 0.02 150)',
        '--ds-success': 'oklch(0.77 0.12 148)',
        '--ds-success-foreground': 'oklch(0.18 0.03 148)',
        '--ds-warning': 'oklch(0.82 0.12 80)',
        '--ds-warning-foreground': 'oklch(0.19 0.035 68)',
        '--ds-danger': 'oklch(0.74 0.13 24)',
        '--ds-danger-foreground': 'oklch(0.17 0.03 24)',
        '--ds-info': 'oklch(0.77 0.1 245)',
        '--ds-info-foreground': 'oklch(0.18 0.03 245)',
        '--ds-border': 'oklch(0.33 0.016 70)',
        '--ds-border-strong': 'oklch(0.64 0.02 78)',
        '--ds-input': 'oklch(0.36 0.018 70)',
        '--ds-ring': 'oklch(0.77 0.11 152)',
      },
    },
  },
  ledger: {
    id: 'ledger',
    label: 'Ledger',
    summary: 'Compact high-density workspace tuned for keyboard speed and tabular numeric clarity.',
    structural: LEDGER_STRUCTURAL,
    modes: {
      light: {
        '--ds-background': 'oklch(0.98 0.004 248)',
        '--ds-foreground': 'oklch(0.2 0.018 252)',
        '--ds-surface': 'oklch(0.995 0.002 248)',
        '--ds-surface-foreground': 'oklch(0.2 0.018 252)',
        '--ds-surface-raised': 'oklch(0.998 0.001 248)',
        '--ds-surface-raised-foreground': 'oklch(0.19 0.018 252)',
        '--ds-surface-muted': 'oklch(0.94 0.008 248)',
        '--ds-surface-muted-foreground': 'oklch(0.42 0.02 252)',
        '--ds-primary': 'oklch(0.43 0.12 254)',
        '--ds-primary-foreground': 'oklch(0.985 0.004 250)',
        '--ds-secondary': 'oklch(0.92 0.012 248)',
        '--ds-secondary-foreground': 'oklch(0.22 0.02 252)',
        '--ds-accent': 'oklch(0.91 0.024 252)',
        '--ds-accent-foreground': 'oklch(0.23 0.04 254)',
        '--ds-success': 'oklch(0.44 0.11 152)',
        '--ds-success-foreground': 'oklch(0.985 0.004 152)',
        '--ds-warning': 'oklch(0.82 0.12 78)',
        '--ds-warning-foreground': 'oklch(0.21 0.035 65)',
        '--ds-danger': 'oklch(0.45 0.155 25)',
        '--ds-danger-foreground': 'oklch(0.985 0.004 25)',
        '--ds-info': 'oklch(0.44 0.092 235)',
        '--ds-info-foreground': 'oklch(0.985 0.004 235)',
        '--ds-border': 'oklch(0.86 0.01 248)',
        '--ds-border-strong': 'oklch(0.53 0.02 250)',
        '--ds-input': 'oklch(0.83 0.012 248)',
        '--ds-ring': 'oklch(0.43 0.12 254)',
      },
      dark: {
        '--ds-background': 'oklch(0.17 0.014 252)',
        '--ds-foreground': 'oklch(0.95 0.006 248)',
        '--ds-surface': 'oklch(0.21 0.016 252)',
        '--ds-surface-foreground': 'oklch(0.95 0.006 248)',
        '--ds-surface-raised': 'oklch(0.24 0.018 252)',
        '--ds-surface-raised-foreground': 'oklch(0.96 0.005 248)',
        '--ds-surface-muted': 'oklch(0.25 0.016 252)',
        '--ds-surface-muted-foreground': 'oklch(0.76 0.014 248)',
        '--ds-primary': 'oklch(0.76 0.11 250)',
        '--ds-primary-foreground': 'oklch(0.17 0.03 252)',
        '--ds-secondary': 'oklch(0.27 0.018 252)',
        '--ds-secondary-foreground': 'oklch(0.94 0.006 248)',
        '--ds-accent': 'oklch(0.29 0.032 252)',
        '--ds-accent-foreground': 'oklch(0.94 0.012 248)',
        '--ds-success': 'oklch(0.77 0.12 152)',
        '--ds-success-foreground': 'oklch(0.17 0.03 152)',
        '--ds-warning': 'oklch(0.82 0.12 78)',
        '--ds-warning-foreground': 'oklch(0.19 0.035 65)',
        '--ds-danger': 'oklch(0.74 0.13 24)',
        '--ds-danger-foreground': 'oklch(0.16 0.03 24)',
        '--ds-info': 'oklch(0.77 0.1 235)',
        '--ds-info-foreground': 'oklch(0.17 0.03 235)',
        '--ds-border': 'oklch(0.32 0.018 252)',
        '--ds-border-strong': 'oklch(0.63 0.02 250)',
        '--ds-input': 'oklch(0.35 0.02 252)',
        '--ds-ring': 'oklch(0.76 0.11 250)',
      },
    },
  },
  tactile: {
    id: 'tactile',
    label: 'Tactile',
    summary: 'Maximum-contrast touch-first system engineered for handheld and field environments.',
    structural: TACTILE_STRUCTURAL,
    modes: {
      light: {
        '--ds-background': 'oklch(0.99 0.002 250)',
        '--ds-foreground': 'oklch(0.15 0.01 255)',
        '--ds-surface': 'oklch(0.998 0.001 250)',
        '--ds-surface-foreground': 'oklch(0.15 0.01 255)',
        '--ds-surface-raised': 'oklch(1 0 0)',
        '--ds-surface-raised-foreground': 'oklch(0.14 0.01 255)',
        '--ds-surface-muted': 'oklch(0.935 0.006 250)',
        '--ds-surface-muted-foreground': 'oklch(0.34 0.015 255)',
        '--ds-primary': 'oklch(0.35 0.1 256)',
        '--ds-primary-foreground': 'oklch(0.99 0.002 250)',
        '--ds-secondary': 'oklch(0.91 0.01 250)',
        '--ds-secondary-foreground': 'oklch(0.16 0.015 255)',
        '--ds-accent': 'oklch(0.89 0.03 252)',
        '--ds-accent-foreground': 'oklch(0.17 0.03 256)',
        '--ds-success': 'oklch(0.36 0.095 150)',
        '--ds-success-foreground': 'oklch(0.99 0.002 150)',
        '--ds-warning': 'oklch(0.84 0.13 82)',
        '--ds-warning-foreground': 'oklch(0.17 0.03 65)',
        '--ds-danger': 'oklch(0.37 0.135 26)',
        '--ds-danger-foreground': 'oklch(0.99 0.002 26)',
        '--ds-info': 'oklch(0.36 0.084 240)',
        '--ds-info-foreground': 'oklch(0.99 0.002 240)',
        '--ds-border': 'oklch(0.74 0.012 252)',
        '--ds-border-strong': 'oklch(0.42 0.02 254)',
        '--ds-input': 'oklch(0.5 0.018 252)',
        '--ds-ring': 'oklch(0.35 0.1 256)',
      },
      dark: {
        '--ds-background': 'oklch(0.14 0.01 255)',
        '--ds-foreground': 'oklch(0.98 0.003 250)',
        '--ds-surface': 'oklch(0.18 0.012 255)',
        '--ds-surface-foreground': 'oklch(0.98 0.003 250)',
        '--ds-surface-raised': 'oklch(0.21 0.014 255)',
        '--ds-surface-raised-foreground': 'oklch(0.985 0.002 250)',
        '--ds-surface-muted': 'oklch(0.22 0.012 255)',
        '--ds-surface-muted-foreground': 'oklch(0.84 0.01 250)',
        '--ds-primary': 'oklch(0.83 0.082 245)',
        '--ds-primary-foreground': 'oklch(0.14 0.02 255)',
        '--ds-secondary': 'oklch(0.26 0.014 255)',
        '--ds-secondary-foreground': 'oklch(0.97 0.004 250)',
        '--ds-accent': 'oklch(0.29 0.028 250)',
        '--ds-accent-foreground': 'oklch(0.97 0.008 250)',
        '--ds-success': 'oklch(0.83 0.12 150)',
        '--ds-success-foreground': 'oklch(0.14 0.025 150)',
        '--ds-warning': 'oklch(0.85 0.13 82)',
        '--ds-warning-foreground': 'oklch(0.15 0.03 65)',
        '--ds-danger': 'oklch(0.81 0.096 24)',
        '--ds-danger-foreground': 'oklch(0.14 0.025 24)',
        '--ds-info': 'oklch(0.83 0.095 235)',
        '--ds-info-foreground': 'oklch(0.14 0.025 235)',
        '--ds-border': 'oklch(0.45 0.016 252)',
        '--ds-border-strong': 'oklch(0.72 0.018 250)',
        '--ds-input': 'oklch(0.56 0.018 252)',
        '--ds-ring': 'oklch(0.83 0.082 245)',
      },
    },
  },
};

export function resolveDesignSystemTokens(
  system: DesignSystemId,
  mode: ColorMode,
): SemanticTokenMap {
  const preset = DESIGN_SYSTEM_PRESETS[system];
  return {
    ...preset.structural,
    ...preset.modes[mode],
  };
}
