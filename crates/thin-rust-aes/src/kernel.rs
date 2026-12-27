// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The choice of the backend, and the forms of both modes in processor
//! instructions: the only code in the crate allowed `unsafe`.
//!
//! A kernel is a module of safe functions that are compiled for the instructions
//! they use. [`Gcm`] and [`Siv`] call them, which is the unsafe part: a key of a
//! kernel is made only once the processor is known to have its features, and a key
//! that exists is the evidence for every later call. A WebAssembly build has no
//! kernel and no unsafe code.
//!
//! Each kernel states its instructions on vectors, and [`bulk!`] builds the parts of
//! the modes on them. Text goes through several vectors side by side, because the
//! instructions take several cycles and a new one starts in every cycle.

use crate::{Backend, portable};

/// Whether this processor has every listed feature: as the standard library detects
/// it with the feature `std` and in a unit test, as the build target states without it.
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
macro_rules! has {
    ($detected:ident: $($feature:tt)+) => {{
        #[cfg(any(test, feature = "std"))]
        let has = $(std::arch::$detected!($feature))&&+;
        #[cfg(not(any(test, feature = "std")))]
        let has = $(cfg!(target_feature = $feature))&&+;
        has
    }};
}

/// Declares the key of one mode in every form, and its operation.
macro_rules! keys {
    (
        $(#[$doc:meta])*
        $name:ident = $key:ident, $new:ident, $run:ident;
        $($(#[$target:meta])* $variant:ident = $backend:ident, $module:ident, $has:expr;)+
    ) => {
        $(#[$doc])*
        #[cfg_attr(
            any(
                target_arch = "x86_64",
                all(target_arch = "aarch64", target_endian = "little")
            ),
            expect(
                clippy::large_enum_variant,
                reason = "the portable form keeps planes, and a box would allocate"
            )
        )]
        pub(crate) enum $name {
            Portable(portable::$key),
            $($(#[$target])* $variant($module::$key),)+
        }

        impl $name {
            /// The key for the fastest form.
            pub(crate) fn new(key: &[u8; 32]) -> Self {
                [Backend::X86Vaes, Backend::X86Aesni, Backend::Aarch64Aes]
                    .into_iter()
                    .find_map(|backend| Self::with_backend(key, backend))
                    .unwrap_or_else(|| Self::Portable(portable::$new(key)))
            }

            /// The key for `backend`, if this build and processor can run it.
            pub(crate) fn with_backend(key: &[u8; 32], backend: Backend) -> Option<Self> {
                match backend {
                    Backend::Portable => Some(Self::Portable(portable::$new(key))),
                    $(
                        $(#[$target])*
                        Backend::$backend if $has => {
                            // SAFETY: the function needs only the processor features
                            // it is compiled for, and the guard of this arm has
                            // just established every one of them.
                            Some(Self::$variant(unsafe { $module::$new(key) }))
                        }
                    )+
                    // A path of another target or of another processor.
                    _ => None,
                }
            }

            /// The key for every kernel that this processor can run, the ones that a
            /// faster kernel for the same backend hides included.
            #[cfg(test)]
            fn kernels(key: &[u8; 32]) -> std::vec::Vec<Self> {
                let mut keys = std::vec::Vec::new();
                $(
                    $(#[$target])*
                    if $has {
                        // SAFETY: the condition has just established every feature
                        // that the function is compiled for.
                        keys.push(Self::$variant(unsafe { $module::$new(key) }));
                    }
                )+
                keys
            }

            /// Encrypts the buffer, or decrypts it where a tag came with it, and
            /// gives the tag that the message must have.
            pub(crate) fn run(
                &self,
                nonce: &[u8; 12],
                aad: &[u8],
                buffer: &mut [u8],
                received: Option<&[u8; 16]>,
            ) -> [u8; 16] {
                match self {
                    Self::Portable(key) => portable::$run(key, nonce, aad, buffer, received),
                    $(
                        $(#[$target])*
                        Self::$variant(key) => {
                            // SAFETY: the function needs only the processor features
                            // that the one that made its key is compiled for as
                            // well. Only the call in `with_backend` makes a key of
                            // this module, where the processor has them.
                            unsafe { $module::$run(key, nonce, aad, buffer, received) }
                        }
                    )+
                }
            }
        }
    };
}

/// Calls [`keys!`] with the kernels of each target.
macro_rules! forms {
    ($(#[$doc:meta])* $name:ident = $key:ident, $new:ident, $run:ident) => {
        keys! {
            $(#[$doc])*
            $name = $key, $new, $run;
            #[cfg(target_arch = "x86_64")]
            Wide = X86Vaes, x86_512,
                has!(is_x86_feature_detected: "aes" "pclmulqdq" "ssse3" "avx2" "vaes" "vpclmulqdq" "avx512f" "avx512bw");
            #[cfg(target_arch = "x86_64")]
            Double = X86Vaes, x86_256,
                has!(is_x86_feature_detected: "aes" "pclmulqdq" "ssse3" "avx2" "vaes" "vpclmulqdq");
            #[cfg(target_arch = "x86_64")]
            Single = X86Aesni, x86_128,
                has!(is_x86_feature_detected: "aes" "pclmulqdq" "ssse3");
            #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
            Arm = Aarch64Aes, aarch64, has!(is_aarch64_feature_detected: "aes" "neon");
        }
    };
}

forms! {
    /// A GCM key.
    Gcm = GcmKey, gcm_new, gcm
}
forms! {
    /// A GCM-SIV key.
    Siv = SivKey, siv_new, siv
}

/// Builds the parts that [`modes!`](crate::modes::modes) needs from the
/// instructions of a kernel, with the processor features that it is given.
///
/// The module holds these items. A [`Block`] is one block in a register, and a `Wide`
/// is a register of `WIDTH` blocks.
///
/// | Item | Meaning |
/// |---|---|
/// | `block`, `number` | a block from its number, and back |
/// | `load`, `store` | blocks from bytes, and back |
/// | `every`, `first` | a block in every place, or in the first with zeros behind it |
/// | `powers` | the blocks of consecutive numbers |
/// | `xor`, `add` | the sum over GF(2), and of 32-bit integers |
/// | `shuffle` | the byte at each index in the same block, or zero from index 128 |
/// | `enter`, `round`, `last` | the parts of AES: before the rounds, one round, the last round |
/// | `low`, `high`, `cross` | the product of the low halves, of the high halves, and the sum of the two others |
/// | `joined` | the sum of the blocks of a register |
///
/// The processors differ in the round key that an instruction adds: the one after the
/// round on x86-64, and the one before it on Arm. So each part gets the keys on both
/// sides of it and adds one, and the parts together add every key once.
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
macro_rules! bulk {
    ($(#[$feature:meta])* lanes = $lanes:literal) => {
        /// The registers of text that go side by side.
        const LANES: usize = $lanes;
        /// The blocks of one pass.
        const PASS: usize = LANES * WIDTH;
        /// The bytes of one pass.
        const BYTES: usize = 16 * PASS;

        /// The round keys, as the numbers of their bytes.
        struct Schedule(SecretArray<u128, 15>);

        /// The powers of a hash key, from the highest down to the key in the last
        /// place. A power is a repeated `dot`.
        struct Powers(SecretArray<u128, PASS>);

        crate::modes::modes!($(#[$feature])*);

        /// The key expansion of FIPS 197, section 5.2, on whole round keys.
        ///
        /// The last round of AES applies `SubBytes` to a block with four equal
        /// columns, which `ShiftRows` leaves alone. That is `SubWord`.
        $(#[$feature])*
        fn expand(key: &[u8; 32]) -> Schedule {
            /// The last word in every column, with and without `RotWord`.
            const ROTATED: u128 = 0x0c0f_0e0d_0c0f_0e0d_0c0f_0e0d_0c0f_0e0d;
            const PLAIN: u128 = 0x0f0e_0d0c_0f0e_0d0c_0f0e_0d0c_0f0e_0d0c;
            /// The columns moved up by one and by two, with zeros below.
            const ONE: u128 = 0x0b0a_0908_0706_0504_0302_0100_8080_8080;
            const TWO: u128 = 0x0706_0504_0302_0100_8080_8080_8080_8080;
            // Each word is the sum of the mixed word and of all words of the
            // earlier key up to its own place.
            $(#[$feature])*
            #[inline]
            fn next(earlier: Block, last_word: Block, constant: u128) -> Block {
                let mixed = narrow::last(last_word, narrow::block(0), narrow::block(constant));
                let pairs = narrow::xor(earlier, narrow::shuffle(earlier, narrow::block(ONE)));
                let sums = narrow::xor(pairs, narrow::shuffle(pairs, narrow::block(TWO)));
                narrow::xor(sums, mixed)
            }

            let mut keys = SecretArray::default();
            let [low, high] = [&key.as_chunks::<16>().0[0], &key.as_chunks::<16>().0[1]];
            keys[0] = u128::from_le_bytes(*low);
            keys[1] = u128::from_le_bytes(*high);
            let (mut even, mut odd) = (narrow::block(keys[0]), narrow::block(keys[1]));
            for step in 0..7 {
                let constant = 0x0000_0001_0000_0001_0000_0001_0000_0001 << step;
                even = next(even, narrow::shuffle(odd, narrow::block(ROTATED)), constant);
                keys[2 * step + 2] = narrow::number(even);
                if step < 6 {
                    odd = next(odd, narrow::shuffle(even, narrow::block(PLAIN)), 0);
                    keys[2 * step + 3] = narrow::number(odd);
                }
            }
            Schedule(keys)
        }

        $(#[$feature])*
        #[inline]
        fn encrypt<const N: usize>(schedule: &Schedule, blocks: [u128; N]) -> [u128; N] {
            let mut before = narrow::block(schedule.0[0]);
            let mut states = [before; N];
            for (state, block) in states.iter_mut().zip(blocks) {
                *state = narrow::enter(narrow::block(block), before);
            }
            for &key in &schedule.0[1..14] {
                let after = narrow::block(key);
                for state in &mut states {
                    *state = narrow::round(*state, before, after);
                }
                before = after;
            }
            let after = narrow::block(schedule.0[14]);
            let mut found = [0; N];
            for (found, state) in found.iter_mut().zip(states) {
                *found = narrow::number(narrow::last(state, before, after));
            }
            found
        }

        /// The element `(low + middle x⁶⁴ + high x¹²⁸) x⁻¹²⁸`.
        ///
        /// Adding `w P` clears a low word `w`. With `P = 1 + x⁶⁴ q + x¹²⁸`, that adds
        /// `w q` one word further up and `w` two words up. Two such steps clear the
        /// low half. The halves of `low`, exchanged, stand where the first step
        /// needs them: one word further up and two.
        $(#[$feature])*
        #[inline]
        fn reduce(low: Block, middle: Block, high: Block) -> Block {
            const SWAP: u128 = 0x0706_0504_0302_0100_0f0e_0d0c_0b0a_0908;
            let q = narrow::block(0xc200_0000_0000_0000);
            let swap = narrow::block(SWAP);
            let once = narrow::xor(narrow::shuffle(low, swap), narrow::low(low, q));
            let middle = narrow::xor(middle, once);
            let twice = narrow::xor(narrow::shuffle(middle, swap), narrow::low(middle, q));
            narrow::xor(high, twice)
        }

        $(#[$feature])*
        #[inline]
        fn dot(a: Block, b: Block) -> Block {
            reduce(narrow::low(a, b), narrow::cross(a, b), narrow::high(a, b))
        }

        /// The powers for up to `blocks` blocks at a time, at least the key itself.
        $(#[$feature])*
        fn prepare(key: u128, blocks: usize) -> Powers {
            let mut powers = SecretArray::default();
            powers[PASS - 1] = key;
            // Each power comes from two of about half its number, so that several
            // products run at the same time.
            for exponent in 2..=blocks.min(PASS) {
                let half = exponent.div_ceil(2);
                let a = narrow::block(powers[PASS - half]);
                let b = narrow::block(powers[PASS - (exponent - half)]);
                powers[PASS - exponent] = narrow::number(dot(a, b));
            }
            Powers(powers)
        }

        /// The element of each block.
        $(#[$feature])*
        #[inline]
        fn elements<const SIV: bool>(blocks: Wide) -> Wide {
            const REVERSED: u128 = 0x0001_0203_0405_0607_0809_0a0b_0c0d_0e0f;
            if SIV { blocks } else { shuffle(blocks, every(REVERSED)) }
        }

        /// One pass of text in registers.
        $(#[$feature])*
        #[inline]
        fn read(text: &[u8; BYTES]) -> [Wide; LANES] {
            let mut lanes = [every(0); LANES];
            for (lane, part) in lanes.iter_mut().zip(text.as_chunks().0) {
                *lane = load(part);
            }
            lanes
        }

        /// The hash after one whole pass of text.
        $(#[$feature])*
        #[inline]
        fn absorb_pass<const SIV: bool>(
            powers: &Powers,
            hash: Block,
            text: [Wide; LANES],
        ) -> Block {
            let mut entry = first(hash);
            let (mut l, mut m, mut h) = (every(0), every(0), every(0));
            for (part, power) in text.into_iter().zip(powers.0.as_chunks().0) {
                let (part, power) = (xor(elements::<SIV>(part), entry), consecutive(power));
                entry = every(0);
                l = xor(l, low(part, power));
                m = xor(m, cross(part, power));
                h = xor(h, high(part, power));
            }
            reduce(joined(l), joined(m), joined(h))
        }

        /// The hash after less than one pass of whole blocks.
        $(#[$feature])*
        #[inline]
        fn absorb_blocks<const SIV: bool>(
            powers: &Powers,
            hash: Block,
            blocks: &[[u8; 16]],
        ) -> Block {
            if blocks.is_empty() {
                return hash;
            }
            let mut entry = hash;
            let zero = narrow::block(0);
            let (mut l, mut m, mut h) = (zero, zero, zero);
            for (block, &power) in blocks.iter().zip(&powers.0[PASS - blocks.len()..]) {
                let element = crate::modes::element::<SIV>(u128::from_le_bytes(*block));
                let (part, power) = (narrow::xor(narrow::block(element), entry), narrow::block(power));
                entry = zero;
                l = narrow::xor(l, narrow::low(part, power));
                m = narrow::xor(m, narrow::cross(part, power));
                h = narrow::xor(h, narrow::high(part, power));
            }
            reduce(l, m, h)
        }

        $(#[$feature])*
        fn absorb<const SIV: bool>(powers: &Powers, hash: u128, data: &[u8]) -> u128 {
            let mut hash = narrow::block(hash);
            let (passes, rest) = data.as_chunks::<BYTES>();
            for pass in passes {
                hash = absorb_pass::<SIV>(powers, hash, read(pass));
            }
            let (blocks, rest) = rest.as_chunks::<16>();
            hash = absorb_blocks::<SIV>(powers, hash, blocks);
            if !rest.is_empty() {
                let mut last = [0; 16];
                last[..rest.len()].copy_from_slice(rest);
                hash = absorb_blocks::<SIV>(powers, hash, &[last]);
            }
            narrow::number(hash)
        }

        /// One pass of text with the key stream added.
        ///
        /// `counters` holds the first counter blocks with the counter in the order of
        /// the processor.
        $(#[$feature])*
        #[inline]
        fn crypt_pass<const SIV: bool>(
            schedule: &Schedule,
            counters: Wide,
            mut text: [Wide; LANES],
        ) -> [Wide; LANES] {
            let mut before = every(schedule.0[0]);
            let mut states = [before; LANES];
            for (lane, state) in states.iter_mut().enumerate() {
                let counters = add(counters, every(ahead::<SIV>(lane * WIDTH)));
                *state = enter(ordered::<SIV>(counters), before);
            }
            for &key in &schedule.0[1..14] {
                let after = every(key);
                for state in &mut states {
                    *state = round(*state, before, after);
                }
                before = after;
            }
            let after = every(schedule.0[14]);
            for (state, part) in states.into_iter().zip(&mut text) {
                // The sum of the text and the key goes in as the key of the round.
                *part = last(state, before, xor(after, *part));
            }
            text
        }

        /// Writes one pass of text.
        $(#[$feature])*
        #[inline]
        fn write(lanes: [Wide; LANES], text: &mut [u8; BYTES]) {
            for (lane, part) in lanes.into_iter().zip(text.as_chunks_mut().0) {
                store(lane, part);
            }
        }

        /// The number that moves a counter block on by `count`, with the counter in
        /// the order of the processor.
        #[inline]
        const fn ahead<const SIV: bool>(count: usize) -> u128 {
            if SIV { count as u128 } else { (count as u128) << 96 }
        }

        /// Counter blocks with their counters in the order of the mode, or back.
        $(#[$feature])*
        #[inline]
        fn ordered<const SIV: bool>(counters: Wide) -> Wide {
            const LAST_REVERSED: u128 = 0x0c0d_0e0f_0b0a_0908_0706_0504_0302_0100;
            if SIV { counters } else { shuffle(counters, every(LAST_REVERSED)) }
        }

        $(#[$feature])*
        fn crypt<const SIV: bool, const HASH: u8>(
            schedule: &Schedule,
            powers: &Powers,
            hash: u128,
            counter: u128,
            buffer: &mut [u8],
        ) -> u128 {
            let mut hash = narrow::block(hash);
            let mut places = [0; WIDTH];
            for (place, number) in places.iter_mut().enumerate() {
                *number = ahead::<SIV>(place);
            }
            let mut counters = add(ordered::<SIV>(every(counter)), consecutive(&places));
            let (passes, rest) = buffer.as_chunks_mut::<BYTES>();
            for pass in passes {
                if HASH == INPUT {
                    hash = absorb_pass::<SIV>(powers, hash, read(pass));
                }
                let text = crypt_pass::<SIV>(schedule, counters, read(pass));
                counters = add(counters, every(ahead::<SIV>(PASS)));
                write(text, pass);
                if HASH == OUTPUT {
                    hash = absorb_pass::<SIV>(powers, hash, text);
                }
            }
            if !rest.is_empty() {
                // A whole pass over a copy takes hardly longer than one block.
                let mut whole = SecretBytes::<BYTES>::new();
                whole[..rest.len()].copy_from_slice(rest);
                let blocks = rest.len().div_ceil(16);
                if HASH == INPUT {
                    hash = absorb_blocks::<SIV>(powers, hash, &whole.as_chunks().0[..blocks]);
                }
                write(crypt_pass::<SIV>(schedule, counters, read(&whole)), &mut whole);
                whole[rest.len()..].fill(0);
                if HASH == OUTPUT {
                    hash = absorb_blocks::<SIV>(powers, hash, &whole.as_chunks().0[..blocks]);
                }
                rest.copy_from_slice(&whole[..rest.len()]);
            }
            narrow::number(hash)
        }
    };
}

/// Declares functions of one instruction or a few on the registers of a kernel.
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
macro_rules! instructions {
    ($features:literal; $(fn $name:ident($($argument:ident: $type:ty),+) -> $result:ty $body:block)+) => {$(
        #[inline]
        #[target_feature(enable = $features)]
        pub(super) fn $name($($argument: $type),+) -> $result $body
    )+};
}

/// The instructions of x86-64 on one block.
#[cfg(target_arch = "x86_64")]
mod x86_block {
    use core::arch::x86_64::{
        __m128i as Block, _mm_add_epi32, _mm_aesenc_si128, _mm_aesenclast_si128,
        _mm_clmulepi64_si128, _mm_cvtsi128_si64, _mm_set_epi64x, _mm_shuffle_epi8,
        _mm_unpackhi_epi64, _mm_xor_si128,
    };

    instructions! {
        "aes,pclmulqdq,ssse3";
        fn block(number: u128) -> Block {
            let [low, high] = super::words(number);
            _mm_set_epi64x(high, low)
        }
        fn number(block: Block) -> u128 {
            let high = _mm_cvtsi128_si64(_mm_unpackhi_epi64(block, block));
            let low = _mm_cvtsi128_si64(block);
            u128::from(high.cast_unsigned()) << 64 | u128::from(low.cast_unsigned())
        }
        fn xor(a: Block, b: Block) -> Block {
            _mm_xor_si128(a, b)
        }
        fn add(a: Block, b: Block) -> Block {
            _mm_add_epi32(a, b)
        }
        fn shuffle(blocks: Block, indices: Block) -> Block {
            _mm_shuffle_epi8(blocks, indices)
        }
        fn enter(state: Block, key: Block) -> Block {
            _mm_xor_si128(state, key)
        }
        fn round(state: Block, _before: Block, after: Block) -> Block {
            _mm_aesenc_si128(state, after)
        }
        fn last(state: Block, _before: Block, after: Block) -> Block {
            _mm_aesenclast_si128(state, after)
        }
        fn low(a: Block, b: Block) -> Block {
            _mm_clmulepi64_si128::<0x00>(a, b)
        }
        fn high(a: Block, b: Block) -> Block {
            _mm_clmulepi64_si128::<0x11>(a, b)
        }
        fn cross(a: Block, b: Block) -> Block {
            let one = _mm_clmulepi64_si128::<0x01>(a, b);
            _mm_xor_si128(one, _mm_clmulepi64_si128::<0x10>(a, b))
        }
    }
}

/// The two halves of a number, the low one first.
#[cfg(target_arch = "x86_64")]
#[inline]
#[expect(clippy::cast_possible_truncation, reason = "each cast takes one half")]
const fn words(number: u128) -> [i64; 2] {
    [number as i64, (number >> 64) as i64]
}

/// The kernel for one block in a register on x86-64.
#[cfg(target_arch = "x86_64")]
mod x86_128 {
    use core::arch::x86_64::__m128i as Block;

    use thin_rust_block::{SecretArray, SecretBytes};

    use super::x86_block as narrow;
    use crate::modes::{INPUT, OUTPUT};
    use Block as Wide;
    use narrow::{add, block as every, cross, enter, high, last, low, round, shuffle, xor};

    const WIDTH: usize = 1;

    bulk! {
        #[target_feature(enable = "aes,pclmulqdq,ssse3")]
        lanes = 8
    }

    instructions! {
        "aes,pclmulqdq,ssse3";
        fn load(bytes: &[u8; 16]) -> Wide {
            every(u128::from_le_bytes(*bytes))
        }
        fn store(blocks: Wide, bytes: &mut [u8; 16]) -> () {
            *bytes = narrow::number(blocks).to_le_bytes();
        }
        fn consecutive(blocks: &[u128; WIDTH]) -> Wide {
            every(blocks[0])
        }
        fn first(block: Block) -> Wide {
            block
        }
        fn joined(blocks: Wide) -> Block {
            blocks
        }
    }
}

/// The kernel for two blocks in a register on x86-64.
#[cfg(target_arch = "x86_64")]
mod x86_256 {
    use core::arch::x86_64::{
        __m128i as Block, __m256i as Wide, _mm_xor_si128, _mm256_add_epi32, _mm256_aesenc_epi128,
        _mm256_aesenclast_epi128, _mm256_broadcastsi128_si256, _mm256_castsi256_si128,
        _mm256_clmulepi64_epi128, _mm256_extracti128_si256, _mm256_loadu_si256, _mm256_set_epi64x,
        _mm256_shuffle_epi8, _mm256_storeu_si256, _mm256_xor_si256, _mm256_zextsi128_si256,
    };

    use thin_rust_block::{SecretArray, SecretBytes};

    use super::x86_block as narrow;
    use crate::modes::{INPUT, OUTPUT};

    const WIDTH: usize = 2;

    bulk! {
        #[target_feature(enable = "aes,pclmulqdq,ssse3,avx2,vaes,vpclmulqdq")]
        lanes = 6
    }

    instructions! {
        "aes,pclmulqdq,ssse3,avx2,vaes,vpclmulqdq";
        fn load(bytes: &[u8; 32]) -> Wide {
            // SAFETY: the reference makes 32 bytes valid for reads, and this load
            // asks for no alignment.
            unsafe { _mm256_loadu_si256(bytes.as_ptr().cast()) }
        }
        fn store(blocks: Wide, bytes: &mut [u8; 32]) -> () {
            // SAFETY: the exclusive reference makes 32 bytes valid for writes, and
            // this store asks for no alignment.
            unsafe { _mm256_storeu_si256(bytes.as_mut_ptr().cast(), blocks) }
        }
        fn consecutive(blocks: &[u128; WIDTH]) -> Wide {
            let [[a, b], [c, d]] = blocks.map(super::words);
            _mm256_set_epi64x(d, c, b, a)
        }
        fn every(block: u128) -> Wide {
            _mm256_broadcastsi128_si256(narrow::block(block))
        }
        fn first(block: Block) -> Wide {
            _mm256_zextsi128_si256(block)
        }
        fn joined(blocks: Wide) -> Block {
            _mm_xor_si128(
                _mm256_castsi256_si128(blocks),
                _mm256_extracti128_si256::<1>(blocks),
            )
        }
        fn xor(a: Wide, b: Wide) -> Wide {
            _mm256_xor_si256(a, b)
        }
        fn add(a: Wide, b: Wide) -> Wide {
            _mm256_add_epi32(a, b)
        }
        fn shuffle(blocks: Wide, indices: Wide) -> Wide {
            _mm256_shuffle_epi8(blocks, indices)
        }
        fn enter(state: Wide, key: Wide) -> Wide {
            _mm256_xor_si256(state, key)
        }
        fn round(state: Wide, _before: Wide, after: Wide) -> Wide {
            _mm256_aesenc_epi128(state, after)
        }
        fn last(state: Wide, _before: Wide, after: Wide) -> Wide {
            _mm256_aesenclast_epi128(state, after)
        }
        fn low(a: Wide, b: Wide) -> Wide {
            _mm256_clmulepi64_epi128::<0x00>(a, b)
        }
        fn high(a: Wide, b: Wide) -> Wide {
            _mm256_clmulepi64_epi128::<0x11>(a, b)
        }
        fn cross(a: Wide, b: Wide) -> Wide {
            let one = _mm256_clmulepi64_epi128::<0x01>(a, b);
            _mm256_xor_si256(one, _mm256_clmulepi64_epi128::<0x10>(a, b))
        }
    }
}

/// The kernel for four blocks in a register on x86-64.
#[cfg(target_arch = "x86_64")]
mod x86_512 {
    use core::arch::x86_64::{
        __m128i as Block, __m512i as Wide, _mm_xor_si128, _mm256_castsi256_si128,
        _mm256_extracti128_si256, _mm256_xor_si256, _mm512_add_epi32, _mm512_aesenc_epi128,
        _mm512_aesenclast_epi128, _mm512_broadcast_i32x4, _mm512_castsi512_si256,
        _mm512_clmulepi64_epi128, _mm512_extracti64x4_epi64, _mm512_loadu_si512, _mm512_set_epi64,
        _mm512_shuffle_epi8, _mm512_storeu_si512, _mm512_xor_si512, _mm512_zextsi128_si512,
    };

    use thin_rust_block::{SecretArray, SecretBytes};

    use super::x86_block as narrow;
    use crate::modes::{INPUT, OUTPUT};

    const WIDTH: usize = 4;

    bulk! {
        #[target_feature(enable = "aes,pclmulqdq,ssse3,avx2,vaes,vpclmulqdq,avx512f,avx512bw")]
        lanes = 4
    }

    instructions! {
        "aes,pclmulqdq,ssse3,avx2,vaes,vpclmulqdq,avx512f,avx512bw";
        fn load(bytes: &[u8; 64]) -> Wide {
            // SAFETY: the reference makes 64 bytes valid for reads, and this load
            // asks for no alignment.
            unsafe { _mm512_loadu_si512(bytes.as_ptr().cast()) }
        }
        fn store(blocks: Wide, bytes: &mut [u8; 64]) -> () {
            // SAFETY: the exclusive reference makes 64 bytes valid for writes, and
            // this store asks for no alignment.
            unsafe { _mm512_storeu_si512(bytes.as_mut_ptr().cast(), blocks) }
        }
        fn consecutive(blocks: &[u128; WIDTH]) -> Wide {
            let [first, second, third, fourth] = blocks.map(super::words);
            _mm512_set_epi64(
                fourth[1], fourth[0], third[1], third[0], second[1], second[0], first[1], first[0],
            )
        }
        fn every(block: u128) -> Wide {
            _mm512_broadcast_i32x4(narrow::block(block))
        }
        fn first(block: Block) -> Wide {
            _mm512_zextsi128_si512(block)
        }
        fn joined(blocks: Wide) -> Block {
            let upper = _mm512_extracti64x4_epi64::<1>(blocks);
            let half = _mm256_xor_si256(_mm512_castsi512_si256(blocks), upper);
            _mm_xor_si128(
                _mm256_castsi256_si128(half),
                _mm256_extracti128_si256::<1>(half),
            )
        }
        fn xor(a: Wide, b: Wide) -> Wide {
            _mm512_xor_si512(a, b)
        }
        fn add(a: Wide, b: Wide) -> Wide {
            _mm512_add_epi32(a, b)
        }
        fn shuffle(blocks: Wide, indices: Wide) -> Wide {
            _mm512_shuffle_epi8(blocks, indices)
        }
        fn enter(state: Wide, key: Wide) -> Wide {
            _mm512_xor_si512(state, key)
        }
        fn round(state: Wide, _before: Wide, after: Wide) -> Wide {
            _mm512_aesenc_epi128(state, after)
        }
        fn last(state: Wide, _before: Wide, after: Wide) -> Wide {
            _mm512_aesenclast_epi128(state, after)
        }
        fn low(a: Wide, b: Wide) -> Wide {
            _mm512_clmulepi64_epi128::<0x00>(a, b)
        }
        fn high(a: Wide, b: Wide) -> Wide {
            _mm512_clmulepi64_epi128::<0x11>(a, b)
        }
        fn cross(a: Wide, b: Wide) -> Wide {
            let one = _mm512_clmulepi64_epi128::<0x01>(a, b);
            _mm512_xor_si512(one, _mm512_clmulepi64_epi128::<0x10>(a, b))
        }
    }
}

/// The kernel for 64-bit Arm.
#[cfg(all(target_arch = "aarch64", target_endian = "little"))]
mod aarch64 {
    use core::arch::aarch64::uint8x16_t as Block;

    use thin_rust_block::{SecretArray, SecretBytes};

    use super::arm_block as narrow;
    use crate::modes::{INPUT, OUTPUT};
    use Block as Wide;
    use narrow::{add, block as every, cross, enter, high, last, low, round, shuffle, xor};

    const WIDTH: usize = 1;

    bulk! {
        #[target_feature(enable = "aes,neon")]
        lanes = 8
    }

    instructions! {
        "aes,neon";
        fn load(bytes: &[u8; 16]) -> Wide {
            every(u128::from_le_bytes(*bytes))
        }
        fn store(blocks: Wide, bytes: &mut [u8; 16]) -> () {
            *bytes = narrow::number(blocks).to_le_bytes();
        }
        fn consecutive(blocks: &[u128; WIDTH]) -> Wide {
            every(blocks[0])
        }
        fn first(block: Block) -> Wide {
            block
        }
        fn joined(blocks: Wide) -> Block {
            blocks
        }
    }
}

/// The instructions of 64-bit Arm on one block.
#[cfg(all(target_arch = "aarch64", target_endian = "little"))]
mod arm_block {
    use core::arch::aarch64::{
        uint8x16_t as Block, vaddq_u32, vaeseq_u8, vaesmcq_u8, veorq_u8, vextq_u8, vgetq_lane_p64,
        vmull_high_p64, vmull_p64, vqtbl1q_u8, vreinterpretq_p64_u8, vreinterpretq_p128_u8,
        vreinterpretq_u8_p128, vreinterpretq_u8_u32, vreinterpretq_u32_u8,
    };

    instructions! {
        "aes,neon";
        fn block(number: u128) -> Block {
            vreinterpretq_u8_p128(number)
        }
        fn number(block: Block) -> u128 {
            vreinterpretq_p128_u8(block)
        }
        fn xor(a: Block, b: Block) -> Block {
            veorq_u8(a, b)
        }
        fn add(a: Block, b: Block) -> Block {
            vreinterpretq_u8_u32(vaddq_u32(vreinterpretq_u32_u8(a), vreinterpretq_u32_u8(b)))
        }
        fn shuffle(blocks: Block, indices: Block) -> Block {
            vqtbl1q_u8(blocks, indices)
        }
        fn enter(state: Block, _key: Block) -> Block {
            state
        }
        fn round(state: Block, before: Block, _after: Block) -> Block {
            vaesmcq_u8(vaeseq_u8(state, before))
        }
        fn last(state: Block, before: Block, after: Block) -> Block {
            veorq_u8(vaeseq_u8(state, before), after)
        }
        fn low(a: Block, b: Block) -> Block {
            let (a, b) = (vreinterpretq_p64_u8(a), vreinterpretq_p64_u8(b));
            let product = vmull_p64(vgetq_lane_p64::<0>(a), vgetq_lane_p64::<0>(b));
            vreinterpretq_u8_p128(product)
        }
        fn high(a: Block, b: Block) -> Block {
            let (a, b) = (vreinterpretq_p64_u8(a), vreinterpretq_p64_u8(b));
            vreinterpretq_u8_p128(vmull_high_p64(a, b))
        }
        fn cross(a: Block, b: Block) -> Block {
            let exchanged = vextq_u8::<8>(b, b);
            veorq_u8(low(a, exchanged), high(a, exchanged))
        }
    }
}

#[cfg(all(
    test,
    any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_endian = "little")
    )
))]
mod tests {
    use thin_rust_testkit::rng::{Xoshiro256, xoshiro256_bytes};

    use super::{Gcm, Siv};
    use crate::Backend;

    /// The text lengths: both sides of every block boundary through two of the
    /// longest passes, 256 bytes each, and through the first blocks of a third.
    fn lengths() -> impl Iterator<Item = usize> {
        (0..=36_usize).flat_map(|blocks| {
            let end = 16 * blocks;
            [end.saturating_sub(1), end, end + 1]
        })
    }

    fn array<const N: usize>(rng: &mut Xoshiro256) -> [u8; N] {
        let mut bytes = [0; N];
        bytes.copy_from_slice(&xoshiro256_bytes(N, rng.next_u64()));
        bytes
    }

    /// Seals and opens with every kernel and with the portable form. The test fails
    /// on a processor without a kernel, where it would compare nothing.
    macro_rules! compare {
        ($mode:ident) => {{
            let mut rng = Xoshiro256::from_seed(0x6b65_726e_656c);
            for len in lengths() {
                let (key, nonce) = (array(&mut rng), array(&mut rng));
                let text = xoshiro256_bytes(len, rng.next_u64());
                let aad = xoshiro256_bytes(600 - len, rng.next_u64());
                // The counter of GCM-SIV starts with the first bytes of the tag. This
                // one wraps around in the middle of a pass.
                let mut foreign: [u8; 16] = array(&mut rng);
                foreign[..4].copy_from_slice(&(u32::MAX - 21).to_le_bytes());
                let outcome = |form: &$mode| {
                    let mut sealed = text.clone();
                    let tag = form.run(&nonce, &aad, &mut sealed, None);
                    let mut opened = sealed.clone();
                    assert_eq!(form.run(&nonce, &aad, &mut opened, Some(&tag)), tag);
                    assert_eq!(opened, text, "{len} bytes");
                    let other = form.run(&nonce, &[], &mut opened, Some(&foreign));
                    (sealed, tag, opened, other)
                };
                let portable = $mode::with_backend(&key, Backend::Portable);
                let expected = portable.as_ref().map(outcome);
                let kernels = $mode::kernels(&key);
                assert!(!kernels.is_empty(), "no kernel here: nothing is compared");
                for (place, kernel) in kernels.iter().enumerate() {
                    assert_eq!(Some(outcome(kernel)), expected, "{place}: {len} bytes");
                }
            }
        }};
    }

    #[test]
    fn every_gcm_kernel_agrees_with_the_portable_form() {
        compare!(Gcm);
    }

    #[test]
    fn every_gcm_siv_kernel_agrees_with_the_portable_form() {
        compare!(Siv);
    }
}
