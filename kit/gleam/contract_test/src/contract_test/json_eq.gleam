//// Lossless structural JSON equality (key-order & whitespace independent, type-exact).

@external(erlang, "contract_test_ffi", "json_equal")
pub fn equal(expected_json: String, actual_json: String) -> Result(Nil, String)
