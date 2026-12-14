import {
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  rmSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import { createRequire } from 'node:module';
import { homedir } from 'node:os';
import { dirname, isAbsolute, join, relative, resolve, sep } from 'node:path';

import {
  chromium,
  type Browser,
  type BrowserContext,
  type Locator,
  type Page,
  type Request as PlaywrightRequest,
} from 'playwright-core';

import {
  BrowserVerificationIntegrityError,
  PhaseBoundaryViolationError,
  StepBlockedError,
  StepInconclusiveError,
} from './errors.js';
import {
  computeTreeSha256,
  isVerifiedGherkinFeatureSpec,
  loadFeatureSpec,
  parseFeatureSource,
  sha256Hex,
  type ComputeTreeSha256Options,
  type GherkinStepKeyword,
  type GherkinStepPhase,
  type LoadedGherkinFeatureSpec,
  type ParsedGherkinScenario,
  type ParsedGherkinStep,
} from './gherkin-spec.js';

export {
  BrowserVerificationIntegrityError,
  PhaseBoundaryViolationError,
  StepBlockedError,
  StepInconclusiveError,
  computeTreeSha256,
  isVerifiedGherkinFeatureSpec,
  loadFeatureSpec,
  parseFeatureSource,
  sha256Hex,
  type ComputeTreeSha256Options,
  type GherkinStepKeyword,
  type GherkinStepPhase,
  type LoadedGherkinFeatureSpec,
};

export type VerificationMode = 'portal-browser' | 'cross-actor-journey';
export type VerificationVerdictStatus = 'PASS' | 'FAIL' | 'BLOCKED' | 'INCONCLUSIVE';
export type VerificationStepStatus = VerificationVerdictStatus | 'SKIPPED';
export type VerificationStepScope = 'feature-background' | 'rule-background' | 'scenario';
export type BrowserColorScheme = 'light' | 'dark';

export type AriaRoleName = Parameters<Page['getByRole']>[0];

export const VALID_ASSERTION_KINDS = [
  'expectVisibleByRole',
  'expectFocusedByRole',
  'expectTextVisible',
  'expectHidden',
  'expectElementCount',
  'expectOrderedTexts',
  'expectPathname',
  'expectInputValueByLabel',
  'expectAxeClean',
] as const;

export type EvidenceAssertionKind = (typeof VALID_ASSERTION_KINDS)[number];

export interface EvidenceAssertionRecord {
  readonly kind: EvidenceAssertionKind;
  readonly expected: unknown;
  readonly observed: unknown;
  readonly passed: boolean;
}

export interface EvidenceStepRecord {
  readonly scope: VerificationStepScope;
  readonly keyword: GherkinStepKeyword;
  readonly phase: GherkinStepPhase;
  readonly text: string;
  readonly line: number;
  readonly status: VerificationStepStatus;
  readonly actions: ReadonlyArray<string>;
  readonly assertions: ReadonlyArray<EvidenceAssertionRecord>;
  readonly screenshots: ReadonlyArray<string>;
  readonly aria_snapshot: string | null;
}

export interface EvidenceAxeViolationSummary {
  readonly id: string;
  readonly impact: string;
  readonly description: string;
  readonly nodes: number;
}

export interface EvidenceAxeRecord {
  readonly ran: boolean;
  readonly serious_or_critical_violations: number;
  readonly total_violations: number;
  readonly violations: ReadonlyArray<EvidenceAxeViolationSummary>;
}

export interface EvidenceUnexpectedHttpRecord {
  readonly method: string;
  readonly url: string;
  readonly status: number;
}

export interface EvidenceNetworkTraceRecord {
  readonly method: string;
  readonly url: string;
  readonly status: number;
  readonly request_headers: Readonly<Record<string, string>>;
  readonly response_headers: Readonly<Record<string, string>>;
}

export interface EvidenceScenarioRecord {
  readonly title: string;
  readonly line: number;
  readonly rule: string | null;
  readonly status: VerificationVerdictStatus;
  readonly steps: ReadonlyArray<EvidenceStepRecord>;
  readonly axe: EvidenceAxeRecord;
  readonly console_errors: ReadonlyArray<string>;
  readonly page_errors: ReadonlyArray<string>;
  readonly unexpected_http_statuses: ReadonlyArray<EvidenceUnexpectedHttpRecord>;
  readonly failed_requests: ReadonlyArray<string>;
  readonly dangling_requests: ReadonlyArray<string>;
  readonly network_trace: ReadonlyArray<EvidenceNetworkTraceRecord>;
  readonly diagnostic: string | null;
}

export interface EvidenceDocumentRecord {
  readonly schema_version: '1.0';
  readonly mode: VerificationMode;
  readonly portal: string | null;
  readonly base_url: string;
  readonly feature_file: string;
  readonly feature_sha256: string;
  readonly tree_sha256: string;
  readonly started_at: string;
  readonly finished_at: string;
  readonly status: VerificationVerdictStatus;
  readonly scenarios: ReadonlyArray<EvidenceScenarioRecord>;
}

const SENSITIVE_QUERY_PARAM_NAMES = new Set([
  'token',
  'access_token',
  'id_token',
  'refresh_token',
  'code',
  'state',
  'session_state',
  'csrf',
  'csrf_token',
  'secret',
  'password',
  'session',
  'session_id',
  'api_key',
  'apikey',
  'sig',
  'signature',
]);

const JWT_TOKEN_RE =
  /(?:e|\\u0065|%65)(?:y|\\u0079|%79)(?:J|\\u004[aA]|%4[aA])[A-Za-z0-9_-]{8,}(?:\.|%2[eE])[A-Za-z0-9_-]{8,}(?:\.|%2[eE])[A-Za-z0-9_-]{8,}/g;
const RAW_HEADER_LINE_SECRET_RE =
  /(^|[^A-Za-z0-9_-]|\\[rnt])((?:cookie|set-cookie|x-csrf-token)\s*:\s*)((?:[^\\\r\n"]|\\[^rnt"])+)/gim;
const RAW_AUTH_SECRET_RE =
  /(^|[^A-Za-z0-9_-]|\\[rnt])((?:authorization|proxy-authorization)\s*:\s*(?:bearer|basic)\s+)((?:[^\\\s"',;}\r\n]|\\[^rnt"\\])+)/gim;
const SENSITIVE_QUERY_PARAM_RE =
  /([?&](?:token|access_token|id_token|refresh_token|code|state|session_state|csrf|csrf_token|secret|password|session|session_id|api_key|apikey|sig|signature)=)((?:[^&#\\\s"',;})\r\n]|\\[^rnt"\\])+)/gi;
const LEADING_FORM_SECRET_RE =
  /(^|[\r\n"]|\\[rnt"])((?:token|access_token|id_token|refresh_token|session_state|csrf|csrf_token|secret|password|session|session_id|api_key|apikey|sig|signature)=)((?:[^&#\\\s"',;})\r\n]|\\[^rnt"\\])+)/gim;
const LEADING_FORM_CODE_STATE_AMP_RE =
  /(^|[\r\n"]|\\[rnt"])((?:code|state)=)((?:[^&#\\\s"',;})\r\n]|\\[^rnt"\\])+)(?=&)/gim;
const JSON_KV_SECRET_RE =
  /(\\"(?:cookie|set-cookie|authorization|proxy-authorization|x-csrf-token|csrf_token|csrf)\\"\s*:\s*\\"|"(?:cookie|set-cookie|authorization|proxy-authorization|x-csrf-token|csrf_token|csrf)"\s*:\s*")((?:[^\\"]|\\[^"\\])+)(\\"|")/gi;
const MULTIPART_FORM_SECRET_RE =
  /(content-disposition\s*:\s*form-data\s*;[^\r\n]*?\bname\s*=\s*(?:\\"|["'])?(?:access_token|id_token|refresh_token|token|session_state|session_id|session|x-csrf-token|csrf_token|csrf|proxy-authorization|authorization|api_key|apikey|signature|sig|password|secret|cookie|code|state)(?:\\"|["']|[;\s\r\n])[^\r\n]*\r?\n(?:[A-Za-z0-9_-]+\s*:[^\r\n]*\r?\n)*\r?\n)((?!--)[^\r\n]+(?:\r?\n(?!--)[^\r\n]+)*)/gi;
const ESCAPED_MULTIPART_FORM_SECRET_RE =
  /(content-disposition\s*:\s*form-data\s*;(?:(?!\\[rn]).)*?\bname\s*=\s*(?:\\"|["'])?(?:access_token|id_token|refresh_token|token|session_state|session_id|session|x-csrf-token|csrf_token|csrf|proxy-authorization|authorization|api_key|apikey|signature|sig|password|secret|cookie|code|state)(?:\\"|["';\s]|(?=\\[rn]))(?:(?!\\[rn]).)*(?:\\r\\n|\\n)(?:[A-Za-z0-9_-]+\s*:(?:(?!\\[rn]).)*(?:\\r\\n|\\n))*(?:\\r\\n|\\n))((?!--)(?:(?!\\[rn]|["\\]).)+)/gi;

export function isSensitiveHeaderOrCookieName(headerOrCookieName: string): boolean {
  const lower = headerOrCookieName.trim().toLowerCase();
  return (
    lower === 'cookie' ||
    lower === 'set-cookie' ||
    lower === 'authorization' ||
    lower === 'proxy-authorization' ||
    lower === 'x-csrf-token' ||
    lower.endsWith('csrf-token')
  );
}

export function isSensitiveQueryParamName(paramName: string): boolean {
  return SENSITIVE_QUERY_PARAM_NAMES.has(paramName.trim().toLowerCase());
}

export function redactSensitiveUrl(rawUrl: string): string {
  return rawUrl
    .replace(JWT_TOKEN_RE, '[REDACTED]')
    .replace(SENSITIVE_QUERY_PARAM_RE, '$1[REDACTED]');
}

export function redactSensitiveText(input: string): string {
  return input
    .replace(JWT_TOKEN_RE, '[REDACTED]')
    .replace(SENSITIVE_QUERY_PARAM_RE, '$1[REDACTED]')
    .replace(LEADING_FORM_SECRET_RE, '$1$2[REDACTED]')
    .replace(LEADING_FORM_CODE_STATE_AMP_RE, '$1$2[REDACTED]')
    .replace(MULTIPART_FORM_SECRET_RE, '$1[REDACTED]')
    .replace(ESCAPED_MULTIPART_FORM_SECRET_RE, '$1[REDACTED]')
    .replace(RAW_HEADER_LINE_SECRET_RE, '$1$2[REDACTED]')
    .replace(RAW_AUTH_SECRET_RE, '$1$2[REDACTED]')
    .replace(JSON_KV_SECRET_RE, '$1[REDACTED]$3');
}

export function redactHeadersMap(
  headers: Readonly<Record<string, string>>,
): Record<string, string> {
  const redacted: Record<string, string> = {};
  for (const key of Object.keys(headers).sort()) {
    const lowerKey = key.toLowerCase();
    const rawVal = headers[key] ?? '';
    redacted[lowerKey] = isSensitiveHeaderOrCookieName(lowerKey)
      ? '[REDACTED]'
      : redactSensitiveText(rawVal);
  }
  return redacted;
}

export function redactHarJson(harValue: unknown): unknown {
  const cloned = structuredClone(harValue);
  if (typeof cloned !== 'object' || cloned === null) {
    return cloned;
  }
  const log = (cloned as { log?: { entries?: unknown[] } }).log;
  if (!log || !Array.isArray(log.entries)) {
    return cloned;
  }

  for (const entry of log.entries) {
    if (typeof entry !== 'object' || entry === null) {
      continue;
    }
    const rec = entry as Record<string, unknown>;
    for (const side of ['request', 'response'] as const) {
      const msg = rec[side];
      if (typeof msg !== 'object' || msg === null) {
        continue;
      }
      const msgObj = msg as Record<string, unknown>;
      if (typeof msgObj.url === 'string') {
        msgObj.url = redactSensitiveUrl(msgObj.url);
      }
      if (typeof msgObj.redirectURL === 'string') {
        msgObj.redirectURL = redactSensitiveUrl(msgObj.redirectURL);
      }
      if (Array.isArray(msgObj.queryString)) {
        for (const q of msgObj.queryString) {
          if (typeof q === 'object' && q !== null) {
            const qRec = q as { name?: unknown; value?: unknown };
            if (typeof qRec.name === 'string' && typeof qRec.value === 'string') {
              qRec.value = isSensitiveQueryParamName(qRec.name)
                ? '[REDACTED]'
                : redactSensitiveText(qRec.value);
            }
          }
        }
      }
      if (Array.isArray(msgObj.headers)) {
        for (const h of msgObj.headers) {
          if (typeof h === 'object' && h !== null) {
            const hRec = h as { name?: unknown; value?: unknown };
            if (typeof hRec.name === 'string' && typeof hRec.value === 'string') {
              hRec.value = isSensitiveHeaderOrCookieName(hRec.name)
                ? '[REDACTED]'
                : redactSensitiveText(hRec.value);
            }
          }
        }
      }
      if (Array.isArray(msgObj.cookies)) {
        for (const c of msgObj.cookies) {
          if (typeof c === 'object' && c !== null) {
            (c as { value?: unknown }).value = '[REDACTED]';
          }
        }
      }
      const postData = msgObj.postData as
        | { mimeType?: unknown; text?: unknown; params?: unknown }
        | undefined;
      if (postData) {
        if (typeof postData.text === 'string') {
          const rawPostText = postData.text;
          const mime = typeof postData.mimeType === 'string' ? postData.mimeType.toLowerCase() : '';
          const looksFormEncoded =
            mime.includes('application/x-www-form-urlencoded') ||
            (!rawPostText.trimStart().startsWith('{') &&
              !rawPostText.trimStart().startsWith('[') &&
              rawPostText.includes('=') &&
              !rawPostText.includes(' '));
          const formScrubbed = looksFormEncoded
            ? rawPostText
                .split('&')
                .map((pair) => {
                  const eqIdx = pair.indexOf('=');
                  if (eqIdx <= 0) {
                    return pair;
                  }
                  const k = pair.slice(0, eqIdx);
                  return isSensitiveQueryParamName(k) || isSensitiveHeaderOrCookieName(k)
                    ? `${k}=[REDACTED]`
                    : `${k}=${redactSensitiveText(pair.slice(eqIdx + 1))}`;
                })
                .join('&')
            : rawPostText;
          postData.text = redactSensitiveText(formScrubbed);
        }
        if (Array.isArray(postData.params)) {
          for (const p of postData.params) {
            if (typeof p === 'object' && p !== null) {
              const pRec = p as { name?: unknown; value?: unknown };
              if (typeof pRec.name === 'string' && typeof pRec.value === 'string') {
                pRec.value =
                  isSensitiveQueryParamName(pRec.name) || isSensitiveHeaderOrCookieName(pRec.name)
                    ? '[REDACTED]'
                    : redactSensitiveText(pRec.value);
              }
            }
          }
        }
      }
      const content = msgObj.content as { text?: unknown } | undefined;
      if (content && typeof content.text === 'string') {
        content.text = redactSensitiveText(content.text);
      }
    }
  }
  return cloned;
}

export function resolveChromiumExecutablePath(explicitPath?: string): string {
  const probed: string[] = [];

  const directCandidates = [explicitPath, process.env.CHROMIUM_EXECUTABLE_PATH].filter(
    (v): v is string => typeof v === 'string' && v.trim().length > 0,
  );
  for (const candidate of directCandidates) {
    const resolvedCandidate = resolve(candidate.trim());
    probed.push(resolvedCandidate);
    if (existsSync(resolvedCandidate) && statSync(resolvedCandidate).isFile()) {
      return resolvedCandidate;
    }
  }

  const cacheRoots = [
    process.env.PLAYWRIGHT_BROWSERS_PATH,
    join(homedir(), '.cache', 'ms-playwright'),
    join(homedir(), 'Library', 'Caches', 'ms-playwright'),
  ].filter((v): v is string => typeof v === 'string' && v.trim().length > 0);

  for (const cacheRoot of cacheRoots) {
    if (!existsSync(cacheRoot) || !statSync(cacheRoot).isDirectory()) {
      probed.push(`${cacheRoot}/chromium-*`);
      continue;
    }
    const chromiumDirs = readdirSync(cacheRoot)
      .filter((name) => name.startsWith('chromium-'))
      .sort()
      .reverse();
    for (const dirName of chromiumDirs) {
      const subCandidates = [
        join(cacheRoot, dirName, 'chrome-linux64', 'chrome'),
        join(cacheRoot, dirName, 'chrome-linux', 'chrome'),
        join(
          cacheRoot,
          dirName,
          'chrome-mac-arm64',
          'Google Chrome for Testing.app',
          'Contents',
          'MacOS',
          'Google Chrome for Testing',
        ),
        join(
          cacheRoot,
          dirName,
          'chrome-mac',
          'Chromium.app',
          'Contents',
          'MacOS',
          'Chromium',
        ),
      ];
      for (const binPath of subCandidates) {
        probed.push(binPath);
        if (existsSync(binPath) && statSync(binPath).isFile()) {
          return binPath;
        }
      }
    }
  }

  const systemCandidates = [
    '/usr/bin/google-chrome-stable',
    '/usr/bin/google-chrome',
    '/usr/bin/chromium',
    '/usr/bin/chromium-browser',
  ];
  for (const sysBin of systemCandidates) {
    probed.push(sysBin);
    if (existsSync(sysBin) && statSync(sysBin).isFile()) {
      return sysBin;
    }
  }

  throw new Error(
    `Unable to locate a Chromium/Chrome executable for playwright-core. Set CHROMIUM_EXECUTABLE_PATH or install Chromium. Probed: ${probed.join(', ')}`,
  );
}

export interface AccessibleQueryOptions {
  readonly name?: string | RegExp;
  readonly exact?: boolean;
  readonly index?: number;
}

export interface RoleObservation {
  readonly visible: boolean;
  readonly count: number;
  readonly texts: ReadonlyArray<string>;
}

export interface FocusObservation {
  readonly count: number;
  readonly focused: boolean;
  readonly activeTag: string | null;
  readonly activeAriaLabel: string | null;
}

export interface TextObservation {
  readonly visible: boolean;
  readonly count: number;
}

export interface InputValueObservation {
  readonly found: boolean;
  readonly value: string | null;
}

export interface BrowserScenarioTelemetry {
  readonly consoleErrors: ReadonlyArray<string>;
  readonly pageErrors: ReadonlyArray<string>;
  readonly unexpectedHttpStatuses: ReadonlyArray<EvidenceUnexpectedHttpRecord>;
  readonly failedRequests?: ReadonlyArray<string>;
  readonly danglingRequests?: ReadonlyArray<string>;
  readonly networkTrace: ReadonlyArray<EvidenceNetworkTraceRecord>;
}

export interface BrowserScenarioDriver {
  navigate(pathOrUrl: string): Promise<void>;
  reload(): Promise<void>;
  waitForSettled?(): Promise<void>;
  setColorScheme?(scheme: BrowserColorScheme): Promise<void>;
  clickByRole(role: AriaRoleName, options?: AccessibleQueryOptions): Promise<void>;
  fillByRole(role: AriaRoleName, value: string, options?: AccessibleQueryOptions): Promise<void>;
  fillByLabel(label: string | RegExp, value: string, options?: { exact?: boolean }): Promise<void>;
  selectByLabel(
    label: string | RegExp,
    optionLabelOrValue: string,
    options?: { exact?: boolean },
  ): Promise<void>;
  pressKey(key: string): Promise<void>;
  allowHttpStatus(status: number, urlSubstring?: string): void;
  allowRequestFailure?(urlSubstring?: string): void;
  setExtraHttpHeaders(headers: Readonly<Record<string, string>>): Promise<void>;
  addCookies(
    cookies: ReadonlyArray<{
      readonly name: string;
      readonly value: string;
      readonly url?: string;
      readonly domain?: string;
      readonly path?: string;
      readonly httpOnly?: boolean;
      readonly secure?: boolean;
      readonly sameSite?: 'Strict' | 'Lax' | 'None';
    }>,
  ): Promise<void>;
  observeByRole(role: AriaRoleName, options?: AccessibleQueryOptions): Promise<RoleObservation>;
  observeFocusByRole?(
    role: AriaRoleName,
    options?: AccessibleQueryOptions,
  ): Promise<FocusObservation>;
  observeText(text: string | RegExp, options?: { exact?: boolean }): Promise<TextObservation>;
  observeInputValueByLabel(
    label: string | RegExp,
    options?: { exact?: boolean },
  ): Promise<InputValueObservation>;
  currentPathname(): Promise<string>;
  runAxe(): Promise<EvidenceAxeRecord>;
  captureScreenshotPng(absPngPath: string): Promise<void>;
  captureAriaSnapshot(): Promise<string>;
  collectTelemetry(): BrowserScenarioTelemetry;
  close(): Promise<void>;
}

export interface BrowserDriverFactoryContext {
  readonly baseUrl: string;
  readonly scenarioTitle: string;
  readonly scenarioIndex: number;
  readonly outputDir: string;
  readonly recordHar: boolean;
}

export interface BrowserDriverFactory {
  createScenarioDriver(ctx: BrowserDriverFactoryContext): Promise<BrowserScenarioDriver>;
  dispose(): Promise<void>;
}

interface RawAxeResult {
  violations?: Array<{
    id?: string;
    impact?: string | null;
    description?: string;
    nodes?: unknown[];
  }>;
}

function resolveAxeCoreScriptPath(): string {
  const req = createRequire(import.meta.url);
  return req.resolve('axe-core');
}

function delayMs(ms: number): Promise<void> {
  return new Promise((resolveDelay) => {
    setTimeout(resolveDelay, ms);
  });
}

export interface PlaywrightDriverOptions {
  readonly executablePath?: string;
  readonly headless?: boolean;
  readonly timeoutMs?: number;
  readonly settleTimeoutMs?: number;
  readonly quietWindowMs?: number;
  readonly axeColorSchemes?: ReadonlyArray<BrowserColorScheme>;
}

const CHROMIUM_SYNTHETIC_HTTP_CONSOLE_RE =
  /^Failed to load resource: the server responded with a status of (\d{3})\b/;

function validateAllowedHttpStatus(status: number): void {
  if (!Number.isInteger(status) || status < 100 || status >= 500) {
    throw new BrowserVerificationIntegrityError(
      `allowHttpStatus(${String(status)}) is forbidden: HTTP 5xx server failures (and invalid codes outside 100..499) can never be allowlisted to PASS.`,
    );
  }
}

function isTrackedHttpRequest(req: PlaywrightRequest): boolean {
  const url = req.url();
  if (!(url.startsWith('http://') || url.startsWith('https://'))) {
    return false;
  }
  const rt = req.resourceType();
  return rt !== 'websocket' && rt !== 'eventsource';
}

export function createPlaywrightChromiumDriverFactory(
  options?: PlaywrightDriverOptions,
): BrowserDriverFactory {
  let browserPromise: Promise<Browser> | null = null;
  const timeoutMs = options?.timeoutMs ?? 10_000;
  const settleTimeoutMs = options?.settleTimeoutMs ?? 5_000;
  const quietWindowMs = options?.quietWindowMs ?? 50;
  const axeColorSchemes: ReadonlyArray<BrowserColorScheme> =
    options?.axeColorSchemes && options.axeColorSchemes.length > 0
      ? options.axeColorSchemes
      : ['light', 'dark'];

  const ensureBrowser = (): Promise<Browser> => {
    if (!browserPromise) {
      const executablePath = resolveChromiumExecutablePath(options?.executablePath);
      browserPromise = chromium.launch({
        executablePath,
        headless: options?.headless ?? true,
      });
    }
    return browserPromise;
  };

  return {
    async createScenarioDriver(ctx: BrowserDriverFactoryContext): Promise<BrowserScenarioDriver> {
      const browser = await ensureBrowser();
      const rawHarPath = ctx.recordHar
        ? join(ctx.outputDir, `scenario-${String(ctx.scenarioIndex + 1)}.raw.har`)
        : undefined;
      const finalHarPath = ctx.recordHar
        ? join(ctx.outputDir, `scenario-${String(ctx.scenarioIndex + 1)}.har`)
        : undefined;

      const browserContext: BrowserContext = await browser.newContext({
        baseURL: ctx.baseUrl,
        ...(rawHarPath ? { recordHar: { path: rawHarPath, content: 'omit' } } : {}),
      });
      browserContext.setDefaultTimeout(timeoutMs);
      const page: Page = await browserContext.newPage();

      const consoleErrors: string[] = [];
      const pageErrors: string[] = [];
      const unexpectedHttpStatuses: EvidenceUnexpectedHttpRecord[] = [];
      const failedRequests: string[] = [];
      const inFlightRequests = new Map<PlaywrightRequest, string>();
      const networkTrace: EvidenceNetworkTraceRecord[] = [];
      const allowedStatuses: Array<{ status: number; urlSubstring?: string }> = [];
      const allowedFailures: Array<{ urlSubstring?: string }> = [];
      let activeColorScheme: BrowserColorScheme = 'light';

      page.on('console', (msg) => {
        if (msg.type() === 'error') {
          const rawText = msg.text();
          if (CHROMIUM_SYNTHETIC_HTTP_CONSOLE_RE.test(rawText.trim())) {
            // Synthetic Chromium HTTP status log: HTTP responses are captured and governed
            // authoritatively by `page.on('response')` (`>= 500` always fails, `403` fails
            // unless allowlisted, and expected `4xx` domain refusals / `401` session probes
            // are recorded in `network_trace`). Transport errors (`net::ERR_*`) still fail via
            // `requestfailed`, and genuine JS `console.error(...)` calls still fail here.
            return;
          }
          consoleErrors.push(redactSensitiveText(rawText));
        }
      });

      page.on('pageerror', (err) => {
        pageErrors.push(redactSensitiveText(err.message || String(err)));
      });

      page.on('request', (req) => {
        if (isTrackedHttpRequest(req)) {
          inFlightRequests.set(
            req,
            `${req.method().toUpperCase()} ${redactSensitiveUrl(req.url())}`,
          );
        }
      });

      page.on('requestfinished', (req) => {
        inFlightRequests.delete(req);
      });

      page.on('requestfailed', (req) => {
        inFlightRequests.delete(req);
        if (!isTrackedHttpRequest(req)) {
          return;
        }
        const safeUrl = redactSensitiveUrl(req.url());
        const isAllowed = allowedFailures.some(
          (rule) => rule.urlSubstring === undefined || safeUrl.includes(rule.urlSubstring),
        );
        if (!isAllowed) {
          const reason = redactSensitiveText(req.failure()?.errorText ?? 'requestfailed');
          failedRequests.push(`${req.method().toUpperCase()} ${safeUrl} (${reason})`);
        }
      });

      page.on('response', (res) => {
        const req = res.request();
        const status = res.status();
        const url = redactSensitiveUrl(res.url());
        const method = req.method().toUpperCase();
        networkTrace.push({
          method,
          url,
          status,
          request_headers: redactHeadersMap(req.headers()),
          response_headers: redactHeadersMap(res.headers()),
        });

        const isAllowlisted =
          status >= 400 &&
          status < 500 &&
          allowedStatuses.some(
            (rule) =>
              rule.status === status &&
              (rule.urlSubstring === undefined || url.includes(rule.urlSubstring)),
          );
        if (status >= 500 || (status >= 400 && !isAllowlisted)) {
          unexpectedHttpStatuses.push({ method, url, status });
        }
      });

      const waitForSettled = async (): Promise<void> => {
        const deadline = Date.now() + settleTimeoutMs;
        let quietSince: number | null = inFlightRequests.size === 0 ? Date.now() : null;

        while (Date.now() < deadline) {
          if (inFlightRequests.size > 0) {
            quietSince = null;
            await delayMs(15);
            continue;
          }
          const now = Date.now();
          if (quietSince === null) {
            quietSince = now;
          }
          if (now - quietSince < quietWindowMs) {
            await delayMs(15);
            continue;
          }
          // Flush microtasks + one paint/timer frame in the page so async state renders settle
          await page
            .evaluate(
              () =>
                new Promise<void>((resolveFrame) => {
                  void Promise.resolve().then(() => {
                    setTimeout(resolveFrame, 16);
                  });
                }),
            )
            .catch(() => undefined);

          if (inFlightRequests.size === 0) {
            return;
          }
          quietSince = null;
        }
      };

      const applyColorScheme = async (scheme: BrowserColorScheme): Promise<void> => {
        activeColorScheme = scheme;
        await page.emulateMedia({ colorScheme: scheme });
        await page
          .evaluate((targetScheme) => {
            const freeze = document.createElement('style');
            freeze.setAttribute('data-kit-axe-freeze', 'true');
            freeze.textContent =
              '*,*::before,*::after{transition-property:none!important;transition-duration:0s!important;transition-delay:0s!important;animation:none!important;}';
            (document.head ?? document.documentElement)?.appendChild(freeze);
            try {
              for (const el of document.querySelectorAll('[data-mode]')) {
                el.setAttribute('data-mode', targetScheme);
              }
              void document.documentElement?.getBoundingClientRect();
              if (document.body) {
                void getComputedStyle(document.body).color;
              }
            } finally {
              freeze.remove();
              void document.documentElement?.getBoundingClientRect();
            }
          }, scheme)
          .catch(() => undefined);
      };

      const pickRoleLocator = (role: AriaRoleName, opts?: AccessibleQueryOptions): Locator => {
        const base = page.getByRole(role, {
          ...(opts?.name !== undefined ? { name: opts.name } : {}),
          ...(opts?.exact !== undefined ? { exact: opts.exact } : {}),
        });
        return opts?.index !== undefined ? base.nth(opts.index) : base;
      };

      return {
        async navigate(pathOrUrl: string): Promise<void> {
          const targetUrl =
            pathOrUrl.startsWith('http://') || pathOrUrl.startsWith('https://')
              ? pathOrUrl
              : new URL(pathOrUrl, ctx.baseUrl).toString();
          await page.goto(targetUrl, { waitUntil: 'load' });
          await waitForSettled();
        },
        async reload(): Promise<void> {
          await page.reload({ waitUntil: 'load' });
          await waitForSettled();
        },
        waitForSettled,
        async setColorScheme(scheme: BrowserColorScheme): Promise<void> {
          await applyColorScheme(scheme);
          await waitForSettled();
        },
        async clickByRole(role: AriaRoleName, opts?: AccessibleQueryOptions): Promise<void> {
          await pickRoleLocator(role, opts).click();
          await waitForSettled();
        },
        async fillByRole(
          role: AriaRoleName,
          value: string,
          opts?: AccessibleQueryOptions,
        ): Promise<void> {
          await pickRoleLocator(role, opts).fill(value);
          await waitForSettled();
        },
        async fillByLabel(
          label: string | RegExp,
          value: string,
          opts?: { exact?: boolean },
        ): Promise<void> {
          await page
            .getByLabel(label, opts?.exact !== undefined ? { exact: opts.exact } : undefined)
            .fill(value);
          await waitForSettled();
        },
        async selectByLabel(
          label: string | RegExp,
          optionLabelOrValue: string,
          opts?: { exact?: boolean },
        ): Promise<void> {
          const loc = page.getByLabel(
            label,
            opts?.exact !== undefined ? { exact: opts.exact } : undefined,
          );
          const tagName = await loc.evaluate((el) => el.tagName.toLowerCase());
          if (tagName === 'select') {
            await loc.selectOption({ label: optionLabelOrValue }).catch(async () => {
              await loc.selectOption(optionLabelOrValue);
            });
          } else {
            await loc.click();
            await page.getByRole('option', { name: optionLabelOrValue }).click();
          }
          await waitForSettled();
        },
        async pressKey(key: string): Promise<void> {
          await page.keyboard.press(key);
          await waitForSettled();
        },
        allowHttpStatus(status: number, urlSubstring?: string): void {
          validateAllowedHttpStatus(status);
          allowedStatuses.push(
            urlSubstring !== undefined ? { status, urlSubstring } : { status },
          );
        },
        allowRequestFailure(urlSubstring?: string): void {
          allowedFailures.push(urlSubstring !== undefined ? { urlSubstring } : {});
        },
        async setExtraHttpHeaders(headers: Readonly<Record<string, string>>): Promise<void> {
          await browserContext.setExtraHTTPHeaders({ ...headers });
        },
        async addCookies(cookies): Promise<void> {
          await browserContext.addCookies(cookies.map((c) => ({ ...c })));
        },
        async observeByRole(
          role: AriaRoleName,
          opts?: AccessibleQueryOptions,
        ): Promise<RoleObservation> {
          const loc = pickRoleLocator(role, opts);
          const count = await loc.count();
          if (count === 0) {
            return { visible: false, count: 0, texts: [] };
          }
          const visible = await loc.first().isVisible();
          const rawTexts = await loc.allInnerTexts();
          const texts = rawTexts.map((t) => t.replace(/\s+/g, ' ').trim());
          return { visible, count, texts };
        },
        async observeFocusByRole(
          role: AriaRoleName,
          opts?: AccessibleQueryOptions,
        ): Promise<FocusObservation> {
          const loc = pickRoleLocator(role, opts);
          const count = await loc.count();
          if (count === 0) {
            const activeMeta = await page
              .evaluate(() => {
                const active = document.activeElement;
                return {
                  activeTag: active ? active.tagName.toLowerCase() : null,
                  activeAriaLabel: active ? active.getAttribute('aria-label') : null,
                };
              })
              .catch(() => ({ activeTag: null, activeAriaLabel: null }));
            return {
              count: 0,
              focused: false,
              activeTag: activeMeta.activeTag,
              activeAriaLabel: activeMeta.activeAriaLabel,
            };
          }
          const focusInfo = await loc
            .first()
            .evaluate((el) => {
              const active = document.activeElement;
              return {
                focused: el === active,
                activeTag: active ? active.tagName.toLowerCase() : null,
                activeAriaLabel: active ? active.getAttribute('aria-label') : null,
              };
            })
            .catch(() => ({ focused: false, activeTag: null, activeAriaLabel: null }));
          return {
            count,
            focused: focusInfo.focused,
            activeTag: focusInfo.activeTag,
            activeAriaLabel: focusInfo.activeAriaLabel,
          };
        },
        async observeText(
          text: string | RegExp,
          opts?: { exact?: boolean },
        ): Promise<TextObservation> {
          const loc = page.getByText(
            text,
            opts?.exact !== undefined ? { exact: opts.exact } : undefined,
          );
          const count = await loc.count();
          const visible = count > 0 ? await loc.first().isVisible() : false;
          return { visible, count };
        },
        async observeInputValueByLabel(
          label: string | RegExp,
          opts?: { exact?: boolean },
        ): Promise<InputValueObservation> {
          const loc = page.getByLabel(
            label,
            opts?.exact !== undefined ? { exact: opts.exact } : undefined,
          );
          const count = await loc.count();
          if (count === 0) {
            return { found: false, value: null };
          }
          const val = await loc.first().inputValue();
          return { found: true, value: val };
        },
        async currentPathname(): Promise<string> {
          const rawUrl = page.url();
          try {
            return new URL(rawUrl).pathname;
          } catch {
            return rawUrl;
          }
        },
        async runAxe(): Promise<EvidenceAxeRecord> {
          await waitForSettled();
          const hasAxe = await page.evaluate(
            () => typeof (globalThis as { axe?: unknown }).axe === 'object',
          );
          if (!hasAxe) {
            await page.addScriptTag({ path: resolveAxeCoreScriptPath() });
          }

          const priorScheme = activeColorScheme;
          const savedDataModes = await page
            .evaluate(() =>
              Array.from(document.querySelectorAll('[data-mode]')).map((el, idx) => ({
                idx,
                mode: el.getAttribute('data-mode') ?? '',
              })),
            )
            .catch(() => [] as Array<{ idx: number; mode: string }>);

          const summaries: EvidenceAxeViolationSummary[] = [];
          try {
            await page
              .evaluate(() => {
                for (const existing of document.querySelectorAll('[data-kit-axe-freeze]')) {
                  existing.remove();
                }
                const freezeStyle = document.createElement('style');
                freezeStyle.setAttribute('data-kit-axe-freeze', 'true');
                freezeStyle.textContent =
                  '*,*::before,*::after{transition-property:none!important;transition-duration:0s!important;transition-delay:0s!important;animation:none!important;}';
                (document.head ?? document.documentElement)?.appendChild(freezeStyle);
              })
              .catch(() => undefined);

            for (const scheme of axeColorSchemes) {
              activeColorScheme = scheme;
              await page.emulateMedia({ colorScheme: scheme, reducedMotion: 'reduce' });
              await page
                .evaluate(async (targetScheme) => {
                  for (const el of document.querySelectorAll('[data-mode]')) {
                    el.setAttribute('data-mode', targetScheme);
                  }
                  const animations =
                    typeof document.getAnimations === 'function' ? document.getAnimations() : [];
                  for (const anim of animations) {
                    try {
                      anim.finish();
                    } catch {
                      try {
                        anim.cancel();
                      } catch {
                        // Ignore non-finishable animations
                      }
                    }
                  }
                  void document.documentElement?.getBoundingClientRect();
                  if (document.body) {
                    void getComputedStyle(document.body).color;
                  }
                  await new Promise<void>((resolveFrame) => {
                    const fallback = setTimeout(resolveFrame, 40);
                    requestAnimationFrame(() => {
                      requestAnimationFrame(() => {
                        clearTimeout(fallback);
                        resolveFrame();
                      });
                    });
                  });
                }, scheme)
                .catch(() => undefined);

              const axeResult = await page.evaluate(async () => {
                const axeApi = (
                  globalThis as unknown as {
                    axe: { run: (ctx?: unknown) => Promise<RawAxeResult> };
                  }
                ).axe;
                return axeApi.run(document);
              });
              const rawViolations = Array.isArray(axeResult.violations) ? axeResult.violations : [];
              for (const v of rawViolations) {
                const baseId = String(v.id ?? 'unknown');
                const taggedId =
                  axeColorSchemes.length > 1 ? `${baseId} [${scheme}]` : baseId;
                summaries.push({
                  id: taggedId,
                  impact: String(v.impact ?? 'unknown'),
                  description: redactSensitiveText(String(v.description ?? '')),
                  nodes: Array.isArray(v.nodes) ? v.nodes.length : 0,
                });
              }
            }
          } finally {
            await page
              .emulateMedia({ colorScheme: priorScheme, reducedMotion: 'reduce' })
              .catch(() => undefined);
            activeColorScheme = priorScheme;
            await page
              .evaluate((entries) => {
                const nodes = Array.from(document.querySelectorAll('[data-mode]'));
                for (const item of entries) {
                  nodes[item.idx]?.setAttribute('data-mode', item.mode);
                }
                void document.documentElement?.getBoundingClientRect();
                if (document.body) {
                  void getComputedStyle(document.body).color;
                }
                for (const freezeNode of document.querySelectorAll('[data-kit-axe-freeze]')) {
                  freezeNode.remove();
                }
                void document.documentElement?.getBoundingClientRect();
              }, savedDataModes)
              .catch(() => undefined);
            await page
              .emulateMedia({ colorScheme: priorScheme, reducedMotion: null })
              .catch(() => undefined);
          }

          const seriousOrCritical = summaries.filter(
            (v) => v.impact === 'serious' || v.impact === 'critical',
          ).length;
          return {
            ran: true,
            serious_or_critical_violations: seriousOrCritical,
            total_violations: summaries.length,
            violations: summaries,
          };
        },
        async captureScreenshotPng(absPngPath: string): Promise<void> {
          mkdirSync(dirname(absPngPath), { recursive: true });
          await page.screenshot({ path: absPngPath, type: 'png', fullPage: true });
        },
        async captureAriaSnapshot(): Promise<string> {
          const snap = await page.locator('body').ariaSnapshot();
          return redactSensitiveText(snap.trim() || '- document');
        },
        collectTelemetry(): BrowserScenarioTelemetry {
          return {
            consoleErrors: [...consoleErrors],
            pageErrors: [...pageErrors],
            unexpectedHttpStatuses: [...unexpectedHttpStatuses],
            failedRequests: [...failedRequests],
            danglingRequests: [...inFlightRequests.values()],
            networkTrace: [...networkTrace],
          };
        },
        async close(): Promise<void> {
          await browserContext.close();
          if (rawHarPath && finalHarPath && existsSync(rawHarPath)) {
            try {
              const parsedHar = JSON.parse(readFileSync(rawHarPath, 'utf8'));
              const redactedHar = redactHarJson(parsedHar);
              writeFileSync(finalHarPath, `${JSON.stringify(redactedHar, null, 2)}\n`, 'utf8');
            } finally {
              rmSync(rawHarPath, { force: true });
            }
          }
        },
      };
    },
    async dispose(): Promise<void> {
      if (browserPromise) {
        const b = await browserPromise;
        browserPromise = null;
        await b.close();
      }
    },
  };
}

export type VerificationCapabilityHandler<TInput = any, TOutput = any> = (
  input: TInput,
  ctx: {
    readonly baseUrl: string;
    readonly driver: BrowserScenarioDriver;
  },
) => TOutput | Promise<TOutput>;

export interface StepExecutionContext {
  readonly scenario: ParsedGherkinScenario;
  readonly step: ParsedGherkinStep;
  readonly scope: VerificationStepScope;
  readonly baseUrl: string;
  capability<TOutput = unknown, TInput = unknown>(name: string, input?: TInput): Promise<TOutput>;
  navigate(pathOrUrl: string): Promise<void>;
  reload(): Promise<void>;
  setColorScheme(scheme: BrowserColorScheme): Promise<void>;
  clickByRole(role: AriaRoleName, options?: AccessibleQueryOptions): Promise<void>;
  fillByRole(role: AriaRoleName, value: string, options?: AccessibleQueryOptions): Promise<void>;
  fillByLabel(label: string | RegExp, value: string, options?: { exact?: boolean }): Promise<void>;
  selectByLabel(
    label: string | RegExp,
    optionLabelOrValue: string,
    options?: { exact?: boolean },
  ): Promise<void>;
  pressKey(key: string): Promise<void>;
  allowHttpStatus(status: number, urlSubstring?: string): void;
  allowRequestFailure(urlSubstring?: string): void;
  expectVisibleByRole(role: AriaRoleName, options?: AccessibleQueryOptions): Promise<void>;
  expectFocusedByRole(role: AriaRoleName, options?: AccessibleQueryOptions): Promise<void>;
  expectTextVisible(text: string | RegExp, options?: { exact?: boolean }): Promise<void>;
  expectHidden(text: string | RegExp, options?: { exact?: boolean }): Promise<void>;
  expectElementCount(
    role: AriaRoleName,
    expectedCount: number,
    options?: AccessibleQueryOptions,
  ): Promise<void>;
  expectOrderedTexts(
    role: AriaRoleName,
    expectedTexts: ReadonlyArray<string>,
    options?: AccessibleQueryOptions,
  ): Promise<void>;
  expectPathname(expectedPathname: string | RegExp): Promise<void>;
  expectInputValueByLabel(
    label: string | RegExp,
    expectedValue: string,
    options?: { exact?: boolean },
  ): Promise<void>;
  expectAxeClean(): Promise<void>;
}

export type BrowserStepInterpreter = (ctx: StepExecutionContext) => void | Promise<void>;

export interface CreateBrowserVerificationSessionOptions {
  readonly spec: LoadedGherkinFeatureSpec;
  readonly mode: VerificationMode;
  readonly portal?: string;
  readonly baseUrl: string;
  readonly workspaceRoot: string;
  readonly outputDir: string;
  readonly contractsRoot?: string;
  readonly webRoot?: string;
  readonly capabilities?: Readonly<Record<string, VerificationCapabilityHandler>>;
  readonly recordHar?: boolean;
  readonly assertionTimeoutMs?: number;
  readonly pollIntervalMs?: number;
  readonly negativeStabilityMs?: number;
  readonly playwright?: PlaywrightDriverOptions;
  readonly driverFactory?: BrowserDriverFactory;
}

export interface BrowserVerificationRunResult {
  readonly evidencePath: string;
  readonly reportPath: string;
  readonly evidence: EvidenceDocumentRecord;
}

export interface BrowserVerificationSession {
  run(interpretStep: BrowserStepInterpreter): Promise<BrowserVerificationRunResult>;
}

function formatQueryTarget(primary: string | RegExp, opts?: AccessibleQueryOptions): string {
  const base = primary instanceof RegExp ? primary.toString() : primary;
  if (!opts || opts.name === undefined) {
    return base;
  }
  const nameStr = opts.name instanceof RegExp ? opts.name.toString() : `'${opts.name}'`;
  return `${base}(name=${nameStr})`;
}

function verifyLiveFeatureIntegrity(spec: LoadedGherkinFeatureSpec, stageLabel: string): void {
  if (!existsSync(spec.filePath) || !statSync(spec.filePath).isFile()) {
    throw new BrowserVerificationIntegrityError(
      `Gherkin feature file "${spec.filePath}" disappeared ${stageLabel} browser verification.`,
    );
  }
  const diskSha = sha256Hex(readFileSync(spec.filePath));
  if (diskSha !== spec.sha256) {
    throw new BrowserVerificationIntegrityError(
      `Gherkin feature integrity violation ${stageLabel} verification for "${spec.filePath}": loaded sha256=${spec.sha256}, on-disk sha256=${diskSha}. Verifiers must never edit .feature specifications.`,
    );
  }
}

function aggregateScenarioStatuses(
  scenarios: ReadonlyArray<EvidenceScenarioRecord>,
): VerificationVerdictStatus {
  if (scenarios.length === 0) {
    return 'INCONCLUSIVE';
  }
  if (scenarios.some((s) => s.status === 'FAIL')) {
    return 'FAIL';
  }
  if (scenarios.some((s) => s.status === 'BLOCKED')) {
    return 'BLOCKED';
  }
  if (scenarios.some((s) => s.status === 'INCONCLUSIVE')) {
    return 'INCONCLUSIVE';
  }
  return 'PASS';
}

function renderMarkdownReport(doc: EvidenceDocumentRecord): string {
  const lines: string[] = [
    `# Browser Verification Evidence Report`,
    '',
    `- **Status:** \`${doc.status}\``,
    `- **Mode:** \`${doc.mode}\``,
    `- **Portal:** \`${doc.portal ?? 'n/a'}\``,
    `- **Base URL:** \`${doc.base_url}\``,
    `- **Feature:** \`${doc.feature_file}\` (\`sha256:${doc.feature_sha256}\`)`,
    `- **Workspace Tree SHA-256:** \`${doc.tree_sha256}\``,
    `- **Started:** \`${doc.started_at}\``,
    `- **Finished:** \`${doc.finished_at}\``,
    '',
    `## Scenarios (${String(doc.scenarios.length)})`,
    '',
  ];

  for (const scen of doc.scenarios) {
    lines.push(`### [${scen.status}] ${scen.title} (line ${String(scen.line)})`);
    if (scen.rule) {
      lines.push(`- **Rule:** ${scen.rule}`);
    }
    if (scen.diagnostic) {
      lines.push(`- **Diagnostic:** ${redactSensitiveText(scen.diagnostic)}`);
    }
    lines.push(
      `- **Axe Accessibility:** ran=\`${String(scen.axe.ran)}\`, serious_or_critical=\`${String(scen.axe.serious_or_critical_violations)}\`, total=\`${String(scen.axe.total_violations)}\``,
    );
    lines.push(
      `- **Runtime Telemetry:** console_errors=\`${String(scen.console_errors.length)}\`, page_errors=\`${String(scen.page_errors.length)}\`, unexpected_http=\`${String(scen.unexpected_http_statuses.length)}\`, failed_requests=\`${String(scen.failed_requests.length)}\`, dangling_requests=\`${String(scen.dangling_requests.length)}\`, network_requests=\`${String(scen.network_trace.length)}\``,
    );
    lines.push('');
    lines.push('| # | Scope | Phase | Step | Status | Assertions | Screenshots |');
    lines.push('| --- | --- | --- | --- | --- | --- | --- |');
    scen.steps.forEach((st, idx) => {
      const escapedStep = `${st.keyword} ${st.text}`.replace(/\|/g, '\\|');
      const shots = st.screenshots.length > 0 ? st.screenshots.join(', ') : '-';
      lines.push(
        `| ${String(idx + 1)} | \`${st.scope}\` | \`${st.phase}\` | ${escapedStep} | \`${st.status}\` | ${String(st.assertions.length)} | ${shots} |`,
      );
    });
    lines.push('');
  }

  return `${lines.join('\n')}\n`;
}

export function createBrowserVerificationSession(
  options: CreateBrowserVerificationSessionOptions,
): BrowserVerificationSession {
  if (!options || !isVerifiedGherkinFeatureSpec(options.spec)) {
    throw new BrowserVerificationIntegrityError(
      'createBrowserVerificationSession requires an authentic LoadedGherkinFeatureSpec loaded from disk via loadFeatureSpec().',
    );
  }
  if (options.mode !== 'portal-browser' && options.mode !== 'cross-actor-journey') {
    throw new BrowserVerificationIntegrityError(
      `Unsupported verification mode "${String(options.mode)}"; expected "portal-browser" or "cross-actor-journey".`,
    );
  }
  const cleanPortal =
    typeof options.portal === 'string' && options.portal.trim().length > 0
      ? options.portal.trim()
      : null;
  if (options.mode === 'portal-browser' && !cleanPortal) {
    throw new BrowserVerificationIntegrityError(
      'Mode "portal-browser" requires a non-empty "portal" slug.',
    );
  }
  if (
    typeof options.baseUrl !== 'string' ||
    !(options.baseUrl.startsWith('http://') || options.baseUrl.startsWith('https://'))
  ) {
    throw new BrowserVerificationIntegrityError(
      `baseUrl "${String(options.baseUrl)}" must start with http:// or https://.`,
    );
  }

  const wsRoot = resolve(options.workspaceRoot);
  const outDir = resolve(options.outputDir);
  const relFeaturePosix = relative(wsRoot, options.spec.filePath).split(sep).join('/');
  if (
    !relFeaturePosix ||
    relFeaturePosix === '..' ||
    relFeaturePosix.startsWith('../') ||
    isAbsolute(relFeaturePosix)
  ) {
    throw new BrowserVerificationIntegrityError(
      `Feature file "${options.spec.filePath}" must reside inside workspaceRoot "${wsRoot}".`,
    );
  }

  const assertionTimeoutMs = Math.max(0, options.assertionTimeoutMs ?? 5_000);
  const pollIntervalMs = Math.max(5, options.pollIntervalMs ?? 50);
  const negativeStabilityMs = Math.max(0, options.negativeStabilityMs ?? 280);

  async function pollAssertion<TObserved>(
    evaluate: () => Promise<{ observed: TObserved; passed: boolean }>,
  ): Promise<{ observed: TObserved; passed: boolean }> {
    const deadline = Date.now() + assertionTimeoutMs;
    let current = await evaluate();
    while (!current.passed && Date.now() < deadline) {
      await delayMs(pollIntervalMs);
      current = await evaluate();
    }
    return current;
  }

  async function verifyNegativeAssertion<TObserved>(
    driver: BrowserScenarioDriver,
    evaluate: () => Promise<{ observed: TObserved; passed: boolean }>,
  ): Promise<{ observed: TObserved; passed: boolean }> {
    await driver.waitForSettled?.();
    let current = await pollAssertion(evaluate);
    if (!current.passed || negativeStabilityMs <= 0) {
      return current;
    }
    const stabilityDeadline = Date.now() + negativeStabilityMs;
    while (Date.now() < stabilityDeadline) {
      const remaining = stabilityDeadline - Date.now();
      await delayMs(Math.min(pollIntervalMs, Math.max(1, remaining)));
      await driver.waitForSettled?.();
      current = await evaluate();
      if (!current.passed) {
        return current;
      }
    }
    await driver.waitForSettled?.();
    return evaluate();
  }

  return {
    async run(interpretStep: BrowserStepInterpreter): Promise<BrowserVerificationRunResult> {
      verifyLiveFeatureIntegrity(options.spec, 'before');
      const startedAt = new Date().toISOString();
      const treeSha = computeTreeSha256({
        workspaceRoot: wsRoot,
        ...(options.contractsRoot !== undefined ? { contractsRoot: options.contractsRoot } : {}),
        ...(options.webRoot !== undefined ? { webRoot: options.webRoot } : {}),
      });

      mkdirSync(join(outDir, 'screenshots'), { recursive: true });

      const factory =
        options.driverFactory ?? createPlaywrightChromiumDriverFactory(options.playwright);
      const capabilities = options.capabilities ?? {};
      const scenarioRecords: EvidenceScenarioRecord[] = [];

      try {
        for (let sIdx = 0; sIdx < options.spec.feature.scenarios.length; sIdx += 1) {
          const scenario = options.spec.feature.scenarios[sIdx]!;
          const driver = await factory.createScenarioDriver({
            baseUrl: options.baseUrl,
            scenarioTitle: scenario.title,
            scenarioIndex: sIdx,
            outputDir: outDir,
            recordHar: options.recordHar ?? true,
          });

          const expandedSteps: Array<{
            readonly scope: VerificationStepScope;
            readonly step: ParsedGherkinStep;
          }> = [
            ...scenario.featureBackgroundSteps.map((step) => ({
              scope: 'feature-background' as const,
              step,
            })),
            ...scenario.ruleBackgroundSteps.map((step) => ({
              scope: 'rule-background' as const,
              step,
            })),
            ...scenario.steps.map((step) => ({
              scope: 'scenario' as const,
              step,
            })),
          ];

          const stepRecords: EvidenceStepRecord[] = [];
          let scenarioStopStatus: VerificationVerdictStatus | null = null;
          let scenarioDiagnostic: string | null = null;
          let latestAxeRecord: EvidenceAxeRecord | null = null;

          try {
            for (let stIdx = 0; stIdx < expandedSteps.length; stIdx += 1) {
              const { scope, step } = expandedSteps[stIdx]!;

              if (scenarioStopStatus !== null) {
                stepRecords.push({
                  scope,
                  keyword: step.keyword,
                  phase: step.phase,
                  text: step.text,
                  line: step.line,
                  status: 'SKIPPED',
                  actions: [],
                  assertions: [],
                  screenshots: [],
                  aria_snapshot: null,
                });
                continue;
              }

              const actions: string[] = [];
              let uiActionCount = 0;
              const assertions: EvidenceAssertionRecord[] = [];
              const screenshots: string[] = [];
              let ariaSnapshot: string | null = null;

              const ensureNotThenMutation = (opName: string): void => {
                if (step.phase === 'Then') {
                  throw new PhaseBoundaryViolationError(
                    `Mutating browser interaction "${opName}" is forbidden during Then-phase step "${step.keyword} ${step.text}" (line ${String(step.line)}).`,
                  );
                }
              };

              const ensureThenAssertionPhase = (assertKind: EvidenceAssertionKind): void => {
                if (step.phase !== 'Then') {
                  throw new PhaseBoundaryViolationError(
                    `Mechanical outcome assertion "${assertKind}" is only permitted during Then-phase steps, not ${step.phase}-phase step "${step.keyword} ${step.text}" (line ${String(step.line)}).`,
                  );
                }
              };

              const recordAndEnforceAssertion = (
                kind: EvidenceAssertionKind,
                expected: unknown,
                observed: unknown,
                passed: boolean,
                failureMessage: string,
              ): void => {
                assertions.push({ kind, expected, observed, passed });
                if (!passed) {
                  throw new Error(failureMessage);
                }
              };

              const stepCtx: StepExecutionContext = {
                scenario,
                step,
                scope,
                baseUrl: options.baseUrl,
                async capability<TOutput = unknown, TInput = unknown>(
                  name: string,
                  input?: TInput,
                ): Promise<TOutput> {
                  if (step.phase !== 'Given') {
                    throw new PhaseBoundaryViolationError(
                      `Privileged setup capability "${name}" is restricted to Given-phase steps and forbidden in ${step.phase}-phase step "${step.keyword} ${step.text}" (line ${String(step.line)}).`,
                    );
                  }
                  const fn = capabilities[name];
                  if (!fn) {
                    throw new StepBlockedError(
                      `Required setup capability "${name}" is not registered in this verification session.`,
                    );
                  }
                  actions.push(redactSensitiveText(`capability:${name}`));
                  uiActionCount += 1;
                  return (await fn(input, { baseUrl: options.baseUrl, driver })) as TOutput;
                },
                async navigate(pathOrUrl: string): Promise<void> {
                  ensureNotThenMutation('navigate');
                  actions.push(redactSensitiveText(`navigate(${redactSensitiveUrl(pathOrUrl)})`));
                  uiActionCount += 1;
                  await driver.navigate(pathOrUrl);
                  await driver.waitForSettled?.();
                },
                async reload(): Promise<void> {
                  // reload() is permitted solely in Given and When steps; Then steps are strictly observational.
                  ensureNotThenMutation('reload');
                  actions.push('reload()');
                  uiActionCount += 1;
                  await driver.reload();
                  await driver.waitForSettled?.();
                },
                async setColorScheme(scheme: BrowserColorScheme): Promise<void> {
                  ensureNotThenMutation('setColorScheme');
                  actions.push(`setColorScheme(${scheme})`);
                  uiActionCount += 1;
                  await driver.setColorScheme?.(scheme);
                  await driver.waitForSettled?.();
                },
                async clickByRole(
                  role: AriaRoleName,
                  queryOpts?: AccessibleQueryOptions,
                ): Promise<void> {
                  ensureNotThenMutation('clickByRole');
                  actions.push(
                    redactSensitiveText(`clickByRole(${formatQueryTarget(role, queryOpts)})`),
                  );
                  uiActionCount += 1;
                  await driver.clickByRole(role, queryOpts);
                  await driver.waitForSettled?.();
                },
                async fillByRole(
                  role: AriaRoleName,
                  value: string,
                  queryOpts?: AccessibleQueryOptions,
                ): Promise<void> {
                  ensureNotThenMutation('fillByRole');
                  actions.push(
                    redactSensitiveText(`fillByRole(${formatQueryTarget(role, queryOpts)})`),
                  );
                  uiActionCount += 1;
                  await driver.fillByRole(role, value, queryOpts);
                  await driver.waitForSettled?.();
                },
                async fillByLabel(
                  label: string | RegExp,
                  value: string,
                  queryOpts?: { exact?: boolean },
                ): Promise<void> {
                  ensureNotThenMutation('fillByLabel');
                  actions.push(redactSensitiveText(`fillByLabel(${formatQueryTarget(label)})`));
                  uiActionCount += 1;
                  await driver.fillByLabel(label, value, queryOpts);
                  await driver.waitForSettled?.();
                },
                async selectByLabel(
                  label: string | RegExp,
                  optionLabelOrValue: string,
                  queryOpts?: { exact?: boolean },
                ): Promise<void> {
                  ensureNotThenMutation('selectByLabel');
                  actions.push(
                    redactSensitiveText(
                      `selectByLabel(${formatQueryTarget(label)}, '${optionLabelOrValue}')`,
                    ),
                  );
                  uiActionCount += 1;
                  await driver.selectByLabel(label, optionLabelOrValue, queryOpts);
                  await driver.waitForSettled?.();
                },
                async pressKey(key: string): Promise<void> {
                  ensureNotThenMutation('pressKey');
                  actions.push(`pressKey(${key})`);
                  uiActionCount += 1;
                  await driver.pressKey(key);
                  await driver.waitForSettled?.();
                },
                allowHttpStatus(status: number, urlSubstring?: string): void {
                  ensureNotThenMutation('allowHttpStatus');
                  validateAllowedHttpStatus(status);
                  actions.push(
                    redactSensitiveText(
                      urlSubstring !== undefined
                        ? `allowHttpStatus(${String(status)}, '${redactSensitiveUrl(urlSubstring)}')`
                        : `allowHttpStatus(${String(status)})`,
                    ),
                  );
                  driver.allowHttpStatus(status, urlSubstring);
                },
                allowRequestFailure(urlSubstring?: string): void {
                  ensureNotThenMutation('allowRequestFailure');
                  actions.push(
                    redactSensitiveText(
                      urlSubstring !== undefined
                        ? `allowRequestFailure('${redactSensitiveUrl(urlSubstring)}')`
                        : 'allowRequestFailure(*)',
                    ),
                  );
                  driver.allowRequestFailure?.(urlSubstring);
                },
                async expectVisibleByRole(
                  role: AriaRoleName,
                  queryOpts?: AccessibleQueryOptions,
                ): Promise<void> {
                  ensureThenAssertionPhase('expectVisibleByRole');
                  const { observed, passed } = await pollAssertion(async () => {
                    const obs = await driver.observeByRole(role, queryOpts);
                    return { observed: obs, passed: obs.visible && obs.count > 0 };
                  });
                  const expected = {
                    role,
                    ...(queryOpts?.name !== undefined ? { name: String(queryOpts.name) } : {}),
                    visible: true,
                  };
                  recordAndEnforceAssertion(
                    'expectVisibleByRole',
                    expected,
                    observed,
                    passed,
                    `Expected accessible role "${formatQueryTarget(role, queryOpts)}" to be visible, observed count=${String(observed.count)}, visible=${String(observed.visible)}.`,
                  );
                },
                async expectFocusedByRole(
                  role: AriaRoleName,
                  queryOpts?: AccessibleQueryOptions,
                ): Promise<void> {
                  ensureThenAssertionPhase('expectFocusedByRole');
                  const { observed, passed } = await pollAssertion(async () => {
                    if (!driver.observeFocusByRole) {
                      return {
                        observed: {
                          count: 0,
                          focused: false,
                          activeTag: null,
                          activeAriaLabel: null,
                        },
                        passed: false,
                      };
                    }
                    const obs = await driver.observeFocusByRole(role, queryOpts);
                    return {
                      observed: {
                        ...obs,
                        activeAriaLabel:
                          obs.activeAriaLabel !== null
                            ? redactSensitiveText(obs.activeAriaLabel)
                            : null,
                      },
                      passed: obs.count > 0 && obs.focused,
                    };
                  });
                  const expected = {
                    role,
                    ...(queryOpts?.name !== undefined ? { name: String(queryOpts.name) } : {}),
                    focused: true,
                  };
                  recordAndEnforceAssertion(
                    'expectFocusedByRole',
                    expected,
                    observed,
                    passed,
                    `Expected accessible role "${formatQueryTarget(role, queryOpts)}" to hold document focus (el === document.activeElement), observed count=${String(observed.count)}, focused=${String(observed.focused)}, activeTag=${String(observed.activeTag)}.`,
                  );
                },
                async expectTextVisible(
                  text: string | RegExp,
                  queryOpts?: { exact?: boolean },
                ): Promise<void> {
                  ensureThenAssertionPhase('expectTextVisible');
                  const { observed, passed } = await pollAssertion(async () => {
                    const obs = await driver.observeText(text, queryOpts);
                    return { observed: obs, passed: obs.visible && obs.count > 0 };
                  });
                  recordAndEnforceAssertion(
                    'expectTextVisible',
                    { text: String(text), visible: true },
                    observed,
                    passed,
                    `Expected text "${String(text)}" to be visible, observed count=${String(observed.count)}, visible=${String(observed.visible)}.`,
                  );
                },
                async expectHidden(
                  text: string | RegExp,
                  queryOpts?: { exact?: boolean },
                ): Promise<void> {
                  ensureThenAssertionPhase('expectHidden');
                  const { observed, passed } = await verifyNegativeAssertion(driver, async () => {
                    const obs = await driver.observeText(text, queryOpts);
                    return { observed: obs, passed: !obs.visible };
                  });
                  recordAndEnforceAssertion(
                    'expectHidden',
                    { text: String(text), visible: false },
                    observed,
                    passed,
                    `Expected text "${String(text)}" to be hidden, but it remained visible (count=${String(observed.count)}).`,
                  );
                },
                async expectElementCount(
                  role: AriaRoleName,
                  expectedCount: number,
                  queryOpts?: AccessibleQueryOptions,
                ): Promise<void> {
                  ensureThenAssertionPhase('expectElementCount');
                  const evaluateCount = async (): Promise<{ observed: number; passed: boolean }> => {
                    const obs = await driver.observeByRole(role, queryOpts);
                    return { observed: obs.count, passed: obs.count === expectedCount };
                  };
                  const { observed, passed } =
                    expectedCount === 0
                      ? await verifyNegativeAssertion(driver, evaluateCount)
                      : await pollAssertion(evaluateCount);
                  recordAndEnforceAssertion(
                    'expectElementCount',
                    {
                      role,
                      name: queryOpts?.name !== undefined ? String(queryOpts.name) : null,
                      exact: queryOpts?.exact ?? false,
                      count: expectedCount,
                    },
                    observed,
                    passed,
                    `Expected ${String(expectedCount)} "${formatQueryTarget(role, queryOpts)}" element(s), observed ${String(observed)}.`,
                  );
                },
                async expectOrderedTexts(
                  role: AriaRoleName,
                  expectedTexts: ReadonlyArray<string>,
                  queryOpts?: AccessibleQueryOptions,
                ): Promise<void> {
                  ensureThenAssertionPhase('expectOrderedTexts');
                  const expectedArr = [...expectedTexts];
                  const evaluateOrdered = async (): Promise<{
                    observed: ReadonlyArray<string>;
                    passed: boolean;
                  }> => {
                    const obs = await driver.observeByRole(role, queryOpts);
                    const ok =
                      obs.texts.length === expectedArr.length &&
                      expectedArr.every((item, idx) => obs.texts[idx] === item);
                    return { observed: obs.texts, passed: ok };
                  };
                  const { observed, passed } =
                    expectedArr.length === 0
                      ? await verifyNegativeAssertion(driver, evaluateOrdered)
                      : await pollAssertion(evaluateOrdered);
                  recordAndEnforceAssertion(
                    'expectOrderedTexts',
                    {
                      role,
                      name: queryOpts?.name !== undefined ? String(queryOpts.name) : null,
                      exact: queryOpts?.exact ?? false,
                      texts: expectedArr,
                    },
                    observed,
                    passed,
                    `Expected ordered texts ${JSON.stringify(expectedArr)} for "${formatQueryTarget(role, queryOpts)}", observed ${JSON.stringify(observed)}.`,
                  );
                },
                async expectPathname(expectedPathname: string | RegExp): Promise<void> {
                  ensureThenAssertionPhase('expectPathname');
                  const { observed, passed } = await pollAssertion(async () => {
                    const actualPath = await driver.currentPathname();
                    const ok =
                      expectedPathname instanceof RegExp
                        ? expectedPathname.test(actualPath)
                        : actualPath === expectedPathname;
                    return { observed: actualPath, passed: ok };
                  });
                  recordAndEnforceAssertion(
                    'expectPathname',
                    String(expectedPathname),
                    observed,
                    passed,
                    `Expected URL pathname "${String(expectedPathname)}", observed "${observed}".`,
                  );
                },
                async expectInputValueByLabel(
                  label: string | RegExp,
                  expectedValue: string,
                  queryOpts?: { exact?: boolean },
                ): Promise<void> {
                  ensureThenAssertionPhase('expectInputValueByLabel');
                  const { observed, passed } = await pollAssertion(async () => {
                    const obs = await driver.observeInputValueByLabel(label, queryOpts);
                    return {
                      observed: obs.value,
                      passed: obs.found && obs.value === expectedValue,
                    };
                  });
                  recordAndEnforceAssertion(
                    'expectInputValueByLabel',
                    {
                      label: String(label),
                      exact: queryOpts?.exact ?? false,
                      value: expectedValue,
                    },
                    observed,
                    passed,
                    `Expected input "${String(label)}" to have value "${expectedValue}", observed ${JSON.stringify(observed)}.`,
                  );
                },
                async expectAxeClean(): Promise<void> {
                  ensureThenAssertionPhase('expectAxeClean');
                  const axeRes = await driver.runAxe();
                  latestAxeRecord = axeRes;
                  recordAndEnforceAssertion(
                    'expectAxeClean',
                    { serious_or_critical_violations: 0 },
                    {
                      serious_or_critical_violations: axeRes.serious_or_critical_violations,
                      total_violations: axeRes.total_violations,
                    },
                    axeRes.serious_or_critical_violations === 0,
                    `Expected 0 serious/critical axe accessibility violations, observed ${String(axeRes.serious_or_critical_violations)}.`,
                  );
                },
              };

              let stepStatus: VerificationStepStatus = 'PASS';
              try {
                await interpretStep(stepCtx);
                if (
                  options.mode === 'portal-browser' &&
                  step.phase === 'When' &&
                  uiActionCount === 0
                ) {
                  stepStatus = 'INCONCLUSIVE';
                  scenarioStopStatus = 'INCONCLUSIVE';
                  scenarioDiagnostic = `When-phase step "${step.keyword} ${step.text}" (line ${String(step.line)}) recorded 0 browser UI actions and was downgraded to INCONCLUSIVE.`;
                } else if (step.phase === 'Then') {
                  if (assertions.length === 0) {
                    stepStatus = 'INCONCLUSIVE';
                    scenarioStopStatus = 'INCONCLUSIVE';
                    scenarioDiagnostic = `Then-phase step "${step.keyword} ${step.text}" (line ${String(step.line)}) recorded 0 mechanical assertions and was downgraded to INCONCLUSIVE.`;
                  } else {
                    const shotRel = `screenshots/scenario-${String(sIdx + 1)}-step-${String(stIdx + 1)}.png`;
                    await driver.captureScreenshotPng(join(outDir, shotRel));
                    screenshots.push(shotRel);
                    ariaSnapshot = redactSensitiveText(await driver.captureAriaSnapshot());
                  }
                }
              } catch (err) {
                if (
                  err instanceof BrowserVerificationIntegrityError ||
                  err instanceof PhaseBoundaryViolationError
                ) {
                  throw err;
                }
                const errMsg = redactSensitiveText(
                  err instanceof Error ? err.message : String(err),
                );
                if (err instanceof StepBlockedError) {
                  stepStatus = 'BLOCKED';
                  scenarioStopStatus = 'BLOCKED';
                } else if (err instanceof StepInconclusiveError) {
                  stepStatus = 'INCONCLUSIVE';
                  scenarioStopStatus = 'INCONCLUSIVE';
                } else {
                  stepStatus = 'FAIL';
                  scenarioStopStatus = 'FAIL';
                }
                scenarioDiagnostic = `Step #${String(stIdx + 1)} ("${step.keyword} ${step.text}") ${stepStatus}: ${errMsg}`;
              }

              stepRecords.push({
                scope,
                keyword: step.keyword,
                phase: step.phase,
                text: step.text,
                line: step.line,
                status: stepStatus,
                actions,
                assertions,
                screenshots,
                aria_snapshot: ariaSnapshot,
              });
            }

            await driver.waitForSettled?.();
            const finalAxe: EvidenceAxeRecord = latestAxeRecord ?? (await driver.runAxe());
            const telemetry = driver.collectTelemetry();
            const failedReqs = (telemetry.failedRequests ?? []).map(redactSensitiveText);
            const danglingReqs = (telemetry.danglingRequests ?? []).map(redactSensitiveText);
            const hasServer5xx = telemetry.networkTrace.some((n) => n.status >= 500);

            let scenarioStatus: VerificationVerdictStatus = scenarioStopStatus ?? 'PASS';
            if (scenarioStatus === 'PASS') {
              const postChecks: string[] = [];
              if (!finalAxe.ran || finalAxe.serious_or_critical_violations > 0) {
                postChecks.push(
                  `${String(finalAxe.serious_or_critical_violations)} serious/critical axe violation(s)`,
                );
              }
              if (telemetry.consoleErrors.length > 0) {
                postChecks.push(`${String(telemetry.consoleErrors.length)} console.error(s)`);
              }
              if (telemetry.pageErrors.length > 0) {
                postChecks.push(`${String(telemetry.pageErrors.length)} uncaught pageerror(s)`);
              }
              if (telemetry.unexpectedHttpStatuses.length > 0 || hasServer5xx) {
                postChecks.push('unexpected HTTP >=500 or unallowlisted 4xx status');
              }
              if (failedReqs.length > 0) {
                postChecks.push(`${String(failedReqs.length)} failed network request(s)`);
              }
              if (danglingReqs.length > 0) {
                postChecks.push(`${String(danglingReqs.length)} dangling in-flight request(s)`);
              }
              if (postChecks.length > 0) {
                scenarioStatus = 'FAIL';
                scenarioDiagnostic = `Post-scenario browser health check failed: ${postChecks.join(', ')}.`;
              }
            }

            scenarioRecords.push({
              title: scenario.title,
              line: scenario.line,
              rule: scenario.rule ?? null,
              status: scenarioStatus,
              steps: stepRecords,
              axe: finalAxe,
              console_errors: telemetry.consoleErrors,
              page_errors: telemetry.pageErrors,
              unexpected_http_statuses: telemetry.unexpectedHttpStatuses,
              failed_requests: failedReqs,
              dangling_requests: danglingReqs,
              network_trace: telemetry.networkTrace,
              diagnostic: scenarioDiagnostic,
            });
          } finally {
            await driver.close();
          }
        }
      } finally {
        await factory.dispose();
      }

      verifyLiveFeatureIntegrity(options.spec, 'after');

      const finishedAt = new Date().toISOString();
      const overallStatus = aggregateScenarioStatuses(scenarioRecords);
      const evidenceDoc: EvidenceDocumentRecord = {
        schema_version: '1.0',
        mode: options.mode,
        portal: cleanPortal,
        base_url: options.baseUrl,
        feature_file: relFeaturePosix,
        feature_sha256: options.spec.sha256,
        tree_sha256: treeSha,
        started_at: startedAt,
        finished_at: finishedAt,
        status: overallStatus,
        scenarios: scenarioRecords,
      };

      mkdirSync(outDir, { recursive: true });
      const evidencePath = join(outDir, 'evidence.json');
      const reportPath = join(outDir, 'report.md');
      writeFileSync(evidencePath, `${JSON.stringify(evidenceDoc, null, 2)}\n`, 'utf8');
      writeFileSync(reportPath, renderMarkdownReport(evidenceDoc), 'utf8');

      return {
        evidencePath,
        reportPath,
        evidence: evidenceDoc,
      };
    },
  };
}
