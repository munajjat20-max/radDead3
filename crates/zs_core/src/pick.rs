//! Picks one of several clips without playing the same one twice in a row.
//!
//! A pool of a handful of groans picked with a plain dice roll repeats itself
//! often enough to sound like a broken loop. This remembers the last few picks
//! and rolls again when it lands on one of them.

use crate::rng::Rng;

/// How many recent picks are kept out of the next roll.
const MEMORY: usize = 3;

/// The last few clips picked from one pool.
#[derive(Debug, Clone, Default)]
pub struct NoRepeat {
    recent: [Option<usize>; MEMORY],
}

impl NoRepeat {
    /// Picks a clip number below `len`, other than the last few picks.
    ///
    /// A small pool remembers fewer picks (a pool of two only avoids the last one),
    /// and a pool of one just repeats rather than failing. An empty pool gives 0.
    pub fn pick(&mut self, len: usize, rng: &mut Rng) -> usize {
        if len == 0 {
            return 0;
        }
        let avoid = MEMORY.min(len - 1);
        let choice = loop {
            let roll = rng.next_u32() as usize % len;
            if !self.recent[..avoid].contains(&Some(roll)) {
                break roll;
            }
        };
        self.recent.rotate_right(1);
        self.recent[0] = Some(choice);
        choice
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pool_never_repeats_one_of_the_last_three_picks() {
        let mut rng = Rng::new(5);
        let mut pool = NoRepeat::default();
        let picks: Vec<usize> = (0..5000).map(|_| pool.pick(8, &mut rng)).collect();
        for window in picks.windows(4) {
            assert!(!window[..3].contains(&window[3]), "repeated within 3: {window:?}");
        }
        for clip in 0..8 {
            assert!(picks.contains(&clip), "clip {clip} was never picked");
        }
    }

    #[test]
    fn small_pools_still_work() {
        let mut rng = Rng::new(9);
        let mut one = NoRepeat::default();
        assert!((0..20).all(|_| one.pick(1, &mut rng) == 0));
        let mut two = NoRepeat::default();
        let picks: Vec<usize> = (0..200).map(|_| two.pick(2, &mut rng)).collect();
        assert!(picks.windows(2).all(|w| w[0] != w[1]), "two clips should alternate");
        assert_eq!(NoRepeat::default().pick(0, &mut rng), 0);
    }
}
