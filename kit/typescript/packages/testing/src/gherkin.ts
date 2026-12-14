import { cleanup } from '@testing-library/react';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';

import { ContractAntiDriftError } from './errors.js';
import {
  advanceGherkinStepPhase,
  isVerifiedGherkinFeature,
  isVerifiedGherkinFeatureSpec,
  isVerifiedGherkinScenario,
  loadFeatureSpec as loadFeatureSpecCore,
  parseFeatureInternal,
  parseFeatureSource,
  sha256Hex,
  type GherkinStepKeyword,
  type GherkinStepPhase,
  type LoadedGherkinFeatureSpec,
  type ParsedGherkinFeature,
  type ParsedGherkinRule,
  type ParsedGherkinScenario,
  type ParsedGherkinStep,
  type StepDataTable,
} from './gherkin-spec.js';
import { isVerifiedContractTestServer, type ContractTestServer } from './msw.js';

export {
  advanceGherkinStepPhase,
  isVerifiedGherkinFeature,
  isVerifiedGherkinFeatureSpec,
  isVerifiedGherkinScenario,
  parseFeatureSource,
  sha256Hex,
  type GherkinStepKeyword,
  type GherkinStepPhase,
  type LoadedGherkinFeatureSpec,
  type ParsedGherkinFeature,
  type ParsedGherkinRule,
  type ParsedGherkinScenario,
  type ParsedGherkinStep,
  type StepDataTable,
};

/**
 * Internal sealed Gherkin parser helper (intentionally omitted from root `@kit/testing` public exports
 * so inline strings cannot forge on-disk `loadFeature` / `loadFeatureSpec` objects).
 */
export function parseFeature(source: string, filePath = 'inline.feature'): ParsedGherkinFeature {
  return parseFeatureInternal(source, filePath, true);
}

function getVitestTestPath(): string | undefined {
  return (expect as unknown as { getState?: () => { testPath?: string } }).getState?.()?.testPath;
}

/**
 * Synchronously reads a Gherkin `.feature` file from disk, computes its exact raw-byte SHA-256 digest,
 * parses its expanded scenarios and phase-resolved steps, and returns a `WeakSet`-sealed `LoadedGherkinFeatureSpec`.
 */
export function loadFeatureSpec(
  featureRelativeOrAbsPath: string,
  callerMetaUrl?: string,
): LoadedGherkinFeatureSpec {
  return loadFeatureSpecCore(featureRelativeOrAbsPath, callerMetaUrl, getVitestTestPath());
}

/**
 * Synchronously loads and parses a Gherkin `.feature` file relative to the calling module.
 */
export function loadFeature(
  featureRelativeOrAbsPath: string,
  callerMetaUrl?: string,
): ParsedGherkinFeature {
  return loadFeatureSpec(featureRelativeOrAbsPath, callerMetaUrl).feature;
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
  | {
      readonly groupCount: 2;
      readonly parse: (g1: string | undefined, g2: string | undefined) => unknown;
    };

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
 * @deprecated Persistent `.steps.ts(x)` step runners are retired in favor of pure business/UX `.feature`
 * specifications verified in a real browser via `loadFeatureSpec` + `createBrowserVerificationSession`,
 * paired with fast deterministic `withContractTest(server, ...)` + `expectNoAxeViolations` portal tests.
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
 * @deprecated Persistent `.steps.ts(x)` step runners are retired; prefer `loadFeatureSpec` +
 * `createBrowserVerificationSession` for Gherkin verification and `withContractTest` for deterministic contract tests.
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
