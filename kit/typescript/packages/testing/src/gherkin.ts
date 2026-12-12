import { readFileSync } from 'node:fs';
import { dirname, isAbsolute, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { cleanup } from '@testing-library/react';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';

import {
  ContractAntiDriftError,
  isVerifiedContractTestServer,
  type ContractTestServer,
} from './msw.js';

export type GherkinStepKeyword = 'Given' | 'When' | 'Then' | 'And' | 'But' | '*';

export interface StepDataTable {
  readonly rows: ReadonlyArray<ReadonlyArray<string>>;
  readonly records: ReadonlyArray<Readonly<Record<string, string>>>;
}

export interface ParsedGherkinStep {
  readonly keyword: GherkinStepKeyword;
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

const VERIFIED_FEATURES = new WeakSet<ParsedGherkinFeature>();
const VERIFIED_SCENARIOS = new WeakSet<ParsedGherkinScenario>();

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

/**
 * Strictly parses a Gherkin `.feature` specification, validating unrecognized lines (`filePath:lineNo`),
 * `# Design:` IDs, adjacent `@no-http` + `# no-http: <reason>` justifications, `Rule:`-scoped `Background:`,
 * `Scenario:` / `Example:`, `Scenario Outline:` with multiple `Examples:`, 1+-row DataTables (`\|`, `\n`, `\\`),
 * and delimiter-matched dedented DocStrings (`"""` / `` ``` ``).
 */
export function parseFeature(source: string, filePath = 'inline.feature'): ParsedGherkinFeature {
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
    | { kind: 'background'; steps: MutableStep[]; seenFirstStep: boolean }
    | { kind: 'scenario'; title: string; steps: MutableStep[]; seenFirstStep: boolean }
    | {
        kind: 'outline';
        draft: RawOutlineDraft;
        seenFirstStep: boolean;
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
      section = { kind: 'background', steps: targetBg, seenFirstStep: false };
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
      section = { kind: 'outline', draft, seenFirstStep: false, activeExamples: null };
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
      section = { kind: 'scenario', title, steps, seenFirstStep: false };
      pendingTags = [];
      pendingNoHttpComment = undefined;
      activeTargetStep = null;
      continue;
    }

    ensureNoDanglingTags(lineNo);
    // Any non-comment, non-tag line breaks adjacency for `# no-http:`!
    pendingNoHttpComment = undefined;

    if (lowercaseStepKeywordRe.test(trimmed)) {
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

      const mutableStep: MutableStep = {
        keyword: stepMatch[1] as GherkinStepKeyword,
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

    // Non-step line: only allowed as free-form description right after Feature:/Rule: or before first step!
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
    VERIFIED_SCENARIOS.add(sealedScenario);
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
  VERIFIED_FEATURES.add(sealedFeature);
  return sealedFeature;
}

function inferCallerDirectory(callerMetaUrl?: string): string {
  if (callerMetaUrl) {
    if (callerMetaUrl.startsWith('file://')) {
      return dirname(fileURLToPath(callerMetaUrl));
    }
    return dirname(callerMetaUrl);
  }

  const vitestPath = (expect as unknown as { getState?: () => { testPath?: string } }).getState?.()
    ?.testPath;
  if (vitestPath && vitestPath.length > 0) {
    return dirname(vitestPath);
  }

  const stack = new Error().stack ?? '';
  const thisFilePath = fileURLToPath(import.meta.url);
  for (const line of stack.split('\n')) {
    const fileUrlMatch = /(file:\/\/[^\s):]+):\d+:\d+/.exec(line);
    if (fileUrlMatch) {
      const candidate = fileURLToPath(fileUrlMatch[1]!);
      if (candidate !== thisFilePath && !candidate.includes('node_modules')) {
        return dirname(candidate);
      }
    }
    const posixMatch = /(\/[^\s):]+\.(?:ts|tsx|js|jsx|mts|mjs)):\d+:\d+/.exec(line);
    if (posixMatch && posixMatch[1] !== thisFilePath && !posixMatch[1]!.includes('node_modules')) {
      return dirname(posixMatch[1]!);
    }
  }

  return process.cwd();
}

/**
 * Synchronously loads and parses a co-located Gherkin `.feature` file relative to the calling
 * `.steps.ts(x)` / `.test.ts(x)` module (`loadFeature('./slice.feature')`).
 */
export function loadFeature(
  featureRelativeOrAbsPath: string,
  callerMetaUrl?: string,
): ParsedGherkinFeature {
  const resolvedPath = isAbsolute(featureRelativeOrAbsPath)
    ? featureRelativeOrAbsPath
    : resolve(inferCallerDirectory(callerMetaUrl), featureRelativeOrAbsPath);
  const raw = readFileSync(resolvedPath, 'utf8');
  return parseFeature(raw, resolvedPath);
}

export type StepPattern = string | RegExp;

export interface StepExecutionExtras {
  readonly dataTable?: StepDataTable;
  readonly docString?: string;
}

export type StepHandler = (...args: any[]) => void | Promise<void>;

export interface RegisteredStepDef {
  readonly pattern: StepPattern;
  readonly handler: StepHandler;
}

export interface StepRegistrar {
  readonly Given: (pattern: StepPattern, handler: StepHandler) => void;
  readonly When: (pattern: StepPattern, handler: StepHandler) => void;
  readonly Then: (pattern: StepPattern, handler: StepHandler) => void;
  readonly And: (pattern: StepPattern, handler: StepHandler) => void;
  readonly But: (pattern: StepPattern, handler: StepHandler) => void;
}

type CapturedConverter =
  | { readonly groupCount: 1; readonly parse: (g1: string) => unknown }
  | { readonly groupCount: 2; readonly parse: (g1: string | undefined, g2: string | undefined) => unknown };

function matchStepPattern(
  pattern: StepPattern,
  stepText: string,
): { matched: true; args: unknown[] } | { matched: false } {
  if (pattern instanceof RegExp) {
    const m = pattern.exec(stepText);
    if (!m) {
      return { matched: false };
    }
    return { matched: true, args: m.slice(1) };
  }

  if (pattern === stepText) {
    return { matched: true, args: [] };
  }

  if (!pattern.includes('{')) {
    return { matched: false };
  }

  const converters: CapturedConverter[] = [];
  const escaped = pattern
    .replace(/[.*+?^$()|[\]\\]/g, '\\$&')
    .replace(/\{string\}|\{int\}|\{float\}|\{word\}/g, (token) => {
      if (token === '{string}') {
        converters.push({
          groupCount: 2,
          parse: (dbl, sgl) => dbl ?? sgl ?? '',
        });
        return '(?:"([^"]*)"|\'([^\']*)\')';
      }
      if (token === '{int}') {
        converters.push({
          groupCount: 1,
          parse: (s) => Number.parseInt(s, 10),
        });
        return '(-?\\d+)';
      }
      if (token === '{float}') {
        converters.push({
          groupCount: 1,
          parse: (s) => Number.parseFloat(s),
        });
        return '(-?\\d+(?:\\.\\d+)?)';
      }
      converters.push({
        groupCount: 1,
        parse: (s) => s,
      });
      return '([^\\s]+)';
    });

  const compiled = new RegExp(`^${escaped}$`);
  const match = compiled.exec(stepText);
  if (!match) {
    return { matched: false };
  }
  const args: unknown[] = [];
  let groupCursor = 1;
  for (const conv of converters) {
    if (conv.groupCount === 2) {
      args.push(conv.parse(match[groupCursor], match[groupCursor + 1]));
      groupCursor += 2;
    } else {
      args.push(conv.parse(match[groupCursor]!));
      groupCursor += 1;
    }
  }
  return { matched: true, args };
}

function createStepCollector(targetList: RegisteredStepDef[]): StepRegistrar {
  const push = (pattern: StepPattern, handler: StepHandler) => {
    targetList.push({ pattern, handler });
  };
  return {
    Given: push,
    When: push,
    Then: push,
    And: push,
    But: push,
  };
}

export interface ExecuteScenarioOptions {
  readonly scenario: ParsedGherkinScenario;
  readonly registeredBackgroundSteps?: ReadonlyArray<RegisteredStepDef>;
  readonly registeredRuleBackgroundSteps?: ReadonlyArray<RegisteredStepDef>;
  readonly registeredScenarioSteps: ReadonlyArray<RegisteredStepDef>;
  readonly contractServer: ContractTestServer;
}

/**
 * Executes a single sealed Gherkin scenario under full contract-sample MSW anti-drift enforcement
 * (verifying authentic `ContractTestServer` and `ParsedGherkinScenario` identities via `WeakSet`)
 * and React Testing Library DOM cleanup.
 */
export async function executeScenarioWithGuards(options: ExecuteScenarioOptions): Promise<void> {
  if (!options || !isVerifiedContractTestServer(options.contractServer)) {
    throw new ContractAntiDriftError(
      'executeScenarioWithGuards requires an authentic ContractTestServer created by createContractTestServer().',
    );
  }
  if (!isVerifiedGherkinScenario(options.scenario)) {
    throw new ContractAntiDriftError(
      'executeScenarioWithGuards requires an authentic, unmodified ParsedGherkinScenario produced by loadFeature().',
    );
  }

  const {
    scenario,
    registeredBackgroundSteps = [],
    registeredRuleBackgroundSteps = [],
    registeredScenarioSteps,
    contractServer,
  } = options;

  contractServer.beginScenario({
    title: scenario.title,
    isNoHttp: scenario.isNoHttp,
    ...(scenario.noHttpReason !== undefined ? { noHttpReason: scenario.noHttpReason } : {}),
  });

  let primaryError: unknown = null;
  try {
    await runOrderedStepSequence(
      `${scenario.title} (Feature Background)`,
      scenario.featureBackgroundSteps,
      registeredBackgroundSteps,
    );
    await runOrderedStepSequence(
      `${scenario.title} (Rule Background)`,
      scenario.ruleBackgroundSteps,
      registeredRuleBackgroundSteps,
    );
    await runOrderedStepSequence(scenario.title, scenario.steps, registeredScenarioSteps);
  } catch (err) {
    primaryError = err;
  } finally {
    cleanup();
    try {
      contractServer.endScenarioVerification();
    } catch (guardErr) {
      if (!primaryError) {
        primaryError = guardErr;
      }
    }
  }

  if (primaryError) {
    throw primaryError;
  }
}

async function runOrderedStepSequence(
  label: string,
  expectedSteps: ReadonlyArray<ParsedGherkinStep>,
  registeredDefs: ReadonlyArray<RegisteredStepDef>,
): Promise<void> {
  if (expectedSteps.length === 0 && registeredDefs.length === 0) {
    return;
  }
  if (registeredDefs.length !== expectedSteps.length) {
    throw new Error(
      `Scenario "${label}" defines ${expectedSteps.length} Gherkin step(s) in .feature, but ${registeredDefs.length} step handler(s) were registered.`,
    );
  }

  for (let idx = 0; idx < expectedSteps.length; idx += 1) {
    const step = expectedSteps[idx]!;
    const def = registeredDefs[idx]!;
    const match = matchStepPattern(def.pattern, step.text);
    if (!match.matched) {
      throw new Error(
        `Scenario "${label}" step #${idx + 1} ("${step.keyword} ${step.text}") did not match registered pattern ${String(def.pattern)}.`,
      );
    }
    const callArgs = [...match.args];
    if (step.dataTable !== undefined || step.docString !== undefined) {
      callArgs.push({
        ...(step.dataTable !== undefined ? { dataTable: step.dataTable } : {}),
        ...(step.docString !== undefined ? { docString: step.docString } : {}),
      } satisfies StepExecutionExtras);
    }
    await def.handler(...callArgs);
  }
}

export interface DescribeRuleContext {
  readonly Background: (defineSteps: (steps: StepRegistrar) => void) => void;
  readonly Scenario: (title: string, defineSteps: (steps: StepRegistrar) => void) => void;
}

export interface DescribeFeatureContext {
  readonly Background: (defineSteps: (steps: StepRegistrar) => void) => void;
  readonly Rule: (ruleTitle: string, defineRule: (ctx: DescribeRuleContext) => void) => void;
  readonly Scenario: (title: string, defineSteps: (steps: StepRegistrar) => void) => void;
}

export interface FeatureRunnerOptions {
  readonly contractServer: ContractTestServer;
}

/**
 * Binds every scenario in a `ParsedGherkinFeature` to Vitest `describe` / `it` blocks wrapped with
 * mandatory `ContractTestServer` golden-sample/refusal runtime verification.
 * Rejects fake servers, unregistered or extra scenarios, and `Background(...)` without a `.feature` `Background:`.
 */
export function describeFeature(
  feature: ParsedGherkinFeature,
  options: FeatureRunnerOptions,
  register: (ctx: DescribeFeatureContext) => void,
): void {
  if (
    !isVerifiedGherkinFeature(feature) ||
    !Array.isArray(feature.scenarios) ||
    feature.scenarios.some((s) => !isVerifiedGherkinScenario(s))
  ) {
    throw new ContractAntiDriftError(
      'describeFeature requires an authentic, unmodified ParsedGherkinFeature loaded via loadFeature() with sealed scenarios.',
    );
  }
  if (!options || !isVerifiedContractTestServer(options.contractServer)) {
    throw new ContractAntiDriftError(
      `describeFeature("${feature.title}") requires an authentic ContractTestServer created by createContractTestServer().`,
    );
  }

  let featureBackgroundBuilder: ((steps: StepRegistrar) => void) | null = null;
  const ruleBackgroundBuilders = new Map<string, (steps: StepRegistrar) => void>();
  const scenarioBuilders = new Map<string, (steps: StepRegistrar) => void>();
  const registeredRuleNames = new Set<string>();

  register({
    Background(fn) {
      if (feature.backgroundSteps.length === 0) {
        throw new Error(
          `Feature "${feature.title}" registers Background(...), but the .feature file defines no Feature-level Background: steps.`,
        );
      }
      featureBackgroundBuilder = fn;
    },
    Rule(ruleTitle, defineRule) {
      const matchingRule = feature.rules.find((r) => r.title === ruleTitle);
      if (!matchingRule) {
        throw new Error(
          `Feature "${feature.title}" registers unknown Rule "${ruleTitle}" not present in .feature.`,
        );
      }
      registeredRuleNames.add(ruleTitle);
      defineRule({
        Background(fn) {
          if (matchingRule.backgroundSteps.length === 0) {
            throw new Error(
              `Rule "${ruleTitle}" in feature "${feature.title}" registers Background(...), but defines no Rule-level Background: steps in .feature.`,
            );
          }
          ruleBackgroundBuilders.set(ruleTitle, fn);
        },
        Scenario(title, fn) {
          if (scenarioBuilders.has(title)) {
            throw new Error(
              `Duplicate Scenario registration "${title}" in feature "${feature.title}".`,
            );
          }
          scenarioBuilders.set(title, fn);
        },
      });
    },
    Scenario(title, fn) {
      if (scenarioBuilders.has(title)) {
        throw new Error(`Duplicate Scenario registration "${title}" in feature "${feature.title}".`);
      }
      scenarioBuilders.set(title, fn);
    },
  });

  if (feature.backgroundSteps.length > 0 && !featureBackgroundBuilder) {
    throw new Error(
      `Feature "${feature.title}" defines Feature-level Background: steps in .feature, but no Background(...) handler was registered.`,
    );
  }

  for (const r of feature.rules) {
    if (r.backgroundSteps.length > 0 && !ruleBackgroundBuilders.has(r.title)) {
      throw new Error(
        `Rule "${r.title}" in feature "${feature.title}" defines Rule-level Background: steps in .feature, but no Rule("${r.title}", ({ Background }) => ...) handler was registered.`,
      );
    }
  }

  const featureTitleSet = new Set(feature.scenarios.map((s) => s.title));
  const missingTitles = feature.scenarios
    .map((s) => s.title)
    .filter((t) => !scenarioBuilders.has(t));
  const unknownTitles = [...scenarioBuilders.keys()].filter((t) => !featureTitleSet.has(t));

  if (missingTitles.length > 0 || unknownTitles.length > 0) {
    const parts: string[] = [];
    if (missingTitles.length > 0) {
      parts.push(`unbound scenario(s): ${missingTitles.join('; ')}`);
    }
    if (unknownTitles.length > 0) {
      parts.push(`unknown scenario(s) not in .feature: ${unknownTitles.join('; ')}`);
    }
    throw new Error(`Feature "${feature.title}" scenario binding mismatch — ${parts.join(' | ')}`);
  }

  void registeredRuleNames;

  describe(`Feature: ${feature.title}`, () => {
    beforeAll(() => {
      options.contractServer.start();
    });

    afterAll(() => {
      options.contractServer.stop();
    });

    for (const scenario of feature.scenarios) {
      const buildScenario = scenarioBuilders.get(scenario.title)!;
      it(scenario.title, async () => {
        const featureBgDefs: RegisteredStepDef[] = [];
        if (featureBackgroundBuilder) {
          featureBackgroundBuilder(createStepCollector(featureBgDefs));
        }

        const ruleBgDefs: RegisteredStepDef[] = [];
        if (scenario.rule) {
          const ruleBgBuilder = ruleBackgroundBuilders.get(scenario.rule);
          if (ruleBgBuilder) {
            ruleBgBuilder(createStepCollector(ruleBgDefs));
          }
        }

        const scenDefs: RegisteredStepDef[] = [];
        buildScenario(createStepCollector(scenDefs));

        await executeScenarioWithGuards({
          scenario,
          registeredBackgroundSteps: featureBgDefs,
          registeredRuleBackgroundSteps: ruleBgDefs,
          registeredScenarioSteps: scenDefs,
          contractServer: options.contractServer,
        });
      });
    }
  });
}

export type DefineFeatureTestFn = (
  title: string,
  defineSteps: (steps: StepRegistrar) => void,
) => void;

/**
 * `jest-cucumber`-compatible alias for `describeFeature`.
 */
export function defineFeature(
  feature: ParsedGherkinFeature,
  options: FeatureRunnerOptions,
  register: (test: DefineFeatureTestFn, background: DescribeFeatureContext['Background']) => void,
): void {
  describeFeature(feature, options, ({ Scenario, Background }) => {
    register(Scenario, Background);
  });
}
