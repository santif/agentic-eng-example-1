import { readFileSync } from 'node:fs';
import { dirname, isAbsolute, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { cleanup } from '@testing-library/react';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';

import { ContractAntiDriftError, type ContractTestServer } from './msw.js';

export type GherkinStepKeyword = 'Given' | 'When' | 'Then' | 'And' | 'But' | '*';

export interface ParsedGherkinStep {
  readonly keyword: GherkinStepKeyword;
  readonly text: string;
  readonly line: number;
  readonly dataTable?: ReadonlyArray<Readonly<Record<string, string>>>;
  readonly docString?: string;
}

export interface ParsedGherkinScenario {
  readonly title: string;
  readonly line: number;
  readonly tags: ReadonlyArray<string>;
  readonly isNoHttp: boolean;
  readonly noHttpReason?: string;
  readonly steps: ReadonlyArray<ParsedGherkinStep>;
}

export interface ParsedGherkinFeature {
  readonly title: string;
  readonly filePath: string;
  readonly designIds: ReadonlyArray<string>;
  readonly tags: ReadonlyArray<string>;
  readonly backgroundSteps: ReadonlyArray<ParsedGherkinStep>;
  readonly scenarios: ReadonlyArray<ParsedGherkinScenario>;
}

interface RawOutlineDraft {
  readonly title: string;
  readonly line: number;
  readonly tags: ReadonlyArray<string>;
  readonly isNoHttp: boolean;
  readonly noHttpReason?: string;
  readonly steps: ParsedGherkinStep[];
  readonly exampleHeaders: string[];
  readonly exampleRows: string[][];
}

function splitTableRow(rawRow: string): string[] {
  const trimmed = rawRow.trim();
  const inner = trimmed.replace(/^\|/, '').replace(/\|$/, '');
  return inner.split('|').map((cell) => cell.trim());
}

function interpolatePlaceholders(template: string, rowMap: Readonly<Record<string, string>>): string {
  return template.replace(/<([^<>]+)>/g, (full, key: string) => {
    const cleanKey = key.trim();
    return Object.prototype.hasOwnProperty.call(rowMap, cleanKey) ? (rowMap[cleanKey] ?? '') : full;
  });
}

/**
 * Parses a Gherkin `.feature` specification, extracting `# Design:` IDs, `@no-http` + `# no-http: <reason>`
 * justifications, `Background:`, `Scenario:` / `Example:`, `Scenario Outline:` + `Examples:`, DataTables, and DocStrings.
 */
export function parseFeature(source: string, filePath = 'inline.feature'): ParsedGherkinFeature {
  const lines = source.split(/\r?\n/);
  const designIds: string[] = [];
  let featureTitle = '';
  let featureTags: string[] = [];
  let featureNoHttpReason: string | undefined;
  const backgroundSteps: ParsedGherkinStep[] = [];
  const scenarios: ParsedGherkinScenario[] = [];

  let seenFeature = false;
  let pendingTags: string[] = [];
  let pendingNoHttpComment: string | undefined;

  type SectionMode =
    | { kind: 'none' }
    | { kind: 'background' }
    | { kind: 'scenario'; steps: ParsedGherkinStep[] }
    | { kind: 'outline'; draft: RawOutlineDraft; inExamples: boolean };

  let section: SectionMode = { kind: 'none' };
  let activeTableRows: string[][] | null = null;
  let activeTargetStep: { dataTable?: ReadonlyArray<Readonly<Record<string, string>>>; docString?: string } | null =
    null;
  let activeDocStringLines: string[] | null = null;

  function flushPendingDataTable(): void {
    if (activeTableRows && activeTableRows.length >= 2 && activeTargetStep) {
      const headers = activeTableRows[0]!;
      const records = activeTableRows.slice(1).map((cells) => {
        const rec: Record<string, string> = {};
        headers.forEach((header, idx) => {
          rec[header] = cells[idx] ?? '';
        });
        return Object.freeze(rec);
      });
      activeTargetStep.dataTable = Object.freeze(records);
    }
    activeTableRows = null;
  }

  function finalizeOutlineIfOpen(): void {
    if (section.kind !== 'outline') {
      return;
    }
    const { draft } = section;
    if (draft.exampleHeaders.length === 0 || draft.exampleRows.length === 0) {
      throw new Error(
        `${filePath}:${draft.line}: Scenario Outline "${draft.title}" must define an Examples table with at least one data row.`,
      );
    }
    for (const rowCells of draft.exampleRows) {
      const rowMap: Record<string, string> = {};
      draft.exampleHeaders.forEach((h, idx) => {
        rowMap[h] = rowCells[idx] ?? '';
      });
      const summary = draft.exampleHeaders.map((h) => `${h}=${rowMap[h] ?? ''}`).join(', ');
      const expandedTitle = summary ? `${draft.title} [${summary}]` : draft.title;
      const expandedSteps: ParsedGherkinStep[] = draft.steps.map((s) => ({
        ...s,
        text: interpolatePlaceholders(s.text, rowMap),
        ...(s.docString !== undefined
          ? { docString: interpolatePlaceholders(s.docString, rowMap) }
          : {}),
      }));
      scenarios.push(
        Object.freeze({
          title: expandedTitle,
          line: draft.line,
          tags: Object.freeze([...draft.tags]),
          isNoHttp: draft.isNoHttp,
          ...(draft.noHttpReason !== undefined ? { noHttpReason: draft.noHttpReason } : {}),
          steps: Object.freeze(expandedSteps),
        }),
      );
    }
  }

  const noHttpCommentRe = /^#\s*no-http\s*:\s*(.+)$/i;
  const stepLineRe = /^(Given|When|Then|And|But|\*)\s+(.+)$/;

  for (let i = 0; i < lines.length; i += 1) {
    const lineNo = i + 1;
    const rawLine = lines[i]!;
    const trimmed = rawLine.trim();

    if (activeDocStringLines !== null) {
      if (trimmed.startsWith('"""') || trimmed.startsWith("'''")) {
        if (activeTargetStep) {
          activeTargetStep.docString = activeDocStringLines.join('\n');
        }
        activeDocStringLines = null;
      } else {
        activeDocStringLines.push(rawLine);
      }
      continue;
    }

    if (trimmed.startsWith('"""') || trimmed.startsWith("'''")) {
      flushPendingDataTable();
      activeDocStringLines = [];
      continue;
    }

    if (trimmed.startsWith('|')) {
      const cells = splitTableRow(trimmed);
      if (section.kind === 'outline' && section.inExamples) {
        if (section.draft.exampleHeaders.length === 0) {
          section.draft.exampleHeaders.push(...cells);
        } else {
          section.draft.exampleRows.push(cells);
        }
      } else {
        if (!activeTableRows) {
          activeTableRows = [];
        }
        activeTableRows.push(cells);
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
        .filter((t) => t.startsWith('@'));
      pendingTags.push(...parsedTags);
      continue;
    }

    if (trimmed.startsWith('Feature:')) {
      seenFeature = true;
      featureTitle = trimmed.slice('Feature:'.length).trim();
      featureTags = [...pendingTags];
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
      continue;
    }

    if (trimmed.startsWith('Rule:')) {
      finalizeOutlineIfOpen();
      section = { kind: 'none' };
      activeTargetStep = null;
      pendingTags = [];
      pendingNoHttpComment = undefined;
      continue;
    }

    if (trimmed.startsWith('Background:')) {
      finalizeOutlineIfOpen();
      section = { kind: 'background' };
      activeTargetStep = null;
      pendingTags = [];
      pendingNoHttpComment = undefined;
      continue;
    }

    if (
      (trimmed.startsWith('Examples:') || trimmed.startsWith('Scenarios:')) &&
      section.kind === 'outline'
    ) {
      section.inExamples = true;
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
      const title = trimmed.slice(outlinePrefix.length).trim();
      const mergedTags = [...featureTags, ...pendingTags];
      const isNoHttp = mergedTags.some((t) => t.toLowerCase() === '@no-http');
      const effectiveReason = pendingNoHttpComment ?? featureNoHttpReason;
      if (isNoHttp && (!effectiveReason || effectiveReason.trim().length === 0)) {
        throw new ContractAntiDriftError(
          `${filePath}:${lineNo}: Scenario Outline "${title}" carries @no-http without an adjacent "# no-http: <reason>" justification comment.`,
        );
      }
      const draft: RawOutlineDraft = {
        title,
        line: lineNo,
        tags: mergedTags,
        isNoHttp,
        ...(isNoHttp && effectiveReason ? { noHttpReason: effectiveReason } : {}),
        steps: [],
        exampleHeaders: [],
        exampleRows: [],
      };
      section = { kind: 'outline', draft, inExamples: false };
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
      const title = trimmed.slice(scenarioPrefix.length).trim();
      const mergedTags = [...featureTags, ...pendingTags];
      const isNoHttp = mergedTags.some((t) => t.toLowerCase() === '@no-http');
      const effectiveReason = pendingNoHttpComment ?? featureNoHttpReason;
      if (isNoHttp && (!effectiveReason || effectiveReason.trim().length === 0)) {
        throw new ContractAntiDriftError(
          `${filePath}:${lineNo}: Scenario "${title}" carries @no-http without an adjacent "# no-http: <reason>" justification comment.`,
        );
      }
      const steps: ParsedGherkinStep[] = [];
      scenarios.push({
        title,
        line: lineNo,
        tags: Object.freeze(mergedTags),
        isNoHttp,
        ...(isNoHttp && effectiveReason ? { noHttpReason: effectiveReason } : {}),
        steps,
      });
      section = { kind: 'scenario', steps };
      pendingTags = [];
      pendingNoHttpComment = undefined;
      activeTargetStep = null;
      continue;
    }

    const stepMatch = stepLineRe.exec(trimmed);
    if (stepMatch) {
      const mutableStep: {
        keyword: GherkinStepKeyword;
        text: string;
        line: number;
        dataTable?: ReadonlyArray<Readonly<Record<string, string>>>;
        docString?: string;
      } = {
        keyword: stepMatch[1] as GherkinStepKeyword,
        text: stepMatch[2]!.trim(),
        line: lineNo,
      };
      activeTargetStep = mutableStep;

      if (section.kind === 'background') {
        backgroundSteps.push(mutableStep);
      } else if (section.kind === 'scenario') {
        section.steps.push(mutableStep);
      } else if (section.kind === 'outline' && !section.inExamples) {
        section.draft.steps.push(mutableStep);
      }
    }
  }

  flushPendingDataTable();
  finalizeOutlineIfOpen();

  if (!seenFeature || !featureTitle) {
    throw new Error(`${filePath}: Gherkin file is missing a "Feature:" declaration.`);
  }
  if (scenarios.length === 0) {
    throw new Error(`${filePath}: Gherkin feature "${featureTitle}" defines no scenarios.`);
  }
  for (const scen of scenarios) {
    if (scen.steps.length === 0) {
      throw new Error(
        `${filePath}:${scen.line}: Scenario "${scen.title}" defines no Gherkin steps.`,
      );
    }
  }

  return Object.freeze({
    title: featureTitle,
    filePath,
    designIds: Object.freeze(designIds),
    tags: Object.freeze(featureTags),
    backgroundSteps: Object.freeze(backgroundSteps),
    scenarios: Object.freeze(scenarios),
  });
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
export function loadFeature(featureRelativeOrAbsPath: string, callerMetaUrl?: string): ParsedGherkinFeature {
  const resolvedPath = isAbsolute(featureRelativeOrAbsPath)
    ? featureRelativeOrAbsPath
    : resolve(inferCallerDirectory(callerMetaUrl), featureRelativeOrAbsPath);
  const raw = readFileSync(resolvedPath, 'utf8');
  return parseFeature(raw, resolvedPath);
}

export type StepPattern = string | RegExp;

export interface StepExecutionExtras {
  readonly dataTable?: ReadonlyArray<Readonly<Record<string, string>>>;
  readonly docString?: string;
}

export type StepHandler = (...args: any[]) => void | Promise<void>;

interface RegisteredStepDef {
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

  // Support Cucumber expressions `{string}`, `{int}`, `{float}`, `{word}`
  if (!pattern.includes('{')) {
    return { matched: false };
  }

  const converters: Array<(raw: string) => unknown> = [];
  const escaped = pattern
    .replace(/[.*+?^$()|[\]\\]/g, '\\$&')
    .replace(/\{string\}/g, () => {
      converters.push((s) => s);
      return '"([^"]*)"';
    })
    .replace(/\{int\}/g, () => {
      converters.push((s) => Number.parseInt(s, 10));
      return '(-?\\d+)';
    })
    .replace(/\{float\}/g, () => {
      converters.push((s) => Number.parseFloat(s));
      return '(-?\\d+(?:\\.\\d+)?)';
    })
    .replace(/\{word\}/g, () => {
      converters.push((s) => s);
      return '([^\\s]+)';
    });

  const compiled = new RegExp(`^${escaped}$`);
  const match = compiled.exec(stepText);
  if (!match) {
    return { matched: false };
  }
  const args = match.slice(1).map((val, idx) => converters[idx]!(val));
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
  readonly backgroundSteps?: ReadonlyArray<ParsedGherkinStep>;
  readonly registeredBackgroundSteps?: ReadonlyArray<RegisteredStepDef>;
  readonly registeredScenarioSteps: ReadonlyArray<RegisteredStepDef>;
  readonly contractServer: ContractTestServer;
}

/**
 * Executes a single parsed Gherkin scenario under full contract-sample MSW anti-drift enforcement
 * and React Testing Library DOM cleanup.
 */
export async function executeScenarioWithGuards(options: ExecuteScenarioOptions): Promise<void> {
  const {
    scenario,
    backgroundSteps = [],
    registeredBackgroundSteps = [],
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
      `${scenario.title} (Background)`,
      backgroundSteps,
      registeredBackgroundSteps,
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
  if (expectedSteps.length === 0) {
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

export interface DescribeFeatureContext {
  readonly Background: (defineSteps: (steps: StepRegistrar) => void) => void;
  readonly Scenario: (title: string, defineSteps: (steps: StepRegistrar) => void) => void;
}

export interface FeatureRunnerOptions {
  readonly contractServer: ContractTestServer;
}

/**
 * Binds every scenario in a `ParsedGherkinFeature` to Vitest `describe` / `it` blocks wrapped with
 * mandatory `ContractTestServer` golden-sample/refusal runtime verification.
 * Fails immediately if any scenario in the `.feature` file is omitted from the test suite.
 */
export function describeFeature(
  feature: ParsedGherkinFeature,
  options: FeatureRunnerOptions,
  register: (ctx: DescribeFeatureContext) => void,
): void {
  if (
    !options ||
    typeof options.contractServer?.beginScenario !== 'function' ||
    typeof options.contractServer?.endScenarioVerification !== 'function'
  ) {
    throw new ContractAntiDriftError(
      `describeFeature("${feature.title}") requires a valid ContractTestServer instance.`,
    );
  }
  let backgroundBuilder: ((steps: StepRegistrar) => void) | null = null;
  const scenarioBuilders = new Map<string, (steps: StepRegistrar) => void>();

  register({
    Background(fn) {
      backgroundBuilder = fn;
    },
    Scenario(title, fn) {
      if (scenarioBuilders.has(title)) {
        throw new Error(`Duplicate Scenario registration "${title}" in feature "${feature.title}".`);
      }
      scenarioBuilders.set(title, fn);
    },
  });

  describe(`Feature: ${feature.title}`, () => {
    beforeAll(() => {
      options.contractServer.start();
    });

    afterAll(() => {
      options.contractServer.stop();
    });

    const featureTitleSet = new Set(feature.scenarios.map((s) => s.title));
    const missingTitles = feature.scenarios
      .map((s) => s.title)
      .filter((t) => !scenarioBuilders.has(t));
    const unknownTitles = [...scenarioBuilders.keys()].filter((t) => !featureTitleSet.has(t));

    if (missingTitles.length > 0 || unknownTitles.length > 0) {
      it('verifies 100% 1-to-1 binding between .feature scenarios and step definitions', () => {
        const parts: string[] = [];
        if (missingTitles.length > 0) {
          parts.push(`unbound scenario(s): ${missingTitles.join('; ')}`);
        }
        if (unknownTitles.length > 0) {
          parts.push(`unknown scenario(s) not in .feature: ${unknownTitles.join('; ')}`);
        }
        throw new Error(`Feature "${feature.title}" mismatch — ${parts.join(' | ')}`);
      });
      return;
    }

    for (const scenario of feature.scenarios) {
      const buildScenario = scenarioBuilders.get(scenario.title)!;
      it(scenario.title, async () => {
        const bgDefs: RegisteredStepDef[] = [];
        if (backgroundBuilder) {
          backgroundBuilder(createStepCollector(bgDefs));
        }
        const scenDefs: RegisteredStepDef[] = [];
        buildScenario(createStepCollector(scenDefs));

        await executeScenarioWithGuards({
          scenario,
          backgroundSteps: feature.backgroundSteps,
          registeredBackgroundSteps: bgDefs,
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
