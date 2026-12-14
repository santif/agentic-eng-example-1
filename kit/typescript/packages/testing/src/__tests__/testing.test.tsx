import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { useState } from 'react';

import { createHttpClient, isProblemError, type StructuredProblem } from '@kit/http';
import { afterAll, afterEach, describe, expect, it } from 'vitest';

import * as TestingPublicApi from '../index.js';
import { executeScenarioWithGuards, parseFeature } from '../gherkin.js';
import {
  ContractAntiDriftError,
  createContractTestServer,
  defineFeature,
  describeFeature,
  expectNoAxeViolations,
  getLastSimulatedScroll,
  isVerifiedGherkinFeature,
  isVerifiedGherkinScenario,
  loadContractSampleCatalog,
  loadFeature,
  renderWithDesignSystem,
  screen,
  setSimulatedColorScheme,
  setSimulatedReducedMotion,
  userEvent,
  type ContractSampleCatalog,
  type ContractTestServer,
  type ParsedGherkinFeature,
  type ParsedGherkinScenario,
  type StepExecutionExtras,
} from '../index.js';

interface EntryItem {
  readonly id: string;
  readonly title: string;
  readonly status: string;
}

function writeJson(filePath: string, data: unknown): void {
  writeFileSync(filePath, `${JSON.stringify(data, null, 2)}\n`, 'utf8');
}

function createSyntheticContractsDir(prefix = 'kit-contracts-'): string {
  const dir = mkdtempSync(join(tmpdir(), prefix));
  mkdirSync(join(dir, 'http'), { recursive: true });
  mkdirSync(join(dir, 'events'), { recursive: true });
  mkdirSync(join(dir, 'samples', 'http'), { recursive: true });
  mkdirSync(join(dir, 'samples', 'events'), { recursive: true });

  writeFileSync(
    join(dir, 'http', 'entries.openapi.yaml'),
    'openapi: "3.1.0"\ninfo:\n  title: Entries API\n  version: "1.0.0"\npaths: {}\n',
    'utf8',
  );
  writeJson(join(dir, 'events', 'entry.created.schema.json'), {
    $schema: 'https://json-schema.org/draft/2020-12/schema',
    type: 'object',
  });

  writeFileSync(
    join(dir, 'refusals.yaml'),
    [
      'version: "1.0"',
      'refusals:',
      '  submission-invalid:',
      '    status: 422',
      '    scope: "domain"',
      '    description: "Submitted entry draft failed validation."',
      '  rate-limited:',
      '    status: 429',
      '    scope: "edge"',
      '    description: "Caller exceeded sliding request window."',
      '',
    ].join('\n'),
    'utf8',
  );

  writeJson(join(dir, 'samples', 'http', 'entries-list.json'), {
    items: [
      { id: 'ENT-1', title: 'Alpha ledger', status: 'active' },
      { id: 'ENT-2', title: 'Beta archive', status: 'archived' },
    ],
  });
  writeJson(join(dir, 'samples', 'http', 'create-entry-payload.json'), {
    title: 'Gamma entry',
  });
  writeJson(join(dir, 'samples', 'http', 'entry-created.json'), {
    id: 'ENT-3',
    title: 'Gamma entry',
    status: 'active',
  });
  writeJson(join(dir, 'samples', 'http', 'refusal-submission-invalid.json'), {
    refusal: 'submission-invalid',
    violations: [{ violation: 'title-too-short', field: 'title' }],
  });
  writeJson(join(dir, 'samples', 'http', 'refusal-rate-limited.json'), {
    refusal: 'rate-limited',
  });
  writeJson(join(dir, 'samples', 'events', 'entry.created.json'), {
    event_id: 'evt-1',
  });

  writeJson(join(dir, 'samples', 'manifest.json'), {
    version: '1.0',
    samples: [
      {
        file: 'http/entries-list.json',
        kind: 'openapi',
        spec: 'http/entries.openapi.yaml',
        schema: 'EntryListResponse',
      },
      {
        file: 'http/create-entry-payload.json',
        kind: 'openapi',
        spec: 'http/entries.openapi.yaml',
        schema: 'CreateEntryRequest',
      },
      {
        file: 'http/entry-created.json',
        kind: 'openapi',
        spec: 'http/entries.openapi.yaml',
        schema: 'EntryCreatedResponse',
      },
      {
        file: 'http/refusal-submission-invalid.json',
        kind: 'refusal',
      },
      {
        file: 'http/refusal-rate-limited.json',
        kind: 'refusal',
      },
      {
        file: 'events/entry.created.json',
        kind: 'event',
        schema: 'events/entry.created.schema.json',
      },
    ],
  });

  return dir;
}

const MAIN_CONTRACTS_DIR = createSyntheticContractsDir('kit-testing-main-');
const TEST_CATALOG = loadContractSampleCatalog({ contractsRoot: MAIN_CONTRACTS_DIR });
const featureServer = createContractTestServer({ catalog: TEST_CATALOG });
const sampleFeature = loadFeature('./fixtures/sample-flow.feature');

afterAll(() => {
  rmSync(MAIN_CONTRACTS_DIR, { recursive: true, force: true });
});

function EntriesProbeView() {
  const [items, setItems] = useState<ReadonlyArray<EntryItem>>([]);
  const [problem, setProblem] = useState<StructuredProblem | null>(null);
  const [localError, setLocalError] = useState<string | null>(null);
  const client = createHttpClient();

  async function loadAll(filterStatus?: string) {
    const res = await client.get<{ items: EntryItem[] }>('http://localhost/api/entries');
    setItems(
      filterStatus ? res.items.filter((item) => item.status === filterStatus) : res.items,
    );
  }

  async function submitInvalid() {
    try {
      await client.post('http://localhost/api/entries', { title: 'x' });
    } catch (err) {
      if (isProblemError(err)) {
        setProblem(err.problem);
      }
    }
  }

  return (
    <div>
      <button type="button" onClick={() => void loadAll()}>
        Load All
      </button>
      <button type="button" onClick={() => void loadAll('active')}>
        Filter active
      </button>
      <button type="button" onClick={() => void loadAll('archived')}>
        Filter archived
      </button>
      <button type="button" onClick={() => void submitInvalid()}>
        Submit Invalid
      </button>
      <button type="button" onClick={() => setLocalError('Title is required')}>
        Validate Blank
      </button>
      <ul aria-label="Entries">
        {items.map((it) => (
          <li key={it.id}>{it.title}</li>
        ))}
      </ul>
      {problem ? (
        <div role="alert">
          {problem.code}:{problem.items.length}
        </div>
      ) : null}
      {localError ? <p>{localError}</p> : null}
    </div>
  );
}

describeFeature(sampleFeature, { contractServer: featureServer }, ({ Background, Rule }) => {
  let shellReady = false;
  let syncContextActive = false;

  Background(({ Given }) => {
    Given('the workspace shell is initialized', () => {
      shellReady = true;
      syncContextActive = false;
      expect(shellReady).toBe(true);
    });
  });

  Rule('Synchronized HTTP operations', ({ Background: RuleBg, Scenario }) => {
    RuleBg(({ Given }) => {
      Given('the synchronization context is active', () => {
        syncContextActive = true;
        expect(syncContextActive).toBe(true);
      });
    });

    Scenario(
      'Load active entries from golden sample with DataTable and DocString',
      ({ Given, When, Then }) => {
        Given(
          'the {string} endpoint returns golden sample {string}',
          (endpoint: string, samplePath: string, extras: StepExecutionExtras) => {
            // Verify single-quoted {string} + 1-row DataTable with \|, \n, \\ escapes (M2, L8)
            expect(endpoint).toBe('/api/entries');
            expect(extras.dataTable?.rows).toEqual([
              ['header|pipe', 'line\nbreak', 'slash\\char'],
            ]);
            expect(extras.dataTable?.records).toEqual([]);
            featureServer.useSample({
              method: 'get',
              path: `http://localhost${endpoint}`,
              sample: samplePath,
            });
          },
        );
        When('the operator loads the entries view with notes:', async (extras: StepExecutionExtras) => {
          // Verify dedented DocString preserving nested ``` inside """ (L8)
          expect(extras.docString).toBe(
            ['First note line', '```', 'Fenced block inside docstring stays intact', '```'].join(
              '\n',
            ),
          );
          const { user } = renderWithDesignSystem(<EntriesProbeView />);
          await user.click(screen.getByRole('button', { name: 'Load All' }));
        });
        Then('{int} entries are displayed', async (expectedCount: number) => {
          const rows = await screen.findAllByRole('listitem');
          expect(rows).toHaveLength(expectedCount);
        });
      },
    );

    Scenario('Display refusal details when creation is rejected', ({ Given, When, Then }) => {
      Given(
        'the {string} mutation refuses with {string} using sample {string}',
        (endpoint: string, refusalCode: string, samplePath: string) => {
          featureServer.useRefusal({
            method: 'post',
            path: `http://localhost${endpoint}`,
            refusal: refusalCode,
            sample: samplePath,
          });
        },
      );
      When('the operator submits an invalid draft', async () => {
        const { user } = renderWithDesignSystem(<EntriesProbeView />);
        await user.click(screen.getByRole('button', { name: 'Submit Invalid' }));
      });
      Then(
        'refusal code {string} with {int} violation is reported',
        async (expectedCode: string, expectedCount: number) => {
          const alert = await screen.findByRole('alert');
          expect(alert).toHaveTextContent(`${expectedCode}:${expectedCount}`);
        },
      );
    });

    for (const statusValue of ['active', 'archived'] as const) {
      Scenario(
        `Filter entries by status tag across multiple Examples blocks [status=${statusValue}, count=1]`,
        ({ Given, When, Then }) => {
          Given(
            'the {string} endpoint returns golden sample {string}',
            (endpoint: string, samplePath: string) => {
              featureServer.useSample({
                method: 'get',
                path: `http://localhost${endpoint}`,
                sample: samplePath,
              });
            },
          );
          When(
            'the operator filters by status {string} expecting table:',
            async (statusArg: string, extras: StepExecutionExtras) => {
              // Verify <placeholder> interpolation inside DataTable cells & records (M2)
              expect(extras.dataTable?.records).toEqual([
                { expected_status: statusValue, expected_count: '1' },
              ]);
              const { user } = renderWithDesignSystem(<EntriesProbeView />);
              await user.click(screen.getByRole('button', { name: `Filter ${statusArg}` }));
            },
          );
          Then('{int} matching entry row is shown', async (expectedCount: number) => {
            const rows = await screen.findAllByRole('listitem');
            expect(rows).toHaveLength(expectedCount);
          });
        },
      );
    }
  });

  Rule('Local input guards', ({ Scenario }) => {
    Scenario('Prevent submission when required title is blank', ({ When, Then }) => {
      When('the operator leaves the title blank', async () => {
        // Rule-scoped Background from Rule 1 MUST NOT leak into Rule 2!
        expect(syncContextActive).toBe(false);
        const { user } = renderWithDesignSystem(<EntriesProbeView />);
        await user.click(screen.getByRole('button', { name: 'Validate Blank' }));
      });
      Then(
        'local validation message {string} is shown without network traffic',
        (expectedMsg: string) => {
          expect(screen.getByText(expectedMsg)).toBeInTheDocument();
        },
      );
    });
  });
});

describe('@kit/testing disk catalog sealing, strict Gherkin parser, negative guards, and polyfills', () => {
  const isolatedServer = createContractTestServer({ catalog: TEST_CATALOG });

  afterEach(() => {
    isolatedServer.stop();
    setSimulatedColorScheme('light');
    setSimulatedReducedMotion(false);
  });

  it('H1 + M1 + M3: hides internal catalog/parser helpers from public exports and rejects forged catalogs, servers, features, and scenarios via WeakSet', async () => {
    expect('createContractSampleCatalog' in TestingPublicApi).toBe(false);
    expect('ContractSampleCatalogInput' in TestingPublicApi).toBe(false);
    expect('parseFeature' in TestingPublicApi).toBe(false);
    expect('executeScenarioWithGuards' in TestingPublicApi).toBe(false);

    const forgedCatalog: ContractSampleCatalog = {
      manifestVersion: '1.0',
      contractsRoot: '/fake',
      hasSample: () => true,
      resolveOpenApiSample: () => ({ fake: true }),
      resolveRefusal: () => ({ code: 'fake', status: 400, payload: { refusal: 'fake' } }),
    };
    expect(() => createContractTestServer({ catalog: forgedCatalog })).toThrow(
      ContractAntiDriftError,
    );

    const forgedServer: ContractTestServer = {
      catalog: TEST_CATALOG,
      start: () => {},
      stop: () => {},
      reset: () => {},
      useSample: () => {},
      useRefusal: () => {},
      useNoContent: () => {},
      beginScenario: () => {},
      endScenarioVerification: () => {},
      getConsumedHandlers: () => [],
    };
    const parsed = parseFeature(`# Design: UC-101
Feature: Forged server probe
  Scenario: Rejects duck-typed server
    Given a step
`);
    await expect(
      executeScenarioWithGuards({
        scenario: parsed.scenarios[0]!,
        contractServer: forgedServer,
        registeredScenarioSteps: [{ pattern: 'a step', handler: () => {} }],
      }),
    ).rejects.toThrow(ContractAntiDriftError);
    expect(() =>
      describeFeature(parsed, { contractServer: forgedServer }, ({ Scenario }) => {
        Scenario('Rejects duck-typed server', ({ Given }) => {
          Given('a step', () => {});
        });
      }),
    ).toThrow(ContractAntiDriftError);

    // M1: Cloned/filtered feature via object spread MUST be rejected by WeakSet in describeFeature & defineFeature
    expect(isVerifiedGherkinFeature(sampleFeature)).toBe(true);
    const forgedFeature: ParsedGherkinFeature = {
      ...sampleFeature,
      backgroundSteps: [],
      scenarios: sampleFeature.scenarios.slice(0, 1),
    };
    expect(isVerifiedGherkinFeature(forgedFeature)).toBe(false);
    expect(() =>
      describeFeature(forgedFeature, { contractServer: isolatedServer }, () => {}),
    ).toThrow(ContractAntiDriftError);
    expect(() =>
      defineFeature(forgedFeature, { contractServer: isolatedServer }, () => {}),
    ).toThrow(ContractAntiDriftError);

    // M1: Cloned scenario forging isNoHttp: true via object spread MUST be rejected by WeakSet
    expect(isVerifiedGherkinScenario(parsed.scenarios[0]!)).toBe(true);
    const forgedScenario: ParsedGherkinScenario = {
      ...parsed.scenarios[0]!,
      isNoHttp: true,
      noHttpReason: 'forged bypass',
    };
    expect(isVerifiedGherkinScenario(forgedScenario)).toBe(false);
    await expect(
      executeScenarioWithGuards({
        scenario: forgedScenario,
        contractServer: isolatedServer,
        registeredScenarioSteps: [{ pattern: 'a step', handler: () => {} }],
      }),
    ).rejects.toThrow(ContractAntiDriftError);

    const featureWithForgedScenario: ParsedGherkinFeature = {
      ...parsed,
      scenarios: [forgedScenario],
    };
    expect(() =>
      describeFeature(featureWithForgedScenario, { contractServer: isolatedServer }, () => {}),
    ).toThrow(ContractAntiDriftError);
  });

  it('H1: loadContractSampleCatalog rejects missing sample files, unlisted orphan JSON files, missing spec/schema files, and invalid refusal definitions on disk', () => {
    // 1. Unlisted orphan JSON under samples/
    const withOrphan = createSyntheticContractsDir('kit-orphan-');
    try {
      writeJson(join(withOrphan, 'samples', 'http', 'unlisted-extra.json'), { drifted: true });
      expect(() => loadContractSampleCatalog({ contractsRoot: withOrphan })).toThrow(
        /unlisted JSON file.*unlisted-extra\.json/i,
      );
    } finally {
      rmSync(withOrphan, { recursive: true, force: true });
    }

    // 2. Missing declared sample file on disk
    const withMissingSample = createSyntheticContractsDir('kit-missing-sample-');
    try {
      rmSync(join(withMissingSample, 'samples', 'http', 'entries-list.json'));
      expect(() => loadContractSampleCatalog({ contractsRoot: withMissingSample })).toThrow(
        /does not exist on disk/i,
      );
    } finally {
      rmSync(withMissingSample, { recursive: true, force: true });
    }

    // 3. Missing OpenAPI spec file on disk
    const withMissingSpec = createSyntheticContractsDir('kit-missing-spec-');
    try {
      rmSync(join(withMissingSpec, 'http', 'entries.openapi.yaml'));
      expect(() => loadContractSampleCatalog({ contractsRoot: withMissingSpec })).toThrow(
        /OpenAPI spec.*does not exist on disk/i,
      );
    } finally {
      rmSync(withMissingSpec, { recursive: true, force: true });
    }

    // 4. Invalid refusal HTTP status (200) in refusals.yaml
    const withBadRefusalStatus = createSyntheticContractsDir('kit-bad-refusal-');
    try {
      writeFileSync(
        join(withBadRefusalStatus, 'refusals.yaml'),
        'version: "1.0"\nrefusals:\n  submission-invalid:\n    status: 200\n',
        'utf8',
      );
      expect(() => loadContractSampleCatalog({ contractsRoot: withBadRefusalStatus })).toThrow(
        /HTTP 4xx\/5xx integer status/i,
      );
    } finally {
      rmSync(withBadRefusalStatus, { recursive: true, force: true });
    }

    // 5. Refusal sample JSON declaring a refusal code absent from refusals.yaml (L4)
    const withUnknownRefusalSample = createSyntheticContractsDir('kit-unknown-refusal-sample-');
    try {
      writeJson(join(withUnknownRefusalSample, 'samples', 'http', 'refusal-rate-limited.json'), {
        refusal: 'unregistered-refusal-code',
      });
      expect(() => loadContractSampleCatalog({ contractsRoot: withUnknownRefusalSample })).toThrow(
        /must declare a "refusal" code registered in refusals\.yaml/i,
      );
    } finally {
      rmSync(withUnknownRefusalSample, { recursive: true, force: true });
    }
  });

  it('extracts # Design: traceability IDs and prevents Examples: tags from leaking into subsequent scenarios', () => {
    expect(sampleFeature.designIds).toEqual(['UC-101', 'BR-CAT-001']);
    const outlineFirst = sampleFeature.scenarios.find((s) => s.title.includes('status=active'))!;
    const outlineSecond = sampleFeature.scenarios.find((s) =>
      s.title.includes('status=archived'),
    )!;
    const trailingNoHttp = sampleFeature.scenarios.find((s) =>
      s.title.includes('Prevent submission'),
    )!;
    expect(outlineFirst.tags).toContain('@primary-batch');
    expect(outlineSecond.tags).toContain('@secondary-batch');
    expect(outlineSecond.tags).not.toContain('@primary-batch');
    expect(trailingNoHttp.tags).toEqual(['@no-http']);
  });

  it('NEGATIVE GUARD 1 (discriminating): fails when an unhandled request occurs EVEN AFTER consuming a valid golden sample', async () => {
    const parsed = parseFeature(`# Design: UC-101
Feature: Discriminating unhandled request probe
  Scenario: Consumes valid sample then hits unregistered endpoint
    When the view consumes a valid sample and also hits an unregistered path
`);

    await expect(
      executeScenarioWithGuards({
        scenario: parsed.scenarios[0]!,
        contractServer: isolatedServer,
        registeredScenarioSteps: [
          {
            pattern: 'the view consumes a valid sample and also hits an unregistered path',
            handler: async () => {
              isolatedServer.useSample({
                method: 'get',
                path: 'http://localhost/api/entries',
                sample: 'http/entries-list.json',
              });
              const okRes = await fetch('http://localhost/api/entries');
              expect(okRes.status).toBe(200);

              try {
                await fetch('http://localhost/api/unregistered-endpoint');
              } catch {
                // Caught by UI code — endScenarioVerification MUST still fail specifically for the unhandled request!
              }
            },
          },
        ],
      }),
    ).rejects.toThrow(/unhandled HTTP request.*\/api\/unregistered-endpoint/i);
  });

  it('NEGATIVE GUARD 2: fails non-@no-http scenario that finishes without consuming any golden sample or refusal handler', async () => {
    const parsed = parseFeature(`# Design: UC-101
Feature: Zero sample consumption probe
  Scenario: Renders static state without hitting MSW
    Given a sample handler is registered but never called
`);

    await expect(
      executeScenarioWithGuards({
        scenario: parsed.scenarios[0]!,
        contractServer: isolatedServer,
        registeredScenarioSteps: [
          {
            pattern: 'a sample handler is registered but never called',
            handler: () => {
              isolatedServer.useSample({
                method: 'get',
                path: 'http://localhost/api/entries',
                sample: 'http/entries-list.json',
              });
            },
          },
        ],
      }),
    ).rejects.toThrow(/completed without consuming any registered contract golden sample/i);
  });

  it('NEGATIVE GUARD 3a: fails @no-http scenario if ANY HTTP request is attempted (both registered and unregistered)', async () => {
    const parsed = parseFeature(`# Design: UC-101
  # no-http: feature-wide pure client calculation
  @no-http
Feature: Illegal traffic in @no-http probe
  Scenario: Sneaks an HTTP call under @no-http
    When the step attempts a network fetch
`);

    await expect(
      executeScenarioWithGuards({
        scenario: parsed.scenarios[0]!,
        contractServer: isolatedServer,
        registeredScenarioSteps: [
          {
            pattern: 'the step attempts a network fetch',
            handler: async () => {
              isolatedServer.useSample({
                method: 'get',
                path: 'http://localhost/api/entries',
                sample: 'http/entries-list.json',
              });
              try {
                await fetch('http://localhost/api/entries');
              } catch {
                // Caught on purpose
              }
            },
          },
        ],
      }),
    ).rejects.toThrow(/tagged @no-http.*attempted 1 HTTP request/i);

    await expect(
      executeScenarioWithGuards({
        scenario: parsed.scenarios[0]!,
        contractServer: isolatedServer,
        registeredScenarioSteps: [
          {
            pattern: 'the step attempts a network fetch',
            handler: async () => {
              try {
                await fetch('http://localhost/api/unregistered-under-no-http');
              } catch {
                // Caught on purpose
              }
            },
          },
        ],
      }),
    ).rejects.toThrow(/tagged @no-http.*attempted 1 HTTP request/i);
  });

  it('NEGATIVE GUARD 3b + L8: rejects @no-http scenarios lacking an immediately adjacent "# no-http: <reason>" comment', () => {
    expect(() =>
      parseFeature(`# Design: UC-101
Feature: Missing no-http reason
  @no-http
  Scenario: Unjustified tag
    Given a step
`),
    ).toThrow(ContractAntiDriftError);

    // Non-adjacent `# no-http:` separated by an earlier scenario MUST NOT leak to a later @no-http scenario (L8)
    expect(() =>
      parseFeature(`# Design: UC-101
Feature: Non-adjacent no-http comment
  # no-http: stale comment above normal scenario
  Scenario: Normal HTTP scenario
    Given an HTTP step

  @no-http
  Scenario: Later scenario missing its own reason
    Given a local step
`),
    ).toThrow(ContractAntiDriftError);

    expect(() =>
      isolatedServer.beginScenario({
        title: 'Direct guard call without reason',
        isNoHttp: true,
      }),
    ).toThrow(ContractAntiDriftError);
  });

  it('NEGATIVE GUARD 4 + M3: rejects non-2xx or 204 useSample status, unregistered samples, event samples, mismatched refusal codes, and drifted request bodies; supports 204 via useNoContent', async () => {
    expect(() =>
      isolatedServer.useSample({
        method: 'get',
        path: 'http://localhost/api/entries',
        sample: 'http/entries-list.json',
        status: 422,
      }),
    ).toThrow(/2xx HTTP status code/i);

    expect(() =>
      isolatedServer.useSample({
        method: 'delete',
        path: 'http://localhost/api/entries/ENT-1',
        sample: 'http/entries-list.json',
        status: 204,
      }),
    ).toThrow(/useNoContent/i);

    const noContentFeature = parseFeature(`# Design: UC-101
Feature: Empty 204 response contract guard
  Scenario: Delete operation completes with 204 No Content and records consumed handler
    When the client deletes an entry via 204 No Content
`);
    let seenCsrf: string | null = null;
    await executeScenarioWithGuards({
      scenario: noContentFeature.scenarios[0]!,
      contractServer: isolatedServer,
      registeredScenarioSteps: [
        {
          pattern: 'the client deletes an entry via 204 No Content',
          handler: async () => {
            isolatedServer.useNoContent({
              method: 'delete',
              path: 'http://localhost/api/entries/ENT-1',
              onRequest: ({ request }) => {
                seenCsrf = request.headers.get('x-csrf-token');
              },
            });
            const client = createHttpClient({
              baseUrl: 'http://localhost',
              getCsrfToken: () => 'csrf-204-token',
            });
            const result = await client.delete<void>('/api/entries/ENT-1');
            expect(result).toBeUndefined();
            expect(isolatedServer.getConsumedHandlers()).toEqual([
              {
                kind: 'no-content',
                identifier: '204-no-content',
                method: 'DELETE',
                path: 'http://localhost/api/entries/ENT-1',
              },
            ]);
          },
        },
      ],
    });
    expect(seenCsrf).toBe('csrf-204-token');

    expect(() => TEST_CATALOG.resolveOpenApiSample('http/invented.json')).toThrow(
      ContractAntiDriftError,
    );
    expect(() => TEST_CATALOG.resolveOpenApiSample('events/entry.created.json')).toThrow(
      ContractAntiDriftError,
    );
    expect(() => TEST_CATALOG.resolveRefusal('invented-refusal')).toThrow(ContractAntiDriftError);
    expect(() =>
      TEST_CATALOG.resolveRefusal('rate-limited', 'http/refusal-submission-invalid.json'),
    ).toThrow(/must declare refusal "rate-limited"/i);

    const firstCopy = TEST_CATALOG.resolveOpenApiSample('http/entry-created.json') as {
      title: string;
    };
    firstCopy.title = 'MUTATED_LOCALLY';
    const secondCopy = TEST_CATALOG.resolveOpenApiSample('http/entry-created.json') as {
      title: string;
    };
    expect(secondCopy.title).toBe('Gamma entry');

    const parsed = parseFeature(`# Design: UC-101
Feature: Request body contract parity
  Scenario: Request body diverges from assertRequestSample
    When the client sends a drifted request payload
`);

    await expect(
      executeScenarioWithGuards({
        scenario: parsed.scenarios[0]!,
        contractServer: isolatedServer,
        registeredScenarioSteps: [
          {
            pattern: 'the client sends a drifted request payload',
            handler: async () => {
              isolatedServer.useSample({
                method: 'post',
                path: 'http://localhost/api/entries',
                sample: 'http/entry-created.json',
                status: 201,
                assertRequestSample: 'http/create-entry-payload.json',
              });
              await fetch('http://localhost/api/entries', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ title: 'DRIFTED_FROM_GOLDEN_REQUEST' }),
              });
            },
          },
        ],
      }),
    ).rejects.toThrow(/diverged from golden request sample/i);
  });

  it('H2 + M2 + M3 + L8: enforces strict Gherkin syntax, table geometry, DocString closing delimiters, and Background/step bindings', async () => {
    // 1. Typo step keyword after first step (`Thne`) -> error with filePath:lineNo
    expect(() =>
      parseFeature(
        `Feature: Typo probe\n  Scenario: S\n    Given valid step\n    Thne typo assertion\n`,
        'typo.feature',
      ),
    ).toThrow(/typo\.feature:4: Unrecognized Gherkin line/i);

    // 2. Lowercase step keyword (`given`) -> error with filePath:lineNo
    expect(() =>
      parseFeature(
        `Feature: Lowercase probe\n  Scenario: S\n    given lowercase step\n`,
        'lower.feature',
      ),
    ).toThrow(/lower\.feature:3: Gherkin step keyword must be capitalized/i);

    // 3. Orphan step before first Scenario/Background
    expect(() =>
      parseFeature(`Feature: Orphan probe\n  Given orphan step\n`, 'orphan.feature'),
    ).toThrow(/orphan\.feature:2: Orphan Gherkin step/i);

    // 4. Step after Examples: inside Scenario Outline
    expect(() =>
      parseFeature(
        `Feature: Post-examples step\n  Scenario Outline: O\n    Given x <k>\n    Examples:\n      | k |\n      | 1 |\n    Then illegal trailing step\n`,
        'after-ex.feature',
      ),
    ).toThrow(/after-ex\.feature:7: Gherkin step.*cannot appear after Examples/i);

    // 5. Empty 0-step Scenario & empty Scenario Outline
    expect(() =>
      parseFeature(`Feature: Empty scenario\n  Scenario: Empty\n`, 'empty-scen.feature'),
    ).toThrow(/empty-scen\.feature:2: Scenario "Empty" defines no Gherkin steps/i);

    expect(() =>
      parseFeature(
        `Feature: Empty outline\n  Scenario Outline: Outline\n    Given <x>\n    Examples:\n      | x |\n`,
        'empty-out.feature',
      ),
    ).toThrow(/empty-out\.feature:4: Examples: block.*must define headers and at least one data row/i);

    // 6. Inconsistent DataTable column count & inconsistent Examples: column count (L4)
    expect(() =>
      parseFeature(
        `Feature: Bad table\n  Scenario: S\n    Given rows:\n      | a | b |\n      | 1 |\n`,
        'bad-table.feature',
      ),
    ).toThrow(/bad-table\.feature:5: Inconsistent DataTable column count/i);

    expect(() =>
      parseFeature(
        `Feature: Bad examples\n  Scenario Outline: O\n    Given <a > and <b>\n    Examples:\n      | a | b |\n      | 1 |\n`,
        'bad-examples.feature',
      ),
    ).toThrow(/bad-examples\.feature:6: Inconsistent Examples column count/i);

    // 6b. Rule: tag inheritance, Background: ordering within Feature/Rule, and duplicate Scenario titles (L3)
    const ruleTagged = parseFeature(
      [
        'Feature: Rule tag inheritance',
        '  # no-http: rule-level local validation',
        '  @rule-only @no-http',
        '  Rule: First rule',
        '    Scenario: Inherits rule tags',
        '      Given a local step',
        '',
        '  Rule: Second rule',
        '    Scenario: Clean tags',
        '      Given an HTTP step',
        '',
      ].join('\n'),
      'rule-tags.feature',
    );
    expect(ruleTagged.scenarios[0]!.tags).toEqual(['@rule-only', '@no-http']);
    expect(ruleTagged.scenarios[0]!.isNoHttp).toBe(true);
    expect(ruleTagged.scenarios[0]!.noHttpReason).toBe('rule-level local validation');
    expect(ruleTagged.scenarios[1]!.tags).toEqual([]);
    expect(ruleTagged.scenarios[1]!.isNoHttp).toBe(false);

    expect(() =>
      parseFeature(
        `Feature: Unjustified rule no-http\n  @no-http\n  Rule: R\n    Scenario: S\n      Given x\n`,
        'bad-rule-nohttp.feature',
      ),
    ).toThrow(ContractAntiDriftError);

    expect(() =>
      parseFeature(
        `Feature: Late feature background\n  Scenario: First\n    Given a\n  Background:\n    Given late\n`,
        'late-fbg.feature',
      ),
    ).toThrow(/late-fbg\.feature:4: Background: must appear before any Scenario/i);

    expect(() =>
      parseFeature(
        `Feature: Late rule background\n  Rule: R\n    Scenario: First\n      Given a\n    Background:\n      Given late\n`,
        'late-rbg.feature',
      ),
    ).toThrow(/late-rbg\.feature:5: Background: must appear before any Scenario.*Rule "R"/i);

    expect(() =>
      parseFeature(
        `Feature: Duplicate titles\n  Scenario: Same\n    Given a\n  Scenario: Same\n    Given b\n`,
        'dup-title.feature',
      ),
    ).toThrow(/dup-title\.feature:4: Duplicate Scenario title "Same"/i);

    expect(() =>
      parseFeature(
        `Feature: Duplicate outline rows\n  Scenario Outline: Row\n    Given <k>\n    Examples:\n      | k |\n      | 1 |\n      | 1 |\n`,
        'dup-outline.feature',
      ),
    ).toThrow(/dup-outline\.feature:7: Duplicate Scenario title "Row \[k=1\]"/i);

    // 7. Mismatched / unclosed DocString delimiter (""" not closed by ```)
    expect(() =>
      parseFeature(
        `Feature: Bad doc\n  Scenario: S\n    Given body:\n      """\n      hello\n      \`\`\`\n`,
        'unclosed-doc.feature',
      ),
    ).toThrow(/unclosed-doc\.feature:4: Unclosed DocString/i);

    // 8. Registering Background(...) when .feature defines no Background:
    const noBgFeature = parseFeature(`Feature: No background\n  Scenario: S\n    Given step\n`);
    expect(() =>
      describeFeature(noBgFeature, { contractServer: isolatedServer }, ({ Background, Scenario }) => {
        Background(({ Given }) => {
          Given('unexpected', () => {});
        });
        Scenario('S', ({ Given }) => {
          Given('step', () => {});
        });
      }),
    ).toThrow(/defines no Feature-level Background/i);

    // 9. Scenario mismatch (missing or unknown Scenario registration)
    expect(() =>
      describeFeature(noBgFeature, { contractServer: isolatedServer }, ({ Scenario }) => {
        Scenario('Typo Scenario Name', ({ Given }) => {
          Given('step', () => {});
        });
      }),
    ).toThrow(/scenario binding mismatch/i);

    // 10. Step count mismatch & step pattern mismatch in executeScenarioWithGuards
    const noHttpSimple = parseFeature(
      `# no-http: step mismatch probe\n@no-http\nFeature: Step mismatch\n  Scenario: S\n    Given exact step\n`,
    );
    await expect(
      executeScenarioWithGuards({
        scenario: noHttpSimple.scenarios[0]!,
        contractServer: isolatedServer,
        registeredScenarioSteps: [],
      }),
    ).rejects.toThrow(/defines 1 Gherkin step.*0 step handler/i);

    await expect(
      executeScenarioWithGuards({
        scenario: noHttpSimple.scenarios[0]!,
        contractServer: isolatedServer,
        registeredScenarioSteps: [{ pattern: 'different step', handler: () => {} }],
      }),
    ).rejects.toThrow(/did not match registered pattern/i);
  });

  it('installs deterministic ResizeObserver, IntersectionObserver, matchMedia, scrollTo, and pointer-capture polyfills and runs axe checks', async () => {
    expect(typeof globalThis.ResizeObserver).toBe('function');
    expect(typeof globalThis.IntersectionObserver).toBe('function');

    const ro = new ResizeObserver(() => {});
    ro.observe(document.body);
    ro.disconnect();

    const io = new IntersectionObserver(() => {}, { threshold: [0, 0.5, 1] });
    expect(io.thresholds).toEqual([0, 0.5, 1]);
    io.observe(document.body);
    expect(io.takeRecords()).toEqual([]);

    const darkQuery = window.matchMedia('(prefers-color-scheme: dark)');
    expect(darkQuery.matches).toBe(false);
    let notified = false;
    darkQuery.addEventListener('change', (e) => {
      notified = e.matches;
    });
    setSimulatedColorScheme('dark');
    expect(darkQuery.matches).toBe(true);
    expect(notified).toBe(true);

    setSimulatedReducedMotion(true);
    expect(window.matchMedia('(prefers-reduced-motion: reduce)').matches).toBe(true);

    window.scrollTo({ top: 120, left: 16 });
    expect(getLastSimulatedScroll()).toEqual({ x: 16, y: 120 });

    const btn = document.createElement('button');
    btn.setPointerCapture(7);
    expect(btn.hasPointerCapture(7)).toBe(true);
    btn.releasePointerCapture(7);
    expect(btn.hasPointerCapture(7)).toBe(false);
    expect(() => btn.scrollIntoView()).not.toThrow();

    const cleanView = renderWithDesignSystem(
      <button type="button" onClick={() => {}}>
        Accessible Action
      </button>,
    );
    const user = userEvent.setup();
    await user.click(screen.getByRole('button', { name: 'Accessible Action' }));
    await expectNoAxeViolations(cleanView.container);

    const brokenContainer = document.createElement('div');
    brokenContainer.innerHTML = '<button type="button"></button>';
    document.body.appendChild(brokenContainer);
    try {
      await expect(expectNoAxeViolations(brokenContainer)).rejects.toThrow(/button-name/i);
    } finally {
      brokenContainer.remove();
    }
  });
});
