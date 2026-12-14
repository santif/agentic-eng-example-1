import { createHash } from 'node:crypto';
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { dirname, isAbsolute, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

import { ContractAntiDriftError } from './errors.js';

export type GherkinStepKeyword = 'Given' | 'When' | 'Then' | 'And' | 'But' | '*';
export type GherkinStepPhase = 'Given' | 'When' | 'Then';

export function advanceGherkinStepPhase(
  current: GherkinStepPhase,
  keyword: GherkinStepKeyword,
): GherkinStepPhase {
  if (keyword === 'Given' || keyword === 'When' || keyword === 'Then') {
    return keyword;
  }
  return current;
}

export interface StepDataTable {
  readonly rows: ReadonlyArray<ReadonlyArray<string>>;
  readonly records: ReadonlyArray<Readonly<Record<string, string>>>;
}

export interface ParsedGherkinStep {
  readonly keyword: GherkinStepKeyword;
  readonly phase: GherkinStepPhase;
  readonly text: string;
  readonly line: number;
  readonly dataTable?: StepDataTable;
  readonly docString?: string;
}

export interface ParsedGherkinScenario {
  readonly title: string;
  readonly line: number;
  readonly rule?: string;
  readonly tags: ReadonlyArray<string>;
  readonly isNoHttp: boolean;
  readonly noHttpReason?: string;
  readonly featureBackgroundSteps: ReadonlyArray<ParsedGherkinStep>;
  readonly ruleBackgroundSteps: ReadonlyArray<ParsedGherkinStep>;
  readonly steps: ReadonlyArray<ParsedGherkinStep>;
}

export interface ParsedGherkinRule {
  readonly title: string;
  readonly line: number;
  readonly tags: ReadonlyArray<string>;
  readonly backgroundSteps: ReadonlyArray<ParsedGherkinStep>;
}

export interface ParsedGherkinFeature {
  readonly title: string;
  readonly filePath: string;
  readonly designIds: ReadonlyArray<string>;
  readonly tags: ReadonlyArray<string>;
  readonly backgroundSteps: ReadonlyArray<ParsedGherkinStep>;
  readonly rules: ReadonlyArray<ParsedGherkinRule>;
  readonly scenarios: ReadonlyArray<ParsedGherkinScenario>;
}

export interface LoadedGherkinFeatureSpec {
  readonly filePath: string;
  readonly sha256: string;
  readonly rawSource: string;
  readonly feature: ParsedGherkinFeature;
}

const VERIFIED_FEATURES = new WeakSet<ParsedGherkinFeature>();
const VERIFIED_SCENARIOS = new WeakSet<ParsedGherkinScenario>();
const VERIFIED_FEATURE_SPECS = new WeakSet<LoadedGherkinFeatureSpec>();

export function isVerifiedGherkinFeature(value: unknown): value is ParsedGherkinFeature {
  return (
    typeof value === 'object' &&
    value !== null &&
    VERIFIED_FEATURES.has(value as ParsedGherkinFeature)
  );
}

export function isVerifiedGherkinScenario(value: unknown): value is ParsedGherkinScenario {
  return (
    typeof value === 'object' &&
    value !== null &&
    VERIFIED_SCENARIOS.has(value as ParsedGherkinScenario)
  );
}

export function isVerifiedGherkinFeatureSpec(value: unknown): value is LoadedGherkinFeatureSpec {
  return (
    typeof value === 'object' &&
    value !== null &&
    VERIFIED_FEATURE_SPECS.has(value as LoadedGherkinFeatureSpec)
  );
}

export function sha256Hex(input: Uint8Array | string): string {
  return createHash('sha256').update(input).digest('hex');
}

interface OutlineExamplesBlock {
  readonly line: number;
  readonly tags: ReadonlyArray<string>;
  readonly noHttpReason?: string;
  readonly headers: string[];
  readonly rows: Array<{ readonly line: number; readonly cells: string[] }>;
}

interface RawOutlineDraft {
  readonly title: string;
  readonly line: number;
  readonly rule?: string;
  readonly ruleBackgroundSteps: ReadonlyArray<ParsedGherkinStep>;
  readonly tags: ReadonlyArray<string>;
  readonly isNoHttp: boolean;
  readonly noHttpReason?: string;
  readonly steps: MutableStep[];
  readonly exampleBlocks: OutlineExamplesBlock[];
}

interface MutableStep {
  keyword: GherkinStepKeyword;
  phase: GherkinStepPhase;
  text: string;
  line: number;
  dataTable?: StepDataTable;
  docString?: string;
}

function hasUnescapedPipeEnd(trimmed: string): boolean {
  if (!trimmed.endsWith('|') || trimmed.length < 2) {
    return false;
  }
  let backslashes = 0;
  for (let i = trimmed.length - 2; i >= 0 && trimmed[i] === '\\'; i -= 1) {
    backslashes += 1;
  }
  return backslashes % 2 === 0;
}

function unescapeCell(rawCell: string): string {
  const trimmed = rawCell.trim();
  let out = '';
  for (let i = 0; i < trimmed.length; i += 1) {
    const ch = trimmed[i]!;
    if (ch === '\\' && i + 1 < trimmed.length) {
      const next = trimmed[i + 1]!;
      if (next === '|') {
        out += '|';
        i += 1;
        continue;
      }
      if (next === 'n') {
        out += '\n';
        i += 1;
        continue;
      }
      if (next === '\\') {
        out += '\\';
        i += 1;
        continue;
      }
    }
    out += ch;
  }
  return out;
}

function splitTableRow(rawRow: string, filePath: string, lineNo: number): string[] {
  const trimmed = rawRow.trim();
  if (!trimmed.startsWith('|') || !hasUnescapedPipeEnd(trimmed)) {
    throw new Error(`${filePath}:${lineNo}: Malformed Gherkin table row "${trimmed}".`);
  }
  const inner = trimmed.slice(1, -1);
  const rawCells: string[] = [];
  let current = '';
  for (let i = 0; i < inner.length; i += 1) {
    const ch = inner[i]!;
    if (ch === '\\' && i + 1 < inner.length) {
      current += ch + inner[i + 1]!;
      i += 1;
      continue;
    }
    if (ch === '|') {
      rawCells.push(unescapeCell(current));
      current = '';
      continue;
    }
    current += ch;
  }
  rawCells.push(unescapeCell(current));
  return rawCells;
}

function buildStepDataTable(rows: ReadonlyArray<ReadonlyArray<string>>): StepDataTable {
  const frozenRows = Object.freeze(rows.map((r) => Object.freeze([...r])));
  if (rows.length < 2) {
    return Object.freeze({
      rows: frozenRows,
      records: Object.freeze([]),
    });
  }
  const headers = rows[0]!;
  const records = rows.slice(1).map((cells) => {
    const rec: Record<string, string> = {};
    headers.forEach((h, idx) => {
      rec[h] = cells[idx] ?? '';
    });
    return Object.freeze(rec);
  });
  return Object.freeze({
    rows: frozenRows,
    records: Object.freeze(records),
  });
}

function interpolatePlaceholders(
  template: string,
  rowMap: Readonly<Record<string, string>>,
): string {
  return template.replace(/<([^<>]+)>/g, (full, key: string) => {
    const cleanKey = key.trim();
    return Object.prototype.hasOwnProperty.call(rowMap, cleanKey) ? (rowMap[cleanKey] ?? '') : full;
  });
}

function interpolateDataTable(
  table: StepDataTable,
  rowMap: Readonly<Record<string, string>>,
): StepDataTable {
  const interpolatedRows = table.rows.map((row) =>
    row.map((cell) => interpolatePlaceholders(cell, rowMap)),
  );
  return buildStepDataTable(interpolatedRows);
}

export function parseFeatureInternal(
  source: string,
  filePath = 'inline.feature',
  sealVerified = false,
): ParsedGherkinFeature {
  const lines = source.split(/\r?\n/);
  const designIds: string[] = [];
  let featureTitle = '';
  let featureTags: string[] = [];
  let featureNoHttpReason: string | undefined;
  const featureBackgroundSteps: MutableStep[] = [];
  interface MutableRuleDraft {
    title: string;
    line: number;
    tags: string[];
    noHttpReason?: string;
    hasBackground: boolean;
    seenScenario: boolean;
    backgroundSteps: MutableStep[];
  }
  const rules: MutableRuleDraft[] = [];
  const scenarios: ParsedGherkinScenario[] = [];

  let seenFeature = false;
  let hasFeatureBackground = false;
  let seenFeatureScenarioOrRule = false;
  let currentRule: MutableRuleDraft | null = null;
  let pendingTags: Array<{ tag: string; line: number }> = [];
  let pendingNoHttpComment: string | undefined;

  type SectionMode =
    | { kind: 'before-feature' }
    | { kind: 'feature-header' }
    | { kind: 'rule-header' }
    | { kind: 'background'; steps: MutableStep[]; seenFirstStep: boolean; phase: GherkinStepPhase }
    | {
        kind: 'scenario';
        title: string;
        steps: MutableStep[];
        seenFirstStep: boolean;
        phase: GherkinStepPhase;
      }
    | {
        kind: 'outline';
        draft: RawOutlineDraft;
        seenFirstStep: boolean;
        phase: GherkinStepPhase;
        activeExamples: OutlineExamplesBlock | null;
      };

  let section: SectionMode = { kind: 'before-feature' };
  let activeTable: Array<{ line: number; cells: string[] }> | null = null;
  let activeTargetStep: MutableStep | null = null;
  let activeDocString: {
    delimiter: '"""' | '```';
    indent: number;
    line: number;
    lines: string[];
  } | null = null;

  function flushPendingDataTable(): void {
    if (!activeTable) {
      return;
    }
    if (!activeTargetStep || activeTable.length === 0) {
      const firstLine = activeTable[0]?.line ?? 1;
      throw new Error(
        `${filePath}:${firstLine}: Unexpected table row without an owning step or Examples: block.`,
      );
    }
    const expectedCols = activeTable[0]!.cells.length;
    for (const row of activeTable) {
      if (row.cells.length !== expectedCols) {
        throw new Error(
          `${filePath}:${row.line}: Inconsistent DataTable column count: expected ${expectedCols}, got ${row.cells.length}.`,
        );
      }
    }
    activeTargetStep.dataTable = buildStepDataTable(activeTable.map((r) => r.cells));
    activeTable = null;
  }

  function finalizeOutlineIfOpen(): void {
    if (section.kind !== 'outline') {
      return;
    }
    const { draft } = section;
    if (draft.steps.length === 0) {
      throw new Error(
        `${filePath}:${draft.line}: Scenario Outline "${draft.title}" defines no Gherkin steps.`,
      );
    }
    if (draft.exampleBlocks.length === 0) {
      throw new Error(
        `${filePath}:${draft.line}: Scenario Outline "${draft.title}" must define at least one Examples: block.`,
      );
    }

    for (const block of draft.exampleBlocks) {
      if (block.headers.length === 0 || block.rows.length === 0) {
        throw new Error(
          `${filePath}:${block.line}: Examples: block in Scenario Outline "${draft.title}" must define headers and at least one data row.`,
        );
      }
      const mergedTags = [...draft.tags, ...block.tags];
      const isNoHttp = mergedTags.some((t) => t.toLowerCase() === '@no-http');
      const effectiveNoHttpReason = block.noHttpReason ?? draft.noHttpReason;
      if (isNoHttp && (!effectiveNoHttpReason || effectiveNoHttpReason.trim().length === 0)) {
        throw new ContractAntiDriftError(
          `${filePath}:${block.line}: Examples: block in Scenario Outline "${draft.title}" carries @no-http without an adjacent "# no-http: <reason>" justification comment.`,
        );
      }

      for (const row of block.rows) {
        const rowMap: Record<string, string> = {};
        block.headers.forEach((h, idx) => {
          rowMap[h] = row.cells[idx] ?? '';
        });
        const summary = block.headers.map((h) => `${h}=${rowMap[h] ?? ''}`).join(', ');
        const expandedTitle = summary ? `${draft.title} [${summary}]` : draft.title;
        const expandedSteps: ParsedGherkinStep[] = draft.steps.map((s) =>
          Object.freeze({
            keyword: s.keyword,
            phase: s.phase,
            text: interpolatePlaceholders(s.text, rowMap),
            line: s.line,
            ...(s.dataTable !== undefined
              ? { dataTable: interpolateDataTable(s.dataTable, rowMap) }
              : {}),
            ...(s.docString !== undefined
              ? { docString: interpolatePlaceholders(s.docString, rowMap) }
              : {}),
          }),
        );
        scenarios.push(
          Object.freeze({
            title: expandedTitle,
            line: row.line,
            ...(draft.rule !== undefined ? { rule: draft.rule } : {}),
            tags: Object.freeze(mergedTags),
            isNoHttp,
            ...(isNoHttp && effectiveNoHttpReason ? { noHttpReason: effectiveNoHttpReason } : {}),
            featureBackgroundSteps: Object.freeze(
              featureBackgroundSteps.map((s) => Object.freeze({ ...s })),
            ),
            ruleBackgroundSteps: Object.freeze(
              draft.ruleBackgroundSteps.map((s) => Object.freeze({ ...s })),
            ),
            steps: Object.freeze(expandedSteps),
          }),
        );
      }
    }
  }

  function ensureNoDanglingTags(beforeLine: number): void {
    if (pendingTags.length > 0) {
      throw new Error(
        `${filePath}:${pendingTags[0]!.line}: Tag "${pendingTags[0]!.tag}" is not attached to a Feature, Rule, Scenario, Scenario Outline, or Examples block (at line ${beforeLine}).`,
      );
    }
  }

  const noHttpCommentRe = /^#\s*no-http\s*:\s*(.+)$/i;
  const docStringOpenRe = /^(\s*)("""|```)(.*)$/;
  const stepLineRe = /^(Given|When|Then|And|But|\*)\s+(.+)$/;
  const lowercaseStepKeywordRe = /^(given|when|then|and|but)\s+/;

  for (let i = 0; i < lines.length; i += 1) {
    const lineNo = i + 1;
    const rawLine = lines[i]!;
    const trimmed = rawLine.trim();

    if (activeDocString !== null) {
      if (trimmed.startsWith(activeDocString.delimiter)) {
        const rest = trimmed.slice(activeDocString.delimiter.length).trim();
        if (rest.length === 0) {
          activeTargetStep!.docString = activeDocString.lines.join('\n');
          activeDocString = null;
          continue;
        }
      }
      let stripped = rawLine;
      let removed = 0;
      while (
        removed < activeDocString.indent &&
        removed < stripped.length &&
        (stripped[removed] === ' ' || stripped[removed] === '\t')
      ) {
        removed += 1;
      }
      stripped = stripped.slice(removed);
      activeDocString.lines.push(stripped);
      continue;
    }

    const docOpenMatch = docStringOpenRe.exec(rawLine);
    if (docOpenMatch) {
      flushPendingDataTable();
      ensureNoDanglingTags(lineNo);
      pendingNoHttpComment = undefined;
      if (!activeTargetStep) {
        throw new Error(
          `${filePath}:${lineNo}: Unexpected DocString without an owning Gherkin step.`,
        );
      }
      activeDocString = {
        delimiter: docOpenMatch[2] as '"""' | '```',
        indent: docOpenMatch[1]!.length,
        line: lineNo,
        lines: [],
      };
      continue;
    }

    if (trimmed.startsWith('|')) {
      ensureNoDanglingTags(lineNo);
      pendingNoHttpComment = undefined;
      const cells = splitTableRow(trimmed, filePath, lineNo);
      if (section.kind === 'outline' && section.activeExamples !== null) {
        const block = section.activeExamples;
        if (block.headers.length === 0) {
          block.headers.push(...cells);
        } else {
          if (cells.length !== block.headers.length) {
            throw new Error(
              `${filePath}:${lineNo}: Inconsistent Examples column count: expected ${block.headers.length}, got ${cells.length}.`,
            );
          }
          block.rows.push({ line: lineNo, cells });
        }
      } else {
        if (!activeTargetStep) {
          throw new Error(
            `${filePath}:${lineNo}: Unexpected table row without an owning step or Examples: block.`,
          );
        }
        if (!activeTable) {
          activeTable = [];
        }
        activeTable.push({ line: lineNo, cells });
      }
      continue;
    }

    flushPendingDataTable();

    if (trimmed.length === 0) {
      continue;
    }

    if (trimmed.startsWith('#')) {
      if (!seenFeature && trimmed.includes('# Design:')) {
        const afterDesign = trimmed.split('# Design:')[1] ?? '';
        for (const token of afterDesign.split(/[,\s]+/)) {
          const clean = token.trim();
          if (clean.length > 0 && !designIds.includes(clean)) {
            designIds.push(clean);
          }
        }
      }
      const noHttpMatch = noHttpCommentRe.exec(trimmed);
      if (noHttpMatch && noHttpMatch[1]!.trim().length > 0) {
        pendingNoHttpComment = noHttpMatch[1]!.trim();
      }
      continue;
    }

    if (trimmed.startsWith('@')) {
      const [tagPartRaw, inlineCommentRaw] = trimmed.split('#', 2);
      if (inlineCommentRaw) {
        const inlineMatch = noHttpCommentRe.exec(`# ${inlineCommentRaw.trim()}`);
        if (inlineMatch && inlineMatch[1]!.trim().length > 0) {
          pendingNoHttpComment = inlineMatch[1]!.trim();
        }
      }
      const parsedTags = (tagPartRaw ?? '')
        .trim()
        .split(/\s+/)
        .filter((t) => t.length > 0);
      for (const tok of parsedTags) {
        if (!tok.startsWith('@') || tok.length < 2) {
          throw new Error(`${filePath}:${lineNo}: Invalid Gherkin tag "${tok}".`);
        }
        pendingTags.push({ tag: tok, line: lineNo });
      }
      continue;
    }

    if (trimmed.startsWith('Feature:')) {
      if (seenFeature) {
        throw new Error(`${filePath}:${lineNo}: Multiple Feature: declarations in one file.`);
      }
      seenFeature = true;
      featureTitle = trimmed.slice('Feature:'.length).trim();
      featureTags = pendingTags.map((t) => t.tag);
      const featureIsNoHttp = featureTags.some((t) => t.toLowerCase() === '@no-http');
      if (featureIsNoHttp) {
        if (!pendingNoHttpComment || pendingNoHttpComment.trim().length === 0) {
          throw new ContractAntiDriftError(
            `${filePath}:${lineNo}: Feature "${featureTitle}" carries @no-http without an adjacent "# no-http: <reason>" justification comment.`,
          );
        }
        featureNoHttpReason = pendingNoHttpComment;
      }
      pendingTags = [];
      pendingNoHttpComment = undefined;
      section = { kind: 'feature-header' };
      activeTargetStep = null;
      continue;
    }

    if (!seenFeature) {
      throw new Error(
        `${filePath}:${lineNo}: Unexpected line before "Feature:" declaration: "${trimmed}".`,
      );
    }

    if (trimmed.startsWith('Rule:')) {
      finalizeOutlineIfOpen();
      seenFeatureScenarioOrRule = true;
      const ruleTitle = trimmed.slice('Rule:'.length).trim();
      if (!ruleTitle) {
        throw new Error(`${filePath}:${lineNo}: Rule: declaration requires a non-empty title.`);
      }
      const ruleTags = pendingTags.map((t) => t.tag);
      const ruleIsNoHttp = ruleTags.some((t) => t.toLowerCase() === '@no-http');
      const effectiveRuleReason = pendingNoHttpComment ?? featureNoHttpReason;
      if (ruleIsNoHttp && (!effectiveRuleReason || effectiveRuleReason.trim().length === 0)) {
        throw new ContractAntiDriftError(
          `${filePath}:${lineNo}: Rule "${ruleTitle}" carries @no-http without an adjacent "# no-http: <reason>" justification comment.`,
        );
      }
      currentRule = {
        title: ruleTitle,
        line: lineNo,
        tags: ruleTags,
        ...(ruleIsNoHttp && effectiveRuleReason ? { noHttpReason: effectiveRuleReason } : {}),
        hasBackground: false,
        seenScenario: false,
        backgroundSteps: [],
      };
      rules.push(currentRule);
      pendingTags = [];
      pendingNoHttpComment = undefined;
      section = { kind: 'rule-header' };
      activeTargetStep = null;
      continue;
    }

    if (trimmed.startsWith('Background:')) {
      ensureNoDanglingTags(lineNo);
      pendingNoHttpComment = undefined;
      finalizeOutlineIfOpen();
      if (currentRule) {
        if (currentRule.hasBackground) {
          throw new Error(
            `${filePath}:${lineNo}: Duplicate Background: declaration in Rule "${currentRule.title}".`,
          );
        }
        if (currentRule.seenScenario) {
          throw new Error(
            `${filePath}:${lineNo}: Background: must appear before any Scenario or Scenario Outline in Rule "${currentRule.title}".`,
          );
        }
        currentRule.hasBackground = true;
      } else {
        if (hasFeatureBackground) {
          throw new Error(`${filePath}:${lineNo}: Duplicate Background: declaration in same scope.`);
        }
        if (seenFeatureScenarioOrRule) {
          throw new Error(
            `${filePath}:${lineNo}: Background: must appear before any Scenario, Scenario Outline, or Rule in Feature scope.`,
          );
        }
        hasFeatureBackground = true;
      }
      const targetBg = currentRule ? currentRule.backgroundSteps : featureBackgroundSteps;
      section = { kind: 'background', steps: targetBg, seenFirstStep: false, phase: 'Given' };
      activeTargetStep = null;
      continue;
    }

    if (trimmed.startsWith('Examples:') || trimmed.startsWith('Scenarios:')) {
      if (section.kind !== 'outline') {
        throw new Error(
          `${filePath}:${lineNo}: Examples: block is only valid inside a Scenario Outline.`,
        );
      }
      const blockTags = pendingTags.map((t) => t.tag);
      const block: OutlineExamplesBlock = {
        line: lineNo,
        tags: blockTags,
        ...(pendingNoHttpComment !== undefined ? { noHttpReason: pendingNoHttpComment } : {}),
        headers: [],
        rows: [],
      };
      section.draft.exampleBlocks.push(block);
      section.activeExamples = block;
      pendingTags = [];
      pendingNoHttpComment = undefined;
      activeTargetStep = null;
      continue;
    }

    const outlinePrefix = trimmed.startsWith('Scenario Outline:')
      ? 'Scenario Outline:'
      : trimmed.startsWith('Scenario Template:')
        ? 'Scenario Template:'
        : null;

    if (outlinePrefix) {
      finalizeOutlineIfOpen();
      if (currentRule) {
        currentRule.seenScenario = true;
      } else {
        seenFeatureScenarioOrRule = true;
      }
      const title = trimmed.slice(outlinePrefix.length).trim();
      if (!title) {
        throw new Error(`${filePath}:${lineNo}: Scenario Outline requires a non-empty title.`);
      }
      const mergedTags = [
        ...featureTags,
        ...(currentRule ? currentRule.tags : []),
        ...pendingTags.map((t) => t.tag),
      ];
      const isNoHttp = mergedTags.some((t) => t.toLowerCase() === '@no-http');
      const effectiveReason =
        pendingNoHttpComment ?? currentRule?.noHttpReason ?? featureNoHttpReason;
      if (isNoHttp && (!effectiveReason || effectiveReason.trim().length === 0)) {
        throw new ContractAntiDriftError(
          `${filePath}:${lineNo}: Scenario Outline "${title}" carries @no-http without an adjacent "# no-http: <reason>" justification comment.`,
        );
      }
      const draft: RawOutlineDraft = {
        title,
        line: lineNo,
        ...(currentRule ? { rule: currentRule.title } : {}),
        ruleBackgroundSteps: currentRule ? [...currentRule.backgroundSteps] : [],
        tags: mergedTags,
        isNoHttp,
        ...(isNoHttp && effectiveReason ? { noHttpReason: effectiveReason } : {}),
        steps: [],
        exampleBlocks: [],
      };
      section = {
        kind: 'outline',
        draft,
        seenFirstStep: false,
        phase: 'Given',
        activeExamples: null,
      };
      pendingTags = [];
      pendingNoHttpComment = undefined;
      activeTargetStep = null;
      continue;
    }

    const scenarioPrefix = trimmed.startsWith('Scenario:')
      ? 'Scenario:'
      : trimmed.startsWith('Example:')
        ? 'Example:'
        : null;

    if (scenarioPrefix) {
      finalizeOutlineIfOpen();
      if (currentRule) {
        currentRule.seenScenario = true;
      } else {
        seenFeatureScenarioOrRule = true;
      }
      const title = trimmed.slice(scenarioPrefix.length).trim();
      if (!title) {
        throw new Error(`${filePath}:${lineNo}: Scenario requires a non-empty title.`);
      }
      const mergedTags = [
        ...featureTags,
        ...(currentRule ? currentRule.tags : []),
        ...pendingTags.map((t) => t.tag),
      ];
      const isNoHttp = mergedTags.some((t) => t.toLowerCase() === '@no-http');
      const effectiveReason =
        pendingNoHttpComment ?? currentRule?.noHttpReason ?? featureNoHttpReason;
      if (isNoHttp && (!effectiveReason || effectiveReason.trim().length === 0)) {
        throw new ContractAntiDriftError(
          `${filePath}:${lineNo}: Scenario "${title}" carries @no-http without an adjacent "# no-http: <reason>" justification comment.`,
        );
      }
      const steps: MutableStep[] = [];
      scenarios.push({
        title,
        line: lineNo,
        ...(currentRule ? { rule: currentRule.title } : {}),
        tags: Object.freeze(mergedTags),
        isNoHttp,
        ...(isNoHttp && effectiveReason ? { noHttpReason: effectiveReason } : {}),
        featureBackgroundSteps: featureBackgroundSteps as unknown as ReadonlyArray<ParsedGherkinStep>,
        ruleBackgroundSteps: (currentRule
          ? [...currentRule.backgroundSteps]
          : []) as unknown as ReadonlyArray<ParsedGherkinStep>,
        steps: steps as unknown as ReadonlyArray<ParsedGherkinStep>,
      });
      section = { kind: 'scenario', title, steps, seenFirstStep: false, phase: 'Given' };
      pendingTags = [];
      pendingNoHttpComment = undefined;
      activeTargetStep = null;
      continue;
    }

    ensureNoDanglingTags(lineNo);
    pendingNoHttpComment = undefined;

    const inStepBlock =
      section.kind === 'background' ||
      section.kind === 'scenario' ||
      (section.kind === 'outline' && section.activeExamples === null);

    if (inStepBlock && lowercaseStepKeywordRe.test(trimmed)) {
      throw new Error(
        `${filePath}:${lineNo}: Gherkin step keyword must be capitalized ("${trimmed}").`,
      );
    }

    const stepMatch = stepLineRe.exec(trimmed);
    if (stepMatch) {
      if (
        section.kind === 'before-feature' ||
        section.kind === 'feature-header' ||
        section.kind === 'rule-header'
      ) {
        throw new Error(
          `${filePath}:${lineNo}: Orphan Gherkin step "${trimmed}" outside Scenario or Background.`,
        );
      }
      if (section.kind === 'outline' && section.activeExamples !== null) {
        throw new Error(
          `${filePath}:${lineNo}: Gherkin step "${trimmed}" cannot appear after Examples: in Scenario Outline "${section.draft.title}".`,
        );
      }

      const kw = stepMatch[1] as GherkinStepKeyword;
      section.phase = advanceGherkinStepPhase(section.phase, kw);

      const mutableStep: MutableStep = {
        keyword: kw,
        phase: section.phase,
        text: stepMatch[2]!.trim(),
        line: lineNo,
      };
      activeTargetStep = mutableStep;

      if (section.kind === 'background') {
        section.seenFirstStep = true;
        section.steps.push(mutableStep);
      } else if (section.kind === 'scenario') {
        section.seenFirstStep = true;
        section.steps.push(mutableStep);
      } else if (section.kind === 'outline') {
        section.seenFirstStep = true;
        section.draft.steps.push(mutableStep);
      }
      continue;
    }

    if (section.kind === 'feature-header' || section.kind === 'rule-header') {
      continue;
    }
    if (section.kind === 'background' && !section.seenFirstStep) {
      continue;
    }
    if (section.kind === 'scenario' && !section.seenFirstStep) {
      continue;
    }
    if (
      section.kind === 'outline' &&
      section.activeExamples === null &&
      !section.seenFirstStep
    ) {
      continue;
    }

    throw new Error(`${filePath}:${lineNo}: Unrecognized Gherkin line "${trimmed}".`);
  }

  if (activeDocString !== null) {
    throw new Error(
      `${filePath}:${activeDocString.line}: Unclosed DocString (${activeDocString.delimiter}).`,
    );
  }

  flushPendingDataTable();
  ensureNoDanglingTags(lines.length);
  finalizeOutlineIfOpen();

  if (!seenFeature || !featureTitle) {
    throw new Error(`${filePath}: Gherkin file is missing a "Feature:" declaration.`);
  }
  if (scenarios.length === 0) {
    throw new Error(`${filePath}: Gherkin feature "${featureTitle}" defines no scenarios.`);
  }

  const frozenFeatureBg = Object.freeze(
    featureBackgroundSteps.map((s) => Object.freeze({ ...s })),
  );

  const seenScenarioTitles = new Set<string>();
  const finalizedScenarios = scenarios.map((scen) => {
    if (scen.steps.length === 0) {
      throw new Error(
        `${filePath}:${scen.line}: Scenario "${scen.title}" defines no Gherkin steps.`,
      );
    }
    if (seenScenarioTitles.has(scen.title)) {
      throw new Error(
        `${filePath}:${scen.line}: Duplicate Scenario title "${scen.title}" in feature "${featureTitle}".`,
      );
    }
    seenScenarioTitles.add(scen.title);
    const sealedScenario: ParsedGherkinScenario = Object.freeze({
      ...scen,
      tags: Object.freeze([...scen.tags]),
      featureBackgroundSteps: frozenFeatureBg,
      ruleBackgroundSteps: Object.freeze(
        scen.ruleBackgroundSteps.map((s) => Object.freeze({ ...s })),
      ),
      steps: Object.freeze(scen.steps.map((s) => Object.freeze({ ...s }))),
    });
    if (sealVerified) {
      VERIFIED_SCENARIOS.add(sealedScenario);
    }
    return sealedScenario;
  });

  const finalizedRules: ParsedGherkinRule[] = rules.map((r) =>
    Object.freeze({
      title: r.title,
      line: r.line,
      tags: Object.freeze([...r.tags]),
      backgroundSteps: Object.freeze(r.backgroundSteps.map((s) => Object.freeze({ ...s }))),
    }),
  );

  const sealedFeature: ParsedGherkinFeature = Object.freeze({
    title: featureTitle,
    filePath,
    designIds: Object.freeze(designIds),
    tags: Object.freeze(featureTags),
    backgroundSteps: frozenFeatureBg,
    rules: Object.freeze(finalizedRules),
    scenarios: Object.freeze(finalizedScenarios),
  });
  if (sealVerified) {
    VERIFIED_FEATURES.add(sealedFeature);
  }
  return sealedFeature;
}

/**
 * Strictly parses a Gherkin `.feature` source string into a deep-frozen AST with expanded scenarios
 * and phase-resolved steps (`phase: 'Given' | 'When' | 'Then'`) without sealing in the disk-verified
 * `WeakSet`s (preventing inline strings from forging on-disk `LoadedGherkinFeatureSpec` receipts).
 */
export function parseFeatureSource(
  source: string,
  filePath = 'inline.feature',
): ParsedGherkinFeature {
  return parseFeatureInternal(source, filePath, false);
}

export function inferCallerDirectory(
  callerMetaUrl?: string,
  vitestTestPathFallback?: string,
): string {
  if (callerMetaUrl) {
    if (callerMetaUrl.startsWith('file://')) {
      return dirname(fileURLToPath(callerMetaUrl));
    }
    return dirname(callerMetaUrl);
  }

  if (vitestTestPathFallback && vitestTestPathFallback.length > 0) {
    return dirname(vitestTestPathFallback);
  }

  const stack = new Error().stack ?? '';
  const thisFilePath = fileURLToPath(import.meta.url);
  for (const line of stack.split('\n')) {
    const fileUrlMatch = /(file:\/\/[^\s):]+):\d+:\d+/.exec(line);
    if (fileUrlMatch) {
      const candidate = fileURLToPath(fileUrlMatch[1]!);
      if (
        candidate !== thisFilePath &&
        !candidate.endsWith('/gherkin.ts') &&
        !candidate.endsWith('/gherkin.js') &&
        !candidate.includes('node_modules')
      ) {
        return dirname(candidate);
      }
    }
    const posixMatch = /(\/[^\s):]+\.(?:ts|tsx|js|jsx|mts|mjs)):\d+:\d+/.exec(line);
    if (
      posixMatch &&
      posixMatch[1] !== thisFilePath &&
      !posixMatch[1]!.endsWith('/gherkin.ts') &&
      !posixMatch[1]!.endsWith('/gherkin.js') &&
      !posixMatch[1]!.includes('node_modules')
    ) {
      return dirname(posixMatch[1]!);
    }
  }

  return process.cwd();
}

const EXPLICIT_HTTP_STATUS_LEAK_RE =
  /(?:(?:^|\b(?:then|and|but|when|that|if)\s+)(?:40[0-9]|41[0-8]|42[1-9]|431|451|50[0-8]|51[01])\s+(?:is|was)\s+(?:returned|received|reported|emitted|thrown|raised)\b|\b(?:HTTP(?:\/\d(?:\.\d)?)?\s+[1-5]\d{2}|status(?:\s+code)?\s*:?\s*[1-5]\d{2}|(?:status|response|error|HTTP|refusal|rejection|returned|return)\s+code\s+is\s+[45]\d{2}|(?:is\s+refused(?:\s+with)?|(?:refuses?|refused|rejects?|rejected)(?:\s+[A-Za-z0-9_-]+){0,3}\s+with|fails?(?:\s+with)?|failed(?:\s+with)?|returns?|returned|responds?(?:\s+with)?|responded(?:\s+with)?|replies(?:\s+with)?|replied(?:\s+with)?|answers?(?:\s+with)?|answered(?:\s+with)?)\s+(?:an?\s+|the\s+)?(?:(?:HTTP|status|error|refusal|response)\s+)?code\s+(?:10[0-3]|20[0-8]|226|30[0-8]|40[0-9]|41[0-8]|42[1-9]|431|451|50[0-8]|51[01])|(?:an?\s+(?:HTTP\s*)?|HTTP\s+)(?:10[0-3]|20[0-8]|226|30[0-8]|40[0-9]|41[0-8]|42[1-9]|431|451|50[0-8]|51[01])\s+(?:is|was)\s+(?:returned|received|responded|replied|answered|reported|emitted|sent|thrown|raised)|(?:responds?(?:\s+with)?|responded(?:\s+with)?|replies(?:\s+with)?|replied(?:\s+with)?|answers?\s+with|answered\s+with)\s+(?:an?\s+)?(?:HTTP\s*)?(?:10[0-3]|20[0-8]|226|30[0-8]|40[0-9]|41[0-8]|42[1-9]|431|451|50[0-8]|51[01])|(?:(?:answers?|answered|fails?(?:\s+with)?|failed(?:\s+with)?)\s+(?:an?\s+)?HTTP\s*|(?:rejects?|rejected)(?:\s+[A-Za-z0-9_-]+){0,3}\s+with\s+(?:an?\s+)?(?:HTTP\s*)?)(?:40[0-9]|41[0-8]|42[1-9]|431|451|50[0-8]|51[01])|(?:HTTP\s*)?(?:40[0-9]|41[0-8]|42[1-9]|431|451|50[0-8]|51[01])\s+(?:refusals?|rejections?|Bad\s+Request|Unauthorized|Payment\s+Required|Forbidden|Not\s+Found|Method\s+Not\s+Allowed|Not\s+Acceptable|Request\s+Timeout|Conflict|Gone|Precondition\s+Failed|Payload\s+Too\s+Large|Unsupported\s+Media\s+Type|Unprocessable(?:\s+(?:Entity|Content))?|Too\s+Many\s+Requests|Internal\s+Server\s+Error|Not\s+Implemented|Bad\s+Gateway|Service\s+Unavailable|Gateway\s+Timeout)|(?:Bad\s+Request|Unauthorized|Payment\s+Required|Forbidden|Not\s+Found|Method\s+Not\s+Allowed|Not\s+Acceptable|Request\s+Timeout|Conflict|Precondition\s+Failed|Payload\s+Too\s+Large|Unsupported\s+Media\s+Type|Unprocessable(?:\s+(?:Entity|Content))?|Too\s+Many\s+Requests|Internal\s+Server\s+Error|Not\s+Implemented|Bad\s+Gateway|Service\s+Unavailable|Gateway\s+Timeout)\s+(?:HTTP\s*)?(?:40[0-9]|41[0-8]|42[1-9]|431|451|50[0-8]|51[01])|(?:returns?|returned|receives?|received|gets?|got|refuses?|refused|replies|replied|says|said)\s+(?:an?\s+)?(?:HTTP\s*)?(?:40[0-9]|41[0-8]|42[1-9]|431|451|50[0-8]|51[01])\s+(?:with|because|when|if|due\s+to|on|for|after))\b)/i;

const REFUSAL_ERROR_HTTP_STATUS_CANDIDATE_RE =
  /\b(?:error\s+(?:HTTP\s*)?[45]\d{2}|(?:(?:refuses?|refused)(?:\s+[A-Za-z0-9_-]+){0,3}\s+with|is\s+refused(?:\s+with)?|fails?(?:\s+with)?|failed(?:\s+with)?|answers?|answered)\s+(?:an?\s+)?(?:HTTP\s*)?(?:40[0-9]|41[0-8]|42[1-9]|431|451|50[0-8]|51[01]))\b/gi;

const REFUSAL_ERROR_HTTP_TRAILING_RE =
  /^\s*(?:$|[,.;:!?)}\]"']|(?:(?:with|because(?:\s+of)?)\s+(?:an?\s+|the\s+)?)?(?:status|responses?|errors?|codes?|http|refusals?|rejections?|problems?|payloads?|bod(?:y|ies)|headers?|json|ok|created|accepted|no\s+content|bad\s+request|unauthorized|forbidden|not\s+found|method\s+not\s+allowed|conflict|gone|precondition|unsupported|unprocessable|too\s+many|internal|bad\s+gateway|unavailable|gateway\s+timeout)\b|(?:with|because(?:\s+of)?)\s+(?:an?\s+|the\s+)?(?:messages?|banners?|alerts?|notices?|warnings?|details?|descriptions?|texts?|dialogs?|toasts?|popups?|modals?|summaries|summary)\b|(?:banners?|alerts?|messages?|notices?|dialogs?|toasts?|badges?|screens?|pages?|warnings?|popups?|modals?|overlays?|panels?|cards?|bars?|fields?|summaries|summary|indicators?|details?|is|was|appears?|appeared|occurs?|occurred|shows?|shown|displays?|displayed|blocks?|blocked|prevents?|prevented|stops?|stopped|halts?|halted|rejects?|rejected|indicates?|indicated|states?|stated|explains?|explained|lists?|listed|highlights?|highlighted|reports?|reported|returns?|returned|because|when|if|due\s+to|on|for|after|from|in|at|into|across|during|while|until|upon|over|under|by|against)\b)/i;

const VERB_HTTP_STATUS_CANDIDATE_RE =
  /\b(?:returns?|returned|answers?|answered|receives?|received|gets?|got|refuses?|refused|replies|replied|says|said)\s+(?:an?\s+)?(?:HTTP\s*)?(?:10[0-3]|20[0-8]|226|30[0-8]|40[0-9]|41[0-8]|42[1-9]|431|451|50[0-8]|51[01])\b/gi;

const VERB_HTTP_TRAILING_LEXICON_RE =
  /^\s*(?:$|[,.;:!?)}\]"']|(?:(?:with|because(?:\s+of)?)\s+(?:an?\s+|the\s+)?)?(?:status|responses?|errors?|codes?|http|refusals?|rejections?|problems?|payloads?|bod(?:y|ies)|headers?|json|ok|created|accepted|no\s+content|bad\s+request|unauthorized|forbidden|not\s+found|method\s+not\s+allowed|conflict|gone|precondition|unsupported|unprocessable|too\s+many|internal|bad\s+gateway|unavailable|gateway\s+timeout)\b)/i;

export function assertPureGherkinHttpProse(rawSource: string, filePath: string): void {
  const lines = rawSource.split(/\r?\n/);
  for (let idx = 0; idx < lines.length; idx += 1) {
    const trimmed = (lines[idx] ?? '').trim();
    if (!trimmed || trimmed.startsWith('#') || trimmed.startsWith('@')) {
      continue;
    }
    const explicitHit = EXPLICIT_HTTP_STATUS_LEAK_RE.exec(trimmed);
    if (explicitHit) {
      throw new ContractAntiDriftError(
        `${filePath}:${String(idx + 1)}: HTTP status phrase "${explicitHit[0]}" is forbidden in pure business/UX Gherkin.`,
      );
    }
    REFUSAL_ERROR_HTTP_STATUS_CANDIDATE_RE.lastIndex = 0;
    let rm: RegExpExecArray | null;
    while ((rm = REFUSAL_ERROR_HTTP_STATUS_CANDIDATE_RE.exec(trimmed)) !== null) {
      const tail = trimmed.slice(rm.index + rm[0].length);
      if (REFUSAL_ERROR_HTTP_TRAILING_RE.test(tail)) {
        throw new ContractAntiDriftError(
          `${filePath}:${String(idx + 1)}: HTTP status phrase "${rm[0]}" is forbidden in pure business/UX Gherkin.`,
        );
      }
    }
    VERB_HTTP_STATUS_CANDIDATE_RE.lastIndex = 0;
    let m: RegExpExecArray | null;
    while ((m = VERB_HTTP_STATUS_CANDIDATE_RE.exec(trimmed)) !== null) {
      const tail = trimmed.slice(m.index + m[0].length);
      if (VERB_HTTP_TRAILING_LEXICON_RE.test(tail)) {
        throw new ContractAntiDriftError(
          `${filePath}:${String(idx + 1)}: HTTP status phrase "${m[0]}" is forbidden in pure business/UX Gherkin.`,
        );
      }
    }
  }
}

/**
 * Synchronously reads a Gherkin `.feature` file from disk, computes its exact raw-byte SHA-256 digest,
 * parses and expands its scenarios and phase-resolved steps without Vitest dependencies, and seals the
 * resulting `LoadedGherkinFeatureSpec` in `VERIFIED_FEATURE_SPECS` for `createBrowserVerificationSession`.
 */
export function loadFeatureSpec(
  featureRelativeOrAbsPath: string,
  callerMetaUrl?: string,
  vitestTestPathFallback?: string,
): LoadedGherkinFeatureSpec {
  const resolvedPath = isAbsolute(featureRelativeOrAbsPath)
    ? featureRelativeOrAbsPath
    : resolve(
        inferCallerDirectory(callerMetaUrl, vitestTestPathFallback),
        featureRelativeOrAbsPath,
      );
  const rawBytes = readFileSync(resolvedPath);
  const sha256 = sha256Hex(rawBytes);
  const rawSource = rawBytes.toString('utf8');
  assertPureGherkinHttpProse(rawSource, resolvedPath);
  const feature = parseFeatureInternal(rawSource, resolvedPath, true);
  const spec: LoadedGherkinFeatureSpec = Object.freeze({
    filePath: resolvedPath,
    sha256,
    rawSource,
    feature,
  });
  VERIFIED_FEATURE_SPECS.add(spec);
  return spec;
}

const SKIPPED_TREE_DIRS = new Set([
  '.git',
  'node_modules',
  'dist',
  'coverage',
  '.turbo',
  '.vite',
  'build',
  'target',
]);

export interface ComputeTreeSha256Options {
  readonly workspaceRoot: string;
  readonly contractsRoot?: string;
  readonly webRoot?: string;
}

/**
 * Computes a deterministic SHA-256 digest over `<contractsRoot>` and `<webRoot>` regular files
 * sorted by UTF-8 byte order of relative POSIX path (`<rel_posix>\0<raw_bytes>\0`), matching
 * `specctl::evidence::compute_workspace_tree_sha256` byte-for-byte.
 */
export function computeTreeSha256(options: ComputeTreeSha256Options): string {
  const wsRoot = resolve(options.workspaceRoot);
  const contractsRel = options.contractsRoot ?? 'contracts';
  const webRel = options.webRoot ?? 'web';
  const roots = [resolve(wsRoot, contractsRel), resolve(wsRoot, webRel)];

  const discovered: Array<{ relPosix: string; fullPath: string }> = [];

  const walk = (dir: string): void => {
    if (!existsSync(dir) || !statSync(dir).isDirectory()) {
      return;
    }
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const fullPath = join(dir, entry.name);
      if (entry.isDirectory()) {
        if (!SKIPPED_TREE_DIRS.has(entry.name)) {
          walk(fullPath);
        }
      } else if (entry.isFile()) {
        if (entry.name === '.DS_Store') {
          continue;
        }
        const relPosix = relative(wsRoot, fullPath).split(sep).join('/');
        discovered.push({ relPosix, fullPath });
      }
    }
  };

  for (const r of roots) {
    walk(r);
  }

  discovered.sort((a, b) =>
    Buffer.compare(Buffer.from(a.relPosix, 'utf8'), Buffer.from(b.relPosix, 'utf8')),
  );

  const hasher = createHash('sha256');
  let prevRel: string | null = null;
  for (const item of discovered) {
    if (item.relPosix === prevRel) {
      continue;
    }
    prevRel = item.relPosix;
    const rawBytes = readFileSync(item.fullPath);
    hasher.update(Buffer.from(item.relPosix, 'utf8'));
    hasher.update(Buffer.from([0]));
    hasher.update(rawBytes);
    hasher.update(Buffer.from([0]));
  }
  return hasher.digest('hex');
}
