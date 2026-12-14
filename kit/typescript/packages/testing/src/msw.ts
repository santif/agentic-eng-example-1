import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { isAbsolute, join, relative, resolve, sep } from 'node:path';

import { cleanup } from '@testing-library/react';
import { HttpResponse, http, type PathParams } from 'msw';
import { setupServer } from 'msw/node';
import YAML from 'yaml';

import { ContractAntiDriftError } from './errors.js';

export { ContractAntiDriftError };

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

export interface LoadContractSampleCatalogOptions {
  readonly contractsRoot: string;
}

export interface ResolvedRefusalFixture {
  readonly code: string;
  readonly status: number;
  readonly payload: unknown;
  readonly sampleFile?: string;
}

export interface ContractSampleCatalog {
  readonly manifestVersion: string;
  readonly contractsRoot: string;
  hasSample(sampleFile: string): boolean;
  resolveOpenApiSample(sampleFile: string): unknown;
  resolveRefusal(refusalCode: string, sampleFile?: string): ResolvedRefusalFixture;
}

const VERIFIED_CATALOGS = new WeakSet<ContractSampleCatalog>();
const VERIFIED_SERVERS = new WeakSet<ContractTestServer>();

export function isVerifiedContractSampleCatalog(
  candidate: unknown,
): candidate is ContractSampleCatalog {
  return (
    typeof candidate === 'object' &&
    candidate !== null &&
    VERIFIED_CATALOGS.has(candidate as ContractSampleCatalog)
  );
}

export function isVerifiedContractTestServer(
  candidate: unknown,
): candidate is ContractTestServer {
  return (
    typeof candidate === 'object' &&
    candidate !== null &&
    VERIFIED_SERVERS.has(candidate as ContractTestServer)
  );
}

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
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
  if (isPlainObject(left) && isPlainObject(right)) {
    const leftKeys = Object.keys(left).sort();
    const rightKeys = Object.keys(right).sort();
    if (leftKeys.length !== rightKeys.length) {
      return false;
    }
    return leftKeys.every(
      (key, idx) => key === rightKeys[idx] && deepEqualJson(left[key], right[key]),
    );
  }
  return false;
}

function resolveContainedFile(boundaryDir: string, relativePath: string, label: string): string {
  const trimmed = relativePath.trim();
  if (!trimmed || isAbsolute(trimmed)) {
    throw new ContractAntiDriftError(
      `${label} "${relativePath}" must be a non-empty relative path inside "${boundaryDir}".`,
    );
  }
  const resolved = resolve(boundaryDir, trimmed);
  const rel = relative(boundaryDir, resolved);
  const parentPrefix = ['..', sep].join('');
  if (!rel || rel === '..' || rel.startsWith(parentPrefix) || isAbsolute(rel)) {
    throw new ContractAntiDriftError(
      `${label} "${relativePath}" escapes boundary directory "${boundaryDir}".`,
    );
  }
  if (!existsSync(resolved) || !statSync(resolved).isFile()) {
    throw new ContractAntiDriftError(
      `${label} "${relativePath}" does not exist on disk at "${resolved}".`,
    );
  }
  return resolved;
}

function collectJsonFilesRecursive(rootDir: string, currentDir: string): string[] {
  const found: string[] = [];
  for (const entryName of readdirSync(currentDir)) {
    const fullPath = join(currentDir, entryName);
    const st = statSync(fullPath);
    if (st.isDirectory()) {
      found.push(...collectJsonFilesRecursive(rootDir, fullPath));
    } else if (st.isFile() && entryName.endsWith('.json')) {
      const relPosix = relative(rootDir, fullPath).split(sep).join('/');
      if (relPosix !== 'manifest.json') {
        found.push(relPosix);
      }
    }
  }
  return found.sort();
}

interface InternalCatalogBuildInput {
  readonly contractsRoot: string;
  readonly manifest: ContractSampleManifest;
  readonly samplePayloads: ReadonlyMap<string, unknown>;
  readonly refusalDefinitions: ReadonlyMap<string, RefusalCatalogEntry>;
}

function buildVerifiedCatalog(input: InternalCatalogBuildInput): ContractSampleCatalog {
  const entriesByFile = new Map<string, SampleManifestEntry>();
  for (const entry of input.manifest.samples) {
    entriesByFile.set(entry.file, Object.freeze({ ...entry }));
  }

  const catalog: ContractSampleCatalog = Object.freeze({
    manifestVersion: input.manifest.version,
    contractsRoot: input.contractsRoot,
    hasSample(sampleFile: string): boolean {
      return entriesByFile.has(sampleFile) && input.samplePayloads.has(sampleFile);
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
      if (!input.samplePayloads.has(sampleFile)) {
        throw new ContractAntiDriftError(
          `Golden sample "${sampleFile}" is listed in manifest but missing from loaded payloads.`,
        );
      }
      return structuredClone(input.samplePayloads.get(sampleFile));
    },
    resolveRefusal(refusalCode: string, sampleFile?: string): ResolvedRefusalFixture {
      const def = input.refusalDefinitions.get(refusalCode);
      if (!def) {
        throw new ContractAntiDriftError(
          `Refusal code "${refusalCode}" is not defined in contracts refusals.yaml.`,
        );
      }
      if (sampleFile === undefined) {
        return Object.freeze({
          code: refusalCode,
          status: def.status,
          payload: Object.freeze({ refusal: refusalCode }),
        });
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
      const payload = structuredClone(input.samplePayloads.get(sampleFile));
      if (
        !isPlainObject(payload) ||
        typeof payload.refusal !== 'string' ||
        payload.refusal !== refusalCode
      ) {
        throw new ContractAntiDriftError(
          `Refusal sample "${sampleFile}" must declare refusal "${refusalCode}".`,
        );
      }
      return Object.freeze({
        code: refusalCode,
        status: def.status,
        payload: deepFreezeClone(payload),
        sampleFile,
      });
    },
  });

  VERIFIED_CATALOGS.add(catalog);
  return catalog;
}

/**
 * Loads and validates `samples/manifest.json`, `refusals.yaml`, every declared golden sample JSON file,
 * and every referenced `spec`/`schema` path directly from `contractsRoot` on disk.
 * Rejects unlisted `.json` files under `samples/`, missing files, invalid YAML/JSON, or forged catalogs.
 */
export function loadContractSampleCatalog(
  options: LoadContractSampleCatalogOptions,
): ContractSampleCatalog {
  if (!options || typeof options.contractsRoot !== 'string' || !options.contractsRoot.trim()) {
    throw new ContractAntiDriftError(
      'loadContractSampleCatalog requires a non-empty contractsRoot directory path.',
    );
  }

  const rootDir = resolve(options.contractsRoot);
  if (!existsSync(rootDir) || !statSync(rootDir).isDirectory()) {
    throw new ContractAntiDriftError(
      `contractsRoot "${options.contractsRoot}" does not exist or is not a directory.`,
    );
  }

  const samplesDir = join(rootDir, 'samples');
  if (!existsSync(samplesDir) || !statSync(samplesDir).isDirectory()) {
    throw new ContractAntiDriftError(
      `contractsRoot "${rootDir}" is missing required "samples/" directory.`,
    );
  }

  const manifestPath = resolveContainedFile(samplesDir, 'manifest.json', 'Sample manifest');
  const refusalsPath = resolveContainedFile(rootDir, 'refusals.yaml', 'Refusals catalog');

  let parsedManifestRaw: unknown;
  try {
    parsedManifestRaw = JSON.parse(readFileSync(manifestPath, 'utf8'));
  } catch (err) {
    throw new ContractAntiDriftError(
      `Failed to parse JSON in "${manifestPath}": ${err instanceof Error ? err.message : String(err)}`,
    );
  }

  if (
    !isPlainObject(parsedManifestRaw) ||
    typeof parsedManifestRaw.version !== 'string' ||
    !parsedManifestRaw.version.trim() ||
    !Array.isArray(parsedManifestRaw.samples) ||
    parsedManifestRaw.samples.length === 0
  ) {
    throw new ContractAntiDriftError(
      `Sample manifest "${manifestPath}" must declare a non-empty string "version" and non-empty "samples" array.`,
    );
  }

  let parsedRefusalsRaw: unknown;
  try {
    parsedRefusalsRaw = YAML.parse(readFileSync(refusalsPath, 'utf8'));
  } catch (err) {
    throw new ContractAntiDriftError(
      `Failed to parse YAML in "${refusalsPath}": ${err instanceof Error ? err.message : String(err)}`,
    );
  }

  if (!isPlainObject(parsedRefusalsRaw) || !isPlainObject(parsedRefusalsRaw.refusals)) {
    throw new ContractAntiDriftError(
      `Refusals catalog "${refusalsPath}" must declare a top-level "refusals" mapping.`,
    );
  }

  const refusalDefinitions = new Map<string, RefusalCatalogEntry>();
  for (const [code, rawDef] of Object.entries(parsedRefusalsRaw.refusals)) {
    if (!isPlainObject(rawDef)) {
      throw new ContractAntiDriftError(`Refusal "${code}" in "${refusalsPath}" must be an object.`);
    }
    const status = rawDef.status;
    if (typeof status !== 'number' || !Number.isInteger(status) || status < 400 || status > 599) {
      throw new ContractAntiDriftError(
        `Refusal "${code}" in "${refusalsPath}" must declare an HTTP 4xx/5xx integer status (got ${String(status)}).`,
      );
    }
    refusalDefinitions.set(
      code,
      Object.freeze({
        status,
        ...(typeof rawDef.scope === 'string' ? { scope: rawDef.scope } : {}),
        ...(typeof rawDef.description === 'string' ? { description: rawDef.description } : {}),
      }),
    );
  }

  const normalizedEntries: SampleManifestEntry[] = [];
  const seenSampleFiles = new Set<string>();
  const samplePayloads = new Map<string, unknown>();

  for (const rawEntry of parsedManifestRaw.samples) {
    if (!isPlainObject(rawEntry) || typeof rawEntry.file !== 'string' || typeof rawEntry.kind !== 'string') {
      throw new ContractAntiDriftError(
        `Every entry in "${manifestPath}" must declare string "file" and "kind" fields.`,
      );
    }
    const cleanFile = rawEntry.file.trim().replace(/\\/g, '/');
    if (!cleanFile || !cleanFile.endsWith('.json')) {
      throw new ContractAntiDriftError(
        `Sample entry "${rawEntry.file}" in "${manifestPath}" must reference a ".json" file.`,
      );
    }
    if (seenSampleFiles.has(cleanFile)) {
      throw new ContractAntiDriftError(
        `Duplicate sample entry "${cleanFile}" in "${manifestPath}".`,
      );
    }
    if (rawEntry.kind !== 'openapi' && rawEntry.kind !== 'refusal' && rawEntry.kind !== 'event') {
      throw new ContractAntiDriftError(
        `Sample "${cleanFile}" declares unsupported kind "${rawEntry.kind}".`,
      );
    }

    const sampleDiskPath = resolveContainedFile(samplesDir, cleanFile, 'Golden sample file');
    let payload: unknown;
    try {
      payload = JSON.parse(readFileSync(sampleDiskPath, 'utf8'));
    } catch (err) {
      throw new ContractAntiDriftError(
        `Failed to parse JSON in golden sample "${sampleDiskPath}": ${err instanceof Error ? err.message : String(err)}`,
      );
    }

    const spec = typeof rawEntry.spec === 'string' ? rawEntry.spec.trim() : undefined;
    const schema = typeof rawEntry.schema === 'string' ? rawEntry.schema.trim() : undefined;

    if (rawEntry.kind === 'openapi') {
      if (!spec || !schema) {
        throw new ContractAntiDriftError(
          `OpenAPI golden sample "${cleanFile}" must declare non-empty "spec" and "schema" fields.`,
        );
      }
      resolveContainedFile(rootDir, spec, `OpenAPI spec for sample "${cleanFile}"`);
    } else if (rawEntry.kind === 'event') {
      if (!schema) {
        throw new ContractAntiDriftError(
          `Event golden sample "${cleanFile}" must declare a non-empty "schema" path.`,
        );
      }
      resolveContainedFile(rootDir, schema, `Event schema for sample "${cleanFile}"`);
    } else if (rawEntry.kind === 'refusal') {
      if (
        !isPlainObject(payload) ||
        typeof payload.refusal !== 'string' ||
        !refusalDefinitions.has(payload.refusal)
      ) {
        throw new ContractAntiDriftError(
          `Refusal sample "${cleanFile}" must declare a "refusal" code registered in refusals.yaml.`,
        );
      }
    }

    seenSampleFiles.add(cleanFile);
    samplePayloads.set(cleanFile, deepFreezeClone(payload));
    normalizedEntries.push(
      Object.freeze({
        file: cleanFile,
        kind: rawEntry.kind,
        ...(spec !== undefined ? { spec } : {}),
        ...(schema !== undefined ? { schema } : {}),
      }),
    );
  }

  const diskSampleJsonFiles = collectJsonFilesRecursive(samplesDir, samplesDir);
  const unlistedFiles = diskSampleJsonFiles.filter((rel) => !seenSampleFiles.has(rel));
  if (unlistedFiles.length > 0) {
    throw new ContractAntiDriftError(
      `Found unlisted JSON file(s) under "${samplesDir}" absent from manifest.json: ${unlistedFiles.join(', ')}.`,
    );
  }

  return buildVerifiedCatalog({
    contractsRoot: rootDir,
    manifest: Object.freeze({
      version: parsedManifestRaw.version.trim(),
      samples: Object.freeze(normalizedEntries),
    }),
    samplePayloads,
    refusalDefinitions,
  });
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

export interface UseNoContentHandlerOptions {
  readonly method: MockHttpMethod;
  readonly path: string;
  readonly headers?: Readonly<Record<string, string>>;
  readonly assertRequestSample?: string;
  readonly onRequest?: (ctx: RequestInspectionContext) => void | Promise<void>;
}

export interface ScenarioGuardContext {
  readonly title: string;
  readonly isNoHttp: boolean;
  readonly noHttpReason?: string;
}

export interface ConsumedContractHandlerRecord {
  readonly kind: 'sample' | 'refusal' | 'no-content';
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
  useNoContent(options: UseNoContentHandlerOptions): void;
  beginScenario(context: ScenarioGuardContext): void;
  endScenarioVerification(): void;
  getConsumedHandlers(): ReadonlyArray<ConsumedContractHandlerRecord>;
}

/**
 * Wraps MSW `setupServer()` with strict contract-sample/refusal enforcement:
 * 0. Requires an authentic on-disk `ContractSampleCatalog` sealed in `VERIFIED_CATALOGS`.
 * 1. `onUnhandledRequest: 'error'` + unhandled-request failure propagation even if UI code catches `fetch`.
 * 2. Every non-`@no-http` scenario MUST consume >= 1 registered golden sample or refusal handler.
 * 3. Every `@no-http` scenario MUST include a `# no-http: <reason>` justification and MUST perform 0 HTTP requests.
 */
export function createContractTestServer(options: {
  readonly catalog: ContractSampleCatalog;
}): ContractTestServer {
  if (!options || !isVerifiedContractSampleCatalog(options.catalog)) {
    throw new ContractAntiDriftError(
      'createContractTestServer requires an authentic ContractSampleCatalog created by loadContractSampleCatalog({ contractsRoot }).',
    );
  }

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
    if (status === 204 || status === 205) {
      throw new ContractAntiDriftError(
        `useSample cannot emit null-body HTTP status ${String(status)}; use useNoContent for 204 No Content responses.`,
      );
    }
    if (!Number.isInteger(status) || status < 200 || status > 299) {
      throw new ContractAntiDriftError(
        `useSample requires a 2xx HTTP status code (got ${String(status)}); use useRefusal for 4xx/5xx refusals.`,
      );
    }
  }

  const server: ContractTestServer = Object.freeze({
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
    useNoContent(handlerOpts: UseNoContentHandlerOptions): void {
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
            kind: 'no-content',
            identifier: '204-no-content',
            method: handlerOpts.method.toUpperCase(),
            path: handlerOpts.path,
          });

          return new HttpResponse(null, {
            status: 204,
            ...(handlerOpts.headers ? { headers: { ...handlerOpts.headers } } : {}),
          });
        }),
      );
    },
    beginScenario(context: ScenarioGuardContext): void {
      if (!started) {
        server.start();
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
  });

  VERIFIED_SERVERS.add(server);
  return server;
}

export interface WithContractTestOptions {
  readonly isNoHttp?: boolean;
  readonly noHttpReason?: string;
}

/**
 * Executes a deterministic Vitest contract/UI test callback inside `server.beginScenario` and
 * `server.endScenarioVerification()`, guaranteeing React Testing Library DOM `cleanup()`, MSW handler
 * reset, and strict verification that at least one registered golden sample/refusal/no-content handler
 * was consumed and zero unhandled HTTP requests occurred.
 */
export async function withContractTest<T>(
  server: ContractTestServer,
  title: string,
  fn: () => T | Promise<T>,
  options?: WithContractTestOptions,
): Promise<T> {
  if (!isVerifiedContractTestServer(server)) {
    throw new ContractAntiDriftError(
      'withContractTest requires an authentic ContractTestServer created by createContractTestServer().',
    );
  }
  const cleanTitle = typeof title === 'string' ? title.trim() : '';
  if (!cleanTitle) {
    throw new ContractAntiDriftError('withContractTest requires a non-empty test scenario title.');
  }

  server.beginScenario({
    title: cleanTitle,
    isNoHttp: options?.isNoHttp ?? false,
    ...(options?.noHttpReason !== undefined ? { noHttpReason: options.noHttpReason } : {}),
  });

  let primaryError: unknown = null;
  let hasResult = false;
  let result!: T;
  try {
    result = await fn();
    hasResult = true;
  } catch (err) {
    primaryError = err;
  } finally {
    cleanup();
    try {
      server.endScenarioVerification();
    } catch (guardErr) {
      if (!primaryError) {
        primaryError = guardErr;
      }
    }
  }

  if (primaryError) {
    throw primaryError;
  }
  if (!hasResult) {
    throw new ContractAntiDriftError(
      `withContractTest("${cleanTitle}") did not complete normally.`,
    );
  }
  return result;
}
