import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer, type Server } from 'node:http';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { normalizeProblemPayload } from '@kit/http';
import { cleanup, renderWithDesignSystem } from '@kit/testing';
import {
  createBrowserVerificationSession,
  loadFeatureSpec,
  resolveChromiumExecutablePath,
} from '@kit/testing/browser';
import { compile } from 'tailwindcss';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';

import {
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FormField,
  Input,
  ProblemBanner,
} from '../index.js';

function detectOptionalChromiumPath(): string | null {
  try {
    return resolveChromiumExecutablePath();
  } catch {
    return null;
  }
}

const detectedChromiumPath = detectOptionalChromiumPath();

const THIS_DIR = dirname(fileURLToPath(import.meta.url));
const DESIGN_SYSTEMS_THEME_CSS_PATH = resolve(
  THIS_DIR,
  '../../../design-systems/src/theme.css',
);

function extractClassCandidatesFromHtml(html: string): string[] {
  const tokens = new Set<string>();
  const classAttrRe = /class="([^"]*)"/g;
  for (const match of html.matchAll(classAttrRe)) {
    const raw = match[1] ?? '';
    for (const tok of raw.split(/\s+/)) {
      if (tok.length > 0) {
        tokens.add(tok);
      }
    }
  }
  return [...tokens];
}

describe('DialogContent live Chromium 1280x720 viewport reachability with real component & compiled Tailwind v4 CSS', () => {
  let server: Server | null = null;
  let baseUrl = '';
  let realDialogHtml = '';
  let strippedDialogHtml = '';

  beforeAll(async () => {
    if (!detectedChromiumPath) {
      return;
    }

    const problem = normalizeProblemPayload(422, {
      code: 'batch-entries-out-of-range',
      title: 'Unable to record batch update',
      detail: '6 entries exceed their allowed upper bounds. Adjust highlighted rows or cancel.',
    });

    renderWithDesignSystem(
      <div>
        <main className="p-6">
          <h1 className="text-xl font-semibold text-foreground">Active Batch Queue</h1>
          <Button id="trigger-row-btn" type="button" variant="primary">
            Inspect batch B-204
          </Button>
          <p id="modal-dismiss-probe" className="mt-3 text-sm text-foreground">
            Dialog currently open
          </p>
        </main>
        <Dialog defaultOpen>
          <DialogContent className="max-w-2xl">
            <DialogHeader>
              <DialogTitle>Record batch B-204 quantities</DialogTitle>
              <DialogDescription>
                Enter non-negative whole quantities for every batch row.
              </DialogDescription>
            </DialogHeader>
            <ProblemBanner problem={problem} heading="Unable to record batch update" />
            <div className="flex flex-col gap-3">
              {Array.from({ length: 6 }, (_, idx) => (
                <div
                  key={idx}
                  className="rounded-control border border-border bg-surface p-3"
                >
                  <FormField
                    label={`Entry ${String(idx + 1)} quantity`}
                    error={`Entry ${String(idx + 1)} exceeds the allowed upper bound of 50.`}
                  >
                    {(controlProps) => (
                      <Input {...controlProps} defaultValue={String((idx + 1) * 100)} />
                    )}
                  </FormField>
                </div>
              ))}
            </div>
            <DialogFooter>
              <Button id="dialog-cancel-btn" type="button" variant="outline">
                Cancel
              </Button>
              <Button id="dialog-confirm-btn" type="button" variant="primary">
                Confirm batch
              </Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      </div>,
      { system: 'tactile', mode: 'light' },
    );

    const renderedBodyMarkup = document.body.innerHTML;
    cleanup();

    const req = createRequire(import.meta.url);
    const tailwindCssEntryPath = req.resolve('tailwindcss/index.css');
    const tailwindIndexCss = readFileSync(tailwindCssEntryPath, 'utf8');
    const themeCss = readFileSync(DESIGN_SYSTEMS_THEME_CSS_PATH, 'utf8');
    const compiler = await compile(`${tailwindIndexCss}\n${themeCss}`);
    const compiledCss = compiler.build(extractClassCandidatesFromHtml(renderedBodyMarkup));

    const buildDocument = (bodyHtml: string): string => `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <link rel="icon" href="data:," />
  <title>Real DialogContent Viewport Check</title>
  <style>${compiledCss}</style>
</head>
<body data-ds="tactile" data-mode="light" class="bg-background text-foreground">
  ${bodyHtml}
  <script>
    const syncScopeMode = () => {
      const mode = document.body.getAttribute('data-mode') || 'light';
      for (const el of document.querySelectorAll('[data-ds]:not(body)')) {
        if (el.getAttribute('data-mode') !== mode) {
          el.setAttribute('data-mode', mode);
        }
      }
    };
    new MutationObserver(syncScopeMode).observe(document.body, {
      attributes: true,
      attributeFilter: ['data-mode'],
    });
    const cancelBtn = document.getElementById('dialog-cancel-btn');
    if (cancelBtn) {
      cancelBtn.addEventListener('click', () => {
        for (const node of document.querySelectorAll('[role="dialog"], [data-state="open"]')) {
          node.remove();
        }
        for (const hiddenSibling of document.querySelectorAll('[data-aria-hidden]')) {
          hiddenSibling.removeAttribute('aria-hidden');
          hiddenSibling.removeAttribute('data-aria-hidden');
        }
        const probe = document.getElementById('modal-dismiss-probe');
        if (probe) {
          probe.textContent = 'Real DialogContent dismissed cleanly';
        }
        const trigger = document.getElementById('trigger-row-btn');
        if (trigger) {
          trigger.focus();
        }
      });
    }
  </script>
</body>
</html>`;

    realDialogHtml = buildDocument(renderedBodyMarkup);

    const strippedMarkup = renderedBodyMarkup
      .replace(/\bmax-h-\[calc\(100vh-2rem\)\]/g, '')
      .replace(/\bsupports-\[height:100dvh\]:max-h-\[calc\(100dvh-2rem\)\]/g, '')
      .replace(/\boverflow-y-auto\b/g, '')
      .replace(/\boverscroll-contain\b/g, '');
    strippedDialogHtml = buildDocument(strippedMarkup);

    server = createServer((reqHttp, resHttp) => {
      const reqUrl = new URL(reqHttp.url ?? '/', 'http://127.0.0.1');
      if (reqHttp.method === 'GET' && reqUrl.pathname === '/real-dialog') {
        const stripBounds = reqUrl.searchParams.get('stripBounds') === '1';
        resHttp.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
        resHttp.end(stripBounds ? strippedDialogHtml : realDialogHtml);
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
    'scrolls and dismisses a tall real @kit/ui DialogContent with compiled Tailwind v4 CSS at 1280x720 while failing if DialogContent viewport bounds are stripped',
    async () => {
      const ws = mkdtempSync(join(tmpdir(), 'kit-ui-real-dialog-chromium-'));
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
          'real-dialog-viewport.feature',
        );
        writeFileSync(
          featureAbs,
          [
            '# Design: UC-101',
            'Feature: Real DialogContent footer reachability on 1280x720 tactile viewport',
            '  Scenario: Operator cancels a tall DialogContent with accumulated errors and restores trigger focus',
            '    Given a tall validation dialog is open on a 1280x720 viewport',
            '    When the operator cancels the dialog from the footer',
            '    Then the dialog closes and keyboard focus returns to the row trigger',
            '',
          ].join('\n'),
          'utf8',
        );

        // 1. Negative control: stripping DialogContent's viewport-bound classes clips Cancel outside 1280x720 -> FAIL
        const strippedSession = createBrowserVerificationSession({
          spec: loadFeatureSpec(featureAbs),
          mode: 'portal-browser',
          portal: 'ops-portal',
          baseUrl,
          workspaceRoot: ws,
          outputDir: join(ws, 'target', 'evidence', 'real-dialog-stripped'),
          assertionTimeoutMs: 600,
          pollIntervalMs: 40,
          playwright: {
            executablePath: detectedChromiumPath!,
            headless: true,
            timeoutMs: 600,
          },
        });

        const strippedRes = await strippedSession.run(async (ctx) => {
          if (ctx.step.text === 'a tall validation dialog is open on a 1280x720 viewport') {
            await ctx.navigate('/real-dialog?stripBounds=1');
          } else if (ctx.step.text === 'the operator cancels the dialog from the footer') {
            await ctx.clickByRole('button', { name: 'Cancel' });
          } else if (
            ctx.step.text === 'the dialog closes and keyboard focus returns to the row trigger'
          ) {
            await ctx.expectTextVisible('Real DialogContent dismissed cleanly');
          }
        });

        expect(strippedRes.evidence.status).toBe('FAIL');
        const strippedScen = strippedRes.evidence.scenarios[0]!;
        expect(strippedScen.status).toBe('FAIL');
        expect(strippedScen.diagnostic ?? '').toMatch(/outside of the viewport/i);

        // 2. Real @kit/ui DialogContent with compiled Tailwind v4 CSS scrolls internally, clicks Cancel, restores focus, and passes light + dark axe
        const realSession = createBrowserVerificationSession({
          spec: loadFeatureSpec(featureAbs),
          mode: 'portal-browser',
          portal: 'ops-portal',
          baseUrl,
          workspaceRoot: ws,
          outputDir: join(ws, 'target', 'evidence', 'real-dialog-pass'),
          assertionTimeoutMs: 2_500,
          pollIntervalMs: 40,
          playwright: {
            executablePath: detectedChromiumPath!,
            headless: true,
          },
        });

        const realRes = await realSession.run(async (ctx) => {
          if (ctx.step.text === 'a tall validation dialog is open on a 1280x720 viewport') {
            await ctx.navigate('/real-dialog');
          } else if (ctx.step.text === 'the operator cancels the dialog from the footer') {
            await ctx.clickByRole('button', { name: 'Cancel' });
          } else if (
            ctx.step.text === 'the dialog closes and keyboard focus returns to the row trigger'
          ) {
            await ctx.expectTextVisible('Real DialogContent dismissed cleanly');
            await ctx.expectFocusedByRole('button', { name: 'Inspect batch B-204' });
            await ctx.expectAxeClean();
          }
        });

        const realScen = realRes.evidence.scenarios[0]!;
        expect(
          realRes.evidence.status,
          `diagnostic=${String(realScen.diagnostic)} axe=${JSON.stringify(realScen.axe)}`,
        ).toBe('PASS');
        expect(realScen.status).toBe('PASS');
        expect(realScen.axe.ran).toBe(true);
        expect(realScen.axe.serious_or_critical_violations).toBe(0);
      } finally {
        rmSync(ws, { recursive: true, force: true });
      }
    },
    60_000,
  );
});
