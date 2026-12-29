// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The choice of the backend, and the forms of all three modes in processor
//! instructions: the only code in the crate allowed `unsafe`.
//!
//! A kernel is a module of safe functions that are compiled for the instructions
//! they use. [`Cbc`], [`Gcm`] and [`Siv`] call them. A key of a
//! kernel is made only once the processor is known to have its features, and a key
//! that exists is the evidence for every later call. [`gcm_once`] checks the same
//! features at the call. A WebAssembly build has no
//! kernel and no unsafe code.
//!
//! Each kernel states its instructions on vectors, and [`cipher!`] and [`bulk!`] build the modes on
//! them. Text goes through several vectors side by side, because the instructions take
//! several cycles and a new one starts in every cycle.

#[cfg(all(
    any(test, feature = "std"),
    any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_endian = "little")
    )
))]
use core::sync::atomic::{AtomicU8, Ordering};

use crate::{Backend, BackendUnavailable, portable};

/// Whether this processor has every listed feature: as the build target states, or as
/// the standard library detects it with the feature `std` and in a unit test.
///
/// The first detection keeps its answer in a byte, so that a new key reads one byte in
/// place of asking for each feature.
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
macro_rules! has {
    ($detected:ident: $($feature:tt)+) => {
        $(cfg!(target_feature = $feature))&&+ || {
            #[cfg(any(test, feature = "std"))]
            let has = {
                static ANSWER: AtomicU8 = AtomicU8::new(UNKNOWN);
                match ANSWER.load(Ordering::Relaxed) {
                    UNKNOWN => {
                        let has = $(std::arch::$detected!($feature))&&+;
                        ANSWER.store(u8::from(has), Ordering::Relaxed);
                        has
                    }
                    answer => answer == 1,
                }
            };
            #[cfg(not(any(test, feature = "std")))]
            let has = false;
            has
        }
    };
}

/// The answer of a detection that has not run.
#[cfg(all(
    any(test, feature = "std"),
    any(
        target_arch = "x86_64",
        all(target_arch = "aarch64", target_endian = "little")
    )
))]
const UNKNOWN: u8 = 2;

/// Declares the key of one mode in every form, and its operation.
macro_rules! keys {
    (
        $(#[$doc:meta])*
        $name:ident = $key:ident, $new:ident, $run:ident($($arg:ident: $ty:ty),+) -> $result:ty;
        $($(#[$target:meta])* $variant:ident = $backend:ident, $module:ident, $has:expr;)+
    ) => {
        $(#[$doc])*
        pub(crate) enum $name {
            Portable(portable::$key),
            $($(#[$target])* $variant($module::$key),)+
        }

        impl $name {
            /// The key for the fastest form, inside the value that `wrap` makes of it.
            ///
            /// Each branch builds the whole value of the caller. A key that is returned
            /// first and wrapped then leaves a copy on the stack that nothing clears.
            #[inline]
            pub(crate) fn fastest<T>(key: &[u8; 32], wrap: impl Fn(Self) -> T) -> T {
                $(
                    $(#[$target])*
                    if $has {
                        // SAFETY: the function needs only the processor features
                        // it is compiled for, and the condition has just established
                        // every one of them.
                        return wrap(Self::$variant(unsafe { $module::$new(key) }));
                    }
                )+
                wrap(Self::Portable(portable::$new(key)))
            }

            /// The key for `backend` in the same way, or an error where this build or
            /// processor cannot run it.
            #[inline]
            pub(crate) fn of<T>(
                key: &[u8; 32],
                backend: Backend,
                wrap: impl Fn(Self) -> T,
            ) -> Result<T, BackendUnavailable> {
                match backend {
                    Backend::Portable => Ok(wrap(Self::Portable(portable::$new(key)))),
                    $(
                        $(#[$target])*
                        Backend::$backend if $has => {
                            // SAFETY: the function needs only the processor features
                            // it is compiled for, and the guard of this arm has just
                            // established every one of them.
                            Ok(wrap(Self::$variant(unsafe { $module::$new(key) })))
                        }
                    )+
                    // A path of another target or of another processor.
                    _ => Err(BackendUnavailable),
                }
            }

            /// The key for every kernel that this processor can run, the ones that a
            /// faster kernel for the same backend hides included.
            #[cfg(test)]
            fn kernels(key: &[u8; 32]) -> std::vec::Vec<Self> {
                let mut kernels = std::vec::Vec::new();
                $(
                    $(#[$target])*
                    if $has {
                        // SAFETY: the function needs only the processor features
                        // it is compiled for, and the condition has just established
                        // every one of them.
                        kernels.push(Self::$variant(unsafe { $module::$new(key) }));
                    }
                )+
                kernels
            }

            pub(crate) fn run(&self, $($arg: $ty),+) -> $result {
                macro_rules! invoke {
                    ($path:ident, $key_ref:ident) => {
                        $path::$run($key_ref, $($arg),+)
                    };
                }
                match self {
                    Self::Portable(key) => invoke!(portable, key),
                    $(
                        $(#[$target])*
                        Self::$variant(key) => {
                            // SAFETY: the function needs only the processor features
                            // it is compiled for. This variant is made in `fastest`,
                            // `of` and the `kernels` of the tests alone, and
                            // each of them establishes these features first.
                            unsafe { invoke!($module, key) }
                        }
                    )+
                }
            }
        }
    };
}

keys! {
    /// A CBC key.
    Cbc = CbcKey, cbc_new, cbc(iv: &[u8; 16], blocks: &mut [[u8; 16]], decrypt: bool) -> ();
    #[cfg(target_arch = "x86_64")]
    Wide = X86Vaes, x86_512, has!(is_x86_feature_detected: "aes" "ssse3" "vaes" "avx512f");
    #[cfg(target_arch = "x86_64")]
    Double = X86Vaes, x86_256, has!(is_x86_feature_detected: "aes" "ssse3" "avx2" "vaes");
    #[cfg(target_arch = "x86_64")]
    Single = X86Aesni, x86_128, has!(is_x86_feature_detected: "aes" "ssse3");
    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    Arm = Aarch64Aes, aarch64, has!(is_aarch64_feature_detected: "aes" "neon");
}

/// GCM and GCM-SIV need both the cipher and the hash instructions.
macro_rules! forms {
    ($($(#[$target:meta])* $variant:ident = $backend:ident, $module:ident, $has:expr;)+) => {
        keys! {
            /// A reusable GCM key.
            Gcm = GcmKey, gcm_new, gcm(nonce: &[u8; 12], aad: &[u8], buffer: &mut [u8], received: Option<&[u8; 16]>) -> [u8; 16];
            $($(#[$target])* $variant = $backend, $module, $has;)+
        }
        keys! {
            /// A GCM-SIV key.
            Siv = SivKey, siv_new, siv(nonce: &[u8; 12], aad: &[u8], buffer: &mut [u8], received: Option<&[u8; 16]>) -> [u8; 16];
            $($(#[$target])* $variant = $backend, $module, $has;)+
        }

        /// A partial powers table may only be used for the message that sized it.
        pub(crate) fn gcm_once(
            key: &[u8; 32],
            nonce: &[u8; 12],
            aad: &[u8],
            buffer: &mut [u8],
            received: Option<&[u8; 16]>,
        ) -> [u8; 16] {
            $(
                $(#[$target])*
                if $has {
                    // SAFETY: the guard establishes every feature of this kernel.
                    return unsafe { $module::gcm_once(key, nonce, aad, buffer, received) };
                }
            )+
            portable::gcm(&portable::gcm_new(key), nonce, aad, buffer, received)
        }
    };
}

forms! {
    #[cfg(target_arch = "x86_64")]
    Wide = X86Vaes, x86_512,
        has!(is_x86_feature_detected: "aes" "pclmulqdq" "ssse3" "avx2" "vaes" "vpclmulqdq" "avx512f" "avx512bw" "avx512vl");
    #[cfg(target_arch = "x86_64")]
    Double = X86Vaes, x86_256,
        has!(is_x86_feature_detected: "aes" "pclmulqdq" "ssse3" "avx2" "vaes" "vpclmulqdq");
    #[cfg(target_arch = "x86_64")]
    Single = X86Aesni, x86_128,
        has!(is_x86_feature_detected: "aes" "pclmulqdq" "ssse3");
    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    Arm = Aarch64Aes, aarch64, has!(is_aarch64_feature_detected: "aes" "neon");
}

/// Shared AES expansion and block encryption. CBC uses no hash instructions.
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
macro_rules! cipher {
    ($(#[$feature:meta])*) => {
        pub(crate) struct CbcKey(Schedule);

        $(#[$feature])*
        pub(crate) fn cbc_new(key: &[u8; 32]) -> CbcKey {
            CbcKey(expand(halves(key)).0)
        }

        $(#[$feature])*
        pub(crate) fn cbc(key: &CbcKey, iv: &[u8; 16], mut blocks: &mut [[u8; 16]], decrypt: bool) {
            let schedule = &key.0;
            let mut chain = narrow::load(iv);
            if !decrypt {
                for block in blocks {
                    chain = encrypt(schedule, [narrow::xor(chain, narrow::load(block))])[0];
                    narrow::store(chain, block);
                }
                return;
            }
            // Work backwards. Each wide register can read the ciphertext one
            // block before its own input, even across the boundary of a pass.
            // The register starting at block zero takes the IV first.
            while blocks.len() >= PASS {
                let start = blocks.len() - PASS;
                let input = blocks[start..].as_flattened().as_chunks::<REGISTER>().0;
                let mut states: [Wide; LANES] = core::array::from_fn(|i| load(&input[i]));
                let mut before = spread(narrow::load(&schedule.0[14]));
                for state in &mut states {
                    *state = enter(*state, before);
                }
                for round in schedule.0[1..14].iter().rev() {
                    let after = spread(narrow::inverse_key(narrow::load(round)));
                    for state in &mut states {
                        *state = inverse(*state, before, after);
                    }
                    before = after;
                }
                let after = spread(narrow::load(&schedule.0[0]));
                for (i, state) in states.into_iter().enumerate().rev() {
                    let at = start + i * WIDTH;
                    let prior = if at == 0 {
                        let mut first = [0; REGISTER];
                        first[..16].copy_from_slice(iv);
                        first[16..].copy_from_slice(blocks[..WIDTH - 1].as_flattened());
                        load(&first)
                    } else {
                        load(&blocks[at - 1..].as_flattened().as_chunks::<REGISTER>().0[0])
                    };
                    let plain = xor(finish_inverse(state, before, after), prior);
                    store(plain, &mut blocks[at..].as_flattened_mut().as_chunks_mut::<REGISTER>().0[0]);
                }
                blocks = &mut blocks[..start];
            }
            let (full, rest) = blocks.as_chunks_mut::<8>();
            for group in full {
                chain = decrypt_short(schedule, chain, group);
            }
            let (four, rest) = rest.as_chunks_mut::<4>();
            for group in four {
                chain = decrypt_short(schedule, chain, group);
            }
            let (two, rest) = rest.as_chunks_mut::<2>();
            for group in two {
                chain = decrypt_short(schedule, chain, group);
            }
            if let Some(block) = rest.first_chunk_mut::<1>() {
                decrypt_short(schedule, chain, block);
            }
        }

        /// In the equivalent inverse cipher only the interior round keys
        /// pass through inverse `MixColumns` (FIPS 197 section 5.3.5).
        $(#[$feature])*
        #[inline]
        fn decrypt_short<const N: usize>(schedule: &Schedule, mut chain: Block, blocks: &mut [[u8; 16]; N]) -> Block {
            let mut before = narrow::load(&schedule.0[14]);
            let mut states: [Block; N] = core::array::from_fn(|i| narrow::enter(narrow::load(&blocks[i]), before));
            for round in schedule.0[1..14].iter().rev() {
                let after = narrow::inverse_key(narrow::load(round));
                for state in &mut states {
                    *state = narrow::inverse(*state, before, after);
                }
                before = after;
            }
            let after = narrow::load(&schedule.0[0]);
            for (state, block) in states.into_iter().zip(blocks) {
                let next = narrow::load(block);
                let plain = narrow::finish_inverse(state, before, after);
                narrow::store(narrow::xor(plain, chain), block);
                chain = next;
            }
            chain
        }

        /// The two blocks of a key.
        $(#[$feature])*
        #[inline]
        fn halves(key: &[u8; 32]) -> [Block; 2] {
            let halves = key.as_chunks::<16>().0;
            [narrow::load(&halves[0]), narrow::load(&halves[1])]
        }

        /// The key expansion of FIPS 197, section 5.2, on whole round keys.
        ///
        /// The last round of AES applies `SubBytes` to a block with four equal
        /// columns, which `ShiftRows` leaves alone. That is `SubWord`.
        ///
        /// The block of zeros goes through the cipher beside the expansion, each round
        /// as soon as its key is there. It gives the hash key of GCM.
        $(#[$feature])*
        #[inline]
        fn expand(key: [Block; 2]) -> (Schedule, Block) {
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

            let mut keys = [[0; 16]; 15];
            let [mut even, mut odd] = key;
            narrow::store(even, &mut keys[0]);
            narrow::store(odd, &mut keys[1]);
            let mut zero = narrow::round(narrow::enter(narrow::block(0), even), even, odd);
            for step in 0..7 {
                let constant = 0x0000_0001_0000_0001_0000_0001_0000_0001 << step;
                even = next(even, narrow::shuffle(odd, narrow::block(ROTATED)), constant);
                narrow::store(even, &mut keys[2 * step + 2]);
                if step < 6 {
                    zero = narrow::round(zero, odd, even);
                    odd = next(odd, narrow::shuffle(even, narrow::block(PLAIN)), 0);
                    narrow::store(odd, &mut keys[2 * step + 3]);
                    zero = narrow::round(zero, even, odd);
                }
            }
            let zero = narrow::last(zero, odd, even);
            (Schedule(SecretArray::from_array(keys)), zero)
        }

        $(#[$feature])*
        #[inline]
        fn encrypt<const N: usize>(schedule: &Schedule, mut states: [Block; N]) -> [Block; N] {
            let mut before = narrow::load(&schedule.0[0]);
            for state in &mut states {
                *state = narrow::enter(*state, before);
            }
            for key in &schedule.0[1..14] {
                let after = narrow::load(key);
                for state in &mut states {
                    *state = narrow::round(*state, before, after);
                }
                before = after;
            }
            let after = narrow::load(&schedule.0[14]);
            for state in &mut states {
                *state = narrow::last(*state, before, after);
            }
            states
        }

    };
}

/// Builds both modes from the instructions of a kernel, with the processor features
/// that it is given.
///
/// The module holds these items. A [`Block`] is one block in a register, and a `Wide`
/// is a register of `WIDTH` blocks. `narrow` has the items for one block, under the
/// same names.
///
/// | Item | Meaning |
/// |---|---|
/// | `block`, `every` | a block from its number, and the same in every place |
/// | `load`, `store` | blocks from bytes, and back |
/// | `first` | a block in the first place with zeros behind it |
/// | `xor`, `add` | the sum over GF(2), and of 32-bit integers |
/// | `times_x` | the product of an element and `x` |
/// | `shuffle` | the byte at each index in the same block, or zero from index 128 |
/// | `enter`, `round`, `last` | the parts of AES: before the rounds, one round, the last round |
/// | `low`, `high`, `cross` | the product of the low halves, of the high halves, and the sum of the two others |
/// | `joined` | the sum of the blocks of a register |
/// | `spread`, `gather` | a register of one block in every place, and of the given blocks |
///
/// The processors differ in the round key that an instruction adds: the one after the
/// round on x86-64, and the one before it on Arm. So each part gets the keys on both
/// sides of it and adds one, and the parts together add every key once.
///
/// # Short and long texts
///
/// A text of less than one pass, and what the passes leave of a longer one, goes through
/// registers of one block. Only the blocks that exist are encrypted, with the block that
/// masks the tag beside the last ones. On a processor with wider registers every
/// [`FIRST`] whole blocks go through those.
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
        /// The bytes of the blocks that go side by side in registers of one block.
        const PART: usize = 16 * FIRST;
        /// The bytes of one register.
        const REGISTER: usize = 16 * WIDTH;

        /// The round keys.
        struct Schedule(SecretArray<[u8; 16], 15>);

        /// The powers of a hash key that one pass takes, from the highest down to the key
        /// in the last place. A power is a repeated `dot`.
        struct Powers(SecretArray<[u8; 16], PASS>);

        /// The state of one GCM key.
        pub(crate) struct GcmKey {
            schedule: Schedule,
            powers: Powers,
        }

        /// The state of one GCM-SIV key.
        pub(crate) struct SivKey(Schedule);

        $(#[$feature])*
        #[inline]
        pub(crate) fn gcm_new(key: &[u8; 32]) -> GcmKey {
            gcm_key(key, PASS)
        }

        $(#[$feature])*
        pub(crate) fn gcm_once(
            key: &[u8; 32],
            nonce: &[u8; 12],
            aad: &[u8],
            buffer: &mut [u8],
            received: Option<&[u8; 16]>,
        ) -> [u8; 16] {
            let blocks = count(aad.len()) + count(buffer.len()) + 1;
            gcm(&gcm_key(key, blocks), nonce, aad, buffer, received)
        }

        $(#[$feature])*
        #[inline]
        fn gcm_key(key: &[u8; 32], blocks: usize) -> GcmKey {
            let (keys, hash_key) = expand(halves(key));
            // The powers need the registers. This puts the round keys into an array that
            // is cleared, before the compiler puts them where nothing clears them.
            let keys = black_box(&keys);
            let reversed = narrow::shuffle(hash_key, narrow::block(REVERSED));
            let powers = prepare(narrow::times_x(reversed), blocks);
            let schedule = Schedule(SecretArray::from_array(*keys.0));
            GcmKey { schedule, powers }
        }

        $(#[$feature])*
        #[inline]
        pub(crate) fn siv_new(key: &[u8; 32]) -> SivKey {
            SivKey(expand(halves(key)).0)
        }

        /// Encrypts the buffer, or decrypts it where a tag came with it, and gives the
        /// tag of the ciphertext.
        $(#[$feature])*
        pub(crate) fn gcm(
            key: &GcmKey,
            nonce: &[u8; 12],
            aad: &[u8],
            buffer: &mut [u8],
            received: Option<&[u8; 16]>,
        ) -> [u8; 16] {
            let work = Work {
                schedule: &key.schedule,
                powers: &key.powers,
                // The counter 1 serves the tag, and the text starts at 2.
                mask: narrow::block(modes::number(nonce) | 1 << 120),
                counter: narrow::block(modes::number(nonce) | 2 << 96),
            };
            let (hash, mask) = if received.is_some() {
                text::<false, INPUT>(&work, aad, buffer)
            } else {
                text::<false, OUTPUT>(&work, aad, buffer)
            };
            let mut tag = [0; 16];
            let hash = narrow::shuffle(hash, narrow::block(REVERSED));
            narrow::store(narrow::xor(hash, mask), &mut tag);
            tag
        }

        /// Encrypts the buffer, or decrypts it with the tag that came with it, and
        /// gives the tag of the data and the plaintext.
        $(#[$feature])*
        pub(crate) fn siv(
            key: &SivKey,
            nonce: &[u8; 12],
            aad: &[u8],
            buffer: &mut [u8],
            received: Option<&[u8; 16]>,
        ) -> [u8; 16] {
            let nonce = modes::number(nonce);
            // The keys of one nonce, RFC 8452, section 4.
            let mut counters = [narrow::block(nonce << 32); 6];
            for (place, counter) in counters.iter_mut().enumerate() {
                *counter = narrow::add(*counter, narrow::block(place as u128));
            }
            let [h0, h1, k0, k1, k2, k3] = encrypt(&key.0, counters);
            let schedule = expand([narrow::pair(k0, k1), narrow::pair(k2, k3)]).0;
            let blocks = count(aad.len()) + count(buffer.len()) + 1;
            let powers = prepare(narrow::pair(h0, h1), blocks);

            let zero = narrow::block(0);
            let top = narrow::block(modes::TOP);
            let counter = |tag: &[u8; 16]| narrow::block(u128::from_le_bytes(*tag) | modes::TOP);
            let mut work = Work { schedule: &schedule, powers: &powers, mask: zero, counter: zero };
            let hash = if let Some(received) = received {
                work.counter = counter(received);
                text::<true, OUTPUT>(&work, aad, buffer).0
            } else {
                digest(&powers, aad, buffer)
            };
            let input = narrow::xor(hash, narrow::block(nonce));
            // The highest bit of the input is zero, and that of a counter block is one.
            let input = narrow::xor(narrow::or(input, top), top);
            let sealed = encrypt(&schedule, [input])[0];
            if received.is_none() {
                // With two blocks per register, eight registers cover 256 bytes.
                // Sealing has already hashed the text, so counter mode can use
                // all eight without extending the twelve-block table of powers.
                const REGISTERS: usize = 8;
                work.counter = narrow::or(sealed, top);
                if WIDTH == 2 && buffer.len().is_multiple_of(REGISTERS * REGISTER) {
                    let step = narrow::block(ahead::<true>(REGISTERS * WIDTH));
                    for group in buffer.as_chunks_mut::<{ REGISTERS * REGISTER }>().0 {
                        let counters = consecutive::<true>(work.counter);
                        let text = crypt_pass::<true, REGISTERS>(&schedule, counters, read(group));
                        write(text, group);
                        work.counter = narrow::add(work.counter, step);
                    }
                } else {
                    text::<true, NOTHING>(&work, &[], buffer);
                }
            }
            let mut tag = [0; 16];
            narrow::store(sealed, &mut tag);
            tag
        }

        /// The number of blocks that hold so many bytes.
        #[inline]
        const fn count(bytes: usize) -> usize {
            bytes.div_ceil(16)
        }

        /// The same round keys, of which the compiler knows nothing on a processor
        /// with registers of one block.
        ///
        /// So it loads each one where a pass uses it. Known keys it loads once for all
        /// passes, and the ones without a register go to the stack, where nothing
        /// clears them. With wider registers the loads cost a long text more cycles.
        #[inline]
        fn fresh(schedule: &Schedule) -> &Schedule {
            if WIDTH == 1 { black_box(schedule) } else { schedule }
        }

        reduction! {
            $(#[$feature])*
            /// On one block.
            fn reduce(Block) = narrow::block, narrow::shuffle, narrow::low, narrow::xor;
        }
        reduction! {
            $(#[$feature])*
            /// On each block of a register.
            fn reduce_wide(Wide) = every, shuffle, low, xor;
        }

        $(#[$feature])*
        #[inline]
        fn dot(a: Block, b: Block) -> Block {
            reduce(narrow::low(a, b), narrow::cross(a, b), narrow::high(a, b))
        }

        /// The first powers of a hash key, as many as a hash of `count` blocks uses. The
        /// other places stay zero.
        $(#[$feature])*
        #[inline]
        fn prepare(key: Block, count: usize) -> Powers {
            let mut powers = [[0; 16]; PASS];
            if count <= 4 {
                narrow::store(key, &mut powers[PASS - 1]);
                if count > 1 {
                    let second = dot(key, key);
                    narrow::store(second, &mut powers[PASS - 2]);
                    if count > 2 {
                        narrow::store(dot(second, key), &mut powers[PASS - 3]);
                        narrow::store(dot(second, second), &mut powers[PASS - 4]);
                    }
                }
                return Powers(SecretArray::from_array(powers));
            }
            let second = dot(key, key);
            let (third, fourth) = (dot(second, key), dot(second, second));
            let (fifth, sixth) = (dot(fourth, key), dot(fourth, second));
            let (seventh, eighth) = (dot(fourth, third), dot(fourth, fourth));
            let first = [eighth, seventh, sixth, fifth, fourth, third, second, key];
            let mut wide = [every(0); FIRST / WIDTH];
            for (wide, blocks) in wide.iter_mut().zip(first.as_chunks().0) {
                *wide = gather(*blocks);
            }
            let (further, near) = powers.split_at_mut(PASS - FIRST);
            for (&power, place) in wide.iter().zip(registers(near)) {
                store(power, place);
            }
            if count > FIRST {
                // Each of the others is the eighth power times another.
                let eighth = spread(eighth);
                let known = &wide[(2 * FIRST - PASS) / WIDTH..];
                for (&power, place) in known.iter().zip(registers(further)) {
                    let (l, m) = (low(power, eighth), cross(power, eighth));
                    store(reduce_wide(l, m, high(power, eighth)), place);
                }
            }
            Powers(SecretArray::from_array(powers))
        }

        /// Blocks in memory as whole registers.
        #[inline]
        const fn registers(blocks: &mut [[u8; 16]]) -> &mut [[u8; REGISTER]] {
            blocks.as_flattened_mut().as_chunks_mut().0
        }

        /// The element of each block.
        $(#[$feature])*
        #[inline]
        fn elements<const SIV: bool>(blocks: Wide) -> Wide {
            if SIV { blocks } else { shuffle(blocks, every(REVERSED)) }
        }

        /// The element of one block.
        $(#[$feature])*
        #[inline]
        fn element<const SIV: bool>(block: Block) -> Block {
            if SIV { block } else { narrow::shuffle(block, narrow::block(REVERSED)) }
        }

        /// A hash that takes one block after the other.
        ///
        /// The number of blocks is known from the start, so each group of up to
        /// [`PASS`] is a sum of products that is reduced once, at its end.
        #[derive(Clone, Copy)]
        struct Sum<'a> {
            powers: &'a [[u8; 16]; PASS],
            /// The hash of the groups before this one, until its first block takes it.
            hash: Block,
            /// The products of this group.
            low: Block,
            middle: Block,
            high: Block,
            /// The blocks that are left in this group and behind it.
            left: usize,
            behind: usize,
        }

        $(#[$feature])*
        #[inline]
        fn begin(powers: &Powers, hash: Block, blocks: usize) -> Sum<'_> {
            let zero = narrow::block(0);
            let left = blocks.min(PASS);
            Sum {
                powers: &powers.0,
                hash,
                low: zero,
                middle: zero,
                high: zero,
                left,
                behind: blocks - left,
            }
        }

        /// Hashes one more element. The last one of a group leaves the whole hash.
        $(#[$feature])*
        #[inline]
        fn take(sum: &mut Sum<'_>, element: Block) {
            let zero = narrow::block(0);
            let power = narrow::load(&sum.powers[(PASS - sum.left) % PASS]);
            let part = narrow::xor(element, sum.hash);
            sum.hash = zero;
            sum.low = narrow::xor(sum.low, narrow::low(part, power));
            sum.middle = narrow::xor(sum.middle, narrow::cross(part, power));
            sum.high = narrow::xor(sum.high, narrow::high(part, power));
            finish(sum, 1);
        }

        /// Counts the blocks of new products, and reduces the sum at the end of a group.
        $(#[$feature])*
        #[inline]
        fn finish(sum: &mut Sum<'_>, blocks: usize) {
            let zero = narrow::block(0);
            sum.left -= blocks;
            if sum.left == 0 {
                sum.hash = reduce(sum.low, sum.middle, sum.high);
                (sum.low, sum.middle, sum.high) = (zero, zero, zero);
                sum.left = sum.behind.min(PASS);
                sum.behind -= sum.left;
            }
        }

        /// Hashes bytes with zeros up to a whole block.
        $(#[$feature])*
        #[inline]
        fn take_bytes<const SIV: bool>(sum: &mut Sum<'_>, data: &[u8]) {
            let (blocks, rest) = data.as_chunks::<16>();
            for block in blocks {
                take(sum, element::<SIV>(narrow::load(block)));
            }
            if !rest.is_empty() {
                take(sum, element::<SIV>(narrow::block(modes::read(rest))));
            }
        }

        /// Text in registers.
        $(#[$feature])*
        #[inline]
        fn read<const N: usize>(text: &[u8]) -> [Wide; N] {
            let mut lanes = [every(0); N];
            for (lane, part) in lanes.iter_mut().zip(text.as_chunks().0) {
                *lane = load(part);
            }
            lanes
        }

        /// The sum of the products of blocks and powers. The hash before them goes to the
        /// first block.
        $(#[$feature])*
        #[inline]
        fn products<const SIV: bool>(
            powers: &[[u8; 16]],
            hash: Block,
            text: &[Wide],
        ) -> (Block, Block, Block) {
            let mut entry = first(hash);
            let (mut l, mut m, mut h) = (every(0), every(0), every(0));
            for (&part, power) in text.iter().zip(powers.as_flattened().as_chunks().0) {
                let (part, power) = (xor(elements::<SIV>(part), entry), load(power));
                entry = every(0);
                l = xor(l, low(part, power));
                m = xor(m, cross(part, power));
                h = xor(h, high(part, power));
            }
            (joined(l), joined(m), joined(h))
        }

        /// The hash after one whole pass of text, a sum of products that is reduced once.
        $(#[$feature])*
        #[inline]
        fn absorb_pass<const SIV: bool>(
            powers: &Powers,
            hash: Block,
            text: [Wide; LANES],
        ) -> Block {
            let (l, m, h) = products::<SIV>(&*powers.0, hash, &text);
            reduce(l, m, h)
        }

        /// The hash after the whole passes of `data`, with the bytes that are left.
        $(#[$feature])*
        #[inline]
        fn absorb<'a, const SIV: bool>(
            powers: &Powers,
            mut hash: Block,
            data: &'a [u8],
        ) -> (Block, &'a [u8]) {
            let (passes, rest) = data.as_chunks::<BYTES>();
            for pass in passes {
                hash = absorb_pass::<SIV>(powers, hash, read(pass));
            }
            (hash, rest)
        }

        /// The hash of the data, the text and their lengths for GCM-SIV.
        $(#[$feature])*
        #[inline]
        fn digest(powers: &Powers, aad: &[u8], text: &[u8]) -> Block {
            let mut hash = narrow::block(0);
            let lengths = narrow::block(modes::lengths::<true>(aad.len(), text.len()));
            let (mut data, mut rest) = (aad, text);
            if aad.len().max(text.len()) >= BYTES {
                (hash, data) = absorb::<true>(powers, hash, aad);
                if text.len() >= BYTES {
                    let mut sum = begin(powers, hash, count(data.len()));
                    take_bytes::<true>(&mut sum, data);
                    data = &[];
                    (hash, rest) = absorb::<true>(powers, sum.hash, text);
                }
            }
            let mut sum = begin(powers, hash, count(data.len()) + count(rest.len()) + 1);
            take_bytes::<true>(&mut sum, data);
            take_bytes::<true>(&mut sum, rest);
            take(&mut sum, lengths);
            sum.hash
        }

        /// What counter mode works with.
        struct Work<'a> {
            schedule: &'a Schedule,
            powers: &'a Powers,
            /// A block to encrypt beside the text.
            mask: Block,
            /// The first counter block, with the counter in the order of the processor.
            counter: Block,
        }

        /// Counter mode on the buffer. Gives the hash of the data, the text and their
        /// lengths, and the mask encrypted.
        $(#[$feature])*
        #[inline]
        fn text<const SIV: bool, const HASH: u8>(
            work: &Work<'_>,
            mut aad: &[u8],
            buffer: &mut [u8],
        ) -> (Block, Block) {
            let mut hash = narrow::block(0);
            let mut counter = work.counter;
            let lengths = narrow::block(modes::lengths::<SIV>(aad.len(), buffer.len()));
            let mut rest = &mut *buffer;
            let mut ready = None;
            if aad.len().max(rest.len()) >= BYTES {
                if HASH != NOTHING {
                    (hash, aad) = absorb::<SIV>(work.powers, hash, aad);
                }
                if rest.len() >= BYTES {
                    if !aad.is_empty() {
                        let mut sum = begin(work.powers, hash, count(aad.len()));
                        take_bytes::<SIV>(&mut sum, aad);
                        (hash, aad) = (sum.hash, &[]);
                    }
                    if !SIV && rest.len().is_multiple_of(BYTES) {
                        // No rest is left that could take the mask along.
                        ready = Some(encrypt(work.schedule, [work.mask])[0]);
                    }
                    (hash, counter, rest) =
                        crypt::<SIV, HASH>(work.schedule, work.powers, hash, counter, rest);
                }
            }
            let mut sum = begin(work.powers, hash, count(aad.len()) + count(rest.len()) + 1);
            if HASH != NOTHING {
                take_bytes::<SIV>(&mut sum, aad);
            }
            // The mask goes beside the last blocks, so with registers of one block at
            // least one block stays for it.
            let whole = rest.len().saturating_sub(usize::from(WIDTH == 1)) / PART * PART;
            let (parts, rest) = rest.split_at_mut(whole);
            for part in parts.as_chunks_mut::<PART>().0 {
                if WIDTH > 1 && (HASH == NOTHING || sum.left >= FIRST) {
                    crypt_part::<SIV, HASH>(work, &mut sum, counter, part);
                } else {
                    short::<SIV, HASH, FIRST>(work, &mut sum, counter, part);
                }
                counter = narrow::add(counter, narrow::block(ahead::<SIV>(FIRST)));
            }
            let mask = match (count(rest.len()), ready) {
                (_, Some(mask)) => mask,
                (0, _) => short::<SIV, HASH, 0>(work, &mut sum, counter, rest),
                (1, _) => short::<SIV, HASH, 1>(work, &mut sum, counter, rest),
                (2, _) => short::<SIV, HASH, 2>(work, &mut sum, counter, rest),
                (3 | 4, _) => short::<SIV, HASH, 4>(work, &mut sum, counter, rest),
                (_, _) if WIDTH > 1 => middling::<SIV, HASH>(work, &mut sum, counter, rest),
                (_, _) => short::<SIV, HASH, FIRST>(work, &mut sum, counter, rest),
            };
            if HASH != NOTHING {
                take(&mut sum, lengths);
            }
            (sum.hash, mask)
        }

        /// Counter mode on at most `N` blocks of text, with the mask beside them.
        $(#[$feature])*
        #[inline]
        fn short<const SIV: bool, const HASH: u8, const N: usize>(
            work: &Work<'_>,
            sum: &mut Sum<'_>,
            counter: Block,
            text: &mut [u8],
        ) -> Block {
            let schedule = fresh(work.schedule);
            let mut before = narrow::load(&schedule.0[0]);
            let mut mask = narrow::enter(work.mask, before);
            let mut states = [before; N];
            for (place, state) in states.iter_mut().enumerate() {
                let counter = narrow::add(counter, narrow::block(ahead::<SIV>(place)));
                let ordered = if SIV {
                    counter
                } else {
                    narrow::shuffle(counter, narrow::block(LAST_REVERSED))
                };
                *state = narrow::enter(ordered, before);
            }
            for key in &schedule.0[1..14] {
                let after = narrow::load(key);
                mask = narrow::round(mask, before, after);
                for state in &mut states {
                    *state = narrow::round(*state, before, after);
                }
                before = after;
            }
            let after = narrow::load(&schedule.0[14]);
            let (blocks, rest) = text.as_chunks_mut::<16>();
            let mut states = states.into_iter();
            for (block, state) in blocks.iter_mut().zip(states.by_ref()) {
                add_stream::<SIV, HASH>(sum, narrow::last(state, before, after), block);
            }
            if let Some(state) = states.next() {
                add_rest::<SIV, HASH>(sum, narrow::last(state, before, after), rest);
            }
            narrow::last(mask, before, after)
        }

        /// The same for more than half of [`FIRST`] blocks of text on wider registers.
        $(#[$feature])*
        #[inline]
        fn middling<const SIV: bool, const HASH: u8>(
            work: &Work<'_>,
            sum: &mut Sum<'_>,
            counter: Block,
            text: &mut [u8],
        ) -> Block {
            let zeros = [every(0); FIRST / WIDTH];
            let mut stream = SecretArray::from_array([[0; 16]; FIRST]);
            let states = consecutive::<SIV>(counter);
            let new = crypt_pass::<SIV, { FIRST / WIDTH }>(work.schedule, states, zeros);
            write(new, stream.as_flattened_mut());
            let (blocks, rest) = text.as_chunks_mut::<16>();
            let mut stream = stream.iter();
            for (block, stream) in blocks.iter_mut().zip(stream.by_ref()) {
                add_stream::<SIV, HASH>(sum, narrow::load(stream), block);
            }
            if let Some(stream) = stream.next() {
                add_rest::<SIV, HASH>(sum, narrow::load(stream), rest);
            }
            encrypt(work.schedule, [work.mask])[0]
        }

        /// Adds the key stream to one block of text, and hashes it.
        $(#[$feature])*
        #[inline]
        fn add_stream<const SIV: bool, const HASH: u8>(
            sum: &mut Sum<'_>,
            stream: Block,
            block: &mut [u8; 16],
        ) {
            let old = narrow::load(block);
            let new = narrow::xor(old, stream);
            narrow::store(new, block);
            if HASH != NOTHING {
                take(sum, element::<SIV>(if HASH == INPUT { old } else { new }));
            }
        }

        /// The same for the bytes behind the last whole block, if there are any.
        $(#[$feature])*
        #[inline]
        fn add_rest<const SIV: bool, const HASH: u8>(
            sum: &mut Sum<'_>,
            stream: Block,
            rest: &mut [u8],
        ) {
            if rest.is_empty() {
                return;
            }
            let old = modes::read(rest);
            let new = modes::start(old ^ narrow::number(stream), rest.len());
            modes::write(new, rest);
            if HASH != NOTHING {
                let hashed = if HASH == INPUT { old } else { new };
                take(sum, element::<SIV>(narrow::block(hashed)));
            }
        }

        /// Counter mode on [`FIRST`] blocks in whole registers. This group of the hash
        /// has room for them.
        $(#[$feature])*
        #[inline]
        fn crypt_part<const SIV: bool, const HASH: u8>(
            work: &Work<'_>,
            sum: &mut Sum<'_>,
            counter: Block,
            part: &mut [u8; PART],
        ) {
            let old = read::<{ FIRST / WIDTH }>(part);
            let states = consecutive::<SIV>(counter);
            let new = crypt_pass::<SIV, { FIRST / WIDTH }>(work.schedule, states, old);
            write(new, part);
            if HASH != NOTHING {
                let powers = &sum.powers[PASS - sum.left..];
                let (l, m, h) =
                    products::<SIV>(powers, sum.hash, if HASH == INPUT { &old } else { &new });
                sum.hash = narrow::block(0);
                sum.low = narrow::xor(sum.low, l);
                sum.middle = narrow::xor(sum.middle, m);
                sum.high = narrow::xor(sum.high, h);
                finish(sum, FIRST);
            }
        }

        /// One pass of text with the key stream added.
        ///
        /// `counters` holds the first counter blocks with the counter in the order of
        /// the processor.
        $(#[$feature])*
        #[inline]
        fn crypt_pass<const SIV: bool, const N: usize>(
            schedule: &Schedule,
            counters: Wide,
            mut text: [Wide; N],
        ) -> [Wide; N] {
            let schedule = fresh(schedule);
            let key = |round: usize| u128::from_le_bytes(schedule.0[round]);
            let mut before = every(key(0));
            let mut states = [before; N];
            for (lane, state) in states.iter_mut().enumerate() {
                let counters = add(counters, every(ahead::<SIV>(lane * WIDTH)));
                let ordered = if SIV {
                    counters
                } else {
                    shuffle(counters, every(LAST_REVERSED))
                };
                *state = enter(ordered, before);
            }
            for number in 1..14 {
                let after = every(key(number));
                for state in &mut states {
                    *state = round(*state, before, after);
                }
                before = after;
            }
            let after = every(key(14));
            for (state, part) in states.into_iter().zip(&mut text) {
                // The sum of the text and the key goes in as the key of the round.
                *part = last(state, before, xor(after, *part));
            }
            text
        }

        /// Writes the text in registers.
        $(#[$feature])*
        #[inline]
        fn write(lanes: impl IntoIterator<Item = Wide>, text: &mut [u8]) {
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

        /// A register of counter blocks from `counter` on.
        $(#[$feature])*
        #[inline]
        fn consecutive<const SIV: bool>(counter: Block) -> Wide {
            let mut places = [0; REGISTER];
            for (place, number) in places.as_chunks_mut().0.iter_mut().enumerate() {
                *number = ahead::<SIV>(place).to_le_bytes();
            }
            add(spread(counter), load(&places))
        }

        /// Counter mode on the whole passes of the buffer. Gives the hash and the
        /// counter after them, and the bytes that are left.
        $(#[$feature])*
        #[inline]
        fn crypt<'a, const SIV: bool, const HASH: u8>(
            schedule: &Schedule,
            powers: &Powers,
            mut hash: Block,
            mut counter: Block,
            buffer: &'a mut [u8],
        ) -> (Block, Block, &'a mut [u8]) {
            let (passes, rest) = buffer.as_chunks_mut::<BYTES>();
            for pass in passes {
                if HASH == INPUT {
                    hash = absorb_pass::<SIV>(powers, hash, read(pass));
                }
                let counters = consecutive::<SIV>(counter);
                let text = crypt_pass::<SIV, LANES>(schedule, counters, read(pass));
                counter = narrow::add(counter, narrow::block(ahead::<SIV>(PASS)));
                write(text, pass);
                if HASH == OUTPUT {
                    hash = absorb_pass::<SIV>(powers, hash, text);
                }
            }
            (hash, counter, rest)
        }
    };
}

/// Declares the element `(low + middle x⁶⁴ + high x¹²⁸) x⁻¹²⁸` on a register.
///
/// Adding `w P` clears a low word `w`. With `P = 1 + x⁶⁴ q + x¹²⁸`, that adds `w q` one
/// word further up and `w` two words up. Two such steps clear the low half. The halves
/// of `low`, exchanged, stand where the first step needs them: one word further up and
/// two.
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
macro_rules! reduction {
    (
        $(#[$attribute:meta])*
        fn $name:ident($register:ty) = $every:path, $shuffle:path, $low:path, $xor:path;
    ) => {
        $(#[$attribute])*
        #[inline]
        fn $name(low: $register, middle: $register, high: $register) -> $register {
            const SWAP: u128 = 0x0706_0504_0302_0100_0f0e_0d0c_0b0a_0908;
            let (q, swap) = ($every(0xc200_0000_0000_0000), $every(SWAP));
            let middle = $xor(middle, $xor($shuffle(low, swap), $low(low, q)));
            $xor(high, $xor($shuffle(middle, swap), $low(middle, q)))
        }
    };
}

/// The powers of a hash key that are made one by one, and the most blocks that go side
/// by side in registers of one block.
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
const FIRST: usize = 8;
/// The bytes of a block in reverse order.
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
const REVERSED: u128 = 0x0001_0203_0405_0607_0809_0a0b_0c0d_0e0f;
/// The last four bytes of a block in reverse order, behind the others.
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
const LAST_REVERSED: u128 = 0x0c0d_0e0f_0b0a_0908_0706_0504_0302_0100;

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
        __m128i as Block, _mm_add_epi32, _mm_add_epi64, _mm_aesenc_si128, _mm_aesenclast_si128,
        _mm_and_si128, _mm_clmulepi64_si128, _mm_cvtsi128_si64, _mm_loadu_si128, _mm_or_si128,
        _mm_set_epi64x, _mm_shuffle_epi8, _mm_shuffle_epi32, _mm_srai_epi32, _mm_srli_epi64,
        _mm_storeu_si128, _mm_unpackhi_epi64, _mm_unpacklo_epi64, _mm_xor_si128,
    };

    instructions! {
        "aes,ssse3";
        fn block(number: u128) -> Block {
            let [low, high] = super::words(number);
            _mm_set_epi64x(high, low)
        }
        fn load(bytes: &[u8; 16]) -> Block {
            // SAFETY: the reference makes 16 bytes valid for reads, and this load
            // asks for no alignment.
            unsafe { _mm_loadu_si128(bytes.as_ptr().cast()) }
        }
        fn store(block: Block, bytes: &mut [u8; 16]) -> () {
            // SAFETY: the exclusive reference makes 16 bytes valid for writes, and
            // this store asks for no alignment.
            unsafe { _mm_storeu_si128(bytes.as_mut_ptr().cast(), block) }
        }
        fn pair(a: Block, b: Block) -> Block {
            _mm_unpacklo_epi64(a, b)
        }
        fn or(a: Block, b: Block) -> Block {
            _mm_or_si128(a, b)
        }
        fn number(block: Block) -> u128 {
            let high = _mm_cvtsi128_si64(_mm_unpackhi_epi64(block, block));
            let low = _mm_cvtsi128_si64(block);
            u128::from(high.cast_unsigned()) << 64 | u128::from(low.cast_unsigned())
        }
        fn times_x(element: Block) -> Block {
            // The bits that leave the halves: that of the low half enters the high one,
            // and that of the high half, `x¹²⁸`, is `x¹²⁷ + x¹²⁶ + x¹²¹ + 1`.
            let leaving = _mm_srli_epi64::<63>(element);
            let entering = _mm_shuffle_epi32::<0x4e>(leaving);
            let sign = _mm_srai_epi32::<31>(_mm_shuffle_epi32::<0xff>(element));
            let fold = _mm_and_si128(sign, block(0xc200_0000_0000_0000 << 64));
            let doubled = _mm_add_epi64(element, element);
            _mm_xor_si128(doubled, _mm_xor_si128(entering, fold))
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
        fn inverse_key(key: Block) -> Block { core::arch::x86_64::_mm_aesimc_si128(key) }
        fn inverse(state: Block, _before: Block, after: Block) -> Block { core::arch::x86_64::_mm_aesdec_si128(state, after) }
        fn finish_inverse(state: Block, _before: Block, after: Block) -> Block { core::arch::x86_64::_mm_aesdeclast_si128(state, after) }
    }
    instructions! {
        "pclmulqdq";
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

    use core::hint::black_box;

    use thin_rust_block::SecretArray;

    use super::x86_block as narrow;
    use super::{FIRST, LAST_REVERSED, REVERSED};
    use crate::modes::{self, INPUT, NOTHING, OUTPUT};
    use Block as Wide;
    use narrow::{
        add, block as every, cross, enter, finish_inverse, high, inverse, last, load, low, round,
        shuffle, store, xor,
    };

    const WIDTH: usize = 1;

    cipher! { #[target_feature(enable = "aes,ssse3")] }
    bulk! {
        #[target_feature(enable = "aes,pclmulqdq,ssse3")]
        lanes = 8
    }

    instructions! {
        "aes,ssse3";
        fn spread(block: Block) -> Wide {
            block
        }
        fn first(block: Block) -> Wide {
            block
        }
        fn joined(blocks: Wide) -> Block {
            blocks
        }
        fn gather(blocks: [Block; 1]) -> Wide {
            blocks[0]
        }
    }
}

/// The kernel for two blocks in a register on x86-64.
#[cfg(target_arch = "x86_64")]
mod x86_256 {
    use core::arch::x86_64::{
        __m128i as Block, __m256i as Wide, _mm_xor_si128, _mm256_add_epi32, _mm256_aesenc_epi128,
        _mm256_aesenclast_epi128, _mm256_broadcastsi128_si256, _mm256_castsi256_si128,
        _mm256_clmulepi64_epi128, _mm256_extracti128_si256, _mm256_loadu_si256, _mm256_set_m128i,
        _mm256_shuffle_epi8, _mm256_storeu_si256, _mm256_xor_si256, _mm256_zextsi128_si256,
    };

    use core::hint::black_box;

    use thin_rust_block::SecretArray;

    use super::x86_block as narrow;
    use super::{FIRST, LAST_REVERSED, REVERSED};
    use crate::modes::{self, INPUT, NOTHING, OUTPUT};

    const WIDTH: usize = 2;

    cipher! { #[target_feature(enable = "aes,ssse3,avx2,vaes")] }
    bulk! {
        #[target_feature(enable = "aes,pclmulqdq,ssse3,avx2,vaes,vpclmulqdq")]
        lanes = 6
    }

    instructions! {
        "avx2,vaes";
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
        fn spread(block: Block) -> Wide {
            _mm256_broadcastsi128_si256(block)
        }
        fn xor(a: Wide, b: Wide) -> Wide {
            _mm256_xor_si256(a, b)
        }
        fn enter(state: Wide, key: Wide) -> Wide {
            _mm256_xor_si256(state, key)
        }
        fn inverse(state: Wide, _before: Wide, after: Wide) -> Wide {
            core::arch::x86_64::_mm256_aesdec_epi128(state, after)
        }
        fn finish_inverse(state: Wide, _before: Wide, after: Wide) -> Wide {
            core::arch::x86_64::_mm256_aesdeclast_epi128(state, after)
        }
    }
    instructions! {
        "aes,pclmulqdq,ssse3,avx2,vaes,vpclmulqdq";
        fn gather(blocks: [Block; 2]) -> Wide {
            _mm256_set_m128i(blocks[1], blocks[0])
        }
        fn every(block: u128) -> Wide {
            spread(narrow::block(block))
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
        fn add(a: Wide, b: Wide) -> Wide {
            _mm256_add_epi32(a, b)
        }
        fn shuffle(blocks: Wide, indices: Wide) -> Wide {
            _mm256_shuffle_epi8(blocks, indices)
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
        _mm256_extracti128_si256, _mm256_set_m128i, _mm256_xor_si256, _mm512_add_epi32,
        _mm512_aesenc_epi128, _mm512_aesenclast_epi128, _mm512_broadcast_i32x4,
        _mm512_castsi256_si512, _mm512_castsi512_si256, _mm512_clmulepi64_epi128,
        _mm512_extracti64x4_epi64, _mm512_inserti64x4, _mm512_loadu_si512, _mm512_shuffle_epi8,
        _mm512_storeu_si512, _mm512_xor_si512, _mm512_zextsi128_si512,
    };

    use core::hint::black_box;

    use thin_rust_block::SecretArray;

    use super::x86_block as narrow;
    use super::{FIRST, LAST_REVERSED, REVERSED};
    use crate::modes::{self, INPUT, NOTHING, OUTPUT};

    const WIDTH: usize = 4;

    cipher! { #[target_feature(enable = "aes,ssse3,vaes,avx512f")] }
    bulk! {
        #[target_feature(enable = "aes,pclmulqdq,ssse3,avx2,vaes,vpclmulqdq,avx512f,avx512bw,avx512vl")]
        lanes = 4
    }

    instructions! {
        "vaes,avx512f";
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
        fn spread(block: Block) -> Wide {
            _mm512_broadcast_i32x4(block)
        }
        fn xor(a: Wide, b: Wide) -> Wide {
            _mm512_xor_si512(a, b)
        }
        fn enter(state: Wide, key: Wide) -> Wide {
            _mm512_xor_si512(state, key)
        }
        fn inverse(state: Wide, _before: Wide, after: Wide) -> Wide {
            core::arch::x86_64::_mm512_aesdec_epi128(state, after)
        }
        fn finish_inverse(state: Wide, _before: Wide, after: Wide) -> Wide {
            core::arch::x86_64::_mm512_aesdeclast_epi128(state, after)
        }
    }
    instructions! {
        "aes,pclmulqdq,ssse3,avx2,vaes,vpclmulqdq,avx512f,avx512bw,avx512vl";
        fn gather(blocks: [Block; 4]) -> Wide {
            let low = _mm256_set_m128i(blocks[1], blocks[0]);
            let high = _mm256_set_m128i(blocks[3], blocks[2]);
            _mm512_inserti64x4::<1>(_mm512_castsi256_si512(low), high)
        }
        fn every(block: u128) -> Wide {
            spread(narrow::block(block))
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
        fn add(a: Wide, b: Wide) -> Wide {
            _mm512_add_epi32(a, b)
        }
        fn shuffle(blocks: Wide, indices: Wide) -> Wide {
            _mm512_shuffle_epi8(blocks, indices)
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

    use core::hint::black_box;

    use thin_rust_block::SecretArray;

    use super::arm_block as narrow;
    use super::{FIRST, LAST_REVERSED, REVERSED};
    use crate::modes::{self, INPUT, NOTHING, OUTPUT};
    use Block as Wide;
    use narrow::{
        add, block as every, cross, enter, finish_inverse, high, inverse, last, load, low, round,
        shuffle, store, xor,
    };

    const WIDTH: usize = 1;

    cipher! { #[target_feature(enable = "aes,neon")] }
    bulk! {
        #[target_feature(enable = "aes,neon")]
        lanes = 8
    }

    instructions! {
        "aes,neon";
        fn spread(block: Block) -> Wide {
            block
        }
        fn first(block: Block) -> Wide {
            block
        }
        fn joined(blocks: Wide) -> Block {
            blocks
        }
        fn gather(blocks: [Block; 1]) -> Wide {
            blocks[0]
        }
    }
}

/// The instructions of 64-bit Arm on one block.
#[cfg(all(target_arch = "aarch64", target_endian = "little"))]
mod arm_block {
    use core::arch::aarch64::{
        uint8x16_t as Block, vaddq_u32, vaeseq_u8, vaesmcq_u8, veorq_u8, vextq_u8, vgetq_lane_p64,
        vld1q_u8, vmull_high_p64, vmull_p64, vorrq_u8, vqtbl1q_u8, vreinterpretq_p64_u8,
        vreinterpretq_p128_u8, vreinterpretq_u8_p128, vreinterpretq_u8_u32, vreinterpretq_u8_u64,
        vreinterpretq_u32_u8, vreinterpretq_u64_u8, vst1q_u8, vzip1q_u64,
    };

    instructions! {
        "aes,neon";
        fn block(number: u128) -> Block {
            vreinterpretq_u8_p128(number)
        }
        fn number(block: Block) -> u128 {
            vreinterpretq_p128_u8(block)
        }
        fn load(bytes: &[u8; 16]) -> Block {
            // SAFETY: the reference makes 16 bytes valid for reads, and this load
            // asks for no alignment.
            unsafe { vld1q_u8(bytes.as_ptr()) }
        }
        fn store(block: Block, bytes: &mut [u8; 16]) -> () {
            // SAFETY: the exclusive reference makes 16 bytes valid for writes, and
            // this store asks for no alignment.
            unsafe { vst1q_u8(bytes.as_mut_ptr(), block) }
        }
        fn pair(a: Block, b: Block) -> Block {
            vreinterpretq_u8_u64(vzip1q_u64(vreinterpretq_u64_u8(a), vreinterpretq_u64_u8(b)))
        }
        fn or(a: Block, b: Block) -> Block {
            vorrq_u8(a, b)
        }
        fn times_x(element: Block) -> Block {
            block(crate::field::ghash_key(number(element)))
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
        fn inverse_key(key: Block) -> Block { core::arch::aarch64::vaesimcq_u8(key) }
        fn inverse(state: Block, before: Block, _after: Block) -> Block {
            inverse_key(core::arch::aarch64::vaesdq_u8(state, before))
        }
        fn finish_inverse(state: Block, before: Block, after: Block) -> Block {
            veorq_u8(core::arch::aarch64::vaesdq_u8(state, before), after)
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

    use super::{Cbc, Gcm, Siv};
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
        core::array::from_fn(|_| rng.next_u64().to_le_bytes()[0])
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
                let portable = $mode::of(&key, Backend::Portable, |form| form);
                let expected = portable.as_ref().map(outcome);
                let kernels = $mode::kernels(&key);
                assert!(!kernels.is_empty(), "no kernel here: nothing is compared");
                for (place, kernel) in kernels.iter().enumerate() {
                    assert_eq!(Ok(outcome(kernel)), expected, "{place}: {len} bytes");
                }
            }
        }};
    }

    /// Independent blocks across a pass must still use the original preceding ciphertext.
    #[test]
    fn every_cbc_kernel_agrees_with_the_portable_form() {
        let mut rng = Xoshiro256::from_seed(0x6362_6321);
        let (key, iv) = (array(&mut rng), array(&mut rng));
        let base = Cbc::of(&key, Backend::Portable, |form| form).unwrap();
        let kernels = Cbc::kernels(&key);
        assert!(!kernels.is_empty(), "no CBC kernel to compare");
        for count in [0, 1, 2, 3, 4, 7, 8, 9, 12, 13, 15, 16, 17, 33] {
            let original: [[u8; 16]; 33] = core::array::from_fn(|_| array(&mut rng));
            let mut expected = original;
            base.run(&iv, &mut expected[..count], false);
            for form in &kernels {
                let mut actual = original;
                form.run(&iv, &mut actual[..count], false);
                assert_eq!(actual, expected);
                form.run(&iv, &mut actual[..count], true);
                assert_eq!(actual, original);
            }
            base.run(&iv, &mut expected[..count], true);
            assert_eq!(expected, original);
        }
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
