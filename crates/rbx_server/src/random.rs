//! Numbers nobody can guess, and comparing them without giving hints.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ring::rand::{SecureRandom, SystemRandom};

fn bytes<const N: usize>() -> [u8; N] {
    let mut out = [0; N];
    // Going on with zeros would hand accounts away.
    SystemRandom::new()
        .fill(&mut out)
        .expect("the system has no random numbers");
    out
}

/// 256 random bits, as they can stand in a link.
pub fn token() -> String {
    URL_SAFE_NO_PAD.encode(bytes::<32>())
}

/// Six digits, every number as likely.
pub fn digits() -> String {
    const MOST: u32 = 1_000_000;
    // The numbers above the last whole million would make small ones more
    // likely.
    const FAIR: u32 = u32::MAX - u32::MAX % MOST;
    loop {
        let number = u32::from_le_bytes(bytes());
        if number < FAIR {
            return format!("{:06}", number % MOST);
        }
    }
}

/// A `Player.UserId` no key gave: in the same range as those that did.
pub fn user_id() -> i64 {
    let first = rbx_multiplayer::FIRST_ID;
    first | (i64::from_le_bytes(bytes()) & (first - 1))
}

/// PKCE's challenge for `verifier` (S256).
pub fn challenge(verifier: &str) -> String {
    let hash = ring::digest::digest(&ring::digest::SHA256, verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(hash)
}

/// Whether both are the same, in a time that doesn't say how much of them
/// is.
pub fn same(one: &str, other: &str) -> bool {
    let pairs = one.bytes().zip(other.bytes());
    let differ = pairs.fold(0, |differ, (a, b)| std::hint::black_box(differ | (a ^ b)));
    one.len() == other.len() && differ == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_things_have_their_shape() {
        assert_eq!(token().len(), 43);
        assert_ne!(token(), token());
        for _ in 0..50 {
            let digits = digits();
            assert!(digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_digit()));
            let id = user_id();
            assert!((1 << 52..1 << 53).contains(&id), "{id}");
        }
        assert!(same("abc", "abc") && !same("abc", "abd") && !same("abc", "ab"));
        assert!(!same("", "a"));
    }

    #[test]
    fn the_challenge_is_the_standards_own_example() {
        // RFC 7636, appendix B.
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }
}
