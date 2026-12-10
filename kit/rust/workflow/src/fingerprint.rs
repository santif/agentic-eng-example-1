//! Canonical SHA-256 request fingerprinting with deterministic lexicographical key sorting.

use sha2::{Digest, Sha256};

/// Canonical JSON-like value used to build deterministic SHA-256 digests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CanonicalValue {
    Null,
    Bool(bool),
    Int(i64),
    Str(String),
    List(Vec<CanonicalValue>),
    Obj(Vec<(String, CanonicalValue)>),
}

impl CanonicalValue {
    pub fn str_val(s: impl Into<String>) -> Self {
        Self::Str(s.into())
    }

    pub fn obj(entries: Vec<(&str, CanonicalValue)>) -> Self {
        Self::Obj(
            entries
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v))
                .collect(),
        )
    }
}

/// Lowercase hexadecimal SHA-256 hash of UTF-8 input.
pub fn sha256_hex(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Deterministically serializes a `CanonicalValue` (object keys sorted lexicographically;
/// list order preserved as supplied by the caller).
pub fn encode_canonical(value: &CanonicalValue) -> String {
    match value {
        CanonicalValue::Null => "null".to_owned(),
        CanonicalValue::Bool(true) => "true".to_owned(),
        CanonicalValue::Bool(false) => "false".to_owned(),
        CanonicalValue::Int(n) => n.to_string(),
        CanonicalValue::Str(s) => format!("\"{}\"", escape_string(s)),
        CanonicalValue::List(items) => {
            let inner = items
                .iter()
                .map(encode_canonical)
                .collect::<Vec<_>>()
                .join(",");
            format!("[{inner}]")
        }
        CanonicalValue::Obj(entries) => {
            let mut sorted: Vec<&(String, CanonicalValue)> = entries.iter().collect();
            sorted.sort_by(|a, b| a.0.cmp(&b.0));
            let inner = sorted
                .into_iter()
                .map(|(k, v)| format!("\"{}\":{}", escape_string(k), encode_canonical(v)))
                .collect::<Vec<_>>()
                .join(",");
            format!("{{{inner}}}")
        }
    }
}

/// Computes the canonical lowercase hex SHA-256 digest of a command kind and its canonical fields.
pub fn digest(command_kind: &str, fields: Vec<(&str, CanonicalValue)>) -> String {
    let payload = encode_canonical(&CanonicalValue::obj(vec![
        ("kind", CanonicalValue::str_val(command_kind)),
        ("fields", CanonicalValue::obj(fields)),
    ]));
    sha256_hex(&payload)
}

fn escape_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_encoding_sorts_object_keys_and_preserves_list_order() {
        let d1 = digest(
            "create-item",
            vec![
                ("b", CanonicalValue::Int(2)),
                ("a", CanonicalValue::str_val("x")),
            ],
        );
        let d2 = digest(
            "create-item",
            vec![
                ("a", CanonicalValue::str_val("x")),
                ("b", CanonicalValue::Int(2)),
            ],
        );
        assert_eq!(d1, d2);
        assert_eq!(d1.len(), 64);

        let l1 = digest(
            "batch",
            vec![(
                "items",
                CanonicalValue::List(vec![CanonicalValue::Int(1), CanonicalValue::Int(2)]),
            )],
        );
        let l2 = digest(
            "batch",
            vec![(
                "items",
                CanonicalValue::List(vec![CanonicalValue::Int(2), CanonicalValue::Int(1)]),
            )],
        );
        assert_ne!(l1, l2);
    }
}
