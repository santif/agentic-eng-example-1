// @vitest-environment node
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { createServer, type Server } from 'node:http';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import {
  createBrowserVerificationSession,
  loadFeatureSpec,
  resolveChromiumExecutablePath,
} from '@kit/testing/browser';
import { compile } from 'tailwindcss';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';

function detectOptionalChromiumPath(): string | null {
  try {
    return resolveChromiumExecutablePath();
  } catch {
    return null;
  }
}

const detectedChromiumPath = detectOptionalChromiumPath();

const THIS_DIR = dirname(fileURLToPath(import.meta.url));
const UI_PACKAGE_ROOT = resolve(THIS_DIR, '../..');
const UI_SRC_ROOT = resolve(THIS_DIR, '..');
const DESIGN_SYSTEMS_THEME_CSS_PATH = resolve(
  THIS_DIR,
  '../../../design-systems/src/theme.css',
);

function collectSourceClassCandidates(dir: string, out = new Set<string>()): string[] {
  for (const entry of readdirSync(dir)) {
    if (entry === '__tests__') {
      continue;
    }
    const full = join(dir, entry);
    const st = statSync(full);
    if (st.isDirectory()) {
      collectSourceClassCandidates(full, out);
    } else if (entry.endsWith('.ts') || entry.endsWith('.tsx')) {
      const src = readFileSync(full, 'utf8');
      for (const literalMatch of src.matchAll(/['"`]([^'"`]+)['"`]/g)) {
        const body = literalMatch[1] ?? '';
        for (const tok of body.split(/\s+/)) {
          if (tok.length > 0 && !tok.includes('${')) {
            out.add(tok);
          }
        }
      }
    }
  }
  return [...out];
}

interface EsbuildApi {
  build(options: Record<string, unknown>): Promise<{
    outputFiles: ReadonlyArray<{ readonly text: string }>;
  }>;
}

function loadWorkspaceEsbuild(): EsbuildApi {
  const uiReq = createRequire(join(UI_PACKAGE_ROOT, 'package.json'));
  const vitestReq = createRequire(uiReq.resolve('vitest'));
  const viteReq = createRequire(vitestReq.resolve('vite'));
  return viteReq('esbuild') as EsbuildApi;
}

describe('SelectContent live Chromium 1280x720 axe accessibility while open in AppShell and DialogContent', () => {
  let server: Server | null = null;
  let baseUrl = '';
  let htmlPage = '';

  beforeAll(async () => {
    if (!detectedChromiumPath) {
      return;
    }

    const esbuild = loadWorkspaceEsbuild();
    const clientEntrySource = `
      import React, { useEffect, useState } from 'react';
      import { createRoot } from 'react-dom/client';
      import { DesignSystemProvider } from '@kit/design-systems';
      import {
        AppShell,
        Button,
        Dialog,
        DialogContent,
        DialogDescription,
        DialogFooter,
        DialogHeader,
        DialogTitle,
        FormField,
        Input,
        PageHeader,
        Select,
        SelectContent,
        SelectGroup,
        SelectItem,
        SelectLabel,
        SelectTrigger,
        SelectValue,
      } from './src/index.ts';

      function LiveSelectHarness() {
        const params = new URLSearchParams(window.location.search);
        const initialMode = params.get('mode') === 'dark' ? 'dark' : 'light';
        const initialDialog = params.get('dialog') === '1';

        const [status, setStatus] = useState('all');
        const [priority, setPriority] = useState('standard');
        const [dialogOpen, setDialogOpen] = useState(initialDialog);
        const [domProbe, setDomProbe] = useState('initializing');
        const [mainTreeHidden, setMainTreeHidden] = useState(false);

        useEffect(() => {
          const computeProbe = () => {
            const inertNodes = Array.from(document.querySelectorAll('[inert]')).filter(
              (el) => (el as HTMLElement).inert === true,
            );
            const excludeNodes = document.querySelectorAll('[data-radix-aria-hidden-exclude]');
            const mainEl = document.querySelector('main');
            const isMainHidden = Boolean(mainEl && mainEl.closest('[aria-hidden="true"]'));
            const dialogEl = document.querySelector('[role="dialog"]');
            const dialogHidden = dialogEl ? String(dialogEl.getAttribute('aria-hidden')) : 'closed';
            setMainTreeHidden(isMainHidden);
            setDomProbe(
              'inertCount=' +
                String(inertNodes.length) +
                ' excludeCount=' +
                String(excludeNodes.length) +
                ' mainTreeHidden=' +
                String(isMainHidden) +
                ' dialogAriaHidden=' +
                dialogHidden,
            );
          };
          computeProbe();
          const observer = new MutationObserver(() => {
            computeProbe();
          });
          observer.observe(document.body, {
            subtree: true,
            childList: true,
            attributes: true,
            attributeFilter: [
              'inert',
              'aria-hidden',
              'data-aria-hidden',
              'data-radix-aria-hidden-exclude',
            ],
          });
          return () => observer.disconnect();
        }, []);

        return (
          <DesignSystemProvider system="atelier" mode={initialMode} applyToRoot>
            <AppShell
              brand="Operations Console"
              navItems={[{ id: 'tasks', label: 'Tasks', href: '#tasks', active: true }]}
              headerActions={
                <Button type="button" variant="outline" size="sm">
                  Refresh view
                </Button>
              }
            >
              <PageHeader
                title="Task Queue"
                description="Filter active tasks by workflow status."
              />
              <div className="grid max-w-xl grid-cols-1 gap-4 rounded-surface border border-border bg-surface p-4">
                <FormField label="Task status">
                  {(controlProps) => (
                    <Select value={status} onValueChange={setStatus}>
                      <SelectTrigger {...controlProps}>
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent>
                        <SelectGroup>
                          <SelectLabel>
                            {\`shellMainTreeHidden=\${String(mainTreeHidden)}\`}
                          </SelectLabel>
                          <SelectItem value="all">All tasks</SelectItem>
                          <SelectItem value="in-review">In review</SelectItem>
                          <SelectItem value="completed">Completed</SelectItem>
                        </SelectGroup>
                      </SelectContent>
                    </Select>
                  )}
                </FormField>

                <FormField label="Search tasks">
                  {(controlProps) => (
                    <Input {...controlProps} placeholder="Filter by identifier..." />
                  )}
                </FormField>

                <FormField label="Probe state">
                  {(controlProps) => (
                    <Input
                      {...controlProps}
                      readOnly
                      value={\`status=\${status} priority=\${priority} \${domProbe}\`}
                    />
                  )}
                </FormField>
              </div>

              <Dialog open={dialogOpen} onOpenChange={setDialogOpen}>
                <DialogContent>
                  <DialogHeader>
                    <DialogTitle>Assign task priority</DialogTitle>
                    <DialogDescription>
                      Choose a priority tier for task T-104.
                    </DialogDescription>
                  </DialogHeader>
                  <FormField label="Priority tier">
                    {(controlProps) => (
                      <Select value={priority} onValueChange={setPriority}>
                        <SelectTrigger {...controlProps}>
                          <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                          <SelectGroup>
                            <SelectLabel>
                              {\`dialogMainTreeHidden=\${String(mainTreeHidden)}\`}
                            </SelectLabel>
                            <SelectItem value="standard">Standard</SelectItem>
                            <SelectItem value="expedited">Expedited</SelectItem>
                            <SelectItem value="critical">Critical</SelectItem>
                          </SelectGroup>
                        </SelectContent>
                      </Select>
                    )}
                  </FormField>
                  <FormField label="Dialog probe state">
                    {(controlProps) => (
                      <Input
                        {...controlProps}
                        readOnly
                        value={\`priority=\${priority} \${domProbe}\`}
                      />
                    )}
                  </FormField>
                  <DialogFooter>
                    <Button
                      type="button"
                      variant="outline"
                      onClick={() => setDialogOpen(false)}
                    >
                      Cancel
                    </Button>
                  </DialogFooter>
                </DialogContent>
              </Dialog>
            </AppShell>
          </DesignSystemProvider>
        );
      }

      const mountEl = document.getElementById('root');
      if (mountEl) {
        createRoot(mountEl).render(<LiveSelectHarness />);
      }
    `;

    const bundled = await esbuild.build({
      stdin: {
        contents: clientEntrySource,
        resolveDir: UI_PACKAGE_ROOT,
        loader: 'tsx',
      },
      bundle: true,
      write: false,
      format: 'iife',
      platform: 'browser',
      define: {
        'process.env.NODE_ENV': '"production"',
      },
    });
    const clientJs = bundled.outputFiles[0]!.text;

    const req = createRequire(import.meta.url);
    const tailwindCssEntryPath = req.resolve('tailwindcss/index.css');
    const tailwindIndexCss = readFileSync(tailwindCssEntryPath, 'utf8');
    const themeCss = readFileSync(DESIGN_SYSTEMS_THEME_CSS_PATH, 'utf8');
    const compiler = await compile(`${tailwindIndexCss}\n${themeCss}`);
    const candidates = collectSourceClassCandidates(UI_SRC_ROOT);
    candidates.push('grid', 'max-w-xl', 'grid-cols-1', 'gap-4', 'p-4', 'font-mono', 'text-xs');
    const compiledCss = compiler.build(candidates);

    htmlPage = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <link rel="icon" href="data:," />
  <title>Live SelectContent Accessibility Check</title>
  <style>${compiledCss}</style>
</head>
<body>
  <div id="root"></div>
  <script>${clientJs}</script>
</body>
</html>`;

    server = createServer((reqHttp, resHttp) => {
      const reqUrl = new URL(reqHttp.url ?? '/', 'http://127.0.0.1');
      if (reqHttp.method === 'GET' && reqUrl.pathname === '/select-harness') {
        resHttp.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
        resHttp.end(htmlPage);
        return;
      }
      resHttp.writeHead(404, { 'Content-Type': 'text/plain' });
      resHttp.end('not found');
    });

    await new Promise<void>((resolveListen) => {
      server!.listen(0, '127.0.0.1', () => {
        const addr = server!.address();
        if (addr && typeof addr === 'object') {
          baseUrl = `http://127.0.0.1:${String(addr.port)}`;
        }
        resolveListen();
      });
    });
  });

  afterAll(async () => {
    if (server) {
      await new Promise<void>((resolveClose) => {
        server!.close(() => resolveClose());
      });
    }
  });

  it.skipIf(!detectedChromiumPath)(
    'passes zero total and serious/critical axe-core violations in Chromium 1280x720 while SelectContent is open in AppShell and inside DialogContent across light and dark modes, with zero residual inert or exclude attributes after closing',
    async () => {
      const ws = mkdtempSync(join(tmpdir(), 'kit-ui-live-select-chromium-'));
      try {
        mkdirSync(join(ws, 'contracts'), { recursive: true });
        mkdirSync(join(ws, 'web', 'apps', 'ops-portal', 'src', 'features', 'live'), {
          recursive: true,
        });

        const featureAbs = join(
          ws,
          'web',
          'apps',
          'ops-portal',
          'src',
          'features',
          'live',
          'select-open-a11y.feature',
        );
        writeFileSync(
          featureAbs,
          [
            '# Design: UC-102',
            'Feature: Live SelectContent accessibility while open in AppShell and DialogContent',
            '  Scenario: Open SelectContent in AppShell passes axe in light mode and cleans up attributes on selection',
            '    Given the workspace shell is loaded in light mode',
            '    When the operator opens the Task status selector',
            '    Then the open selector popup has zero axe violations while keeping main accessible',
            '    When the operator chooses the In review option',
            '    Then the selector closes with zero residual inert or exclude attributes and zero axe violations',
            '',
            '  Scenario: Open SelectContent in AppShell passes axe in dark mode and cleans up attributes on selection',
            '    Given the workspace shell is loaded in dark mode',
            '    When the operator opens the Task status selector',
            '    Then the open selector popup has zero axe violations while keeping main accessible',
            '    When the operator chooses the Completed option',
            '    Then the selector closes in dark mode with zero residual inert or exclude attributes and zero axe violations',
            '',
            '  Scenario: Open SelectContent inside modal DialogContent passes axe in light mode while keeping main hidden',
            '    Given the modal priority dialog is open in light mode',
            '    When the operator opens the Priority tier selector inside the dialog',
            '    Then the dialog selector popup has zero axe violations while main remains hidden behind the dialog',
            '    When the operator chooses the Expedited priority option',
            '    Then the dialog remains interactive with zero residual inert while main stays hidden behind the dialog',
            '    When the operator dismisses the modal priority dialog',
            '    Then the dialog closes with main restored and zero residual inert or exclude attributes in light mode',
            '',
            '  Scenario: Open SelectContent inside modal DialogContent passes axe in dark mode while keeping main hidden',
            '    Given the modal priority dialog is open in dark mode',
            '    When the operator opens the Priority tier selector inside the dialog',
            '    Then the dialog selector popup has zero axe violations while main remains hidden behind the dialog',
            '    When the operator chooses the Critical priority option',
            '    Then the dialog remains interactive in dark mode with zero residual inert while main stays hidden behind the dialog',
            '    When the operator dismisses the modal priority dialog',
            '    Then the dialog closes with main restored and zero residual inert or exclude attributes in dark mode',
            '',
          ].join('\n'),
          'utf8',
        );

        const openAxeSnapshots: Array<{
          scenario: string;
          status: string;
          diagnostic: string | null;
          seriousOrCritical: number;
          total: number;
          violationIds: string[];
        }> = [];

        const session = createBrowserVerificationSession({
          spec: loadFeatureSpec(featureAbs),
          mode: 'portal-browser',
          portal: 'ops-portal',
          baseUrl,
          workspaceRoot: ws,
          outputDir: join(ws, 'target', 'evidence', 'live-select-a11y'),
          assertionTimeoutMs: 3_000,
          pollIntervalMs: 40,
          playwright: {
            executablePath: detectedChromiumPath!,
            headless: true,
          },
        });

        const runResult = await session.run(async (ctx) => {
          const text = ctx.step.text;
          if (text === 'the workspace shell is loaded in light mode') {
            await ctx.setColorScheme('light');
            await ctx.navigate('/select-harness?mode=light');
          } else if (text === 'the workspace shell is loaded in dark mode') {
            await ctx.setColorScheme('dark');
            await ctx.navigate('/select-harness?mode=dark');
          } else if (text === 'the modal priority dialog is open in light mode') {
            await ctx.setColorScheme('light');
            await ctx.navigate('/select-harness?mode=light&dialog=1');
          } else if (text === 'the modal priority dialog is open in dark mode') {
            await ctx.setColorScheme('dark');
            await ctx.navigate('/select-harness?mode=dark&dialog=1');
          } else if (text === 'the operator opens the Task status selector') {
            await ctx.clickByRole('combobox', { name: 'Task status' });
          } else if (
            text ===
            'the open selector popup has zero axe violations while keeping main accessible'
          ) {
            await ctx.expectVisibleByRole('option', { name: 'In review' });
            await ctx.expectTextVisible('shellMainTreeHidden=false');
            await ctx.expectAxeClean();
          } else if (text === 'the operator chooses the In review option') {
            await ctx.clickByRole('option', { name: 'In review' });
          } else if (text === 'the operator chooses the Completed option') {
            await ctx.clickByRole('option', { name: 'Completed' });
          } else if (
            text ===
            'the selector closes with zero residual inert or exclude attributes and zero axe violations'
          ) {
            await ctx.expectInputValueByLabel(
              'Probe state',
              'status=in-review priority=standard inertCount=0 excludeCount=0 mainTreeHidden=false dialogAriaHidden=closed',
            );
            await ctx.expectAxeClean();
          } else if (
            text ===
            'the selector closes in dark mode with zero residual inert or exclude attributes and zero axe violations'
          ) {
            await ctx.expectInputValueByLabel(
              'Probe state',
              'status=completed priority=standard inertCount=0 excludeCount=0 mainTreeHidden=false dialogAriaHidden=closed',
            );
            await ctx.expectAxeClean();
          } else if (
            text === 'the operator opens the Priority tier selector inside the dialog'
          ) {
            await ctx.clickByRole('combobox', { name: 'Priority tier' });
          } else if (
            text ===
            'the dialog selector popup has zero axe violations while main remains hidden behind the dialog'
          ) {
            await ctx.expectVisibleByRole('option', { name: 'Expedited' });
            await ctx.expectTextVisible('dialogMainTreeHidden=true');
            await ctx.expectAxeClean();
          } else if (text === 'the operator chooses the Expedited priority option') {
            await ctx.clickByRole('option', { name: 'Expedited' });
          } else if (text === 'the operator chooses the Critical priority option') {
            await ctx.clickByRole('option', { name: 'Critical' });
          } else if (
            text ===
            'the dialog remains interactive with zero residual inert while main stays hidden behind the dialog'
          ) {
            await ctx.expectInputValueByLabel(
              'Dialog probe state',
              'priority=expedited inertCount=0 excludeCount=0 mainTreeHidden=true dialogAriaHidden=null',
            );
            await ctx.expectAxeClean();
          } else if (
            text ===
            'the dialog remains interactive in dark mode with zero residual inert while main stays hidden behind the dialog'
          ) {
            await ctx.expectInputValueByLabel(
              'Dialog probe state',
              'priority=critical inertCount=0 excludeCount=0 mainTreeHidden=true dialogAriaHidden=null',
            );
            await ctx.expectAxeClean();
          } else if (text === 'the operator dismisses the modal priority dialog') {
            await ctx.clickByRole('button', { name: 'Cancel' });
          } else if (
            text ===
            'the dialog closes with main restored and zero residual inert or exclude attributes in light mode'
          ) {
            await ctx.expectInputValueByLabel(
              'Probe state',
              'status=all priority=expedited inertCount=0 excludeCount=0 mainTreeHidden=false dialogAriaHidden=closed',
            );
            await ctx.expectAxeClean();
          } else if (
            text ===
            'the dialog closes with main restored and zero residual inert or exclude attributes in dark mode'
          ) {
            await ctx.expectInputValueByLabel(
              'Probe state',
              'status=all priority=critical inertCount=0 excludeCount=0 mainTreeHidden=false dialogAriaHidden=closed',
            );
            await ctx.expectAxeClean();
          }
        });

        for (const scen of runResult.evidence.scenarios) {
          openAxeSnapshots.push({
            scenario: scen.title,
            status: scen.status,
            diagnostic: scen.diagnostic,
            seriousOrCritical: scen.axe.serious_or_critical_violations,
            total: scen.axe.total_violations,
            violationIds: scen.axe.violations.map((v) => `${v.id}(${String(v.impact)})`),
          });
          // Also verify every single expectAxeClean assertion inside every Then step had total_violations === 0
          for (const st of scen.steps) {
            for (const asrt of st.assertions) {
              if (asrt.kind === 'expectAxeClean') {
                const obs = asrt.observed as {
                  serious_or_critical_violations: number;
                  total_violations: number;
                };
                expect(
                  obs.serious_or_critical_violations,
                  `${scen.title} -> ${st.text}: ${JSON.stringify(scen.axe)}`,
                ).toBe(0);
                expect(
                  obs.total_violations,
                  `${scen.title} -> ${st.text}: ${JSON.stringify(scen.axe)}`,
                ).toBe(0);
              }
            }
          }
        }

        expect(
          runResult.evidence.status,
          `Live Chromium SelectContent axe summary: ${JSON.stringify(openAxeSnapshots)}`,
        ).toBe('PASS');

        for (const snap of openAxeSnapshots) {
          expect(snap.seriousOrCritical, JSON.stringify(snap)).toBe(0);
          expect(snap.total, JSON.stringify(snap)).toBe(0);
        }
      } finally {
        rmSync(ws, { recursive: true, force: true });
      }
    },
    60_000,
  );
});
