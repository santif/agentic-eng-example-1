import { HttpResponse, http, type PathParams } from 'msw';
import { setupServer } from 'msw/node';

export class ContractAntiDriftError extends Error {
  public constructor(message: string) {
    super(message);
    this.name = 'ContractAntiDriftError';
  }
}

export type ContractSampleKind = 'openapi' | 'refusal' | 'event';

export interface SampleManifestEntry {
  readonly file: string;
  readonly kind: ContractSampleKind;
  readonly spec?: string;
  readonly schema?: string;
}

export interface ContractSampleManifest {
  readonly version: string;
  readonly samples: ReadonlyArray<SampleManifestEntry>;
}

export interface RefusalCatalogEntry {
  readonly status: number;
  readonly scope?: string;
  readonly description?: string;
}

export interface ContractRefusalCatalog {
  readonly version?: string;
  readonly refusals: Readonly<Record<string, RefusalCatalogEntry>>;
}

export interface ContractSampleCatalogInput {
  readonly manifest: ContractSampleManifest;
  readonly samplePayloads: Readonly<Record<string, unknown>>;
  readonly refusals: ContractRefusalCatalog;
}

export interface ResolvedRefusalFixture {
  readonly code: string;
  readonly status: number;
  readonly payload: unknown;
  readonly sampleFile?: string;
}

export interface ContractSampleCatalog {
  readonly manifestVersion: string;
  hasSample(sampleFile: string): boolean;
  resolveOpenApiSample(sampleFile: string): unknown;
  resolveRefusal(refusalCode: string, sampleFile?: string): ResolvedRefusalFixture;
}

function deepFreezeClone<T>(value: T): T {
  const cloned = structuredClone(value);
  const visit = (node: unknown): void => {
    if (typeof node === 'object' && node !== null) {
      Object.freeze(node);
      if (Array.isArray(node)) {
        for (const item of node) {
          visit(item);
        }
      } else {
        for (const child of Object.values(node as Record<string, unknown>)) {
          visit(child);
        }
      }
    }
  };
  visit(cloned);
  return cloned;
}

function deepEqualJson(left: unknown, right: unknown): boolean {
  if (Object.is(left, right)) {
    return true;
  }
  if (typeof left !== typeof right || left === null || right === null) {
    return false;
  }
  if (Array.isArray(left) && Array.isArray(right)) {
    if (left.length !== right.length) {
      return false;
    }
    return left.every((item, idx) => deepEqualJson(item, right[idx]));
  }
  if (typeof left === 'object' && typeof right === 'object' && !Array.isArray(left) && !Array.isArray(right)) {
    const leftKeys = Object.keys(left as Record<string, unknown>).sort();
    const rightKeys = Object.keys(right as Record<string, unknown>).sort();
    if (leftKeys.length !== rightKeys.length) {
      return false;
    }
    return leftKeys.every(
      (key, idx) =>
        key === rightKeys[idx] &&
        deepEqualJson(
          (left as Record<string, unknown>)[key],
          (right as Record<string, unknown>)[key],
        ),
    );
  }
  return false;
}

/**
 * Builds an immutable, manifest-verified contract golden-sample and refusal catalog.
 * Rejects any attempt to resolve unregistered sample paths, non-HTTP event samples, or unknown refusal codes.
 */
export function createContractSampleCatalog(
  input: ContractSampleCatalogInput,
): ContractSampleCatalog {
  if (!input.manifest || !Array.isArray(input.manifest.samples) || input.manifest.samples.length === 0) {
    throw new ContractAntiDriftError(
      'ContractSampleCatalog requires a non-empty manifest.samples list.',
    );
  }

  const entriesByFile = new Map<string, SampleManifestEntry>();
  for (const entry of input.manifest.samples) {
    const cleanFile = entry.file.trim();
    if (!cleanFile) {
      throw new ContractAntiDriftError('Manifest contains an entry with an empty sample file path.');
    }
    if (
      entry.kind === 'openapi' &&
      (!entry.spec || entry.spec.trim().length === 0 || !entry.schema || entry.schema.trim().length === 0)
    ) {
      throw new ContractAntiDriftError(
        `OpenAPI golden sample "${cleanFile}" must declare non-empty "spec" and "schema" fields in manifest.`,
      );
    }
    entriesByFile.set(cleanFile, { ...entry, file: cleanFile });
  }

  const frozenPayloads = new Map<string, unknown>();
  for (const [rawKey, payload] of Object.entries(input.samplePayloads)) {
    const key = rawKey.trim();
    if (!entriesByFile.has(key)) {
      throw new ContractAntiDriftError(
        `Sample payload "${key}" is not declared in contracts sample manifest.`,
      );
    }
    frozenPayloads.set(key, deepFreezeClone(payload));
  }

  const refusalDefinitions = new Map<string, RefusalCatalogEntry>();
  for (const [code, def] of Object.entries(input.refusals.refusals ?? {})) {
    if (!Number.isInteger(def.status) || def.status < 400 || def.status > 599) {
      throw new ContractAntiDriftError(
        `Refusal "${code}" must declare an HTTP 4xx/5xx integer status (got ${String(def.status)}).`,
      );
    }
    refusalDefinitions.set(code, { ...def });
  }

  return {
    manifestVersion: input.manifest.version,
    hasSample(sampleFile: string): boolean {
      return entriesByFile.has(sampleFile) && frozenPayloads.has(sampleFile);
    },
    resolveOpenApiSample(sampleFile: string): unknown {
      const entry = entriesByFile.get(sampleFile);
      if (!entry) {
        throw new ContractAntiDriftError(
          `Golden sample "${sampleFile}" is not registered in contracts sample manifest.`,
        );
      }
      if (entry.kind !== 'openapi') {
        throw new ContractAntiDriftError(
          `Sample "${sampleFile}" has kind "${entry.kind}"; expected "openapi" for 2xx HTTP handlers.`,
        );
      }
      if (!frozenPayloads.has(sampleFile)) {
        throw new ContractAntiDriftError(
          `Golden sample "${sampleFile}" is listed in manifest but its JSON payload was not loaded.`,
        );
      }
      return structuredClone(frozenPayloads.get(sampleFile));
    },
    resolveRefusal(refusalCode: string, sampleFile?: string): ResolvedRefusalFixture {
      const def = refusalDefinitions.get(refusalCode);
      if (!def) {
        throw new ContractAntiDriftError(
          `Refusal code "${refusalCode}" is not defined in contracts refusals catalog.`,
        );
      }
      if (sampleFile === undefined) {
        return {
          code: refusalCode,
          status: def.status,
          payload: Object.freeze({ refusal: refusalCode }),
        };
      }
      const entry = entriesByFile.get(sampleFile);
      if (!entry) {
        throw new ContractAntiDriftError(
          `Refusal sample "${sampleFile}" is not registered in contracts sample manifest.`,
        );
      }
      if (entry.kind !== 'refusal') {
        throw new ContractAntiDriftError(
          `Sample "${sampleFile}" has kind "${entry.kind}"; expected "refusal" for refusal HTTP handlers.`,
        );
      }
      if (!frozenPayloads.has(sampleFile)) {
        throw new ContractAntiDriftError(
          `Refusal sample "${sampleFile}" is listed in manifest but its JSON payload was not loaded.`,
        );
      }
      const payload = structuredClone(frozenPayloads.get(sampleFile));
      if (
        typeof payload !== 'object' ||
        payload === null ||
        Array.isArray(payload) ||
        typeof (payload as { refusal?: unknown }).refusal !== 'string' ||
        (payload as { refusal: string }).refusal !== refusalCode
      ) {
        throw new ContractAntiDriftError(
          `Refusal sample "${sampleFile}" must declare refusal "${refusalCode}".`,
        );
      }
      return {
        code: refusalCode,
        status: def.status,
        payload,
        sampleFile,
      };
    },
  };
}

export type MockHttpMethod = 'get' | 'post' | 'put' | 'patch' | 'delete';

export interface RequestInspectionContext {
  readonly request: Request;
  readonly params: PathParams;
}

export interface UseSampleHandlerOptions {
  readonly method: MockHttpMethod;
  readonly path: string;
  readonly sample: string;
  readonly status?: number;
  readonly headers?: Readonly<Record<string, string>>;
  readonly assertRequestSample?: string;
  readonly onRequest?: (ctx: RequestInspectionContext) => void | Promise<void>;
}

export interface UseRefusalHandlerOptions {
  readonly method: MockHttpMethod;
  readonly path: string;
  readonly refusal: string;
  readonly sample?: string;
  readonly retryAfterSeconds?: number;
  readonly headers?: Readonly<Record<string, string>>;
  readonly onRequest?: (ctx: RequestInspectionContext) => void | Promise<void>;
}

export interface ScenarioGuardContext {
  readonly title: string;
  readonly isNoHttp: boolean;
  readonly noHttpReason?: string;
}

export interface ConsumedContractHandlerRecord {
  readonly kind: 'sample' | 'refusal';
  readonly identifier: string;
  readonly method: string;
  readonly path: string;
}

export interface ContractTestServer {
  readonly catalog: ContractSampleCatalog;
  start(): void;
  stop(): void;
  reset(): void;
  useSample(options: UseSampleHandlerOptions): void;
  useRefusal(options: UseRefusalHandlerOptions): void;
  beginScenario(context: ScenarioGuardContext): void;
  endScenarioVerification(): void;
  getConsumedHandlers(): ReadonlyArray<ConsumedContractHandlerRecord>;
}

/**
 * Wraps MSW `setupServer()` with strict contract-sample/refusal enforcement:
 * 1. `onUnhandledRequest: 'error'` + unhandled-request failure propagation even if application code catches `fetch`.
 * 2. Every non-`@no-http` scenario MUST consume >= 1 registered golden sample or refusal handler.
 * 3. Every `@no-http` scenario MUST include a `# no-http: <reason>` justification and MUST perform 0 HTTP requests.
 */
export function createContractTestServer(options: {
  readonly catalog: ContractSampleCatalog;
}): ContractTestServer {
  const { catalog } = options;
  const mswServer = setupServer();

  let started = false;
  let activeScenario: ScenarioGuardContext | null = null;
  let consumedHandlers: ConsumedContractHandlerRecord[] = [];
  let attemptedRequests: string[] = [];
  let unhandledRequests: string[] = [];
  let contractAssertionFailures: string[] = [];

  mswServer.events.on('request:start', ({ request }) => {
    attemptedRequests.push(`${request.method} ${request.url}`);
  });

  mswServer.events.on('request:unhandled', ({ request }) => {
    unhandledRequests.push(`${request.method} ${request.url}`);
  });

  function ensureSuccessStatus(status: number): void {
    if (!Number.isInteger(status) || status < 200 || status > 299) {
      throw new ContractAntiDriftError(
        `useSample requires a 2xx HTTP status code (got ${String(status)}); use useRefusal for 4xx/5xx refusals.`,
      );
    }
  }

  return {
    catalog,
    start(): void {
      if (!started) {
        mswServer.listen({ onUnhandledRequest: 'error' });
        started = true;
      }
    },
    stop(): void {
      if (started) {
        mswServer.close();
        started = false;
      }
      activeScenario = null;
    },
    reset(): void {
      mswServer.resetHandlers();
      consumedHandlers = [];
      attemptedRequests = [];
      unhandledRequests = [];
      contractAssertionFailures = [];
      activeScenario = null;
    },
    useSample(handlerOpts: UseSampleHandlerOptions): void {
      const status = handlerOpts.status ?? 200;
      ensureSuccessStatus(status);
      const responsePayload = catalog.resolveOpenApiSample(handlerOpts.sample);
      const expectedReqPayload = handlerOpts.assertRequestSample
        ? catalog.resolveOpenApiSample(handlerOpts.assertRequestSample)
        : undefined;

      const registerFn = http[handlerOpts.method];
      mswServer.use(
        registerFn(handlerOpts.path, async ({ request, params }) => {
          if (activeScenario?.isNoHttp) {
            return HttpResponse.error();
          }

          if (expectedReqPayload !== undefined) {
            const actualBody = await request.clone().json().catch(() => Symbol('invalid-json'));
            if (!deepEqualJson(actualBody, expectedReqPayload)) {
              contractAssertionFailures.push(
                `Request payload to ${handlerOpts.method.toUpperCase()} ${handlerOpts.path} diverged from golden request sample "${handlerOpts.assertRequestSample}".`,
              );
            }
          }

          await handlerOpts.onRequest?.({ request: request.clone(), params });

          consumedHandlers.push({
            kind: 'sample',
            identifier: handlerOpts.sample,
            method: handlerOpts.method.toUpperCase(),
            path: handlerOpts.path,
          });

          return HttpResponse.json(structuredClone(responsePayload) as Record<string, unknown>, {
            status,
            ...(handlerOpts.headers ? { headers: { ...handlerOpts.headers } } : {}),
          });
        }),
      );
    },
    useRefusal(handlerOpts: UseRefusalHandlerOptions): void {
      const resolved = catalog.resolveRefusal(handlerOpts.refusal, handlerOpts.sample);
      const registerFn = http[handlerOpts.method];
      const mergedHeaders: Record<string, string> = {
        ...(handlerOpts.headers ?? {}),
      };
      if (handlerOpts.retryAfterSeconds !== undefined) {
        mergedHeaders['Retry-After'] = String(handlerOpts.retryAfterSeconds);
      }

      mswServer.use(
        registerFn(handlerOpts.path, async ({ request, params }) => {
          if (activeScenario?.isNoHttp) {
            return HttpResponse.error();
          }

          await handlerOpts.onRequest?.({ request: request.clone(), params });

          consumedHandlers.push({
            kind: 'refusal',
            identifier: resolved.sampleFile
              ? `${resolved.code}:${resolved.sampleFile}`
              : resolved.code,
            method: handlerOpts.method.toUpperCase(),
            path: handlerOpts.path,
          });

          return HttpResponse.json(structuredClone(resolved.payload) as Record<string, unknown>, {
            status: resolved.status,
            ...(Object.keys(mergedHeaders).length > 0 ? { headers: mergedHeaders } : {}),
          });
        }),
      );
    },
    beginScenario(context: ScenarioGuardContext): void {
      if (!started) {
        this.start();
      }
      mswServer.resetHandlers();
      consumedHandlers = [];
      attemptedRequests = [];
      unhandledRequests = [];
      contractAssertionFailures = [];

      if (context.isNoHttp && (!context.noHttpReason || context.noHttpReason.trim().length === 0)) {
        activeScenario = null;
        throw new ContractAntiDriftError(
          `Scenario "${context.title}" is tagged @no-http without an adjacent "# no-http: <reason>" justification comment.`,
        );
      }
      activeScenario = context;
    },
    endScenarioVerification(): void {
      const finishedScenario = activeScenario;
      const snapshotConsumed = [...consumedHandlers];
      const snapshotAttempted = [...attemptedRequests];
      const snapshotUnhandled = [...unhandledRequests];
      const snapshotContractFailures = [...contractAssertionFailures];

      mswServer.resetHandlers();
      consumedHandlers = [];
      attemptedRequests = [];
      unhandledRequests = [];
      contractAssertionFailures = [];
      activeScenario = null;

      if (!finishedScenario) {
        return;
      }

      if (snapshotContractFailures.length > 0) {
        throw new ContractAntiDriftError(snapshotContractFailures.join(' | '));
      }

      if (finishedScenario.isNoHttp) {
        if (snapshotAttempted.length > 0) {
          throw new ContractAntiDriftError(
            `Scenario "${finishedScenario.title}" is tagged @no-http (# no-http: ${finishedScenario.noHttpReason}) but attempted ${snapshotAttempted.length} HTTP request(s): ${snapshotAttempted.join(', ')}.`,
          );
        }
        return;
      }

      if (snapshotUnhandled.length > 0) {
        throw new ContractAntiDriftError(
          `Scenario "${finishedScenario.title}" issued ${snapshotUnhandled.length} unhandled HTTP request(s) without a registered contract sample/refusal handler: ${snapshotUnhandled.join(', ')}.`,
        );
      }

      if (snapshotConsumed.length === 0) {
        throw new ContractAntiDriftError(
          `Scenario "${finishedScenario.title}" completed without consuming any registered contract golden sample or refusal MSW handler. Tag pure client-only scenarios explicitly with @no-http and "# no-http: <reason>".`,
        );
      }
    },
    getConsumedHandlers(): ReadonlyArray<ConsumedContractHandlerRecord> {
      return [...consumedHandlers];
    },
  };
}
