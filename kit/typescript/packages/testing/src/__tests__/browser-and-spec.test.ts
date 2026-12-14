import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

import { describe, expect, it } from 'vitest';

import * as RootTestingExports from '../index.js';
import { assertPureGherkinHttpProse } from '../gherkin-spec.js';
import {
  BrowserVerificationIntegrityError,
  PhaseBoundaryViolationError,
  computeTreeSha256,
  createBrowserVerificationSession,
  redactHarJson,
  redactHeadersMap,
  redactSensitiveText,
  redactSensitiveUrl,
  resolveChromiumExecutablePath,
  type BrowserDriverFactory,
  type BrowserScenarioDriver,
  type BrowserScenarioTelemetry,
  type EvidenceAxeRecord,
} from '../browser.js';
import {
  ContractAntiDriftError,
  createContractTestServer,
  isVerifiedGherkinFeature,
  isVerifiedGherkinFeatureSpec,
  loadContractSampleCatalog,
  loadFeatureSpec,
  parseFeatureSource,
  sha256Hex,
  withContractTest,
  type ContractTestServer,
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
  readonly failedRequests?: ReadonlyArray<string>;
  readonly danglingRequests?: ReadonlyArray<string>;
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
        async reload(): Promise<void> {
          mutableTexts.add('reloaded:true');
        },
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
                ? Array.from({ length: serious }, (_, i) => ({
                    id: `color-contrast-${String(i + 1)}`,
                    impact: 'serious',
                    description: 'Insufficient contrast ratio',
                    nodes: 1,
                  }))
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
            url: redactSensitiveUrl(r.url),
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
              url: redactSensitiveUrl(r.url),
              status: r.status,
            }));

          return {
            consoleErrors: (config.consoleErrors ?? []).map(redactSensitiveText),
            pageErrors: (config.pageErrors ?? []).map(redactSensitiveText),
            unexpectedHttpStatuses,
            failedRequests: [...(config.failedRequests ?? [])],
            danglingRequests: [...(config.danglingRequests ?? [])],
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

describe('@kit/testing subpath isolation, loadFeatureSpec, withContractTest, and discriminating browser session guards', () => {
  it('L7.1: keeps playwright-core browser exports strictly out of root @kit/testing jsdom barrel', () => {
    expect('createBrowserVerificationSession' in RootTestingExports).toBe(false);
    expect('createPlaywrightChromiumDriverFactory' in RootTestingExports).toBe(false);
    expect('resolveChromiumExecutablePath' in RootTestingExports).toBe(false);
  });

  it('M2 + M3 + loadFeatureSpec: accepts Feature/Rule description lines starting with lowercase "and ...", rejects cross-Rule duplicate titles, and seals on-disk SHA-256', () => {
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
        '  As a workspace operator',
        '  and as a shift supervisor reviewing pending tasks',
        '',
        '  Background:',
        '    Given the operator session is active',
        '    And the queue contains seeded records',
        '',
        '  Rule: Filtering records',
        '    Active filters display only matching records',
        '    and archived items stay out of view.',
        '',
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

      // Cross-Rule duplicate scenario title is rejected globally per .feature file (M2.a)
      expect(() =>
        parseFeatureSource(
          [
            'Feature: Cross-rule duplicate',
            '  Rule: First',
            '    Scenario: Shared title',
            '      Given step one',
            '      Then outcome one',
            '  Rule: Second',
            '    Scenario: Shared title',
            '      Given step two',
            '      Then outcome two',
          ].join('\n'),
          'dup-rules.feature',
        ),
      ).toThrow(/Duplicate Scenario title "Shared title"/i);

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

        await expect(
          withContractTest(server, 'unused sample', async () => {
            server.useSample({
              method: 'get',
              path: 'http://localhost/api/records',
              sample: 'http/records-list.json',
            });
          }),
        ).rejects.toThrow(ContractAntiDriftError);

        await expect(
          withContractTest(server, 'primary failure preserved', async () => {
            throw new Error('custom UI assertion failure');
          }),
        ).rejects.toThrow('custom UI assertion failure');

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

  it('L1 + M2.b: computeTreeSha256 skips artifact dirs without sibling package.json and redaction scrubs full-line multi-cookie headers and HAR query strings', () => {
    const ws = createTempWorkspace('kit-tree-sha-');
    try {
      mkdirSync(join(ws, 'web', 'nested-no-pkg', 'dist'), { recursive: true });
      writeFileSync(join(ws, 'web', 'nested-no-pkg', 'dist', 'bundle.js'), 'ignored', 'utf8');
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

      // Full-line & mid-line multi-cookie + URL query-param redaction (L1)
      const leakedText = [
        'Token eyJhbGciOiJFZERTQSJ9.eyJzdWIiOiJvcC0xIn0.c2lnbmF0dXJlX2J5dGVz',
        'Cookie: theme=dark; bff_session=second_cookie_secret',
        'Midline dump -> Set-Cookie: locale=en; __Host-sess=midline_secret; HttpOnly',
        '- X-CSRF-Token: secret_csrf_456',
        'Authorization: Bearer top_secret_jwt',
        'Callback https://localhost/cb?code=oauth_code_999&state=oauth_state_888&view=full',
      ].join('\n');
      const scrubbed = redactSensitiveText(leakedText);
      expect(scrubbed).not.toContain('eyJhbGci');
      expect(scrubbed).not.toContain('second_cookie_secret');
      expect(scrubbed).not.toContain('midline_secret');
      expect(scrubbed).not.toContain('secret_csrf_456');
      expect(scrubbed).not.toContain('top_secret_jwt');
      expect(scrubbed).not.toContain('oauth_code_999');
      expect(scrubbed).not.toContain('oauth_state_888');
      expect(scrubbed).toContain('view=full');
      expect(redactSensitiveText(scrubbed)).toBe(scrubbed);
      const scrubbedUrl = redactSensitiveUrl('https://localhost/cb?token=raw_tok&ok=1');
      expect(scrubbedUrl).toBe('https://localhost/cb?token=[REDACTED]&ok=1');
      expect(redactSensitiveUrl(scrubbedUrl)).toBe(scrubbedUrl);

      const scrubbedHeaders = redactHeadersMap({
        Cookie: 'theme=dark; bff_session=abc',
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
                url: 'http://127.0.0.1:4173/auth/cb?code=raw_code&state=raw_state&ok=1',
                queryString: [
                  { name: 'code', value: 'raw_code' },
                  { name: 'state', value: 'raw_state' },
                  { name: 'ok', value: '1' },
                ],
                headers: [
                  { name: 'Cookie', value: 'theme=dark; raw-cookie=1' },
                  { name: 'X-CSRF-Token', value: 'raw-csrf' },
                ],
                cookies: [{ name: 'bff_session', value: 'raw-cookie' }],
              },
              response: {
                redirectURL: 'http://127.0.0.1:4173/?token=raw_redir_tok',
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
              url: string;
              queryString: Array<{ name: string; value: string }>;
              headers: Array<{ value: string }>;
              cookies: Array<{ value: string }>;
            };
            response: {
              redirectURL: string;
              headers: Array<{ value: string }>;
              cookies: Array<{ value: string }>;
            };
          }>;
        };
      };
      const entry = scrubbedHar.log.entries[0]!;
      expect(entry.request.url).toBe(
        'http://127.0.0.1:4173/auth/cb?code=[REDACTED]&state=[REDACTED]&ok=1',
      );
      expect(entry.request.queryString).toEqual([
        { name: 'code', value: '[REDACTED]' },
        { name: 'state', value: '[REDACTED]' },
        { name: 'ok', value: '1' },
      ]);
      expect(entry.response.redirectURL).toBe('http://127.0.0.1:4173/?token=[REDACTED]');
      expect(entry.request.headers.every((h) => h.value === '[REDACTED]')).toBe(true);
      expect(entry.request.cookies[0]!.value).toBe('[REDACTED]');
      expect(entry.response.headers[0]!.value).toBe('[REDACTED]');
      expect(entry.response.cookies[0]!.value).toBe('[REDACTED]');

      const fakeBin = join(ws, 'fake-chromium-bin');
      writeFileSync(fakeBin, '#!/bin/sh\n', 'utf8');
      expect(resolveChromiumExecutablePath(fakeBin)).toBe(fakeBin);
    } finally {
      rmSync(ws, { recursive: true, force: true });
    }
  });

  it('M4 + M1: discriminates failed assertions, expectHidden failure, isolated post-checks (5xx / console.error / pageerror / axe / failedRequests / danglingRequests), feature hash mismatch, portal requirement, and Then reload()', async () => {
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

      // M4(e): portal slug is mandatory in portal-browser mode, optional in cross-actor-journey
      expect(() =>
        createBrowserVerificationSession({
          spec,
          mode: 'portal-browser',
          baseUrl: 'http://127.0.0.1:4173',
          workspaceRoot: ws,
          outputDir: outDir,
        }),
      ).toThrow(/requires a non-empty "portal" slug/i);
      expect(() =>
        createBrowserVerificationSession({
          spec,
          mode: 'portal-browser',
          portal: '   ',
          baseUrl: 'http://127.0.0.1:4173',
          workspaceRoot: ws,
          outputDir: outDir,
        }),
      ).toThrow(/requires a non-empty "portal" slug/i);
      expect(() =>
        createBrowserVerificationSession({
          spec,
          mode: 'cross-actor-journey',
          baseUrl: 'http://127.0.0.1:4173',
          workspaceRoot: ws,
          outputDir: outDir,
        }),
      ).not.toThrow();

      // Rejects forged unsealed spec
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

      const fastBaseOpts = {
        spec,
        mode: 'portal-browser' as const,
        portal: 'ops-portal',
        baseUrl: 'http://127.0.0.1:4173',
        workspaceRoot: ws,
        outputDir: outDir,
        assertionTimeoutMs: 40,
        pollIntervalMs: 10,
        negativeStabilityMs: 25,
        capabilities: { seedAuth: () => ({ ok: true }) },
      };

      // Phase boundary guards: capability() in When, clickByRole() in Then, expectTextVisible() in Given
      const phaseSession = createBrowserVerificationSession({
        ...fastBaseOpts,
        driverFactory: createStubDriverFactory(),
      });
      await expect(
        phaseSession.run(async (ctx) => {
          if (ctx.step.phase === 'When') {
            await ctx.capability('seedAuth');
          }
        }),
      ).rejects.toThrow(PhaseBoundaryViolationError);
      await expect(
        phaseSession.run(async (ctx) => {
          if (ctx.step.phase === 'Given') {
            await ctx.capability('seedAuth');
          } else if (ctx.step.phase === 'When') {
            await ctx.navigate('/queue');
          } else if (ctx.step.phase === 'Then') {
            await ctx.clickByRole('button', { name: 'Save' });
          }
        }),
      ).rejects.toThrow(PhaseBoundaryViolationError);
      await expect(
        phaseSession.run(async (ctx) => {
          if (ctx.step.phase === 'Given') {
            await ctx.expectTextVisible('Workspace Queue');
          }
        }),
      ).rejects.toThrow(PhaseBoundaryViolationError);
      await expect(
        phaseSession.run(async (ctx) => {
          if (ctx.step.phase === 'Given') {
            await ctx.capability('seedAuth');
          } else if (ctx.step.phase === 'When') {
            await ctx.navigate('/queue');
          } else if (ctx.step.phase === 'Then') {
            ctx.allowHttpStatus(403);
          }
        }),
      ).rejects.toThrow(PhaseBoundaryViolationError);
      await expect(
        phaseSession.run(async (ctx) => {
          if (ctx.step.phase === 'Given') {
            await ctx.capability('seedAuth');
          } else if (ctx.step.phase === 'When') {
            await ctx.navigate('/queue');
          } else if (ctx.step.phase === 'Then') {
            await ctx.reload();
          }
        }),
      ).rejects.toThrow(PhaseBoundaryViolationError);
      await expect(
        phaseSession.run(async (ctx) => {
          if (ctx.step.phase === 'Given') {
            await ctx.capability('seedAuth');
          } else if (ctx.step.phase === 'When') {
            await ctx.navigate('/queue');
          } else if (ctx.step.phase === 'Then') {
            await ctx.setColorScheme('dark');
          }
        }),
      ).rejects.toThrow(PhaseBoundaryViolationError);

      // M5.2: allowHttpStatus(>= 500) is strictly rejected (5xx can never be allowlisted to PASS),
      // while allowHttpStatus(403) / allowRequestFailure(...) record auditable entries in step.actions
      // without satisfying When-phase UI-interaction requirement on their own
      await expect(
        phaseSession.run(async (ctx) => {
          if (ctx.step.phase === 'Given') {
            ctx.allowHttpStatus(500);
          }
        }),
      ).rejects.toThrow(BrowserVerificationIntegrityError);
      await expect(
        phaseSession.run(async (ctx) => {
          if (ctx.step.phase === 'Given') {
            ctx.allowHttpStatus(503, '/api/down');
          }
        }),
      ).rejects.toThrow(BrowserVerificationIntegrityError);

      const allowOnlyInWhenRes = await phaseSession.run(async (ctx) => {
        if (ctx.step.phase === 'Given') {
          ctx.allowHttpStatus(403, '/api/restricted?token=secret_q');
          ctx.allowRequestFailure('/api/offline?code=secret_c');
          await ctx.capability('seedAuth');
        } else if (ctx.step.phase === 'When') {
          ctx.allowHttpStatus(403);
        }
      });
      expect(allowOnlyInWhenRes.evidence.status).toBe('INCONCLUSIVE');
      expect(allowOnlyInWhenRes.evidence.scenarios[0]!.steps[0]!.actions).toEqual([
        "allowHttpStatus(403, '/api/restricted?token=[REDACTED]')",
        "allowRequestFailure('/api/offline?code=[REDACTED]')",
        'capability:seedAuth',
      ]);
      expect(allowOnlyInWhenRes.evidence.scenarios[0]!.steps[1]!.actions).toEqual([
        'allowHttpStatus(403)',
      ]);
      expect(allowOnlyInWhenRes.evidence.scenarios[0]!.steps[1]!.status).toBe('INCONCLUSIVE');

      // M4(a): Failing assertion records passed: false, marks step FAIL, skips subsequent step, and fails scenario
      const failAssertSession = createBrowserVerificationSession({
        ...fastBaseOpts,
        driverFactory: createStubDriverFactory({
          visibleTexts: new Set(['Workspace Queue']),
          roleItems: { listitem: ['REC-1'] },
        }),
      });
      const failAssertRes = await failAssertSession.run(async (ctx) => {
        if (ctx.step.phase === 'Given') {
          await ctx.capability('seedAuth');
        } else if (ctx.step.phase === 'When') {
          await ctx.navigate('/queue');
        } else if (ctx.step.text.includes('heading')) {
          await ctx.expectElementCount('listitem', 5);
        } else {
          await ctx.expectElementCount('listitem', 1);
        }
      });
      expect(failAssertRes.evidence.status).toBe('FAIL');
      expect(failAssertRes.evidence.scenarios[0]!.steps[2]!.status).toBe('FAIL');
      expect(failAssertRes.evidence.scenarios[0]!.steps[2]!.assertions[0]).toEqual({
        kind: 'expectElementCount',
        expected: { role: 'listitem', name: null, exact: false, count: 5 },
        observed: 1,
        passed: false,
      });
      expect(failAssertRes.evidence.scenarios[0]!.steps[3]!.status).toBe('SKIPPED');

      // M4(b): expectHidden fails when target text IS visible
      const failHiddenRes = await failAssertSession.run(async (ctx) => {
        if (ctx.step.phase === 'Given') {
          await ctx.capability('seedAuth');
        } else if (ctx.step.phase === 'When') {
          await ctx.navigate('/queue');
        } else if (ctx.step.text.includes('heading')) {
          await ctx.expectHidden('Workspace Queue');
        }
      });
      expect(failHiddenRes.evidence.status).toBe('FAIL');
      expect(failHiddenRes.evidence.scenarios[0]!.steps[2]!.status).toBe('FAIL');
      expect(failHiddenRes.evidence.scenarios[0]!.steps[2]!.assertions[0]!.kind).toBe(
        'expectHidden',
      );
      expect(failHiddenRes.evidence.scenarios[0]!.steps[2]!.assertions[0]!.passed).toBe(false);

      // Anti-complacency: 0 assertions on Then -> INCONCLUSIVE
      const complacentRes = await phaseSession.run(async (ctx) => {
        if (ctx.step.phase === 'Given') {
          await ctx.capability('seedAuth');
        } else if (ctx.step.phase === 'When') {
          await ctx.navigate('/queue');
        }
      });
      expect(complacentRes.evidence.status).toBe('INCONCLUSIVE');
      expect(complacentRes.evidence.scenarios[0]!.steps[2]!.status).toBe('INCONCLUSIVE');
      expect(complacentRes.evidence.scenarios[0]!.steps[3]!.status).toBe('SKIPPED');

      // M4(d): Pre-run AND mid-run .feature tampering each throw BrowserVerificationIntegrityError
      writeFileSync(featureAbs, `${featureText}\n# tampered pre-run\n`, 'utf8');
      await expect(phaseSession.run(async () => {})).rejects.toThrow(
        BrowserVerificationIntegrityError,
      );
      writeFileSync(featureAbs, featureText, 'utf8');

      await expect(
        phaseSession.run(async (ctx) => {
          if (ctx.step.phase === 'Given') {
            await ctx.capability('seedAuth');
          } else if (ctx.step.phase === 'When') {
            writeFileSync(featureAbs, `${featureText}\n# tampered mid-run\n`, 'utf8');
            await ctx.navigate('/queue');
          }
        }),
      ).rejects.toThrow(BrowserVerificationIntegrityError);
      writeFileSync(featureAbs, featureText, 'utf8');

      // Happy-path PASS with reload() in When and strictly observational Then (zero actions in Then)
      const runCleanSteps = async (ctx: Parameters<Parameters<typeof phaseSession.run>[0]>[0]) => {
        if (ctx.step.text === 'the operator is authenticated') {
          await ctx.capability('seedAuth');
        } else if (ctx.step.text === 'the operator opens the queue page') {
          await ctx.navigate('/queue');
          await ctx.reload();
        } else if (ctx.step.text === 'the heading "Workspace Queue" is visible') {
          await ctx.expectPathname('/queue');
          await ctx.expectVisibleByRole('heading', { name: 'Workspace Queue' });
          await ctx.expectTextVisible('reloaded:true');
        } else if (ctx.step.text === '2 queue rows are listed in order') {
          await ctx.expectElementCount('listitem', 2);
          await ctx.expectOrderedTexts('listitem', ['REC-1', 'REC-2'], {
            name: /REC/,
            exact: false,
          });
          await ctx.expectInputValueByLabel('Filter query', 'REC-1', { exact: true });
        }
      };

      const passSession = createBrowserVerificationSession({
        ...fastBaseOpts,
        driverFactory: createStubDriverFactory({
          visibleTexts: new Set(['Workspace Queue']),
          roleItems: {
            heading: ['Workspace Queue'],
            listitem: ['REC-1', 'REC-2'],
          },
          inputValues: {
            'Filter query': 'REC-1',
          },
          httpResponses: [
            {
              method: 'GET',
              url: 'http://127.0.0.1:4173/api/records?token=raw_secret',
              status: 200,
              requestHeaders: {
                cookie: 'theme=dark; bff_session=live_secret',
                'x-csrf-token': 'csrf_live_secret',
              },
              responseHeaders: {
                'content-type': 'application/json',
              },
            },
          ],
        }),
      });
      const passRes = await passSession.run(runCleanSteps);
      expect(passRes.evidence.status).toBe('PASS');
      expect(existsSync(passRes.evidencePath)).toBe(true);
      expect(existsSync(passRes.reportPath)).toBe(true);
      expect(passRes.evidence.scenarios[0]!.network_trace[0]!.url).toBe(
        'http://127.0.0.1:4173/api/records?token=[REDACTED]',
      );
      expect(passRes.evidence.scenarios[0]!.steps[1]!.actions).toContain('reload()');
      expect(passRes.evidence.scenarios[0]!.steps[2]!.actions).toEqual([]);
      expect(passRes.evidence.scenarios[0]!.steps[3]!.assertions[1]).toMatchObject({
        kind: 'expectOrderedTexts',
        expected: {
          role: 'listitem',
          name: '/REC/',
          exact: false,
          texts: ['REC-1', 'REC-2'],
        },
        observed: ['REC-1', 'REC-2'],
        passed: true,
      });
      expect(passRes.evidence.scenarios[0]!.steps[3]!.assertions[2]).toMatchObject({
        kind: 'expectInputValueByLabel',
        expected: {
          label: 'Filter query',
          exact: true,
          value: 'REC-1',
        },
        observed: 'REC-1',
        passed: true,
      });

      // LC + L2 + L-K2: HTTP status prose leak parity in gherkin-spec.ts (loadFeatureSpec)
      expect(() =>
        assertPureGherkinHttpProse(
          'Feature: F\n  Scenario: S\n    Then the server responds with 422 because the amount is invalid\n',
          'probe.feature',
        ),
      ).toThrow(/responds with 422/i);
      expect(() =>
        assertPureGherkinHttpProse(
          'Feature: F\n  Scenario: S\n    Then the gateway returns 503 with an outage banner\n',
          'probe.feature',
        ),
      ).toThrow(/returns 503/i);
      expect(() =>
        assertPureGherkinHttpProse(
          'Feature: F\n  Scenario: S\n    Then error 422 with a message appears\n',
          'probe.feature',
        ),
      ).toThrow(/error 422/i);
      expect(() =>
        assertPureGherkinHttpProse(
          'Feature: F\n  Scenario: S\n    Then the server says 503\n',
          'probe.feature',
        ),
      ).toThrow(/says 503/i);
      expect(() =>
        assertPureGherkinHttpProse(
          'Feature: F\n  Scenario: S\n    Then service unavailable 503 appears\n',
          'probe.feature',
        ),
      ).toThrow(/service unavailable 503/i);
      for (const conj of ['Then', 'And', 'But', 'When', 'that', 'if']) {
        expect(() =>
          assertPureGherkinHttpProse(
            `Feature: F\n  Scenario: S\n    Then the form checks ${conj} 422 is returned\n`,
            'probe.feature',
          ),
        ).toThrow(/422 is returned/i);
        expect(() =>
          assertPureGherkinHttpProse(
            `Feature: F\n  Scenario: S\n    ${conj === 'that' || conj === 'if' ? 'Then ' + conj : conj} 503 is returned\n`,
            'probe.feature',
          ),
        ).toThrow(/503 is returned/i);
      }
      expect(() =>
        assertPureGherkinHttpProse(
          'Feature: F\n  Scenario: S\n    When the requester returns 300 with a receipt\n    And the line fails 500 to 550 grams tolerance\n    And the coordinator answers 500 to the supplier\n    Then the directory search returns 200 records\n',
          'probe.feature',
        ),
      ).not.toThrow();

      // LB: Discriminating negativeStabilityMs anti-mutant tests for expectHidden AND expectElementCount(..., 0)
      // (kills mutant negativeStabilityMs = 0: element is absent on initial poll and appears 35ms later!)
      let hiddenAppearAt = 0;
      const delayedAppearHiddenFactory: BrowserDriverFactory = {
        async createScenarioDriver() {
          const base = await createStubDriverFactory({
            visibleTexts: new Set(['Workspace Queue']),
            roleItems: { heading: ['Workspace Queue'] },
          }).createScenarioDriver({
            baseUrl: 'http://127.0.0.1:4173',
            scenarioTitle: 'S',
            scenarioIndex: 0,
            outputDir: outDir,
            recordHar: false,
          });
          return {
            ...base,
            async observeText(txt) {
              const str = String(txt);
              if (str === 'Delayed Alert') {
                const visible = Date.now() >= hiddenAppearAt;
                return { visible, count: visible ? 1 : 0 };
              }
              return base.observeText(txt);
            },
            async observeByRole(role, qOpts) {
              if (role === 'listitem') {
                const appeared = Date.now() >= hiddenAppearAt;
                return {
                  visible: appeared,
                  count: appeared ? 1 : 0,
                  texts: appeared ? ['LATE-ROW'] : [],
                };
              }
              return base.observeByRole(role, qOpts);
            },
          };
        },
        async dispose() {},
      };

      const negStabilitySession = createBrowserVerificationSession({
        ...fastBaseOpts,
        pollIntervalMs: 15,
        negativeStabilityMs: 90,
        driverFactory: delayedAppearHiddenFactory,
      });

      const delayedHiddenRes = await negStabilitySession.run(async (ctx) => {
        if (ctx.step.phase === 'Given') {
          await ctx.capability('seedAuth');
        } else if (ctx.step.phase === 'When') {
          hiddenAppearAt = Date.now() + 35;
          await ctx.navigate('/queue');
        } else if (ctx.step.text.includes('heading')) {
          await ctx.expectHidden('Delayed Alert');
        }
      });
      expect(delayedHiddenRes.evidence.status).toBe('FAIL');
      expect(delayedHiddenRes.evidence.scenarios[0]!.steps[2]!.assertions[0]).toEqual({
        kind: 'expectHidden',
        expected: { text: 'Delayed Alert', visible: false },
        observed: { visible: true, count: 1 },
        passed: false,
      });

      const delayedZeroCountRes = await negStabilitySession.run(async (ctx) => {
        if (ctx.step.phase === 'Given') {
          await ctx.capability('seedAuth');
        } else if (ctx.step.phase === 'When') {
          hiddenAppearAt = Date.now() + 35;
          await ctx.navigate('/queue');
        } else if (ctx.step.text.includes('heading')) {
          await ctx.expectElementCount('listitem', 0);
        }
      });
      expect(delayedZeroCountRes.evidence.status).toBe('FAIL');
      expect(delayedZeroCountRes.evidence.scenarios[0]!.steps[2]!.assertions[0]).toEqual({
        kind: 'expectElementCount',
        expected: { role: 'listitem', name: null, exact: false, count: 0 },
        observed: 1,
        passed: false,
      });

      const namedCountRes = await failAssertSession.run(async (ctx) => {
        if (ctx.step.phase === 'Given') {
          await ctx.capability('seedAuth');
        } else if (ctx.step.phase === 'When') {
          await ctx.navigate('/queue');
        } else if (ctx.step.text.includes('heading')) {
          await ctx.expectElementCount('listitem', 2, { name: 'REC-1', exact: true });
        }
      });
      expect(namedCountRes.evidence.status).toBe('FAIL');
      expect(namedCountRes.evidence.scenarios[0]!.steps[2]!.assertions[0]).toEqual({
        kind: 'expectElementCount',
        expected: { role: 'listitem', name: 'REC-1', exact: true, count: 2 },
        observed: 1,
        passed: false,
      });

      // M4(c): Each post-scenario health check fails INDEPENDENTLY (killing || -> && mutants!)
      const healthyDom = {
        visibleTexts: new Set(['Workspace Queue']),
        roleItems: { heading: ['Workspace Queue'], listitem: ['REC-1', 'REC-2'] },
      };

      for (const [caseName, extraDriverCfg] of [
        [
          'only HTTP 503',
          {
            httpResponses: [
              { method: 'GET', url: 'http://127.0.0.1:4173/api/records', status: 503 },
            ],
          },
        ],
        ['only console.error', { consoleErrors: ['Unhandled React error'] }],
        ['only pageerror', { pageErrors: ['ReferenceError: x is not defined'] }],
        ['only axe serious violation', { axeSeriousViolations: 1 }],
        ['only failedRequest', { failedRequests: ['POST http://127.0.0.1:4173/api/x (ERR_FAILED)'] }],
        ['only danglingRequest', { danglingRequests: ['POST http://127.0.0.1:4173/api/slow'] }],
      ] as const) {
        const isolatedSession = createBrowserVerificationSession({
          ...fastBaseOpts,
          driverFactory: createStubDriverFactory({
            ...healthyDom,
            ...extraDriverCfg,
          }),
        });
        const isolatedRes = await isolatedSession.run(runCleanSteps);
        expect(isolatedRes.evidence.status, `expected FAIL for ${caseName}`).toBe('FAIL');
        expect(isolatedRes.evidence.scenarios[0]!.status, `expected scenario FAIL for ${caseName}`).toBe(
          'FAIL',
        );
      }
    } finally {
      rmSync(ws, { recursive: true, force: true });
    }
  });

  it('L2: assertPureGherkinHttpProse rejects answers 422, fails with 409, and a 422 refusal while permitting business quantities', () => {
    const ws = createTempWorkspace('kit-http-prose-parity-');
    try {
      const fPath = join(
        ws,
        'web',
        'apps',
        'ops-portal',
        'src',
        'features',
        'queue',
        'prose.feature',
      );
      mkdirSync(join(ws, 'web', 'apps', 'ops-portal', 'src', 'features', 'queue'), {
        recursive: true,
      });

      for (const badLine of [
        'Then the workspace answers 422 for the invalid entry',
        'Then the operation fails with 409 due to a duplicate key',
        'Then the form displays a 422 refusal to the operator',
        'Then the form displays a 409 rejection banner',
        'Then the service rejects it with 422',
        'Then the operator receives 422',
        'Then the visitor gets 404',
        'Then the dialog reports 400 Bad Request',
        'Then the gate reports 401 Unauthorized and 403 Forbidden',
        'Then the lookup reports 404 Not Found or 409 Conflict',
        'Then validation reports 422 Unprocessable',
        'Then outage reports 503 Service Unavailable or 500 Internal Server Error',
        'Then the request is refused with 403',
        'Then the request is refused with a 422',
        'Then the service refuses it with 422',
        'Then the service refuses it with a 409',
        'Then the duplicate entry refused 409',
        'Then the gateway replies 503',
        'Then the upstream replied with 404',
        'Then an error 422 banner appears',
        'Then the response code is 404',
        'Then the status code is 422',
      ]) {
        writeFileSync(
          fPath,
          [
            '# Design: UC-101',
            'Feature: Prose parity',
            '  Scenario: Leak check',
            '    Given open',
            `    ${badLine}`,
            '',
          ].join('\n'),
          'utf8',
        );
        expect(() => loadFeatureSpec(fPath), `expected rejection for: ${badLine}`).toThrow(
          ContractAntiDriftError,
        );
      }

      // Business quantities and generic count nouns such as "200 items", "300 entries", "404 grams", "500 errors", and "401 codes" MUST pass without false positives
      writeFileSync(
        fPath,
        [
          '# Design: UC-101',
          'Feature: Pure business quantities',
          '  Scenario: Large batch counts',
          '    Given the warehouse holds 200 items and 300 entries',
          '    And the legacy import summary lists 500 errors across 401 codes',
          '    And the reward balance credits 500 loyalty points to the member',
          '    And the voucher code is 412 for the seasonal promotion',
          '    And the transfer is refused with 400 damaged items',
          '    And the operator reports error 404 crates missing',
          '    And the supervisor refuses the substitution with 409 reasons',
          '    When the operator weighs 404 grams into a 500 gram container',
          '    Then the batch returns 200 items to the active shelf',
          '',
        ].join('\n'),
        'utf8',
      );
      const validSpec = loadFeatureSpec(fPath);
      expect(validSpec.feature.scenarios).toHaveLength(1);
    } finally {
      rmSync(ws, { recursive: true, force: true });
    }
  });

  it('T5 boundary redaction: redacts JWTs and sensitive headers after real/escaped newlines, without word boundaries, and across HAR payloads', () => {
    const sampleJwt =
      'eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3OCJ9.signature12345';

    expect(redactSensitiveText(`- text:\n${sampleJwt}`)).toBe('- text:\n[REDACTED]');
    expect(redactSensitiveText(`- text:\\n${sampleJwt}`)).toBe('- text:\\n[REDACTED]');
    expect(redactSensitiveText(`prefix_${sampleJwt} suffix`)).toBe('prefix_[REDACTED] suffix');
    expect(
      redactSensitiveText(
        `escaped:\\u0065yJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3OCJ9.signature12345 pct:%65yJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3OCJ9.signature12345`,
      ),
    ).toBe('escaped:[REDACTED] pct:[REDACTED]');
    expect(
      redactSensitiveText(
        'http://127.0.0.1:4173/cb?session_state=raw_oidc_session&state=raw_state',
      ),
    ).toBe('http://127.0.0.1:4173/cb?session_state=[REDACTED]&state=[REDACTED]');
    expect(
      redactSensitiveText('{"authenticated":true,"csrf_token":"raw_csrf_tok","csrf":"raw_csrf2"}'),
    ).toBe('{"authenticated":true,"csrf_token":"[REDACTED]","csrf":"[REDACTED]"}');
    expect(
      redactSensitiveText(
        'token=raw_form_tok&csrf_token=raw_form_csrf\ncode=raw_form_code&state=raw_form_state',
      ),
    ).toBe('token=[REDACTED]&csrf_token=[REDACTED]\ncode=[REDACTED]&state=[REDACTED]');
    expect(redactSensitiveText('{"x":"session=raw_quoted_sess","y":"code=raw_qcode&state=raw_qstate"}')).toBe(
      '{"x":"session=[REDACTED]","y":"code=[REDACTED]&state=[REDACTED]"}',
    );
    const rawMultipart = [
      '------FormBoundary99',
      'Content-Disposition: form-data; name="csrf_token"',
      '',
      'raw_multipart_csrf_secret',
      '------FormBoundary99',
      'Content-Disposition: form-data; name="title"',
      '',
      'Safe public title',
      '------FormBoundary99',
      'Content-Disposition: form-data; name="password"',
      'Content-Type: text/plain; charset=utf-8',
      '',
      'raw_multipart_pw_secret',
      '------FormBoundary99--',
    ].join('\r\n');
    const scrubbedMultipart = redactSensitiveText(rawMultipart);
    expect(scrubbedMultipart).not.toContain('raw_multipart_csrf_secret');
    expect(scrubbedMultipart).not.toContain('raw_multipart_pw_secret');
    expect(scrubbedMultipart).toContain('Safe public title');
    expect(redactSensitiveText(scrubbedMultipart)).toBe(scrubbedMultipart);

    expect(
      redactSensitiveText(
        'trace:\nCookie: bff_session=rawsecret123\nSet-Cookie: sid=raw2\nAuthorization: Bearer rawtok\nnext: ok',
      ),
    ).toBe(
      'trace:\nCookie: [REDACTED]\nSet-Cookie: [REDACTED]\nAuthorization: Bearer [REDACTED]\nnext: ok',
    );

    expect(
      redactSensitiveText(
        'trace:\\nCookie: bff_session=rawsecret123\\nSet-Cookie: sid=raw2\\nAuthorization: Bearer rawtok\\nnext: ok',
      ),
    ).toBe(
      'trace:\\nCookie: [REDACTED]\\nSet-Cookie: [REDACTED]\\nAuthorization: Bearer [REDACTED]\\nnext: ok',
    );

    const redactedHar = redactHarJson({
      log: {
        entries: [
          {
            request: {
              url: `http://127.0.0.1:4173/cb?token=url_sec&note=prefix_${sampleJwt}`,
              headers: [
                { name: 'Cookie', value: 'bff_session=cookie_sec' },
                { name: 'X-Debug-Note', value: `line1\n${sampleJwt}` },
              ],
              cookies: [{ name: 'bff_session', value: 'cookie_val_sec' }],
              postData: {
                mimeType: 'application/x-www-form-urlencoded',
                params: [
                  { name: 'csrf_token', value: 'param_csrf_sec' },
                  { name: 'code', value: 'param_code_sec' },
                ],
                text: `token=form_tok_sec&code=form_code_sec&note=\\n${sampleJwt}\\nCookie: bff_session=post_sec`,
              },
            },
            response: {
              headers: [{ name: 'Set-Cookie', value: 'bff_session=resp_sec; HttpOnly' }],
              cookies: [{ name: 'bff_session', value: 'resp_cookie_sec' }],
                content: {
                  mimeType: 'application/json',
                  text: `{"dump":"\\n${sampleJwt}\\nAuthorization: Bearer resp_bearer","embedded":"session=resp_quoted_sess"}`,
                },
              },
            },
            {
              request: {
                url: 'http://127.0.0.1:4173/upload',
                headers: [],
                cookies: [],
                postData: {
                  mimeType: 'multipart/form-data; boundary=----FormBoundary99',
                  text: rawMultipart,
                },
              },
              response: { headers: [], cookies: [] },
            },
          ],
        },
      });
    const serializedHar = JSON.stringify(redactedHar);
    expect(serializedHar).not.toContain('eyJhbGci');
    expect(serializedHar).not.toContain('url_sec');
    expect(serializedHar).not.toContain('cookie_sec');
    expect(serializedHar).not.toContain('cookie_val_sec');
    expect(serializedHar).not.toContain('post_sec');
    expect(serializedHar).not.toContain('param_csrf_sec');
    expect(serializedHar).not.toContain('param_code_sec');
    expect(serializedHar).not.toContain('form_tok_sec');
    expect(serializedHar).not.toContain('form_code_sec');
    expect(serializedHar).not.toContain('resp_sec');
    expect(serializedHar).not.toContain('resp_cookie_sec');
    expect(serializedHar).not.toContain('resp_bearer');
    expect(serializedHar).not.toContain('resp_quoted_sess');
    expect(serializedHar).not.toContain('raw_multipart_csrf_secret');
    expect(serializedHar).not.toContain('raw_multipart_pw_secret');
    expect(serializedHar).toContain('Safe public title');
  });
});
