import { useState } from 'react';

import { createHttpClient, isProblemError, type StructuredProblem } from '@kit/http';
import { afterEach, describe, expect, it } from 'vitest';

import {
  ContractAntiDriftError,
  createContractSampleCatalog,
  createContractTestServer,
  describeFeature,
  executeScenarioWithGuards,
  expectNoAxeViolations,
  getLastSimulatedScroll,
  loadFeature,
  parseFeature,
  renderWithDesignSystem,
  screen,
  setSimulatedColorScheme,
  setSimulatedReducedMotion,
  userEvent,
} from '../index.js';

interface RecordItem {
  readonly id: string;
  readonly title: string;
  readonly status: string;
}

const TEST_CATALOG = createContractSampleCatalog({
  manifest: {
    version: '1.0',
    samples: [
      {
        file: 'http/records-list.json',
        kind: 'openapi',
        spec: 'http/records.openapi.yaml',
        schema: 'RecordListResponse',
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
        file: 'events/record.created.json',
        kind: 'event',
        schema: 'events/record.created.schema.json',
      },
    ],
  },
  samplePayloads: {
    'http/records-list.json': {
      items: [
        { id: 'REC-1', title: 'Alpha ledger', status: 'active' },
        { id: 'REC-2', title: 'Beta archive', status: 'archived' },
      ],
    },
    'http/create-entry-payload.json': {
      title: 'Gamma entry',
    },
    'http/entry-created.json': {
      id: 'REC-3',
      title: 'Gamma entry',
      status: 'active',
    },
    'http/refusal-submission-invalid.json': {
      refusal: 'submission-invalid',
      violations: [{ violation: 'title-too-short', field: 'title' }],
    },
    'events/record.created.json': {
      event_id: 'evt-1',
    },
  },
  refusals: {
    version: '1.0',
    refusals: {
      'submission-invalid': {
        status: 422,
        scope: 'domain',
        description: 'Submitted record draft failed domain validation.',
      },
      'rate-limited': {
        status: 429,
        scope: 'edge',
        description: 'Caller exceeded request window.',
      },
    },
  },
});

const featureServer = createContractTestServer({ catalog: TEST_CATALOG });
const sampleFeature = loadFeature('./fixtures/sample-flow.feature');

function RecordsProbeView() {
  const [items, setItems] = useState<ReadonlyArray<RecordItem>>([]);
  const [problem, setProblem] = useState<StructuredProblem | null>(null);
  const [localError, setLocalError] = useState<string | null>(null);
  const client = createHttpClient();

  async function loadAll(filterStatus?: string) {
    const res = await client.get<{ items: RecordItem[] }>('http://localhost/api/records');
    setItems(
      filterStatus ? res.items.filter((item) => item.status === filterStatus) : res.items,
    );
  }

  async function submitInvalid() {
    try {
      await client.post('http://localhost/api/records', { title: 'x' });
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
      <ul aria-label="Records">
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

describeFeature(sampleFeature, { contractServer: featureServer }, ({ Background, Scenario }) => {
  let shellReady = false;

  Background(({ Given }) => {
    Given('the workspace shell is initialized', () => {
      shellReady = true;
      expect(shellReady).toBe(true);
    });
  });

  Scenario('Load active records from golden sample', ({ Given, When, Then }) => {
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
    When('the operator loads the records view', async () => {
      const { user } = renderWithDesignSystem(<RecordsProbeView />);
      await user.click(screen.getByRole('button', { name: 'Load All' }));
    });
    Then('{int} records are displayed', async (expectedCount: number) => {
      const rows = await screen.findAllByRole('listitem');
      expect(rows).toHaveLength(expectedCount);
    });
  });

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
      const { user } = renderWithDesignSystem(<RecordsProbeView />);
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
      `Filter records by status tag [status=${statusValue}, count=1]`,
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
        When('the operator filters by status {string}', async (statusArg: string) => {
          const { user } = renderWithDesignSystem(<RecordsProbeView />);
          await user.click(screen.getByRole('button', { name: `Filter ${statusArg}` }));
        });
        Then('{int} matching record row is shown', async (expectedCount: number) => {
          const rows = await screen.findAllByRole('listitem');
          expect(rows).toHaveLength(expectedCount);
        });
      },
    );
  }

  Scenario('Prevent submission when required title is blank', ({ When, Then }) => {
    When('the operator leaves the title blank', async () => {
      const { user } = renderWithDesignSystem(<RecordsProbeView />);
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

describe('@kit/testing negative runtime anti-drift guards & polyfills', () => {
  const isolatedServer = createContractTestServer({ catalog: TEST_CATALOG });

  afterEach(() => {
    isolatedServer.stop();
    setSimulatedColorScheme('light');
    setSimulatedReducedMotion(false);
  });

  it('extracts # Design: traceability IDs from loaded .feature header', () => {
    expect(sampleFeature.designIds).toEqual(['UC-101', 'BR-CAT-001']);
  });

  it('NEGATIVE GUARD 1: fails onUnhandledRequest when an unregistered HTTP endpoint is called (even if caught by UI code)', async () => {
    const parsed = parseFeature(`# Design: UC-101
Feature: Unhandled request probe
  Scenario: Swallowed unhandled request still fails scenario
    When the view calls an unregistered endpoint
`);

    await expect(
      executeScenarioWithGuards({
        scenario: parsed.scenarios[0]!,
        contractServer: isolatedServer,
        registeredScenarioSteps: [
          {
            pattern: 'the view calls an unregistered endpoint',
            handler: async () => {
              // Simulate a component/query hook catching the rejected fetch promise
              try {
                await fetch('http://localhost/api/unregistered-endpoint');
              } catch {
                // Swallowed on purpose: endScenarioVerification MUST still catch it!
              }
            },
          },
        ],
      }),
    ).rejects.toThrow(ContractAntiDriftError);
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
                path: 'http://localhost/api/records',
                sample: 'http/records-list.json',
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
                path: 'http://localhost/api/records',
                sample: 'http/records-list.json',
              });
              try {
                await fetch('http://localhost/api/records');
              } catch {
                // Even if caught, @no-http guard must fail the scenario!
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
                // Caught unregistered fetch under @no-http must also fail!
              }
            },
          },
        ],
      }),
    ).rejects.toThrow(/tagged @no-http.*attempted 1 HTTP request/i);
  });

  it('NEGATIVE GUARD 3b: rejects @no-http scenarios lacking a "# no-http: <reason>" justification', () => {
    expect(() =>
      parseFeature(`# Design: UC-101
Feature: Missing no-http reason
  @no-http
  Scenario: Unjustified tag
    Given a step
`),
    ).toThrow(ContractAntiDriftError);

    expect(() =>
      isolatedServer.beginScenario({
        title: 'Direct guard call without reason',
        isNoHttp: true,
      }),
    ).toThrow(ContractAntiDriftError);
  });

  it('NEGATIVE GUARD 4: rejects unregistered samples, non-HTTP event samples, unknown refusals, and drifted request bodies', async () => {
    expect(() => TEST_CATALOG.resolveOpenApiSample('http/invented.json')).toThrow(
      ContractAntiDriftError,
    );
    expect(() => TEST_CATALOG.resolveOpenApiSample('events/record.created.json')).toThrow(
      ContractAntiDriftError,
    );
    expect(() => TEST_CATALOG.resolveRefusal('invented-refusal')).toThrow(ContractAntiDriftError);

    // Golden sample payloads returned by resolveOpenApiSample must be cloned so in-place test edits never corrupt subsequent scenarios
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
                path: 'http://localhost/api/records',
                sample: 'http/entry-created.json',
                status: 201,
                assertRequestSample: 'http/create-entry-payload.json',
              });
              await fetch('http://localhost/api/records', {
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

    // Negative axe verification: an empty button with no accessible name MUST fail expectNoAxeViolations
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
