//! Deterministic randomness (decision 0004).
//!
//! Every random draw in the rules comes from one of five ChaCha8 streams that
//! share a key derived from the run's seed. Separate streams mean that, for
//! example, a cosmetic particle effect can never shift the map or the combat
//! rolls of the same seed.
//!
//! Everything that turns raw bits into game values is written here rather than
//! taken from `rand`'s distributions, so the output is pinned by this crate
//! alone and cannot change when a dependency changes its sampling algorithm.

use rand_chacha::ChaCha8Rng;
use rand_core::{Rng, SeedableRng};

/// The independent random streams of a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Stream {
    /// Map and dungeon generation.
    Mapgen,
    /// Attack and damage rolls, item effects.
    Combat,
    /// Monster decisions.
    Ai,
    /// Animation and particles; never read by the rules.
    Cosmetic,
    /// Fire, fog and flood.
    Environment,
}

impl Stream {
    /// Every stream, in a fixed order.
    pub const ALL: [Stream; 5] = [
        Stream::Mapgen,
        Stream::Combat,
        Stream::Ai,
        Stream::Cosmetic,
        Stream::Environment,
    ];

    /// ChaCha stream number. Pinned: changing it changes every seed.
    const fn id(self) -> u64 {
        match self {
            Stream::Mapgen => 1,
            Stream::Combat => 2,
            Stream::Ai => 3,
            Stream::Cosmetic => 4,
            Stream::Environment => 5,
        }
    }
}

/// One deterministic source of random values.
#[derive(Clone, Debug)]
pub struct GameRng {
    inner: ChaCha8Rng,
}

impl GameRng {
    /// The stream `stream` for the run seeded with `seed`.
    pub fn new(seed: u64, stream: Stream) -> Self {
        let mut inner = ChaCha8Rng::from_seed(expand_seed(seed));
        inner.set_stream(stream.id());
        Self { inner }
    }

    /// A uniformly distributed `u32`.
    pub fn next_u32(&mut self) -> u32 {
        self.inner.next_u32()
    }

    /// A uniformly distributed `u64`.
    pub fn next_u64(&mut self) -> u64 {
        self.inner.next_u64()
    }

    /// A uniform value in `0..n`. Panics if `n` is zero.
    ///
    /// Lemire's nearly divisionless method with rejection, so there is no
    /// modulo bias.
    pub fn below(&mut self, n: u32) -> u32 {
        assert!(n > 0, "GameRng::below needs a non-empty range");
        let n64 = u64::from(n);
        let threshold = n.wrapping_neg() % n;
        loop {
            let product = u64::from(self.next_u32()) * n64;
            // Truncation is intended: the low half decides rejection.
            let low = product as u32;
            if low >= threshold {
                return (product >> 32) as u32;
            }
        }
    }

    /// A uniform value in `lo..=hi`. Panics if `lo > hi`.
    pub fn range_inclusive(&mut self, lo: i32, hi: i32) -> i32 {
        assert!(lo <= hi, "GameRng::range_inclusive needs lo <= hi");
        let span = i64::from(hi) - i64::from(lo);
        let offset = match u32::try_from(span + 1) {
            Ok(n) => i64::from(self.below(n)),
            // The full i32 range: every u32 is a valid offset.
            Err(_) => i64::from(self.next_u32()),
        };
        // In range by construction: lo + offset <= hi.
        i32::try_from(i64::from(lo) + offset).expect("offset stays within lo..=hi")
    }

    /// True with probability `numerator / denominator`.
    pub fn chance(&mut self, numerator: u32, denominator: u32) -> bool {
        assert!(
            denominator > 0,
            "GameRng::chance needs a positive denominator"
        );
        self.below(denominator) < numerator
    }
}

/// The streams of one run.
#[derive(Clone, Debug)]
pub struct RunRng {
    mapgen: GameRng,
    combat: GameRng,
    ai: GameRng,
    cosmetic: GameRng,
    environment: GameRng,
}

impl RunRng {
    /// All streams for `seed`.
    pub fn new(seed: u64) -> Self {
        Self {
            mapgen: GameRng::new(seed, Stream::Mapgen),
            combat: GameRng::new(seed, Stream::Combat),
            ai: GameRng::new(seed, Stream::Ai),
            cosmetic: GameRng::new(seed, Stream::Cosmetic),
            environment: GameRng::new(seed, Stream::Environment),
        }
    }

    /// The stream for `stream`.
    pub fn stream(&mut self, stream: Stream) -> &mut GameRng {
        match stream {
            Stream::Mapgen => &mut self.mapgen,
            Stream::Combat => &mut self.combat,
            Stream::Ai => &mut self.ai,
            Stream::Cosmetic => &mut self.cosmetic,
            Stream::Environment => &mut self.environment,
        }
    }
}

/// SplitMix64 expansion of a 64-bit seed into a 256-bit ChaCha key.
///
/// Written out here, not taken from `SeedableRng::seed_from_u64`, so the key
/// for a seed cannot change with a `rand_core` release.
fn expand_seed(seed: u64) -> [u8; 32] {
    let mut state = seed;
    let mut key = [0u8; 32];
    let (chunks, _) = key.as_chunks_mut::<8>();
    for chunk in chunks {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        *chunk = z.to_le_bytes();
    }
    key
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first_16(seed: u64, stream: Stream) -> [u32; 16] {
        let mut rng = GameRng::new(seed, stream);
        std::array::from_fn(|_| rng.next_u32())
    }

    /// Golden values for seed 42 (feature p0-rng). If this fails, the same
    /// seed now produces a different game: that needs a RULES_VERSION bump and
    /// the owner's agreement, not a new golden.
    #[test]
    fn golden_first_16_values_seed_42() {
        let golden: [(Stream, [u32; 16]); 4] = [
            (Stream::Mapgen, GOLDEN_MAPGEN),
            (Stream::Combat, GOLDEN_COMBAT),
            (Stream::Ai, GOLDEN_AI),
            (Stream::Cosmetic, GOLDEN_COSMETIC),
        ];
        for (stream, expected) in golden {
            assert_eq!(first_16(42, stream), expected, "stream {stream:?}");
        }
    }

    #[test]
    fn streams_differ_from_each_other() {
        for (i, a) in Stream::ALL.iter().enumerate() {
            for b in &Stream::ALL[i + 1..] {
                assert_ne!(first_16(42, *a), first_16(42, *b), "{a:?} vs {b:?}");
            }
        }
    }

    #[test]
    fn same_seed_same_values_different_seed_different_values() {
        assert_eq!(first_16(7, Stream::Combat), first_16(7, Stream::Combat));
        assert_ne!(first_16(7, Stream::Combat), first_16(8, Stream::Combat));
    }

    #[test]
    fn drawing_from_one_stream_does_not_move_another() {
        let mut run = RunRng::new(42);
        for _ in 0..1000 {
            run.stream(Stream::Cosmetic).next_u64();
        }
        let after: [u32; 16] = std::array::from_fn(|_| run.stream(Stream::Mapgen).next_u32());
        assert_eq!(after, first_16(42, Stream::Mapgen));
    }

    #[test]
    fn below_stays_in_range_and_hits_every_value() {
        let mut rng = GameRng::new(1, Stream::Combat);
        let mut seen = [false; 6];
        for _ in 0..600 {
            let v = rng.below(6);
            assert!(v < 6);
            seen[v as usize] = true;
        }
        assert!(seen.iter().all(|s| *s));
    }

    #[test]
    fn range_inclusive_edges() {
        let mut rng = GameRng::new(3, Stream::Combat);
        for _ in 0..200 {
            let v = rng.range_inclusive(-2, 2);
            assert!((-2..=2).contains(&v));
        }
        assert_eq!(rng.range_inclusive(5, 5), 5);
        // The full range must not overflow.
        rng.range_inclusive(i32::MIN, i32::MAX);
    }

    #[test]
    fn chance_extremes() {
        let mut rng = GameRng::new(9, Stream::Ai);
        assert!((0..100).all(|_| !rng.chance(0, 4)));
        assert!((0..100).all(|_| rng.chance(4, 4)));
    }

    const GOLDEN_MAPGEN: [u32; 16] = [
        4197242414, 3396886315, 307590720, 670080313, 2887789553, 3546122417, 467235246,
        3963867559, 1405889338, 926724926, 3503646335, 3286475929, 2724676159, 3732481080,
        3952398761, 3426814279,
    ];
    const GOLDEN_COMBAT: [u32; 16] = [
        1278822942, 3613295286, 1855649320, 1277060323, 2444008879, 192597791, 544912862,
        4245976783, 2812214616, 1704565295, 2705264515, 2512100140, 3538462660, 967572024,
        1264928259, 2916633041,
    ];
    const GOLDEN_AI: [u32; 16] = [
        2485389997, 3338178800, 3573872582, 317726830, 2746169809, 3830198069, 3871513929,
        3512846047, 1562530531, 3146033270, 2352358327, 3012913790, 2153655268, 4267335163,
        3092310625, 4184222334,
    ];
    const GOLDEN_COSMETIC: [u32; 16] = [
        231942313, 1298016523, 247017375, 30910579, 2653292128, 3719654566, 3908361799, 1790700475,
        1314075111, 1332704580, 353873850, 252476544, 3475276073, 2400741260, 2390455708,
        1595228093,
    ];
}
