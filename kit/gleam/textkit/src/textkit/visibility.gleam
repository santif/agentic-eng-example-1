//// Unicode visibility predicates for pure domain text validation.
////
//// `string.trim` is unsuitable for validation shared with another runtime: on the
//// Erlang target it strips `Pattern_White_Space`, so it keeps `U+00A0` and strips
//// `U+200E`, while runtimes based on Unicode `White_Space` do the opposite. These
//// predicates spell out the `White_Space` code points so every runtime agrees.

import gleam/list
import gleam/string

/// Returns True iff the code point has the Unicode `White_Space` property.
pub fn is_white_space(codepoint: UtfCodepoint) -> Bool {
  case string.utf_codepoint_to_int(codepoint) {
    0x0009
    | 0x000A
    | 0x000B
    | 0x000C
    | 0x000D
    | 0x0020
    | 0x0085
    | 0x00A0
    | 0x1680
    | 0x2000
    | 0x2001
    | 0x2002
    | 0x2003
    | 0x2004
    | 0x2005
    | 0x2006
    | 0x2007
    | 0x2008
    | 0x2009
    | 0x200A
    | 0x2028
    | 0x2029
    | 0x202F
    | 0x205F
    | 0x3000 -> True
    _ -> False
  }
}

/// Returns True iff the code point is a Unicode control character (C0, DEL, or C1).
pub fn is_control(codepoint: UtfCodepoint) -> Bool {
  let n = string.utf_codepoint_to_int(codepoint)
  n < 0x0020 || n == 0x007F || { n >= 0x0080 && n <= 0x009F }
}

/// Returns True iff the code point is neither `White_Space` nor a control character.
pub fn is_visible(codepoint: UtfCodepoint) -> Bool {
  !is_white_space(codepoint) && !is_control(codepoint)
}

/// Returns True iff the text contains at least one visible code point.
pub fn has_visible(text: String) -> Bool {
  text
  |> string.to_utf_codepoints
  |> list.any(is_visible)
}

/// Returns True iff the text is empty or contains only `White_Space` code points.
pub fn is_blank(text: String) -> Bool {
  text
  |> string.to_utf_codepoints
  |> list.all(is_white_space)
}
