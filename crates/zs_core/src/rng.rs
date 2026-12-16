//! A tiny seeded random number generator.
//!
//! Recoil twist and bullet drift need a little randomness. Keeping it seeded
//! and inside the core means shooting can be tested and replayed exactly.

/// Xorshift generator. Fast, small and good enough for gun shake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rng(u32);

impl Rng {
    /// A generator that always produces the same sequence for the same `seed`.
    pub fn new(seed: u32) -> Self {
        // Xorshift gets stuck on zero.
        Self(if seed == 0 { 0x9E37_79B9 } else { seed })
    }

    /// The next raw number.
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    /// A number from -1 up to (not including) 1.
    pub fn signed(&mut self) -> f32 {
        // Use the top 24 bits so every value is exact in an f32.
        (self.next_u32() >> 8) as f32 / 8_388_608.0 - 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_gives_the_same_numbers() {
        let mut a = Rng::new(7);
        let mut b = Rng::new(7);
        for _ in 0..100 {
            assert_eq!(a.next_u32(), b.next_u32());
        }
    }

    #[test]
    fn signed_numbers_stay_in_range_and_cover_both_signs() {
        let mut rng = Rng::new(1);
        let values: Vec<f32> = (0..2000).map(|_| rng.signed()).collect();
        assert!(values.iter().all(|v| (-1.0..1.0).contains(v)));
        assert!(values.iter().any(|v| *v < -0.8) && values.iter().any(|v| *v > 0.8));
    }

    #[test]
    fn a_zero_seed_does_not_get_stuck() {
        let mut rng = Rng::new(0);
        assert_ne!(rng.next_u32(), 0);
        assert_ne!(rng.next_u32(), rng.next_u32());
    }
}
