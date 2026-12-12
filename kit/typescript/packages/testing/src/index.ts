import { installJsdomPolyfills } from './polyfills.js';

// Automatically install deterministic jsdom polyfills on @kit/testing import.
// Note: Real-browser Playwright/Chromium helpers live exclusively under `@kit/testing/browser`
// so jsdom unit/contract suites never load `playwright-core`.
installJsdomPolyfills();

export {
  advanceGherkinStepPhase,
  defineFeature,
  describeFeature,
  isVerifiedGherkinFeature,
  isVerifiedGherkinFeatureSpec,
  isVerifiedGherkinScenario,
  loadFeature,
  loadFeatureSpec,
  parseFeatureSource,
  sha256Hex,
  type DefineFeatureTestFn,
  type DescribeFeatureContext,
  type DescribeRuleContext,
  type FeatureRunnerOptions,
  type GherkinStepKeyword,
  type GherkinStepPhase,
  type LoadedGherkinFeatureSpec,
  type ParsedGherkinFeature,
  type ParsedGherkinRule,
  type ParsedGherkinScenario,
  type ParsedGherkinStep,
  type RegisteredStepDef,
  type StepDataTable,
  type StepExecutionExtras,
  type StepHandler,
  type StepPattern,
  type StepRegistrar,
} from './gherkin.js';
export {
  ContractAntiDriftError,
  createContractTestServer,
  isVerifiedContractSampleCatalog,
  isVerifiedContractTestServer,
  loadContractSampleCatalog,
  withContractTest,
  type ConsumedContractHandlerRecord,
  type ContractRefusalCatalog,
  type ContractSampleCatalog,
  type ContractSampleKind,
  type ContractSampleManifest,
  type ContractTestServer,
  type LoadContractSampleCatalogOptions,
  type MockHttpMethod,
  type RefusalCatalogEntry,
  type RequestInspectionContext,
  type ResolvedRefusalFixture,
  type SampleManifestEntry,
  type ScenarioGuardContext,
  type UseNoContentHandlerOptions,
  type UseRefusalHandlerOptions,
  type UseSampleHandlerOptions,
  type WithContractTestOptions,
} from './msw.js';
export {
  getLastSimulatedScroll,
  installJsdomPolyfills,
  setSimulatedColorScheme,
  setSimulatedReducedMotion,
  type SimulatedColorScheme,
} from './polyfills.js';
export {
  allDesignSystemModes,
  expectNoAxeViolations,
  renderWithDesignSystem,
  runAxe,
  type DesignSystemMatrixEntry,
  type DesignSystemRenderResult,
  type RenderWithDesignSystemOptions,
} from './render.js';
export {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react';
export { default as userEvent } from '@testing-library/user-event';
