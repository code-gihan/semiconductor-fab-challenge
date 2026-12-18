//! Random variates for the fab models.
//!
//! Every atomic model draws from its own streams, derived from the
//! replication seed and a stream number. Changing one model's decisions
//! therefore leaves the random numbers of all other models unchanged (common
//! random numbers when comparing dispatching rules).

use des_engine::SimTime;

use crate::dataset::{Distribution, Probability};

/// xoshiro256++ generator (Blackman and Vigna), seeded through SplitMix64.
pub(crate) struct Random {
    state: [u64; 4],
}

impl Random {
    pub fn new(seed: u64, stream: u64) -> Self {
        let mut mix = seed ^ stream.wrapping_mul(0xD1B5_4A32_D192_ED03);
        let mut next = || {
            mix = mix.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = mix;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        Random { state: [next(), next(), next(), next()] }
    }

    fn next_u64(&mut self) -> u64 {
        let [s0, s1, s2, s3] = &mut self.state;
        let result = s0.wrapping_add(*s3).rotate_left(23).wrapping_add(*s0);
        let t = *s1 << 17;
        *s2 ^= *s0;
        *s3 ^= *s1;
        *s1 ^= *s2;
        *s0 ^= *s3;
        *s2 ^= t;
        *s3 = s3.rotate_left(45);
        result
    }

    /// Uniform integer in `0..bound` (Lemire's unbiased multiply-and-reject).
    pub fn below(&mut self, bound: u64) -> u64 {
        assert!(bound > 0, "empty range");
        let threshold = bound.wrapping_neg() % bound;
        loop {
            let product = u128::from(self.next_u64()) * u128::from(bound);
            if (product as u64) >= threshold {
                return (product >> 64) as u64;
            }
        }
    }

    /// Whether an event of probability `p` occurs. Certain and impossible
    /// events consume no random number.
    pub fn chance(&mut self, p: Probability) -> bool {
        let ppm = p.parts_per_million();
        match ppm {
            0 => false,
            _ if p == Probability::ONE => true,
            _ => self.below(u64::from(Probability::ONE.parts_per_million())) < u64::from(ppm),
        }
    }

    /// A duration drawn from `distribution`, in whole milliseconds.
    pub fn sample(&mut self, distribution: Distribution) -> SimTime {
        match distribution {
            Distribution::Constant(value) => value,
            Distribution::Uniform { mean, half_width } => {
                let width = 2 * half_width.as_milliseconds() as u64 + 1;
                mean - half_width + SimTime::from_milliseconds(self.below(width) as i64)
            }
            Distribution::Exponential { mean } => {
                // Inversion with u in (0, 1]; the variate is rounded once to milliseconds.
                let u = 1.0 - (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64);
                SimTime::from_milliseconds((-(mean.as_milliseconds() as f64) * u.ln()).round() as i64)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams_are_reproducible_and_distinct() {
        let draws = |seed, stream| {
            let mut random = Random::new(seed, stream);
            (0..4).map(|_| random.next_u64()).collect::<Vec<_>>()
        };
        assert_eq!(draws(1, 7), draws(1, 7));
        assert_ne!(draws(1, 7), draws(1, 8));
        assert_ne!(draws(1, 7), draws(2, 7));
    }

    #[test]
    fn uniform_covers_its_closed_range() {
        let mut random = Random::new(3, 0);
        let uniform = Distribution::Uniform { mean: SimTime::from_milliseconds(10), half_width: SimTime::from_milliseconds(2) };
        let mut seen = [false; 5];
        for _ in 0..1000 {
            let value = random.sample(uniform).as_milliseconds();
            assert!((8..=12).contains(&value));
            seen[(value - 8) as usize] = true;
        }
        assert!(seen.iter().all(|&hit| hit));
    }

    #[test]
    fn exponential_and_chance_have_the_right_means() {
        let mut random = Random::new(5, 1);
        let mean = SimTime::from_milliseconds(1_000_000);
        let n = 200_000;
        let total: i64 = (0..n).map(|_| random.sample(Distribution::Exponential { mean }).as_milliseconds()).sum();
        assert!((total as f64 / n as f64 / 1e6 - 1.0).abs() < 0.01);
        let hits = (0..n).filter(|_| random.chance(Probability::from_parts_per_million(17_000))).count();
        assert!((hits as f64 / n as f64 - 0.017).abs() < 0.002);
    }
}
