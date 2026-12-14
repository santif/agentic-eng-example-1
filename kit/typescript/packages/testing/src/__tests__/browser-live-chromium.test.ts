import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer, type Server } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

import { afterAll, beforeAll, describe, expect, it } from 'vitest';

import {
  PhaseBoundaryViolationError,
  createBrowserVerificationSession,
  loadFeatureSpec,
  resolveChromiumExecutablePath,
} from '../browser.js';

let detectedChromiumPath: string | null = null;
try {
  detectedChromiumPath = resolveChromiumExecutablePath();
} catch {
  detectedChromiumPath = null;
}

describe('H1.4: live Chromium real-browser auto-wait, network quiescence, reload persistence, light/dark axe, and HAR redaction', () => {
  let server: Server | null = null;
  let baseUrl = '';
  let persistedSavedRecord = false;

  beforeAll(async () => {
    if (!detectedChromiumPath) {
      return;
    }
    server = createServer((req, res) => {
      const url = new URL(req.url ?? '/', 'http://127.0.0.1');

      if (req.method === 'GET' && url.pathname === '/app') {
        const persistedBanner = persistedSavedRecord
          ? '<p id="saved-msg">Entry saved to server</p>'
          : '';
        const html = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <link rel="icon" href="data:," />
  <title>Workspace Queue</title>
  <style>
    :root, [data-mode="light"] { background: #ffffff; color: #111111; }
    [data-mode="dark"] { background: #121212; color: #f5f5f5; }
    button { background: #1d4ed8; color: #ffffff; border: 0; padding: 8px 12px; margin: 4px; }
  </style>
</head>
<body data-mode="light">
  <main>
    <h1>Live Queue</h1>
    <label for="search-input">Search batch</label>
    <input id="search-input" type="text" />
    <button type="button" id="btn-422">Submit Invalid</button>
    <button type="button" id="btn-optimistic-422">Optimistic Save</button>
    <button type="button" id="btn-200">Save Valid</button>
    <div id="status-slot">${persistedBanner}</div>
  </main>
  <script>
    let debounceTimer = null;
    document.getElementById('search-input').addEventListener('input', (ev) => {
      if (debounceTimer) clearTimeout(debounceTimer);
      const q = ev.target.value;
      debounceTimer = setTimeout(async () => {
        const r = await fetch('/api/debounced-search?q=' + encodeURIComponent(q), { method: 'POST' });
        if (r.status === 422) {
          const body = await r.json();
          const el = document.createElement('div');
          el.setAttribute('role', 'alert');
          el.textContent = body.message;
          document.getElementById('status-slot').appendChild(el);
        }
      }, 245);
    });
    document.getElementById('btn-optimistic-422').addEventListener('click', async () => {
      const p = document.createElement('p');
      p.textContent = 'Optimistic save complete';
      document.getElementById('status-slot').appendChild(p);
      await fetch('/api/submit-422', { method: 'POST' });
    });
    document.getElementById('btn-422').addEventListener('click', async () => {
      const r = await fetch('/api/submit-422?token=raw_url_secret_999', { method: 'POST' });
      if (r.status === 422) {
        const body = await r.json();
        const el = document.createElement('div');
        el.setAttribute('role', 'alert');
        el.textContent = body.message;
        document.getElementById('status-slot').appendChild(el);
      }
    });
    document.getElementById('btn-200').addEventListener('click', async () => {
      const r = await fetch('/api/save-200', { method: 'POST' });
      if (r.ok) {
        const body = await r.json();
        setTimeout(() => {
          const p = document.createElement('p');
          p.textContent = body.message;
          document.getElementById('status-slot').appendChild(p);
        }, 120);
      }
    });
  </script>
</body>
</html>`;
        res.writeHead(200, {
          'Content-Type': 'text/html; charset=utf-8',
          'Set-Cookie': 'bff_session=live_cookie_secret_777; Path=/; HttpOnly',
        });
        res.end(html);
        return;
      }

      if (req.method === 'POST' && url.pathname === '/api/submit-422') {
        setTimeout(() => {
          res.writeHead(422, { 'Content-Type': 'application/json' });
          res.end(JSON.stringify({ message: 'Submission refused: invalid amount' }));
        }, 240);
        return;
      }

      if (req.method === 'POST' && url.pathname === '/api/save-200') {
        setTimeout(() => {
          persistedSavedRecord = true;
          res.writeHead(200, { 'Content-Type': 'application/json' });
          res.end(JSON.stringify({ message: 'Entry saved to server' }));
        }, 200);
        return;
      }

      if (req.method === 'POST' && url.pathname === '/api/debounced-search') {
        setTimeout(() => {
          res.writeHead(422, { 'Content-Type': 'application/problem+json' });
          res.end(JSON.stringify({ message: 'Debounced filter rejected' }));
        }, 25);
        return;
      }

      if (req.method === 'GET' && url.pathname === '/login-gate') {
        const loginHtml = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <link rel="icon" href="data:," />
  <title>Workspace Access</title>
  <style>
    :root, [data-mode="light"] { background: #ffffff; color: #111111; }
    [data-mode="dark"] { background: #121212; color: #f5f5f5; }
    button { background: #1d4ed8; color: #ffffff; border: 0; padding: 8px 12px; }
  </style>
</head>
<body data-mode="light">
  <main id="gate-root"><p>Checking session...</p></main>
  <script>
    (async () => {
      const r = await fetch('/auth/session');
      if (r.status === 401) {
        document.getElementById('gate-root').innerHTML =
          '<h1>Sign in to Workspace</h1><p>Your session is unauthenticated.</p><button type="button">Continue with SSO</button>';
      }
    })();
  </script>
</body>
</html>`;
        res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
        res.end(loginHtml);
        return;
      }

      if (req.method === 'GET' && url.pathname === '/auth/session') {
        setTimeout(() => {
          res.writeHead(401, { 'Content-Type': 'application/problem+json' });
          res.end(JSON.stringify({ title: 'Unauthorized', status: 401 }));
        }, 80);
        return;
      }

      if (req.method === 'GET' && url.pathname === '/transition-contrast') {
        const brokenDark = url.searchParams.get('brokenDark') === '1';
        const darkForeground = brokenDark ? '#475569' : '#f8fafc';
        const transitionHtml = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <link rel="icon" href="data:," />
  <title>Theme Transition Surface</title>
  <style>
    :root, [data-mode="light"] {
      --surface-bg: #f8fafc;
      --surface-fg: #10171e;
      --control-bg: #e2e8f0;
      --control-fg: #10171e;
    }
    [data-mode="dark"] {
      --surface-bg: #131920;
      --surface-fg: ${darkForeground};
      --control-bg: #1e293b;
      --control-fg: ${darkForeground};
    }
    body {
      background-color: var(--surface-bg);
      color: var(--surface-fg);
      margin: 0;
      padding: 16px;
    }
    .transition-badge {
      display: inline-flex;
      padding: 4px 10px;
      background-color: var(--surface-bg);
      color: var(--surface-fg);
      transition: color 600ms linear;
    }
    .transition-action {
      padding: 8px 14px;
      border: 1px solid currentColor;
      background-color: var(--control-bg);
      color: var(--control-fg);
      transition: background-color 600ms linear 400ms, color 0ms linear;
    }
  </style>
</head>
<body data-mode="light">
  <main>
    <h1>Theme Transition Check</h1>
    <p><span id="badge-under-test" class="transition-badge">Active record</span></p>
    <button type="button" class="transition-action">Archive record</button>
    <p id="post-axe-probe">Post-axe state: pending</p>
  </main>
  <script>
    const badgeEl = document.getElementById('badge-under-test');
    const probeEl = document.getElementById('post-axe-probe');
    const mql = window.matchMedia('(prefers-reduced-motion: reduce)');
    function refreshProbe() {
      const freezeCount = document.querySelectorAll('[data-kit-axe-freeze]').length;
      const mode = document.body.getAttribute('data-mode');
      const duration = getComputedStyle(badgeEl).transitionDuration;
      const nextText =
        'Post-axe state: freeze=' +
        freezeCount +
        ' mode=' +
        mode +
        ' transition=' +
        duration +
        ' reducedMotion=' +
        String(mql.matches);
      if (probeEl.textContent !== nextText) {
        probeEl.textContent = nextText;
      }
    }
    refreshProbe();
    new MutationObserver(refreshProbe).observe(document.head, {
      childList: true,
    });
    new MutationObserver(refreshProbe).observe(document.body, {
      attributes: true,
      attributeFilter: ['data-mode'],
    });
    mql.addEventListener('change', refreshProbe);
  </script>
</body>
</html>`;
        res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
        res.end(transitionHtml);
        return;
      }

      if (req.method === 'GET' && url.pathname === '/tall-dialog') {
        const scrollable = url.searchParams.get('scrollable') === '1';
        const rowsHtml = Array.from(
          { length: 6 },
          (_, index) => `
          <div class="field-card">
            <label for="row-input-${String(index + 1)}">Entry ${String(index + 1)} quantity</label>
            <input id="row-input-${String(index + 1)}" type="text" value="${String((index + 1) * 100)}" aria-invalid="true" aria-describedby="row-err-${String(index + 1)}" />
            <p id="row-err-${String(index + 1)}" class="field-err">Entry ${String(index + 1)} exceeds the allowed upper bound of 50.</p>
          </div>`,
        ).join('\n');
        const tallDialogHtml = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <link rel="icon" href="data:," />
  <title>Tall Fixed Dialog Viewport Check</title>
  <style>
    :root, [data-mode="light"] {
      --surface-bg: #f8fafc;
      --surface-fg: #0f172a;
      --dialog-bg: #ffffff;
      --dialog-border: #334155;
      --alert-bg: #fef2f2;
      --alert-fg: #7f1d1d;
      --btn-bg: #0f172a;
      --btn-fg: #ffffff;
    }
    [data-mode="dark"] {
      --surface-bg: #0f172a;
      --surface-fg: #f8fafc;
      --dialog-bg: #1e293b;
      --dialog-border: #94a3b8;
      --alert-bg: #450a0a;
      --alert-fg: #fecaca;
      --btn-bg: #f8fafc;
      --btn-fg: #0f172a;
    }
    body {
      margin: 0;
      padding: 24px;
      font-family: system-ui, sans-serif;
      background-color: var(--surface-bg);
      color: var(--surface-fg);
    }
    .dialog-backdrop {
      position: fixed;
      inset: 0;
      z-index: 40;
      background: rgba(15, 23, 42, 0.55);
    }
    .dialog-panel {
      position: fixed;
      left: 50%;
      top: 50%;
      z-index: 50;
      display: grid;
      width: 100%;
      max-width: 42rem;
      transform: translate(-50%, -50%);
      gap: 16px;
      box-sizing: border-box;
      border: 1px solid var(--dialog-border);
      border-radius: 8px;
      background-color: var(--dialog-bg);
      color: var(--surface-fg);
      padding: 24px;
      ${scrollable ? 'max-height: calc(100vh - 2rem); overflow-y: auto; overscroll-behavior: contain;' : ''}
    }
    .refusal-banner {
      border: 1px solid currentColor;
      border-radius: 6px;
      padding: 12px 16px;
      background-color: var(--alert-bg);
      color: var(--alert-fg);
    }
    .field-card {
      border: 1px solid var(--dialog-border);
      border-radius: 6px;
      padding: 14px;
      display: grid;
      gap: 8px;
    }
    .field-card input {
      min-height: 44px;
      padding: 8px 12px;
      font-size: 16px;
      border: 1px solid var(--dialog-border);
      background-color: var(--dialog-bg);
      color: var(--surface-fg);
    }
    .field-err {
      margin: 0;
      font-size: 14px;
      color: var(--alert-fg);
    }
    .dialog-footer {
      display: flex;
      justify-content: flex-end;
      gap: 12px;
      padding-top: 8px;
    }
    .action-btn {
      min-height: 44px;
      padding: 10px 16px;
      border: 1px solid var(--dialog-border);
      border-radius: 6px;
      background-color: var(--btn-bg);
      color: var(--btn-fg);
      font-size: 15px;
      cursor: pointer;
    }
  </style>
</head>
<body data-mode="light">
  <main>
    <h1>Batch Queue</h1>
    <button type="button" id="reopen-trigger" class="action-btn">Inspect batch B-204</button>
    <p id="dialog-status">Modal currently open</p>
  </main>
  <div id="modal-root">
    <div class="dialog-backdrop" aria-hidden="true"></div>
    <div role="dialog" aria-modal="true" aria-labelledby="tall-dialog-title" class="dialog-panel">
      <h2 id="tall-dialog-title">Record batch B-204 quantities</h2>
      <div role="alert" class="refusal-banner">
        <strong>Unable to record batch result</strong>
        <p>6 entries exceed their allowed upper bounds.</p>
      </div>
      ${rowsHtml}
      <div class="dialog-footer">
        <button type="button" id="cancel-modal-btn" class="action-btn">Cancel</button>
        <button type="button" id="confirm-modal-btn" class="action-btn">Confirm batch</button>
      </div>
    </div>
  </div>
  <script>
    document.getElementById('cancel-modal-btn').addEventListener('click', () => {
      const root = document.getElementById('modal-root');
      if (root) {
        root.remove();
      }
      document.getElementById('dialog-status').textContent = 'Modal dismissed cleanly';
      document.getElementById('reopen-trigger').focus();
    });
  </script>
</body>
</html>`;
        res.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' });
        res.end(tallDialogHtml);
        return;
      }

      res.writeHead(404, { 'Content-Type': 'text/plain' });
      res.end('not found');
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
    'prevents false PASS on delayed 422 with expectHidden and passes delayed 200 + post-response timer + reload() + light/dark axe',
    async () => {
      const ws = mkdtempSync(join(tmpdir(), 'kit-live-chromium-'));
      try {
        mkdirSync(join(ws, 'contracts'), { recursive: true });
        mkdirSync(join(ws, 'web', 'apps', 'ops-portal', 'src', 'features', 'live'), {
          recursive: true,
        });

        // 1. Delayed 422 error banner MUST defeat expectHidden (zero false PASS) and appear in network_trace + redacted HAR
        const failFeatureAbs = join(
          ws,
          'web',
          'apps',
          'ops-portal',
          'src',
          'features',
          'live',
          'delayed-refusal.feature',
        );
        writeFileSync(
          failFeatureAbs,
          [
            '# Design: UC-101',
            'Feature: Delayed refusal banner',
            '  Scenario: Delayed refusal is not missed by expectHidden',
            '    Given the live queue page is open',
            '    When the operator clicks submit invalid',
            '    Then the refusal message remains hidden',
            '',
          ].join('\n'),
          'utf8',
        );
        const failOutDir = join(ws, 'target', 'evidence', 'delayed-422');
        const failSession = createBrowserVerificationSession({
          spec: loadFeatureSpec(failFeatureAbs),
          mode: 'portal-browser',
          portal: 'ops-portal',
          baseUrl,
          workspaceRoot: ws,
          outputDir: failOutDir,
          assertionTimeoutMs: 350,
          pollIntervalMs: 40,
          playwright: {
            executablePath: detectedChromiumPath!,
            headless: true,
          },
        });

        const failRes = await failSession.run(async (ctx) => {
          if (ctx.step.text === 'the live queue page is open') {
            await ctx.navigate('/app');
          } else if (ctx.step.text === 'the operator clicks submit invalid') {
            await ctx.clickByRole('button', { name: 'Submit Invalid' });
          } else if (ctx.step.text === 'the refusal message remains hidden') {
            await ctx.expectHidden('Submission refused: invalid amount');
          }
        });

        expect(failRes.evidence.status).toBe('FAIL');
        const failScen = failRes.evidence.scenarios[0]!;
        expect(failScen.status).toBe('FAIL');
        expect(failScen.steps[2]!.status).toBe('FAIL');
        expect(failScen.steps[2]!.assertions[0]!.kind).toBe('expectHidden');
        expect(failScen.steps[2]!.assertions[0]!.passed).toBe(false);

        const post422 = failScen.network_trace.find(
          (n) => n.method === 'POST' && n.url.includes('/api/submit-422'),
        );
        expect(post422).toBeDefined();
        expect(post422!.status).toBe(422);
        expect(post422!.url).toContain('token=[REDACTED]');
        expect(post422!.url).not.toContain('raw_url_secret_999');

        const harPath1 = join(failOutDir, 'scenario-1.har');
        expect(existsSync(harPath1)).toBe(true);
        const harRaw1 = readFileSync(harPath1, 'utf8');
        expect(harRaw1).not.toContain('raw_url_secret_999');
        expect(harRaw1).not.toContain('live_cookie_secret_777');

        // 2. Delayed 200 + post-response 120ms DOM render + reload() in When + observational Then + light/dark axe MUST PASS
        persistedSavedRecord = false;
        const passFeatureAbs = join(
          ws,
          'web',
          'apps',
          'ops-portal',
          'src',
          'features',
          'live',
          'delayed-save.feature',
        );
        writeFileSync(
          passFeatureAbs,
          [
            '# Design: UC-101',
            'Feature: Delayed save and reload persistence',
            '  Scenario: Delayed save settles cleanly and survives page reload',
            '    Given the live queue page is open',
            '    When the operator clicks save valid',
            '    Then the confirmation is visible',
            '    When the operator reloads the queue page',
            '    Then the confirmation persists after reload',
            '',
          ].join('\n'),
          'utf8',
        );
        const passOutDir = join(ws, 'target', 'evidence', 'delayed-200');
        const passSession = createBrowserVerificationSession({
          spec: loadFeatureSpec(passFeatureAbs),
          mode: 'portal-browser',
          portal: 'ops-portal',
          baseUrl,
          workspaceRoot: ws,
          outputDir: passOutDir,
          assertionTimeoutMs: 2_500,
          pollIntervalMs: 40,
          playwright: {
            executablePath: detectedChromiumPath!,
            headless: true,
          },
        });

        // Calling reload() inside Then MUST throw PhaseBoundaryViolationError
        await expect(
          passSession.run(async (ctx) => {
            if (ctx.step.text === 'the live queue page is open') {
              await ctx.navigate('/app');
            } else if (ctx.step.text === 'the operator clicks save valid') {
              await ctx.clickByRole('button', { name: 'Save Valid' });
            } else if (ctx.step.text === 'the confirmation is visible') {
              await ctx.reload();
            }
          }),
        ).rejects.toThrow(PhaseBoundaryViolationError);

        persistedSavedRecord = false;
        const passRes = await passSession.run(async (ctx) => {
          if (ctx.step.text === 'the live queue page is open') {
            await ctx.navigate('/app');
          } else if (ctx.step.text === 'the operator clicks save valid') {
            await ctx.clickByRole('button', { name: 'Save Valid' });
          } else if (ctx.step.text === 'the confirmation is visible') {
            await ctx.expectTextVisible('Entry saved to server');
            await ctx.expectFocusedByRole('button', { name: 'Save Valid' });
          } else if (ctx.step.text === 'the operator reloads the queue page') {
            await ctx.reload();
          } else if (ctx.step.text === 'the confirmation persists after reload') {
            await ctx.expectTextVisible('Entry saved to server');
            await ctx.expectAxeClean();
          }
        });

        const passScen = passRes.evidence.scenarios[0]!;
        expect(
          passRes.evidence.status,
          `diagnostic=${String(passScen.diagnostic)} console=${JSON.stringify(passScen.console_errors)} axe=${JSON.stringify(passScen.axe)}`,
        ).toBe('PASS');
        expect(passScen.status).toBe('PASS');
        expect(passScen.axe.ran).toBe(true);
        expect(passScen.axe.serious_or_critical_violations).toBe(0);
        expect(passScen.failed_requests).toEqual([]);
        expect(passScen.dangling_requests).toEqual([]);
        expect(passScen.steps[2]!.actions).toEqual([]);
        expect(passScen.steps[2]!.assertions[1]!.kind).toBe('expectFocusedByRole');
        expect(passScen.steps[2]!.assertions[1]!.passed).toBe(true);
        expect(passScen.steps[3]!.actions).toContain('reload()');
        expect(passScen.steps[4]!.actions).toEqual([]);
        expect(passScen.steps[4]!.screenshots).toHaveLength(1);
        const pngBytes = readFileSync(join(passOutDir, passScen.steps[4]!.screenshots[0]!));
        expect(pngBytes.subarray(0, 8).equals(Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]))).toBe(
          true,
        );
        expect(passScen.steps[4]!.aria_snapshot).toContain('Live Queue');

        // Negative expectFocusedByRole check: asserting focus on an unfocused button records passed: false -> FAIL
        const wrongFocusOutDir = join(ws, 'target', 'evidence', 'wrong-focus');
        const wrongFocusSession = createBrowserVerificationSession({
          spec: loadFeatureSpec(failFeatureAbs),
          mode: 'portal-browser',
          portal: 'ops-portal',
          baseUrl,
          workspaceRoot: ws,
          outputDir: wrongFocusOutDir,
          assertionTimeoutMs: 180,
          pollIntervalMs: 30,
          playwright: {
            executablePath: detectedChromiumPath!,
            headless: true,
          },
        });
        const wrongFocusRes = await wrongFocusSession.run(async (ctx) => {
          if (ctx.step.text === 'the live queue page is open') {
            await ctx.navigate('/app');
          } else if (ctx.step.text === 'the operator clicks submit invalid') {
            ctx.allowHttpStatus(422, '/api/submit-422');
            await ctx.clickByRole('button', { name: 'Submit Invalid' });
          } else if (ctx.step.text === 'the refusal message remains hidden') {
            await ctx.expectFocusedByRole('button', { name: 'Save Valid' });
          }
        });
        expect(wrongFocusRes.evidence.status).toBe('FAIL');
        const wrongFocusStep = wrongFocusRes.evidence.scenarios[0]!.steps[2]!;
        expect(wrongFocusStep.status).toBe('FAIL');
        expect(wrongFocusStep.assertions[0]!.kind).toBe('expectFocusedByRole');
        expect(wrongFocusStep.assertions[0]!.passed).toBe(false);
      } finally {
        rmSync(ws, { recursive: true, force: true });
      }
    },
    60_000,
  );

  it.skipIf(!detectedChromiumPath)(
    'handles allowlisted 422/401 responses cleanly, fails unallowlisted 422 in optimistic UIs, and catches debounced 422 banners',
    async () => {
      const ws = mkdtempSync(join(tmpdir(), 'kit-live-chromium-refusals-'));
      try {
        mkdirSync(join(ws, 'contracts'), { recursive: true });
        mkdirSync(join(ws, 'web', 'apps', 'ops-portal', 'src', 'features', 'live'), {
          recursive: true,
        });

        // 3. M5(a): Expected delayed 422 business refusal renders alert cleanly -> status: 'PASS', console_errors: []
        const expected422FeatureAbs = join(
          ws,
          'web',
          'apps',
          'ops-portal',
          'src',
          'features',
          'live',
          'expected-refusal.feature',
        );
        writeFileSync(
          expected422FeatureAbs,
          [
            '# Design: UC-101',
            'Feature: Expected domain refusal banner',
            '  Scenario: Invalid submission renders refusal notice cleanly',
            '    Given the live queue page is open',
            '    When the operator clicks submit invalid',
            '    Then the refusal notice is displayed accessibly',
            '',
          ].join('\n'),
          'utf8',
        );
        const expected422OutDir = join(ws, 'target', 'evidence', 'expected-422-pass');
        const expected422Session = createBrowserVerificationSession({
          spec: loadFeatureSpec(expected422FeatureAbs),
          mode: 'portal-browser',
          portal: 'ops-portal',
          baseUrl,
          workspaceRoot: ws,
          outputDir: expected422OutDir,
          assertionTimeoutMs: 2_500,
          pollIntervalMs: 40,
          playwright: {
            executablePath: detectedChromiumPath!,
            headless: true,
          },
        });

        const expected422Res = await expected422Session.run(async (ctx) => {
          if (ctx.step.text === 'the live queue page is open') {
            await ctx.navigate('/app');
          } else if (ctx.step.text === 'the operator clicks submit invalid') {
            ctx.allowHttpStatus(422, '/api/submit-422');
            await ctx.clickByRole('button', { name: 'Submit Invalid' });
          } else if (ctx.step.text === 'the refusal notice is displayed accessibly') {
            await ctx.expectVisibleByRole('alert');
            await ctx.expectTextVisible('Submission refused: invalid amount');
            await ctx.expectAxeClean();
          }
        });

        const expected422Scen = expected422Res.evidence.scenarios[0]!;
        expect(
          expected422Res.evidence.status,
          `diagnostic=${String(expected422Scen.diagnostic)} console=${JSON.stringify(expected422Scen.console_errors)}`,
        ).toBe('PASS');
        expect(expected422Scen.status).toBe('PASS');
        expect(expected422Scen.console_errors).toEqual([]);
        expect(expected422Scen.unexpected_http_statuses).toEqual([]);
        expect(expected422Scen.steps[1]!.actions).toContain(
          "allowHttpStatus(422, '/api/submit-422')",
        );
        expect(
          expected422Scen.network_trace.some(
            (n) => n.method === 'POST' && n.url.includes('/api/submit-422') && n.status === 422,
          ),
        ).toBe(true);

        // 3b. LA: Unallowlisted 422 in an optimistic UI MUST FAIL even when all Then UI assertions pass!
        const optimisticFailFeatureAbs = join(
          ws,
          'web',
          'apps',
          'ops-portal',
          'src',
          'features',
          'live',
          'optimistic-unallowlisted-422.feature',
        );
        writeFileSync(
          optimisticFailFeatureAbs,
          [
            '# Design: UC-101',
            'Feature: Optimistic UI masking unexpected refusal',
            '  Scenario: Silent 422 without allowHttpStatus fails scenario post-check',
            '    Given the live queue page is open',
            '    When the operator triggers optimistic save',
            '    Then the optimistic confirmation appears',
            '',
          ].join('\n'),
          'utf8',
        );
        const optimisticOutDir = join(ws, 'target', 'evidence', 'optimistic-422-fail');
        const optimisticSession = createBrowserVerificationSession({
          spec: loadFeatureSpec(optimisticFailFeatureAbs),
          mode: 'portal-browser',
          portal: 'ops-portal',
          baseUrl,
          workspaceRoot: ws,
          outputDir: optimisticOutDir,
          assertionTimeoutMs: 2_500,
          pollIntervalMs: 40,
          playwright: {
            executablePath: detectedChromiumPath!,
            headless: true,
          },
        });
        const optimisticRes = await optimisticSession.run(async (ctx) => {
          if (ctx.step.text === 'the live queue page is open') {
            await ctx.navigate('/app');
          } else if (ctx.step.text === 'the operator triggers optimistic save') {
            await ctx.clickByRole('button', { name: 'Optimistic Save' });
          } else if (ctx.step.text === 'the optimistic confirmation appears') {
            await ctx.expectTextVisible('Optimistic save complete');
            await ctx.expectAxeClean();
          }
        });
        expect(optimisticRes.evidence.status).toBe('FAIL');
        const optimisticScen = optimisticRes.evidence.scenarios[0]!;
        expect(optimisticScen.status).toBe('FAIL');
        expect(optimisticScen.unexpected_http_statuses.some((u) => u.status === 422)).toBe(true);
        expect(optimisticScen.diagnostic).toContain('unallowlisted 4xx status');

        // 4. M5(b): Anonymous initial load with GET /auth/session -> 401 renders sign-in gate -> status: 'PASS', console_errors: []
        const anon401FeatureAbs = join(
          ws,
          'web',
          'apps',
          'ops-portal',
          'src',
          'features',
          'live',
          'anonymous-session.feature',
        );
        writeFileSync(
          anon401FeatureAbs,
          [
            '# Design: UC-101',
            'Feature: Anonymous session sign-in prompt',
            '  Scenario: Unauthenticated visitor sees workspace sign-in prompt',
            '    Given the visitor opens the protected workspace',
            '    When the sign-in screen finishes loading',
            '    Then the workspace sign-in prompt is visible',
            '',
          ].join('\n'),
          'utf8',
        );
        const anon401OutDir = join(ws, 'target', 'evidence', 'anon-401-pass');
        const anon401Session = createBrowserVerificationSession({
          spec: loadFeatureSpec(anon401FeatureAbs),
          mode: 'portal-browser',
          portal: 'ops-portal',
          baseUrl,
          workspaceRoot: ws,
          outputDir: anon401OutDir,
          assertionTimeoutMs: 2_500,
          pollIntervalMs: 40,
          playwright: {
            executablePath: detectedChromiumPath!,
            headless: true,
          },
        });

        const anon401Res = await anon401Session.run(async (ctx) => {
          if (ctx.step.text === 'the visitor opens the protected workspace') {
            ctx.allowHttpStatus(401, '/auth/session');
            await ctx.navigate('/login-gate');
          } else if (ctx.step.text === 'the sign-in screen finishes loading') {
            await ctx.pressKey('Tab');
          } else if (ctx.step.text === 'the workspace sign-in prompt is visible') {
            await ctx.expectVisibleByRole('heading', { name: 'Sign in to Workspace' });
            await ctx.expectVisibleByRole('button', { name: 'Continue with SSO' });
            await ctx.expectAxeClean();
          }
        });

        const anon401Scen = anon401Res.evidence.scenarios[0]!;
        expect(
          anon401Res.evidence.status,
          `diagnostic=${String(anon401Scen.diagnostic)} console=${JSON.stringify(anon401Scen.console_errors)}`,
        ).toBe('PASS');
        expect(anon401Scen.status).toBe('PASS');
        expect(anon401Scen.console_errors).toEqual([]);
        expect(anon401Scen.unexpected_http_statuses).toEqual([]);
        expect(
          anon401Scen.network_trace.some(
            (n) => n.method === 'GET' && n.url.includes('/auth/session') && n.status === 401,
          ),
        ).toBe(true);

        // 5. LB: Debounced input (150ms debounce -> 120ms 422 response) is caught by default negativeStabilityMs (280ms)
        const debounceFeatureAbs = join(
          ws,
          'web',
          'apps',
          'ops-portal',
          'src',
          'features',
          'live',
          'debounced-search.feature',
        );
        writeFileSync(
          debounceFeatureAbs,
          [
            '# Design: UC-101',
            'Feature: Debounced search validation',
            '  Scenario: Debounced refusal banner is caught by default negative stability window',
            '    Given the live queue page is open',
            '    When the operator types an invalid search filter',
            '    Then no debounced refusal banner appears',
            '',
          ].join('\n'),
          'utf8',
        );
        const debounceOutDir = join(ws, 'target', 'evidence', 'debounced-422-fail');
        const debounceSession = createBrowserVerificationSession({
          spec: loadFeatureSpec(debounceFeatureAbs),
          mode: 'portal-browser',
          portal: 'ops-portal',
          baseUrl,
          workspaceRoot: ws,
          outputDir: debounceOutDir,
          assertionTimeoutMs: 400,
          pollIntervalMs: 40,
          playwright: {
            executablePath: detectedChromiumPath!,
            headless: true,
          },
        });

        const debounceRes = await debounceSession.run(async (ctx) => {
          if (ctx.step.text === 'the live queue page is open') {
            await ctx.navigate('/app');
          } else if (ctx.step.text === 'the operator types an invalid search filter') {
            ctx.allowHttpStatus(422, '/api/debounced-search');
            await ctx.fillByLabel('Search batch', 'bad-query');
          } else if (ctx.step.text === 'no debounced refusal banner appears') {
            await ctx.expectHidden('Debounced filter rejected');
          }
        });

        expect(debounceRes.evidence.status).toBe('FAIL');
        const debounceScen = debounceRes.evidence.scenarios[0]!;
        expect(debounceScen.status).toBe('FAIL');
        expect(debounceScen.console_errors).toEqual([]);
        expect(debounceScen.steps[2]!.status).toBe('FAIL');
        expect(debounceScen.steps[2]!.assertions[0]!.kind).toBe('expectHidden');
        expect(debounceScen.steps[2]!.assertions[0]!.passed).toBe(false);
      } finally {
        rmSync(ws, { recursive: true, force: true });
      }
    },
    60_000,
  );

  it.skipIf(!detectedChromiumPath)(
    'freezes slow CSS color transitions during runAxe light/dark switching without suppressing genuine dark-mode contrast defects',
    async () => {
      const ws = mkdtempSync(join(tmpdir(), 'kit-live-chromium-axe-freeze-'));
      try {
        mkdirSync(join(ws, 'contracts'), { recursive: true });
        mkdirSync(join(ws, 'web', 'apps', 'ops-portal', 'src', 'features', 'live'), {
          recursive: true,
        });

        // 1. CSS color-transition race during runAxe light/dark scheme switching MUST NOT trigger false transient color-contrast violations, and MUST clean up freeze style afterward
        const transitionFeatureAbs = join(
          ws,
          'web',
          'apps',
          'ops-portal',
          'src',
          'features',
          'live',
          'theme-transition-axe.feature',
        );
        writeFileSync(
          transitionFeatureAbs,
          [
            '# Design: UC-101',
            'Feature: Theme transition accessibility stability',
            '  Scenario: Slow CSS color transitions settle cleanly across light and dark axe passes',
            '    Given the transition surface is open',
            '    When the operator views the active controls',
            '    Then light and dark accessibility checks pass with zero transient contrast violations',
            '',
          ].join('\n'),
          'utf8',
        );
        const transitionOutDir = join(ws, 'target', 'evidence', 'transition-axe');
        const transitionSession = createBrowserVerificationSession({
          spec: loadFeatureSpec(transitionFeatureAbs),
          mode: 'portal-browser',
          portal: 'ops-portal',
          baseUrl,
          workspaceRoot: ws,
          outputDir: transitionOutDir,
          assertionTimeoutMs: 2_000,
          pollIntervalMs: 40,
          playwright: {
            executablePath: detectedChromiumPath!,
            headless: true,
          },
        });

        const transitionRes = await transitionSession.run(async (ctx) => {
          if (ctx.step.text === 'the transition surface is open') {
            await ctx.navigate('/transition-contrast');
          } else if (ctx.step.text === 'the operator views the active controls') {
            await ctx.clickByRole('button', { name: 'Archive record' });
          } else if (
            ctx.step.text ===
            'light and dark accessibility checks pass with zero transient contrast violations'
          ) {
            await ctx.expectTextVisible('Active record');
            await ctx.expectAxeClean();
            await ctx.expectTextVisible(
              'Post-axe state: freeze=0 mode=light transition=0.6s reducedMotion=false',
            );
            await ctx.expectVisibleByRole('button', { name: 'Archive record' });
          }
        });

        const transitionScen = transitionRes.evidence.scenarios[0]!;
        expect(
          transitionRes.evidence.status,
          `diagnostic=${String(transitionScen.diagnostic)} axe=${JSON.stringify(transitionScen.axe)}`,
        ).toBe('PASS');
        expect(transitionScen.axe.ran).toBe(true);
        expect(transitionScen.axe.serious_or_critical_violations).toBe(0);
        expect(transitionScen.axe.total_violations).toBe(0);

        // 7. Genuine settled dark-mode contrast defect with CSS transitions STILL fails expectAxeClean (no dark-mode suppression)
        const brokenDarkOutDir = join(ws, 'target', 'evidence', 'transition-broken-dark');
        const brokenDarkSession = createBrowserVerificationSession({
          spec: loadFeatureSpec(transitionFeatureAbs),
          mode: 'portal-browser',
          portal: 'ops-portal',
          baseUrl,
          workspaceRoot: ws,
          outputDir: brokenDarkOutDir,
          assertionTimeoutMs: 1_500,
          pollIntervalMs: 40,
          playwright: {
            executablePath: detectedChromiumPath!,
            headless: true,
          },
        });

        const brokenDarkRes = await brokenDarkSession.run(async (ctx) => {
          if (ctx.step.text === 'the transition surface is open') {
            await ctx.navigate('/transition-contrast?brokenDark=1');
          } else if (ctx.step.text === 'the operator views the active controls') {
            await ctx.clickByRole('button', { name: 'Archive record' });
          } else if (
            ctx.step.text ===
            'light and dark accessibility checks pass with zero transient contrast violations'
          ) {
            await ctx.expectAxeClean();
          }
        });

        expect(brokenDarkRes.evidence.status).toBe('FAIL');
        const brokenDarkScen = brokenDarkRes.evidence.scenarios[0]!;
        expect(brokenDarkScen.axe.serious_or_critical_violations).toBeGreaterThanOrEqual(1);
        expect(brokenDarkScen.axe.violations.some((v) => v.id === 'color-contrast [dark]')).toBe(
          true,
        );
      } finally {
        rmSync(ws, { recursive: true, force: true });
      }
    },
    60_000,
  );

  it.skipIf(!detectedChromiumPath)(
    'detects 1280x720 viewport clipping on unbounded fixed centered dialogs and scrolls footer actions cleanly when viewport max-height + overflow-y:auto are present',
    async () => {
      const ws = mkdtempSync(join(tmpdir(), 'kit-live-chromium-tall-dialog-'));
      try {
        mkdirSync(join(ws, 'contracts'), { recursive: true });
        mkdirSync(join(ws, 'web', 'apps', 'ops-portal', 'src', 'features', 'live'), {
          recursive: true,
        });

        const tallDialogFeatureAbs = join(
          ws,
          'web',
          'apps',
          'ops-portal',
          'src',
          'features',
          'live',
          'tall-dialog-viewport.feature',
        );
        writeFileSync(
          tallDialogFeatureAbs,
          [
            '# Design: UC-101',
            'Feature: Tall modal footer reachability at 1280x720 viewport',
            '  Scenario: Operator cancels a tall modal with accumulated validation errors and returns focus to trigger',
            '    Given a tall validation modal is open on a 1280x720 viewport',
            '    When the operator cancels the modal from the footer',
            '    Then the modal closes and focus returns to the row action trigger',
            '',
          ].join('\n'),
          'utf8',
        );

        // 1. Unbounded fixed centered dialog (?scrollable=0) clips Cancel outside 1280x720 -> FAIL ("outside of the viewport")
        const clippedOutDir = join(ws, 'target', 'evidence', 'tall-dialog-clipped');
        const clippedSession = createBrowserVerificationSession({
          spec: loadFeatureSpec(tallDialogFeatureAbs),
          mode: 'portal-browser',
          portal: 'ops-portal',
          baseUrl,
          workspaceRoot: ws,
          outputDir: clippedOutDir,
          assertionTimeoutMs: 600,
          pollIntervalMs: 40,
          playwright: {
            executablePath: detectedChromiumPath!,
            headless: true,
            timeoutMs: 600,
          },
        });

        const clippedRes = await clippedSession.run(async (ctx) => {
          if (ctx.step.text === 'a tall validation modal is open on a 1280x720 viewport') {
            await ctx.navigate('/tall-dialog?scrollable=0');
          } else if (ctx.step.text === 'the operator cancels the modal from the footer') {
            await ctx.clickByRole('button', { name: 'Cancel' });
          } else if (
            ctx.step.text === 'the modal closes and focus returns to the row action trigger'
          ) {
            await ctx.expectTextVisible('Modal dismissed cleanly');
          }
        });

        expect(clippedRes.evidence.status).toBe('FAIL');
        const clippedScen = clippedRes.evidence.scenarios[0]!;
        expect(clippedScen.status).toBe('FAIL');
        expect(clippedScen.steps[1]!.status).toBe('FAIL');
        expect(clippedScen.diagnostic ?? '').toMatch(/outside of the viewport/i);

        // 2. Viewport-bounded dialog (?scrollable=1: max-height: calc(100vh - 2rem); overflow-y: auto; overscroll-behavior: contain) scrolls to Cancel and PASSES
        const scrollableOutDir = join(ws, 'target', 'evidence', 'tall-dialog-scrollable');
        const scrollableSession = createBrowserVerificationSession({
          spec: loadFeatureSpec(tallDialogFeatureAbs),
          mode: 'portal-browser',
          portal: 'ops-portal',
          baseUrl,
          workspaceRoot: ws,
          outputDir: scrollableOutDir,
          assertionTimeoutMs: 2_500,
          pollIntervalMs: 40,
          playwright: {
            executablePath: detectedChromiumPath!,
            headless: true,
          },
        });

        const scrollableRes = await scrollableSession.run(async (ctx) => {
          if (ctx.step.text === 'a tall validation modal is open on a 1280x720 viewport') {
            await ctx.navigate('/tall-dialog?scrollable=1');
          } else if (ctx.step.text === 'the operator cancels the modal from the footer') {
            await ctx.clickByRole('button', { name: 'Cancel' });
          } else if (
            ctx.step.text === 'the modal closes and focus returns to the row action trigger'
          ) {
            await ctx.expectTextVisible('Modal dismissed cleanly');
            await ctx.expectFocusedByRole('button', { name: 'Inspect batch B-204' });
            await ctx.expectAxeClean();
          }
        });

        const scrollableScen = scrollableRes.evidence.scenarios[0]!;
        expect(
          scrollableRes.evidence.status,
          `diagnostic=${String(scrollableScen.diagnostic)} axe=${JSON.stringify(scrollableScen.axe)}`,
        ).toBe('PASS');
        expect(scrollableScen.status).toBe('PASS');
        expect(scrollableScen.axe.ran).toBe(true);
        expect(scrollableScen.axe.serious_or_critical_violations).toBe(0);
      } finally {
        rmSync(ws, { recursive: true, force: true });
      }
    },
    60_000,
  );
});
