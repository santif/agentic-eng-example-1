import type { ReactElement } from 'react';

import {
  COLOR_MODES,
  DESIGN_SYSTEM_IDS,
  DesignSystemProvider,
  type ColorMode,
  type DesignSystemId,
} from '@kit/design-systems';
import '@testing-library/jest-dom/vitest';
import { render, type RenderOptions, type RenderResult } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import axeCore, { type AxeResults, type RunOptions } from 'axe-core';
import { afterEach, expect } from 'vitest';
import * as axeMatchers from 'vitest-axe/matchers';

import { cleanup } from '@testing-library/react';

expect.extend(axeMatchers);
afterEach(() => {
  cleanup();
});

export interface RenderWithDesignSystemOptions extends Omit<RenderOptions, 'wrapper'> {
  readonly system?: DesignSystemId;
  readonly mode?: ColorMode;
}

export interface DesignSystemRenderResult extends RenderResult {
  readonly user: ReturnType<typeof userEvent.setup>;
  readonly system: DesignSystemId;
  readonly mode: ColorMode;
}

export function renderWithDesignSystem(
  ui: ReactElement,
  options: RenderWithDesignSystemOptions = {},
): DesignSystemRenderResult {
  const { system = 'atelier', mode = 'light', ...renderOpts } = options;
  const user = userEvent.setup();
  const result = render(
    <DesignSystemProvider system={system} mode={mode}>
      {ui}
    </DesignSystemProvider>,
    renderOpts,
  );
  return {
    ...result,
    user,
    system,
    mode,
  };
}

export interface DesignSystemMatrixEntry {
  readonly system: DesignSystemId;
  readonly mode: ColorMode;
  readonly label: string;
}

export function allDesignSystemModes(): ReadonlyArray<DesignSystemMatrixEntry> {
  const entries: DesignSystemMatrixEntry[] = [];
  for (const system of DESIGN_SYSTEM_IDS) {
    for (const mode of COLOR_MODES) {
      entries.push({ system, mode, label: `${system}/${mode}` });
    }
  }
  return entries;
}

export async function runAxe(
  container: Element,
  options?: RunOptions,
): Promise<AxeResults> {
  return axeCore.run(container, {
    rules: {
      // jsdom does not implement layout/computed contrast geometry; WCAG contrast is verified
      // mathematically across all 6 OKLCH palettes in @kit/design-systems tests.
      'color-contrast': { enabled: false },
    },
    ...options,
  });
}

export async function expectNoAxeViolations(
  container: Element,
  options?: RunOptions,
): Promise<void> {
  const results = await runAxe(container, options);
  if (results.violations.length > 0) {
    const details = results.violations
      .map((v) => {
        const nodes = v.nodes.map((n) => n.html).join(' | ');
        return `[${v.impact ?? 'violation'}] ${v.id}: ${v.help} (${nodes})`;
      })
      .join('\n');
    throw new Error(`Expected 0 axe accessibility violations, found ${results.violations.length}:\n${details}`);
  }
  expect(results.violations).toHaveLength(0);
}
