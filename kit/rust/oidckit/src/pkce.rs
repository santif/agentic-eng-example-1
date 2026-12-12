use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rand::RngCore;
use sha2::{Digest, Sha256};

/// Cryptographic PKCE verifier and S256 challenge pair (RFC 7636).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PkcePair {
    pub verifier: String,
    pub challenge: String,
}

impl PkcePair {
    /// Generates a cryptographically random 32-byte URL-safe verifier and its SHA-256 S256 challenge.
    pub fn generate() -> Self {
        let verifier = random_urlsafe_token(32);
        let challenge = Self::derive_s256(&verifier);
        Self {
            verifier,
            challenge,
        }
    }

    /// Computes the RFC 7636 `S256` challenge (`BASE64URL-ENCODE(SHA256(ASCII(verifier)))`).
    pub fn derive_s256(verifier: &str) -> String {
        let digest = Sha256::digest(verifier.as_bytes());
        URL_SAFE_NO_PAD.encode(digest)
    }
}

/// Generates a cryptographically random Base64URL-no-pad string from `num_bytes` of OS entropy.
pub fn random_urlsafe_token(num_bytes: usize) -> String {
    let mut bytes = vec![0u8; num_bytes];
    rand::thread_rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_s256_matches_rfc_7636_appendix_b_vector() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let expected_challenge = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
        assert_eq!(PkcePair::derive_s256(verifier), expected_challenge);
    }

    #[test]
    fn generated_pkce_pairs_are_unique_and_valid_length() {
        let a = PkcePair::generate();
        let b = PkcePair::generate();
        assert_ne!(a.verifier, b.verifier);
        assert!(a.verifier.len() >= 43);
        assert_eq!(a.challenge, PkcePair::derive_s256(&a.verifier));
    }
}
