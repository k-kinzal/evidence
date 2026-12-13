//! Replaceable randomness port for production cryptographic entropy and deterministic simulation.

use std::fmt;

use crate::{Error, Result};

/// Source of random bytes used for keys, nonces, salts, and opaque identifiers.
pub trait Entropy: fmt::Debug + Send + Sync {
    /// Fills `dest` with random bytes.
    fn fill(&mut self, dest: &mut [u8]) -> Result<()>;
}

/// Cryptographically secure randomness backed by the operating system (`getrandom`).
#[derive(Debug, Default, Clone, Copy)]
pub struct OsEntropy;

impl Entropy for OsEntropy {
    fn fill(&mut self, dest: &mut [u8]) -> Result<()> {
        getrandom::fill(dest).map_err(|_| Error::Invalid("system randomness unavailable".into()))
    }
}

/// Deterministic pseudo-random generator (`SplitMix64`) for reproducible simulations and tests.
///
/// Never use `SeededEntropy` for production cryptographic keys or nonces.
#[derive(Debug, Clone)]
pub struct SeededEntropy {
    state: u64,
}

impl SeededEntropy {
    /// Creates a deterministic generator initialized from `seed`.
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Produces the next deterministic 64-bit word.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Produces a deterministic unbiased index in `0..bound`.
    ///
    /// # Panics
    ///
    /// Panics if `bound` is zero.
    pub fn next_usize(&mut self, bound: usize) -> usize {
        assert!(bound > 0, "bound must be non-zero");
        let bound_u64 = u64::try_from(bound).unwrap_or(u64::MAX);
        let threshold = bound_u64.wrapping_neg() % bound_u64;
        loop {
            let value = self.next_u64();
            if value >= threshold {
                return usize::try_from(value % bound_u64).unwrap_or(0);
            }
        }
    }

    /// Returns `true` with probability `numerator / denominator`.
    pub fn chance(&mut self, numerator: u32, denominator: u32) -> bool {
        if numerator == 0 || denominator == 0 {
            return false;
        }
        if numerator >= denominator {
            return true;
        }
        (self.next_u64() % u64::from(denominator)) < u64::from(numerator)
    }
}

impl Entropy for SeededEntropy {
    fn fill(&mut self, dest: &mut [u8]) -> Result<()> {
        for chunk in dest.chunks_mut(8) {
            let bytes = self.next_u64().to_le_bytes();
            chunk.copy_from_slice(&bytes[..chunk.len()]);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeded_entropy_is_reproducible_and_diverges_across_seeds() {
        let mut a = SeededEntropy::new(42);
        let mut b = SeededEntropy::new(42);
        let mut c = SeededEntropy::new(43);
        let mut buf_a = [0u8; 32];
        let mut buf_b = [0u8; 32];
        let mut buf_c = [0u8; 32];
        a.fill(&mut buf_a).unwrap();
        b.fill(&mut buf_b).unwrap();
        c.fill(&mut buf_c).unwrap();
        assert_eq!(buf_a, buf_b);
        assert_ne!(buf_a, buf_c);
    }
}
