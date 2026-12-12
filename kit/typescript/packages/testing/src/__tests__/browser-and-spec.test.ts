import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

import { describe, expect, it } from 'vitest';

import {
  BrowserVerificationIntegrityError,
  ContractAntiDriftError,
  PhaseBoundaryViolationError,
  computeTreeSha256,
  createBrowserVerificationSession,
  createContractTestServer,
  isVerifiedGherkinFeature,
  isVerifiedGherkinFeatureSpec,
  loadContractSampleCatalog,
  loadFeatureSpec,
  parseFeatureSource,
  redactHarJson,
  redactHeadersMap,
  redactSensitiveText,
  resolveChromiumExecutablePath,
  sha256Hex,
  withContractTest,
  type BrowserDriverFactory,
  type BrowserScenarioDriver,
  type BrowserScenarioTelemetry,
  type ContractTestServer,
  type EvidenceAxeRecord,
  type LoadedGherkinFeatureSpec,
} from '../index.js';

const PNG_MAGIC_BYTES = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0]);

interface StubDriverConfig {
  readonly visibleTexts?: ReadonlySet<string>;
  readonly roleItems?: Readonly<Record<string, ReadonlyArray<string>>>;
  readonly inputValues?: Readonly<Record<string, string>>;
  readonly pathname?: string;
  readonly axeSeriousViolations?: number;
  readonly consoleErrors?: ReadonlyArray<string>;
  readonly pageErrors?: ReadonlyArray<string>;
  readonly httpResponses?: ReadonlyArray<{
    readonly method: string;
    readonly url: string;
    readonly status: number;
    readonly requestHeaders?: Readonly<Record<string, string>>;
    readonly responseHeaders?: Readonly<Record<string, string>>;
  }>;
}

function createStubDriverFactory(config: StubDriverConfig = {}): BrowserDriverFactory {
  let currentPath = config.pathname ?? '/workspace';
  const mutableRoleItems = new Map<string, string[]>(
    Object.entries(config.roleItems ?? {}).map(([k, v]) => [k, [...v]]),
  );
  const mutableInputs = new Map<string, string>(Object.entries(config.inputValues ?? {}));
  const mutableTexts = new Set<string>(config.visibleTexts ?? []);

  return {
    async createScenarioDriver(): Promise<BrowserScenarioDriver> {
      const allowedStatuses: Array<{ status: number; urlSubstring?: string }> = [];

      const driver: BrowserScenarioDriver = {
        async navigate(pathOrUrl: string): Promise<void> {
          currentPath = pathOrUrl.startsWith('http')
            ? new URL(pathOrUrl).pathname
            : pathOrUrl;
        },
        async reload(): Promise<void> {},
        async clickByRole(_role, opts): Promise<void> {
          if (typeof opts?.name === 'string') {
            mutableTexts.add(`clicked:${opts.name}`);
          }
        },
        async fillByRole(_role, value, opts): Promise<void> {
          if (typeof opts?.name === 'string') {
            mutableInputs.set(opts.name, value);
          }
        },
        async fillByLabel(label, value): Promise<void> {
          mutableInputs.set(String(label), value);
        },
        async selectByLabel(label, optionLabelOrValue): Promise<void> {
          mutableInputs.set(String(label), optionLabelOrValue);
        },
        async pressKey(key: string): Promise<void> {
          mutableTexts.add(`key:${key}`);
        },
        allowHttpStatus(status: number, urlSubstring?: string): void {
          allowedStatuses.push(
            urlSubstring !== undefined ? { status, urlSubstring } : { status },
          );
        },
        async setExtraHttpHeaders(): Promise<void> {},
        async addCookies(): Promise<void> {},
        async observeByRole(role): Promise<{
          visible: boolean;
          count: number;
          texts: ReadonlyArray<string>;
        }> {
          const items = mutableRoleItems.get(role) ?? [];
          return {
            visible: items.length > 0,
            count: items.length,
            texts: [...items],
          };
        },
        async observeText(text): Promise<{ visible: boolean; count: number }> {
          const hit = mutableTexts.has(String(text));
          return { visible: hit, count: hit ? 1 : 0 };
        },
        async observeInputValueByLabel(
          label,
        ): Promise<{ found: boolean; value: string | null }> {
          const key = String(label);
          if (!mutableInputs.has(key)) {
            return { found: false, value: null };
          }
          return { found: true, value: mutableInputs.get(key) ?? '' };
        },
        async currentPathname(): Promise<string> {
          return currentPath;
        },
        async runAxe(): Promise<EvidenceAxeRecord> {
          const serious = config.axeSeriousViolations ?? 0;
          return {
            ran: true,
            serious_or_critical_violations: serious,
            total_violations: serious,
            violations:
              serious > 0
                ? [
                    {
                      id: 'color-contrast',
                      impact: 'serious',
                      description: 'Insufficient contrast ratio',
                      nodes: serious,
                    },
                  ]
                : [],
          };
        },
        async captureScreenshotPng(absPngPath: string): Promise<void> {
          writeFileSync(absPngPath, PNG_MAGIC_BYTES);
        },
        async captureAriaSnapshot(): Promise<string> {
          return '- main:\n  - heading "Workspace Queue" [level=1]';
        },
        collectTelemetry(): BrowserScenarioTelemetry {
          const responses = config.httpResponses ?? [];
          const networkTrace = responses.map((r) => ({
            method: r.method.toUpperCase(),
            url: redactSensitiveText(r.url),
            status: r.status,
            request_headers: redactHeadersMap(r.requestHeaders ?? {}),
            response_headers: redactHeadersMap(r.responseHeaders ?? {}),
          }));
          const unexpectedHttpStatuses = responses
            .filter((r) => {
              const allowed = allowedStatuses.some(
                (rule) =>
                  rule.status === r.status &&
                  (rule.urlSubstring === undefined || r.url.includes(rule.urlSubstring)),
              );
              return !allowed && (r.status >= 500 || r.status === 403);
            })
            .map((r) => ({
              method: r.method.toUpperCase(),
              url: redactSensitiveText(r.url),
              status: r.status,
            }));

          return {
            consoleErrors: (config.consoleErrors ?? []).map(redactSensitiveText),
            pageErrors: (config.pageErrors ?? []).map(redactSensitiveText),
            unexpectedHttpStatuses,
            networkTrace,
          };
        },
        async close(): Promise<void> {},
      };

      return driver;
    },
    async dispose(): Promise<void> {},
  };
}

function createTempWorkspace(prefix = 'kit-browser-ws-'): string {
  const ws = mkdtempSync(join(tmpdir(), prefix));
  mkdirSync(join(ws, 'contracts', 'http'), { recursive: true });
  mkdirSync(join(ws, 'contracts', 'samples', 'http'), { recursive: true });
  mkdirSync(join(ws, 'web', 'apps', 'ops-portal', 'src', 'features', 'queue'), {
    recursive: true,
  });

  writeFileSync(
    join(ws, 'contracts', 'http', 'records.openapi.yaml'),
    'openapi: "3.1.0"\ninfo:\n  title: Records\n  version: "1.0.0"\npaths: {}\n',
    'utf8',
  );
  writeFileSync(
    join(ws, 'contracts', 'refusals.yaml'),
    'version: "1.0"\nrefusals:\n  invalid-draft:\n    status: 422\n',
    'utf8',
  );
  writeFileSync(
    join(ws, 'contracts', 'samples', 'http', 'records-list.json'),
    '{"items":[{"id":"REC-1"}]}\n',
    'utf8',
  );
  writeFileSync(
    join(ws, 'contracts', 'samples', 'manifest.json'),
    JSON.stringify(
      {
        version: '1.0',
        samples: [
          {
            file: 'http/records-list.json',
            kind: 'openapi',
            spec: 'http/records.openapi.yaml',
            schema: 'RecordList',
          },
        ],
      },
      null,
      2,
    ),
    'utf8',
  );
  return ws;
}

describe('@kit/testing loadFeatureSpec, withContractTest, and real-browser verification harness', () => {
  it('loadFeatureSpec seals on-disk SHA-256 and resolves Given/When/Then step phases while parseFeatureSource stays unsealed', () => {
    const ws = createTempWorkspace('kit-spec-phase-');
    try {
      const featurePath = join(
        ws,
        'web',
        'apps',
        'ops-portal',
        'src',
        'features',
        'queue',
        'queue.feature',
      );
      const rawSource = [
        '# Design: UC-101',
        'Feature: Queue workspace',
        '  Background:',
        '    Given the operator session is active',
        '    And the queue contains seeded records',
        '',
        '  Rule: Filtering records',
        '    Scenario Outline: Filter by <label>',
        '      When the operator selects "<label>"',
        '      And confirms the filter bar',
        '      Then the heading "<heading>" is shown',
        '      But archived records remain hidden',
        '',
        '      Examples:',
        '        | label  | heading        |',
        '        | Active | Active records |',
        '',
      ].join('\n');
      writeFileSync(featurePath, rawSource, 'utf8');

      const spec = loadFeatureSpec(featurePath);
      expect(isVerifiedGherkinFeatureSpec(spec)).toBe(true);
      expect(spec.sha256).toBe(sha256Hex(Buffer.from(rawSource, 'utf8')));
      expect(spec.feature.scenarios).toHaveLength(1);

      const scen = spec.feature.scenarios[0]!;
      expect(scen.featureBackgroundSteps.map((s) => s.phase)).toEqual(['Given', 'Given']);
      expect(scen.steps.map((s) => [s.keyword, s.phase])).toEqual([
        ['When', 'When'],
        ['And', 'When'],
        ['Then', 'Then'],
        ['But', 'Then'],
      ]);

      // Inline parseFeatureSource must NOT seal in VERIFIED_FEATURES or VERIFIED_FEATURE_SPECS
      const inlineFeature = parseFeatureSource(rawSource, 'inline.feature');
      expect(isVerifiedGherkinFeature(inlineFeature)).toBe(false);
      const forgedSpec: LoadedGherkinFeatureSpec = {
        filePath: featurePath,
        sha256: spec.sha256,
        rawSource,
        feature: inlineFeature,
      };
      expect(isVerifiedGherkinFeatureSpec(forgedSpec)).toBe(false);
    } finally {
      rmSync(ws, { recursive: true, force: true });
    }
  });

  it('withContractTest enforces golden sample consumption, resets handlers, and preserves primary callback errors', async () => {
    const ws = createTempWorkspace('kit-with-contract-');
    try {
      const catalog = loadContractSampleCatalog({ contractsRoot: join(ws, 'contracts') });
      const server = createContractTestServer({ catalog });
      server.start();
      try {
        const count = await withContractTest(server, 'loads records sample', async () => {
          server.useSample({
            method: 'get',
            path: 'http://localhost/api/records',
            sample: 'http/records-list.json',
          });
          const res = await fetch('http://localhost/api/records');
          const body = (await res.json()) as { items: Array<{ id: string }> };
          return body.items.length;
        });
        expect(count).toBe(1);

        // Zero sample consumption fails with ContractAntiDriftError
        await expect(
          withContractTest(server, 'unused sample', async () => {
            server.useSample({
              method: 'get',
              path: 'http://localhost/api/records',
              sample: 'http/records-list.json',
            });
          }),
        ).rejects.toThrow(ContractAntiDriftError);

        // Primary error inside fn() is preserved rather than masked by 0-sample consumption guard
        await expect(
          withContractTest(server, 'primary failure preserved', async () => {
            throw new Error('custom UI assertion failure');
          }),
        ).rejects.toThrow('custom UI assertion failure');

        // Forged server is rejected
        const forged = { ...server } as ContractTestServer;
        await expect(withContractTest(forged, 'forged', async () => {})).rejects.toThrow(
          ContractAntiDriftError,
        );
      } finally {
        server.stop();
      }
    } finally {
      rmSync(ws, { recursive: true, force: true });
    }
  });

  it('computeTreeSha256 matches deterministic byte-sorted framing and redaction helpers scrub JWTs, cookies, Authorization, and CSRF headers', () => {
    const ws = createTempWorkspace('kit-tree-sha-');
    try {
      // Ignored artifact directories and .DS_Store must not affect tree digest
      mkdirSync(join(ws, 'web', 'node_modules', 'pkg'), { recursive: true });
      writeFileSync(join(ws, 'web', 'node_modules', 'pkg', 'index.js'), 'ignored', 'utf8');
      writeFileSync(join(ws, 'web', '.DS_Store'), 'ignored', 'utf8');
      writeFileSync(join(ws, 'web', 'apps', 'ops-portal', 'src', 'main.ts'), 'export {};\n', 'utf8');

      const relFiles = [
        'contracts/http/records.openapi.yaml',
        'contracts/refusals.yaml',
        'contracts/samples/http/records-list.json',
        'contracts/samples/manifest.json',
        'web/apps/ops-portal/src/main.ts',
      ].sort();
      const manualHasher = createHash('sha256');
      for (const rel of relFiles) {
        manualHasher.update(Buffer.from(rel, 'utf8'));
        manualHasher.update(Buffer.from([0]));
        manualHasher.update(readFileSync(join(ws, rel)));
        manualHasher.update(Buffer.from([0]));
      }
      expect(computeTreeSha256({ workspaceRoot: ws })).toBe(manualHasher.digest('hex'));

      // Secret redaction checks
      const leakedText = [
        'Token eyJhbGciOiJFZERTQSJ9.eyJzdWIiOiJvcC0xIn0.c2lnbmF0dXJlX2J5dGVz',
        'Set-Cookie: bff_session=secret_cookie_123',
        '- X-CSRF-Token: secret_csrf_456',
        'Authorization: Bearer top_secret_jwt',
      ].join('\n');
      const scrubbed = redactSensitiveText(leakedText);
      expect(scrubbed).not.toContain('eyJhbGci');
      expect(scrubbed).not.toContain('secret_cookie_123');
      expect(scrubbed).not.toContain('secret_csrf_456');
      expect(scrubbed).not.toContain('top_secret_jwt');

      const scrubbedHeaders = redactHeadersMap({
        Cookie: 'bff_session=abc',
        'X-CSRF-Token': 'csrf-123',
        Authorization: 'Bearer tok-123',
        Accept: 'application/json',
      });
      expect(scrubbedHeaders).toEqual({
        accept: 'application/json',
        authorization: '[REDACTED]',
        cookie: '[REDACTED]',
        'x-csrf-token': '[REDACTED]',
      });

      const scrubbedHar = redactHarJson({
        log: {
          entries: [
            {
              request: {
                headers: [
                  { name: 'Cookie', value: 'raw-cookie' },
                  { name: 'X-CSRF-Token', value: 'raw-csrf' },
                ],
                cookies: [{ name: 'bff_session', value: 'raw-cookie' }],
              },
              response: {
                headers: [{ name: 'Set-Cookie', value: 'bff_session=raw' }],
                cookies: [{ name: 'bff_session', value: 'raw' }],
              },
            },
          ],
        },
      }) as {
        log: {
          entries: Array<{
            request: {
              headers: Array<{ value: string }>;
              cookies: Array<{ value: string }>;
            };
            response: {
              headers: Array<{ value: string }>;
              cookies: Array<{ value: string }>;
            };
          }>;
        };
      };
      const entry = scrubbedHar.log.entries[0]!;
      expect(entry.request.headers.every((h) => h.value === '[REDACTED]')).toBe(true);
      expect(entry.request.cookies[0]!.value).toBe('[REDACTED]');
      expect(entry.response.headers[0]!.value).toBe('[REDACTED]');
      expect(entry.response.cookies[0]!.value).toBe('[REDACTED]');

      // Chromium executable resolver supports explicit path
      const fakeBin = join(ws, 'fake-chromium-bin');
      writeFileSync(fakeBin, '#!/bin/sh\n', 'utf8');
      expect(resolveChromiumExecutablePath(fakeBin)).toBe(fakeBin);
    } finally {
      rmSync(ws, { recursive: true, force: true });
    }
  });

  it('createBrowserVerificationSession enforces WeakSet sealing, Given/When/Then phase guards, feature SHA-256 immutability, anti-complacency INCONCLUSIVE downgrade, and PASS evidence emission', async () => {
    const ws = createTempWorkspace('kit-browser-session-');
    try {
      const featureRel = 'web/apps/ops-portal/src/features/queue/queue.feature';
      const featureAbs = join(ws, featureRel);
      const featureText = [
        '# Design: UC-101',
        'Feature: Queue verification',
        '  Background:',
        '    Given the operator is authenticated',
        '',
        '  Scenario: View active queue items',
        '    When the operator opens the queue page',
        '    Then the heading "Workspace Queue" is visible',
        '    And 2 queue rows are listed in order',
        '',
      ].join('\n');
      writeFileSync(featureAbs, featureText, 'utf8');
      const spec = loadFeatureSpec(featureAbs);
      const outDir = join(ws, 'target', 'evidence', 'ops-portal');

      // 1. Rejects forged unsealed spec
      expect(() =>
        createBrowserVerificationSession({
          spec: { ...spec },
          mode: 'portal-browser',
          portal: 'ops-portal',
          baseUrl: 'http://127.0.0.1:4173',
          workspaceRoot: ws,
          outputDir: outDir,
        }),
      ).toThrow(BrowserVerificationIntegrityError);

      // 2. Phase boundary guard: capability() in When throws PhaseBoundaryViolationError
      const phaseWhenSession = createBrowserVerificationSession({
        spec,
        mode: 'portal-browser',
        portal: 'ops-portal',
        baseUrl: 'http://127.0.0.1:4173',
        workspaceRoot: ws,
        outputDir: outDir,
        capabilities: { seedAuth: () => 'ok' },
        driverFactory: createStubDriverFactory(),
      });
      await expect(
        phaseWhenSession.run(async (ctx) => {
          if (ctx.step.phase === 'When') {
            await ctx.capability('seedAuth');
          }
        }),
      ).rejects.toThrow(PhaseBoundaryViolationError);

      // 3. Phase boundary guard: clickByRole() in Then throws PhaseBoundaryViolationError
      await expect(
        phaseWhenSession.run(async (ctx) => {
          if (ctx.step.phase === 'Then') {
            await ctx.clickByRole('button', { name: 'Save' });
          }
        }),
      ).rejects.toThrow(PhaseBoundaryViolationError);

      // 4. Phase boundary guard: expectTextVisible() in Given throws PhaseBoundaryViolationError
      await expect(
        phaseWhenSession.run(async (ctx) => {
          if (ctx.step.phase === 'Given') {
            await ctx.expectTextVisible('Workspace Queue');
          }
        }),
      ).rejects.toThrow(PhaseBoundaryViolationError);

      // 5. Anti-complacency: Then step recording 0 mechanical assertions is automatically downgraded to INCONCLUSIVE
      const complacentRes = await phaseWhenSession.run(async (ctx) => {
        if (ctx.step.phase === 'Given') {
          await ctx.capability('seedAuth');
        } else if (ctx.step.phase === 'When') {
          await ctx.navigate('/queue');
        }
        // Intentionally performs zero mechanical assertions in Then!
      });
      expect(complacentRes.evidence.status).toBe('INCONCLUSIVE');
      expect(complacentRes.evidence.scenarios[0]!.status).toBe('INCONCLUSIVE');
      expect(complacentRes.evidence.scenarios[0]!.steps[2]!.status).toBe('INCONCLUSIVE');
      expect(complacentRes.evidence.scenarios[0]!.steps[3]!.status).toBe('SKIPPED');

      // 6. Mid-run .feature tampering throws BrowserVerificationIntegrityError
      await expect(
        phaseWhenSession.run(async (ctx) => {
          if (ctx.step.phase === 'When') {
            writeFileSync(featureAbs, `${featureText}\n# tampered mid-run\n`, 'utf8');
          }
        }),
      ).rejects.toThrow(BrowserVerificationIntegrityError);
      writeFileSync(featureAbs, featureText, 'utf8');

      // 7. Full happy-path PASS evidence generation with mechanical assertions, PNG screenshots, ARIA snapshot, axe, and redacted headers
      const passSession = createBrowserVerificationSession({
        spec,
        mode: 'portal-browser',
        portal: 'ops-portal',
        baseUrl: 'http://127.0.0.1:4173',
        workspaceRoot: ws,
        outputDir: outDir,
        capabilities: {
          seedAuth: () => ({ ok: true }),
        },
        driverFactory: createStubDriverFactory({
          visibleTexts: new Set(['Workspace Queue']),
          roleItems: {
            heading: ['Workspace Queue'],
            listitem: ['REC-1', 'REC-2'],
          },
          httpResponses: [
            {
              method: 'GET',
              url: 'http://127.0.0.1:4173/api/records',
              status: 200,
              requestHeaders: {
                cookie: 'bff_session=live_secret',
                'x-csrf-token': 'csrf_live_secret',
              },
              responseHeaders: {
                'content-type': 'application/json',
              },
            },
          ],
        }),
      });

      const passRes = await passSession.run(async (ctx) => {
        if (ctx.step.text === 'the operator is authenticated') {
          await ctx.capability('seedAuth');
        } else if (ctx.step.text === 'the operator opens the queue page') {
          await ctx.navigate('/queue');
        } else if (ctx.step.text === 'the heading "Workspace Queue" is visible') {
          await ctx.expectPathname('/queue');
          await ctx.expectVisibleByRole('heading', { name: 'Workspace Queue' });
          await ctx.expectTextVisible('Workspace Queue');
        } else if (ctx.step.text === '2 queue rows are listed in order') {
          await ctx.expectElementCount('listitem', 2);
          await ctx.expectOrderedTexts('listitem', ['REC-1', 'REC-2']);
          await ctx.expectAxeClean();
        }
      });

      expect(passRes.evidence.status).toBe('PASS');
      expect(passRes.evidence.feature_file).toBe(featureRel);
      expect(passRes.evidence.feature_sha256).toBe(spec.sha256);
      expect(existsSync(passRes.evidencePath)).toBe(true);
      expect(existsSync(passRes.reportPath)).toBe(true);

      const scenEv = passRes.evidence.scenarios[0]!;
      expect(scenEv.status).toBe('PASS');
      expect(scenEv.axe.ran).toBe(true);
      expect(scenEv.axe.serious_or_critical_violations).toBe(0);
      expect(scenEv.network_trace[0]!.request_headers.cookie).toBe('[REDACTED]');
      expect(scenEv.network_trace[0]!.request_headers['x-csrf-token']).toBe('[REDACTED]');
      expect(scenEv.steps[2]!.assertions).toHaveLength(3);
      expect(scenEv.steps[2]!.screenshots).toHaveLength(1);
      expect(existsSync(join(outDir, scenEv.steps[2]!.screenshots[0]!))).toBe(true);
      expect(scenEv.steps[2]!.aria_snapshot).toContain('Workspace Queue');

      // 8. Runtime console.error or HTTP >=500 degrades scenario from PASS to FAIL
      const runtimeErrSession = createBrowserVerificationSession({
        spec,
        mode: 'portal-browser',
        portal: 'ops-portal',
        baseUrl: 'http://127.0.0.1:4173',
        workspaceRoot: ws,
        outputDir: outDir,
        capabilities: { seedAuth: () => ({ ok: true }) },
        driverFactory: createStubDriverFactory({
          visibleTexts: new Set(['Workspace Queue']),
          roleItems: { heading: ['Workspace Queue'], listitem: ['REC-1', 'REC-2'] },
          consoleErrors: ['Unhandled runtime error'],
          httpResponses: [{ method: 'GET', url: 'http://127.0.0.1:4173/api/records', status: 503 }],
        }),
      });

      const runtimeErrRes = await runtimeErrSession.run(async (ctx) => {
        if (ctx.step.phase === 'Given') {
          await ctx.capability('seedAuth');
        } else if (ctx.step.phase === 'When') {
          await ctx.navigate('/queue');
        } else if (ctx.step.text.includes('heading')) {
          await ctx.expectTextVisible('Workspace Queue');
        } else {
          await ctx.expectElementCount('listitem', 2);
        }
      });
      expect(runtimeErrRes.evidence.status).toBe('FAIL');
      expect(runtimeErrRes.evidence.scenarios[0]!.status).toBe('FAIL');
    } finally {
      rmSync(ws, { recursive: true, force: true });
    }
  });
});
