import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { act, fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import {
  ALL_SEMANTIC_TOKEN_KEYS,
  COLOR_MODES,
  DESIGN_SYSTEM_IDS,
  DESIGN_SYSTEM_PRESETS,
  DesignSystemProvider,
  SEMANTIC_COLOR_TOKEN_KEYS,
  oklchContrastRatio,
  oklchToSrgb,
  parseOklch,
  resolveDesignSystemTokens,
  useDesignSystem,
  type ColorMode,
  type DesignSystemId,
  type SemanticColorTokenKey,
} from '../index.js';

const TEXT_CONTRAST_PAIRS: ReadonlyArray<
  readonly [SemanticColorTokenKey, SemanticColorTokenKey, string]
> = [
  ['--ds-foreground', '--ds-background', 'body copy on page background'],
  ['--ds-surface-foreground', '--ds-surface', 'surface copy on surface'],
  ['--ds-surface-raised-foreground', '--ds-surface-raised', 'popover copy on raised surface'],
  ['--ds-surface-muted-foreground', '--ds-background', 'muted copy on page background'],
  ['--ds-surface-muted-foreground', '--ds-surface-muted', 'muted copy on muted surface'],
  ['--ds-primary-foreground', '--ds-primary', 'primary action label on primary fill'],
  ['--ds-secondary-foreground', '--ds-secondary', 'secondary action label on secondary fill'],
  ['--ds-accent-foreground', '--ds-accent', 'accent label on accent fill'],
  ['--ds-success-foreground', '--ds-success', 'success badge label on success fill'],
  ['--ds-warning-foreground', '--ds-warning', 'warning badge label on warning fill'],
  ['--ds-danger-foreground', '--ds-danger', 'danger/refusal label on danger fill'],
  ['--ds-info-foreground', '--ds-info', 'info label on info fill'],
];

const UI_BOUNDARY_CONTRAST_PAIRS: ReadonlyArray<
  readonly [SemanticColorTokenKey, SemanticColorTokenKey, string]
> = [
  ['--ds-border-strong', '--ds-background', 'strong control border on background'],
  ['--ds-border-strong', '--ds-surface', 'strong control border on surface'],
  ['--ds-ring', '--ds-background', 'focus ring on background'],
  ['--ds-ring', '--ds-surface', 'focus ring on surface'],
];

describe('@kit/design-systems token contract and WCAG verification', () => {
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

  it('enforces WCAG AA (>= 4.5:1) text contrast and >= 3.0:1 UI boundary contrast across all 6 combinations, plus WCAG AAA (>= 7.0:1) on tactile', () => {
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
    // Tactile medium control must be >= 3rem (48px WCAG 2.5.5 touch target)
    expect(tactileMd).toBeGreaterThanOrEqual(3);
    expect(DESIGN_SYSTEM_PRESETS.tactile.structural['--ds-border-width']).toBe('2px');
    expect(DESIGN_SYSTEM_PRESETS.tactile.structural['--ds-focus-ring-width']).toBe('3px');
  });

  it('keeps theme.css synchronized with @theme { --color-*: initial; } and every preset/mode token', () => {
    const here = dirname(fileURLToPath(import.meta.url));
    const css = readFileSync(join(here, '..', 'theme.css'), 'utf8');

    expect(css).toContain('@theme');
    expect(css).toContain('--color-*: initial;');
    expect(css).toContain('prefers-reduced-motion: reduce');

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

  it('mounts DesignSystemProvider, switches system/mode, syncs root attributes when applyToRoot is enabled, and reacts to prefers-color-scheme', () => {
    let mqlDark = false;
    const listeners = new Set<(event: MediaQueryListEvent) => void>();
    const originalMatchMedia = window.matchMedia;
    window.matchMedia = ((query: string) => ({
      matches: query.includes('dark') ? mqlDark : false,
      media: query,
      onchange: null,
      addListener: () => {},
      removeListener: () => {},
      addEventListener: (_type: string, cb: EventListenerOrEventListenerObject) => {
        if (typeof cb === 'function') {
          listeners.add(cb as (event: MediaQueryListEvent) => void);
        }
      },
      removeEventListener: (_type: string, cb: EventListenerOrEventListenerObject) => {
        if (typeof cb === 'function') {
          listeners.delete(cb as (event: MediaQueryListEvent) => void);
        }
      },
      dispatchEvent: () => true,
    })) as typeof window.matchMedia;

    try {
      function Inspector() {
        const { system, resolvedMode, tokens, setSystem, setModePreference } = useDesignSystem();
        return (
          <div>
            <span data-testid="active-ds">{system}</span>
            <span data-testid="active-mode">{resolvedMode}</span>
            <span data-testid="active-primary">{tokens['--ds-primary']}</span>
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

      render(
        <DesignSystemProvider system="atelier" mode="light" applyToRoot>
          <Inspector />
        </DesignSystemProvider>,
      );

      expect(screen.getByTestId('active-ds').textContent).toBe('atelier');
      expect(screen.getByTestId('active-mode').textContent).toBe('light');
      expect(document.documentElement.getAttribute('data-ds')).toBe('atelier');
      expect(document.documentElement.getAttribute('data-mode')).toBe('light');

      fireEvent.click(screen.getByRole('button', { name: 'Use Ledger' }));
      fireEvent.click(screen.getByRole('button', { name: 'Use Dark' }));

      expect(screen.getByTestId('active-ds').textContent).toBe('ledger');
      expect(screen.getByTestId('active-mode').textContent).toBe('dark');
      expect(document.documentElement.getAttribute('data-ds')).toBe('ledger');
      expect(document.documentElement.getAttribute('data-mode')).toBe('dark');
      expect(document.documentElement.classList.contains('dark')).toBe(true);

      fireEvent.click(screen.getByRole('button', { name: 'Use System' }));
      expect(screen.getByTestId('active-mode').textContent).toBe('light');

      act(() => {
        mqlDark = true;
        for (const cb of listeners) {
          cb({ matches: true, media: '(prefers-color-scheme: dark)' } as MediaQueryListEvent);
        }
      });
      expect(screen.getByTestId('active-mode').textContent).toBe('dark');
    } finally {
      window.matchMedia = originalMatchMedia;
    }
  });
});
