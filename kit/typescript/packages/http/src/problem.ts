export interface StructuredProblemItem {
  readonly code: string;
  readonly field?: string;
  readonly position?: number;
  readonly message?: string;
  readonly attributes: Readonly<Record<string, unknown>>;
}

export interface StructuredProblem {
  readonly code: string;
  readonly status: number;
  readonly title: string;
  readonly detail?: string;
  readonly items: ReadonlyArray<StructuredProblemItem>;
  readonly retryAfterSeconds?: number;
  readonly raw: Readonly<Record<string, unknown>>;
}

export function humanizeProblemCode(code: string): string {
  const cleaned = code.trim().replace(/^urn:[^:]+:/i, '').replace(/[_-]+/g, ' ').trim();
  if (!cleaned) {
    return 'Request refused';
  }
  return cleaned.charAt(0).toUpperCase() + cleaned.slice(1);
}

function isPlainRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function extractProblemItems(record: Record<string, unknown>): StructuredProblemItem[] {
  const items: StructuredProblemItem[] = [];

  const candidateArrays: Array<[unknown, string]> = [
    [record.violations, 'violation'],
    [record.problems, 'problem'],
    [record.errors, 'code'],
  ];

  for (const [listCandidate, primaryKey] of candidateArrays) {
    if (!Array.isArray(listCandidate)) {
      continue;
    }
    for (const rawEntry of listCandidate) {
      if (!isPlainRecord(rawEntry)) {
        continue;
      }
      const rawCode =
        typeof rawEntry[primaryKey] === 'string'
          ? (rawEntry[primaryKey] as string)
          : typeof rawEntry.code === 'string'
            ? rawEntry.code
            : 'validation-issue';
      const field = typeof rawEntry.field === 'string' ? rawEntry.field : undefined;
      const position =
        typeof rawEntry.position === 'number'
          ? rawEntry.position
          : typeof rawEntry.line_position === 'number'
            ? rawEntry.line_position
            : undefined;
      const message =
        typeof rawEntry.message === 'string'
          ? rawEntry.message
          : typeof rawEntry.detail === 'string'
            ? rawEntry.detail
            : undefined;

      const attributes: Record<string, unknown> = {};
      for (const [k, v] of Object.entries(rawEntry)) {
        if (
          k !== primaryKey &&
          k !== 'code' &&
          k !== 'field' &&
          k !== 'position' &&
          k !== 'line_position' &&
          k !== 'message' &&
          k !== 'detail'
        ) {
          attributes[k] = v;
        }
      }

      items.push(
        Object.freeze({
          code: rawCode,
          ...(field !== undefined ? { field } : {}),
          ...(position !== undefined ? { position } : {}),
          ...(message !== undefined ? { message } : {}),
          attributes: Object.freeze(attributes),
        }),
      );
    }
  }

  return items;
}

/**
 * Parses `Retry-After` from either delta-seconds (`"30"`) or an RFC 9110 HTTP-date string.
 */
export function parseRetryAfterSeconds(
  headerValue: string | null | undefined,
  nowMs: number = Date.now(),
): number | undefined {
  if (!headerValue) {
    return undefined;
  }
  const trimmed = headerValue.trim();
  if (!trimmed) {
    return undefined;
  }
  if (/^\d+$/.test(trimmed)) {
    const parsed = Number.parseInt(trimmed, 10);
    return Number.isSafeInteger(parsed) && parsed >= 0 ? parsed : undefined;
  }
  const dateMs = Date.parse(trimmed);
  if (!Number.isNaN(dateMs)) {
    return Math.max(0, Math.ceil((dateMs - nowMs) / 1000));
  }
  return undefined;
}

/**
 * Normalizes either a structured refusal envelope (`{ refusal: "code", violations?: [...], problems?: [...] }`)
 * or an RFC 9457 Problem Details payload (`{ type, title, status, detail }`) into an immutable `StructuredProblem`.
 * Always preserves the actual HTTP transport `status` so body fields cannot spoof a different status code.
 */
export function normalizeProblemPayload(
  status: number,
  payload: unknown,
  headers?: Pick<Headers, 'get'> | null,
  nowMs?: number,
): StructuredProblem {
  const retryAfterSeconds = parseRetryAfterSeconds(headers?.get('retry-after'), nowMs);

  if (!isPlainRecord(payload)) {
    const fallbackText =
      typeof payload === 'string' && payload.trim().length > 0 ? payload.trim() : undefined;
    return Object.freeze({
      code: `http-${status}`,
      status,
      title: `HTTP ${status}`,
      ...(fallbackText !== undefined ? { detail: fallbackText } : {}),
      items: Object.freeze([]),
      ...(retryAfterSeconds !== undefined ? { retryAfterSeconds } : {}),
      raw: Object.freeze({}),
    });
  }

  const code =
    typeof payload.refusal === 'string' && payload.refusal.trim().length > 0
      ? payload.refusal.trim()
      : typeof payload.code === 'string' && payload.code.trim().length > 0
        ? payload.code.trim()
        : typeof payload.type === 'string' &&
            payload.type.trim().length > 0 &&
            payload.type !== 'about:blank'
          ? payload.type.trim()
          : `http-${status}`;

  const title =
    typeof payload.title === 'string' && payload.title.trim().length > 0
      ? payload.title.trim()
      : humanizeProblemCode(code);

  const detail =
    typeof payload.detail === 'string' && payload.detail.trim().length > 0
      ? payload.detail.trim()
      : typeof payload.message === 'string' && payload.message.trim().length > 0
        ? payload.message.trim()
        : undefined;

  const items = Object.freeze(extractProblemItems(payload));

  return Object.freeze({
    code,
    status,
    title,
    ...(detail !== undefined ? { detail } : {}),
    items,
    ...(retryAfterSeconds !== undefined ? { retryAfterSeconds } : {}),
    raw: Object.freeze({ ...payload }),
  });
}

export class ProblemError extends Error {
  public readonly problem: StructuredProblem;
  public readonly status: number;

  public constructor(problem: StructuredProblem) {
    super(problem.detail ? `${problem.title}: ${problem.detail}` : problem.title);
    this.name = 'ProblemError';
    this.problem = problem;
    this.status = problem.status;
  }
}

export function isProblemError(error: unknown): error is ProblemError {
  return error instanceof ProblemError;
}
