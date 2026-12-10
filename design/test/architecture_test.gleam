//// Static architecture boundary enforcement and dynamic KB-to-design @implements traceability check.

import architecture_guard/layers.{LayerConfig}
import architecture_guard/traceability.{TraceabilityConfig}
import gleam/option.{Some}

pub fn layer_and_context_boundaries_test() {
  let config =
    LayerConfig(src_dir: "src", root_module: "shop", contexts: [
      "ordering",
      "billing",
      "shipping",
      "notifications",
    ])
  let assert Ok(violations) = layers.check_boundaries(config)
  assert violations == []
}

pub fn traceability_and_kb_coverage_test() {
  let config =
    TraceabilityConfig(
      src_dir: "src",
      kb_rules_dir: "../kb/rules",
      kb_use_cases_dir: "../kb/use-cases",
      kb_reactions_dir: "../kb/reactions",
      kb_requirements_dir: "../kb/requirements",
      kb_decisions_dir: "../kb/decisions",
      output_json_path: Some("build/traceability.json"),
    )
  let assert Ok(report) = traceability.check(config)
  // Dynamic checks only (no hardcoded counts):
  // 1. Every source module must declare `//// @implements ...`.
  // 2. Every cited ID must exist in `kb/`.
  // 3. Every KB rule, use case, and reaction must be covered.
  assert report.required_count > 0
  assert report.missing_implements == []
  assert report.unknown_ids == []
  assert report.uncovered_ids == []
}
