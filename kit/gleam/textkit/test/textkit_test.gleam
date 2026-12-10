import gleam/string
import gleeunit
import textkit/visibility

pub fn main() -> Nil {
  gleeunit.main()
}

pub fn has_visible_requires_one_visible_code_point_test() {
  assert visibility.has_visible("a")
  assert visibility.has_visible("\u{00A0}a\u{0007}")
  assert !visibility.has_visible("")
  assert !visibility.has_visible(" \t\r\n")
  assert !visibility.has_visible("\u{00A0}\u{3000}")
  assert !visibility.has_visible("\u{0007}\u{007F}\u{0085}")
}

/// `string.trim` disagrees with Unicode `White_Space` on both of these code points.
pub fn follows_white_space_property_rather_than_pattern_white_space_test() {
  assert visibility.is_blank("\u{00A0}")
  assert !visibility.is_blank("\u{200E}")
  assert visibility.has_visible("\u{200E}")
}

pub fn is_blank_ignores_control_characters_outside_white_space_test() {
  assert visibility.is_blank("")
  assert visibility.is_blank(" \u{0085}\u{2028}")
  assert !visibility.is_blank("\u{0007}")
  assert !visibility.is_blank(" a ")
}

pub fn white_space_and_control_sets_have_exact_sizes_test() {
  assert count_codepoints(visibility.is_white_space) == 25
  assert count_codepoints(visibility.is_control) == 65
}

/// Counts matches across the Basic Multilingual Plane, which holds both full sets.
fn count_codepoints(predicate: fn(UtfCodepoint) -> Bool) -> Int {
  count_from(0, predicate, 0)
}

fn count_from(n: Int, predicate: fn(UtfCodepoint) -> Bool, count: Int) -> Int {
  case n > 0xFFFF, string.utf_codepoint(n) {
    True, _ -> count
    False, Ok(codepoint) ->
      case predicate(codepoint) {
        True -> count_from(n + 1, predicate, count + 1)
        False -> count_from(n + 1, predicate, count)
      }
    False, Error(Nil) -> count_from(n + 1, predicate, count)
  }
}
