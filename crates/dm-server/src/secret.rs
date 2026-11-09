//! Random tokens and codes, and the hashes they're stored as. Only hashes are kept,
//! so a copy of the database can't be used to sign in or join a game.

use sha2::{Digest, Sha256};

/// A random token, 32 bytes as hex, for links, sessions, and invites.
pub fn token() -> String {
    hex(&rand::random::<[u8; 32]>())
}

/// A six-digit code, for typing in when the email is read on another device.
pub fn code() -> String {
    format!("{:06}", rand::random_range(0..1_000_000u32))
}

pub fn hash(secret: &str) -> String {
    hex(&Sha256::digest(secret.as_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_tokens_and_codes() {
        assert_eq!(token().len(), 64);
        assert_ne!(token(), token());
        let code = code();
        assert!(code.len() == 6 && code.chars().all(|c| c.is_ascii_digit()), "{code}");
        assert_eq!(hash("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
