import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';

import {
  ALL_SEMANTIC_TOKEN_KEYS,
  COLOR_MODES,
  DESIGN_SYSTEM_IDS,
  DESIGN_SYSTEM_PRESETS,
  DesignSystemProvider,
  SEMANTIC_COLOR_TOKEN_KEYS,
  oklchContrastRatio,
  oklchRelativeLuminance,
  oklchToSrgb,
  parseOklch,
  resolveDesignSystemTokens,
  useDesignSystem,
  type ColorMode,
  type DesignSystemId,
  type SemanticColorTokenKey,
} from '../index.js';

afterEach(() => {
  cleanup();
});

const TEXT_CONTRAST_PAIRS: ReadonlyArray<
  readonly [SemanticColorTokenKey, SemanticColorTokenKey, string]
> = [
  ['--ds-foreground', '--ds-background', 'body copy on page background'],
  ['--ds-surface-foreground', '--ds-surface', 'surface copy on surface'],
  ['--ds-surface-raised-foreground', '--ds-surface-raised', 'popover copy on raised surface'],
  ['--ds-surface-muted-foreground', '--ds-background', 'muted copy on page background'],
  ['--ds-surface-muted-foreground', '--ds-surface', 'muted copy on surface'],
  ['--ds-surface-muted-foreground', '--ds-surface-raised', 'muted copy on raised surface'],
  ['--ds-surface-muted-foreground', '--ds-surface-muted', 'muted copy on muted surface'],
  ['--ds-primary-foreground', '--ds-primary', 'primary action label on primary fill'],
  ['--ds-secondary-foreground', '--ds-secondary', 'secondary action label on secondary fill'],
  ['--ds-accent-foreground', '--ds-accent', 'accent label on accent fill'],
  ['--ds-success-foreground', '--ds-success', 'success badge label on success fill'],
  ['--ds-warning-foreground', '--ds-warning', 'warning badge label on warning fill'],
  ['--ds-danger-foreground', '--ds-danger', 'danger/refusal label on danger fill'],
  ['--ds-danger', '--ds-background', 'inline danger error text on page background'],
  ['--ds-danger', '--ds-surface', 'inline danger error text on surface'],
  ['--ds-info-foreground', '--ds-info', 'info label on info fill'],
];

const UI_BOUNDARY_CONTRAST_PAIRS: ReadonlyArray<
  readonly [SemanticColorTokenKey, SemanticColorTokenKey, string]
> = [
  ['--ds-border-strong', '--ds-background', 'strong control border on background'],
  ['--ds-border-strong', '--ds-surface', 'strong control border on surface'],
  ['--ds-input', '--ds-background', 'input control border on background'],
  ['--ds-input', '--ds-surface', 'input control border on surface'],
  ['--ds-ring', '--ds-background', 'focus ring on background'],
  ['--ds-ring', '--ds-surface', 'focus ring on surface'],
  ['--ds-danger', '--ds-background', 'danger border/icon on background'],
  ['--ds-danger', '--ds-surface', 'danger border/icon on surface'],
];

describe('@kit/design-systems token contract and WCAG verification', () => {
  it('verifies known reference values and boundary rejections in OKLCH/sRGB/WCAG color math', () => {
    // Pure white vs pure black in OKLCH must yield exact 21:1 WCAG contrast ratio
    expect(oklchRelativeLuminance('oklch(1 0 0)')).toBeCloseTo(1, 4);
    expect(oklchRelativeLuminance('oklch(0 0 0)')).toBeCloseTo(0, 4);
    expect(oklchContrastRatio('oklch(1 0 0)', 'oklch(0 0 0)')).toBeCloseTo(21, 2);
    expect(oklchContrastRatio('oklch(0.55 0.08 150)', 'oklch(0.55 0.08 150)')).toBeCloseTo(1, 5);

    // Percentage lightness and explicit alpha parsing
    const pct = parseOklch('oklch(50% 0.05 180 / 80%)');
    expect(pct.l).toBeCloseTo(0.5, 5);
    expect(pct.alpha).toBeCloseTo(0.8, 5);

    // Known super-saturated P3/Rec2020 color must report inGamut === false in sRGB
    const outOfGamut = oklchToSrgb(parseOklch('oklch(0.7 0.4 30)'));
    expect(outOfGamut.inGamut).toBe(false);

    // Invalid syntax and out-of-range channel rejections
    expect(() => parseOklch('rgb(255, 0, 0)')).toThrow(/Invalid OKLCH/i);
    expect(() => parseOklch('oklch(1.2 0 0)')).toThrow(/Out-of-range OKLCH/i);
    expect(() => parseOklch('oklch(0.5 -0.1 90)')).toThrow(/Invalid OKLCH|Out-of-range/i);
    expect(() => parseOklch('oklch(0.5 0.1 90 / 1.4)')).toThrow(/Out-of-range OKLCH/i);
  });

  it('registers atelier, ledger, and tactile with 100% token completeness across all 5 axes', () => {
    expect(DESIGN_SYSTEM_IDS).toEqual(['atelier', 'ledger', 'tactile']);

    for (const system of DESIGN_SYSTEM_IDS) {
      for (const mode of COLOR_MODES) {
        const tokens = resolveDesignSystemTokens(system, mode);
        for (const key of ALL_SEMANTIC_TOKEN_KEYS) {
          expect(tokens[key], `${system}/${mode} missing ${key}`).toBeTruthy();
          expect(tokens[key].trim().length).toBeGreaterThan(0);
        }
        for (const colorKey of SEMANTIC_COLOR_TOKEN_KEYS) {
          const parsed = parseOklch(tokens[colorKey]);
          const srgb = oklchToSrgb(parsed);
          expect(
            srgb.inGamut,
            `${system}/${mode} ${colorKey} (${tokens[colorKey]}) exceeds sRGB gamut`,
          ).toBe(true);
        }
      }
    }
  });

  it('enforces WCAG AA (>= 4.5:1) text contrast and >= 3.0:1 UI boundary contrast (including --ds-input) across all 6 combinations, plus WCAG AAA (>= 7.0:1) on tactile', () => {
    for (const system of DESIGN_SYSTEM_IDS) {
      const minTextRatio = system === 'tactile' ? 7.0 : 4.5;
      for (const mode of COLOR_MODES) {
        const tokens = resolveDesignSystemTokens(system, mode);
        for (const [fgKey, bgKey, label] of TEXT_CONTRAST_PAIRS) {
          const ratio = oklchContrastRatio(tokens[fgKey], tokens[bgKey]);
          expect(
            ratio,
            `${system}/${mode} ${label} (${fgKey} on ${bgKey}) achieved ${ratio.toFixed(2)}:1, expected >= ${minTextRatio}:1`,
          ).toBeGreaterThanOrEqual(minTextRatio);
        }
        for (const [uiKey, bgKey, label] of UI_BOUNDARY_CONTRAST_PAIRS) {
          const ratio = oklchContrastRatio(tokens[uiKey], tokens[bgKey]);
          expect(
            ratio,
            `${system}/${mode} ${label} (${uiKey} on ${bgKey}) achieved ${ratio.toFixed(2)}:1, expected >= 3.0:1`,
          ).toBeGreaterThanOrEqual(3.0);
        }
      }
    }
  });

  it('differentiates spatial density, control height, and border geometry across atelier, ledger, and tactile', () => {
    const parseRem = (val: string) => Number.parseFloat(val.replace('rem', ''));
    const ledgerMd = parseRem(DESIGN_SYSTEM_PRESETS.ledger.structural['--ds-control-height-md']);
    const atelierMd = parseRem(DESIGN_SYSTEM_PRESETS.atelier.structural['--ds-control-height-md']);
    const tactileMd = parseRem(DESIGN_SYSTEM_PRESETS.tactile.structural['--ds-control-height-md']);

    expect(ledgerMd).toBeLessThan(atelierMd);
    expect(atelierMd).toBeLessThan(tactileMd);
    expect(tactileMd).toBeGreaterThanOrEqual(3);
    expect(DESIGN_SYSTEM_PRESETS.tactile.structural['--ds-border-width']).toBe('2px');
    expect(DESIGN_SYSTEM_PRESETS.tactile.structural['--ds-focus-ring-width']).toBe('3px');
  });

  it('keeps theme.css standalone and synchronized with @theme { --color-*: initial; }, motion tokens, and every preset/mode token', () => {
    const here = dirname(fileURLToPath(import.meta.url));
    const css = readFileSync(join(here, '..', 'theme.css'), 'utf8');

    expect(css).toContain('@theme');
    expect(css).toContain('--color-*: initial;');
    expect(css).toContain('--default-transition-duration: var(--ds-duration-fast);');
    expect(css).toContain('prefers-reduced-motion: reduce');
    // theme.css must stay decoupled from sibling package relative paths
    expect(css).not.toContain('../../ui');

    for (const system of DESIGN_SYSTEM_IDS) {
      expect(css).toContain(`[data-ds="${system}"]`);
      for (const mode of COLOR_MODES) {
        expect(css).toContain(`[data-ds="${system}"][data-mode="${mode}"]`);
        const tokens = resolveDesignSystemTokens(system, mode);
        for (const key of ALL_SEMANTIC_TOKEN_KEYS) {
          expect(css, `theme.css missing ${system}/${mode} ${key}: ${tokens[key]}`).toContain(
            `${key}: ${tokens[key]};`,
          );
        }
      }
    }
  });

  it('mounts DesignSystemProvider with scoped portalContainer, reacts to prefers-color-scheme and prefers-reduced-motion, and restores <html> state on unmount', () => {
    let mqlDark = false;
    let mqlReducedMotion = false;
    const darkListeners = new Set<(event: MediaQueryListEvent) => void>();
    const motionListeners = new Set<(event: MediaQueryListEvent) => void>();
    const originalMatchMedia = window.matchMedia;

    document.documentElement.setAttribute('data-ds', 'pre-existing');
    document.documentElement.classList.remove('dark');

    window.matchMedia = ((query: string) => {
      const isDarkQuery = query.includes('prefers-color-scheme: dark');
      const isMotionQuery = query.includes('prefers-reduced-motion: reduce');
      const bucket = isDarkQuery ? darkListeners : isMotionQuery ? motionListeners : null;
      return {
        get matches() {
          if (isDarkQuery) return mqlDark;
          if (isMotionQuery) return mqlReducedMotion;
          return false;
        },
        media: query,
        onchange: null,
        addListener: () => {},
        removeListener: () => {},
        addEventListener: (_type: string, cb: EventListenerOrEventListenerObject) => {
          if (bucket && typeof cb === 'function') {
            bucket.add(cb as (event: MediaQueryListEvent) => void);
          }
        },
        removeEventListener: (_type: string, cb: EventListenerOrEventListenerObject) => {
          if (bucket && typeof cb === 'function') {
            bucket.delete(cb as (event: MediaQueryListEvent) => void);
          }
        },
        dispatchEvent: () => true,
      };
    }) as typeof window.matchMedia;

    try {
      function Inspector() {
        const {
          system,
          resolvedMode,
          reducedMotion,
          tokens,
          portalContainer,
          setSystem,
          setModePreference,
        } = useDesignSystem();
        return (
          <div>
            <span data-testid="active-ds">{system}</span>
            <span data-testid="active-mode">{resolvedMode}</span>
            <span data-testid="active-motion">{String(reducedMotion)}</span>
            <span data-testid="fast-dur">{tokens['--ds-duration-fast']}</span>
            <span data-testid="normal-dur">{tokens['--ds-duration-normal']}</span>
            <span data-testid="portal-inside-ds">
              {String(Boolean(portalContainer?.closest('[data-ds]')))}
            </span>
            <button type="button" onClick={() => setSystem('ledger' as DesignSystemId)}>
              Use Ledger
            </button>
            <button type="button" onClick={() => setModePreference('dark' as ColorMode)}>
              Use Dark
            </button>
            <button type="button" onClick={() => setModePreference('system')}>
              Use System
            </button>
          </div>
        );
      }

      const view = render(
        <DesignSystemProvider system="atelier" mode="light" applyToRoot>
          <Inspector />
        </DesignSystemProvider>,
      );

      expect(screen.getByTestId('active-ds').textContent).toBe('atelier');
      expect(screen.getByTestId('active-mode').textContent).toBe('light');
      expect(screen.getByTestId('portal-inside-ds').textContent).toBe('true');
      expect(screen.getByTestId('fast-dur').textContent).toBe('140ms');
      expect(document.documentElement.getAttribute('data-ds')).toBe('atelier');
      expect(document.documentElement.getAttribute('data-mode')).toBe('light');

      fireEvent.click(screen.getByRole('button', { name: 'Use Ledger' }));
      fireEvent.click(screen.getByRole('button', { name: 'Use Dark' }));
      expect(screen.getByTestId('active-ds').textContent).toBe('ledger');
      expect(screen.getByTestId('active-mode').textContent).toBe('dark');
      expect(document.documentElement.classList.contains('dark')).toBe(true);

      fireEvent.click(screen.getByRole('button', { name: 'Use System' }));
      expect(screen.getByTestId('active-mode').textContent).toBe('light');

      act(() => {
        mqlDark = true;
        for (const cb of darkListeners) {
          cb({ matches: true, media: '(prefers-color-scheme: dark)' } as MediaQueryListEvent);
        }
      });
      expect(screen.getByTestId('active-mode').textContent).toBe('dark');

      act(() => {
        mqlReducedMotion = true;
        for (const cb of motionListeners) {
          cb({ matches: true, media: '(prefers-reduced-motion: reduce)' } as MediaQueryListEvent);
        }
      });
      expect(screen.getByTestId('active-motion').textContent).toBe('true');
      expect(screen.getByTestId('fast-dur').textContent).toBe('0ms');
      expect(screen.getByTestId('normal-dur').textContent).toBe('0ms');
      expect(screen.getByTestId('ds-scope').style.getPropertyValue('--ds-duration-fast')).toBe(
        '0ms',
      );
      expect(document.documentElement.style.getPropertyValue('--ds-duration-fast')).toBe('0ms');

      view.unmount();
      expect(document.documentElement.getAttribute('data-ds')).toBe('pre-existing');
      expect(document.documentElement.getAttribute('data-mode')).toBeNull();
      expect(document.documentElement.classList.contains('dark')).toBe(false);
      expect(document.documentElement.style.getPropertyValue('--ds-primary')).toBe('');
    } finally {
      document.documentElement.removeAttribute('data-ds');
      window.matchMedia = originalMatchMedia;
    }
  });
});
