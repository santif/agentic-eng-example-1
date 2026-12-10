//// Applicative error-accumulation helpers for multi-field domain validation.

import gleam/list

/// Combines two validations, accumulating errors from both branches when either fails.
pub fn map2(
  first: Result(a, List(e)),
  second: Result(b, List(e)),
  combine: fn(a, b) -> c,
) -> Result(c, List(e)) {
  case first, second {
    Ok(a), Ok(b) -> Ok(combine(a, b))
    Error(e1), Ok(_) -> Error(e1)
    Ok(_), Error(e2) -> Error(e2)
    Error(e1), Error(e2) -> Error(list.append(e1, e2))
  }
}

/// Combines three validations, accumulating all errors in order.
pub fn map3(
  first: Result(a, List(e)),
  second: Result(b, List(e)),
  third: Result(c, List(e)),
  combine: fn(a, b, c) -> d,
) -> Result(d, List(e)) {
  map2(map2(first, second, fn(a, b) { #(a, b) }), third, fn(ab, c) {
    combine(ab.0, ab.1, c)
  })
}

/// Collects a list of validations, returning either all `Ok` values or all accumulated errors.
pub fn all(results: List(Result(a, List(e)))) -> Result(List(a), List(e)) {
  let #(oks, errs) =
    list.fold(results, #([], []), fn(acc, item) {
      case item {
        Ok(v) -> #([v, ..acc.0], acc.1)
        Error(es) -> #(acc.0, list.append(acc.1, es))
      }
    })
  case errs {
    [] -> Ok(list.reverse(oks))
    _ -> Error(errs)
  }
}
