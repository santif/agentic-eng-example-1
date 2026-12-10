import architecture_guard/layers.{LayerConfig}
import architecture_guard/traceability.{TraceabilityConfig}
import gleam/list
import gleam/option.{None}
import gleam/string
import gleeunit
import simplifile

pub fn main() -> Nil {
  gleeunit.main()
}

pub fn detects_boundary_violations_missing_implements_unknown_and_uncovered_ids_test() {
  let root = "build/test-fixture-guard"
  let _ = simplifile.delete(root)

  // Seed minimal synthetic KB (alpha context)
  let assert Ok(Nil) = simplifile.create_directory_all(root <> "/kb/rules")
  let assert Ok(Nil) = simplifile.create_directory_all(root <> "/kb/use-cases")
  let assert Ok(Nil) = simplifile.create_directory_all(root <> "/kb/reactions")
  let assert Ok(Nil) =
    simplifile.create_directory_all(root <> "/kb/requirements")
  let assert Ok(Nil) = simplifile.create_directory_all(root <> "/kb/decisions")
  let assert Ok(Nil) =
    simplifile.create_directory_all(root <> "/src/alpha/domain")
  let assert Ok(Nil) =
    simplifile.create_directory_all(root <> "/src/beta/domain")

  let assert Ok(Nil) =
    simplifile.write(
      root <> "/kb/rules/br-alp-001.md",
      "---\nx-spec-id: BR-ALP-001\n---\n",
    )
  let assert Ok(Nil) =
    simplifile.write(
      root <> "/kb/rules/br-alp-002.md",
      "---\nx-spec-id: BR-ALP-002\n---\n",
    )
  let assert Ok(Nil) =
    simplifile.write(
      root <> "/kb/use-cases/uc-001.md",
      "---\nx-spec-id: UC-001\n---\n",
    )
  let assert Ok(Nil) =
    simplifile.write(
      root <> "/kb/reactions/alpha.md",
      "# Reactions\n\n## ALP-R001 Do thing\n",
    )

  // Module 1: valid @implements + unknown ID + illegal cross-context import
  let assert Ok(Nil) =
    simplifile.write(
      root <> "/src/alpha/domain/item.gleam",
      "//// @implements BR-ALP-001, UC-001, BR-DOES-NOT-EXIST\nimport beta/domain/other\n",
    )
  // Module 2: missing @implements header altogether
  let assert Ok(Nil) =
    simplifile.write(
      root <> "/src/beta/domain/other.gleam",
      "//// Pure module missing implements tag\n",
    )

  let assert Ok(violations) =
    layers.check_boundaries(
      LayerConfig(src_dir: root <> "/src", root_module: "app", contexts: [
        "alpha",
        "beta",
      ]),
    )
  assert list.any(violations, fn(v) {
    string.contains(v, "alpha/domain/item must not import beta/domain/other")
  })

  let assert Ok(report) =
    traceability.check(TraceabilityConfig(
      src_dir: root <> "/src",
      kb_rules_dir: root <> "/kb/rules",
      kb_use_cases_dir: root <> "/kb/use-cases",
      kb_reactions_dir: root <> "/kb/reactions",
      kb_requirements_dir: root <> "/kb/requirements",
      kb_decisions_dir: root <> "/kb/decisions",
      output_json_path: None,
    ))

  assert report.missing_implements == ["beta/domain/other"]
  assert report.unknown_ids == [#("alpha/domain/item", "BR-DOES-NOT-EXIST")]
  assert report.uncovered_ids == ["BR-ALP-002", "ALP-R001"]
  assert report.required_count == 4

  let _ = simplifile.delete(root)
}
