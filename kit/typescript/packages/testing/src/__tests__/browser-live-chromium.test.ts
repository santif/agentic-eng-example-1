import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer, type Server } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

import { afterAll, beforeAll, describe, expect, it } from 'vitest';

import {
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
      }, 150);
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
        }, 120);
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

        // 2. Delayed 200 + post-response 120ms DOM render + reload() inside Then + light/dark axe MUST PASS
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
            '    Then the confirmation is visible and persists across reload',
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

        const passRes = await passSession.run(async (ctx) => {
          if (ctx.step.text === 'the live queue page is open') {
            await ctx.navigate('/app');
          } else if (ctx.step.text === 'the operator clicks save valid') {
            await ctx.clickByRole('button', { name: 'Save Valid' });
          } else if (ctx.step.text === 'the confirmation is visible and persists across reload') {
            await ctx.expectTextVisible('Entry saved to server');
            await ctx.reload();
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
        expect(passScen.steps[2]!.actions).toContain('reload()');
        expect(passScen.steps[2]!.screenshots).toHaveLength(1);
        const pngBytes = readFileSync(join(passOutDir, passScen.steps[2]!.screenshots[0]!));
        expect(pngBytes.subarray(0, 8).equals(Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]))).toBe(
          true,
        );
        expect(passScen.steps[2]!.aria_snapshot).toContain('Live Queue');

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
    30_000,
  );
});
