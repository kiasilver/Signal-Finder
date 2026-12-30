//! Huawei HiLink SCRAM-SHA256 login helpers.
//!
//! Huawei's browser implementation ("SCRAMJS") swaps the HMAC arguments
//! compared to RFC 5802, i.e. `HMAC(key="Client Key", message=saltedPassword)`
//! and `clientSignature = HMAC(key=authMessage, message=storedKey)`.

use hmac::{Hmac, Mac};
use rand::RngCore;
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC accepts keys of any size");
    mac.update(message);
    mac.finalize().into_bytes().into()
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

/// RFC 2898 PBKDF2 with HMAC-SHA256 (used by SCRAM-SHA-256).
pub fn pbkdf2_hmac_sha256(password: &[u8], salt: &[u8], iterations: u32, dk_len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(dk_len);
    let mut block_index: u32 = 1;
    while out.len() < dk_len {
        let mut salt_block = Vec::with_capacity(salt.len() + 4);
        salt_block.extend_from_slice(salt);
        salt_block.extend_from_slice(&block_index.to_be_bytes());

        let mut u = hmac_sha256(password, &salt_block);
        let mut t = u;
        for _ in 1..iterations.max(1) {
            u = hmac_sha256(password, &u);
            for (a, b) in t.iter_mut().zip(u.iter()) {
                *a ^= *b;
            }
        }
        out.extend_from_slice(&t);
        block_index = block_index.wrapping_add(1);
    }
    out.truncate(dk_len);
    out
}

pub fn random_nonce() -> String {
    let mut bytes = [0u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    hex::encode(bytes)
}

/// Computes the `clientproof` value expected by `api/user/authentication_login`.
pub fn compute_proof(
    password: &str,
    salt_hex: &str,
    iterations: u32,
    first_nonce: &str,
    final_nonce: &str,
) -> Result<String, String> {
    let salt = hex::decode(salt_hex.trim()).map_err(|_| "invalid salt from modem".to_string())?;
    let salted = pbkdf2_hmac_sha256(password.as_bytes(), &salt, iterations, 32);
    let client_key = hmac_sha256(b"Client Key", &salted);
    let stored_key = sha256(&client_key);
    let auth_message = format!("{first_nonce},{final_nonce},{final_nonce}");
    let client_sig = hmac_sha256(auth_message.as_bytes(), &stored_key);
    let proof: Vec<u8> = client_key
        .iter()
        .zip(client_sig.iter())
        .map(|(a, b)| a ^ b)
        .collect();
    Ok(hex::encode(proof))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pbkdf2_matches_rfc_vectors() {
        // RFC 6070-style HMAC-SHA256 vectors (widely published test vectors).
        assert_eq!(
            hex::encode(pbkdf2_hmac_sha256(b"password", b"salt", 1, 32)),
            "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
        );
        assert_eq!(
            hex::encode(pbkdf2_hmac_sha256(b"password", b"salt", 2, 32)),
            "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43"
        );
        assert_eq!(
            hex::encode(pbkdf2_hmac_sha256(b"password", b"salt", 4096, 32)),
            "c5e478d59288c841aa530db6845c4c8d962893a001ce4e11a4963873aa98134a"
        );
    }

    #[test]
    fn proof_matches_reference_implementation() {
        // Cross-checked against the original Python implementation used with
        // Huawei 5G CPE Max N5368X firmware 10.0.5.2.
        let salt = "ef0d6b666319cbb6d15558843e3f8636c35e72a01dc08c224c4aef4056a86934";
        let proof = compute_proof("s3cret.pw", salt, 1000, "abc", "abcSRV").unwrap();
        assert_eq!(proof.len(), 64);
        assert_eq!(
            proof,
            "846e0e5f8c0b652180d10248994d7abeea25d1d3b8cfad15c66681b96ddd773c"
        );
    }

    #[test]
    fn nonce_is_hex_and_unique() {
        let a = random_nonce();
        let b = random_nonce();
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    }
}
