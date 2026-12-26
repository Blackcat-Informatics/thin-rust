// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The functions of each execution path, and the only code in the crate allowed
//! `unsafe`.
//!
//! A hardware kernel is a set of safe `#[target_feature]` functions in a module
//! of its own. The wrappers here call them, and [`kernel`] hands the wrappers
//! out only once the processor is known to have the features. Those calls are
//! unsafe code, and so are the load of a block into a 512-bit vector and the
//! rotation instruction of x86-64. A WebAssembly build has none of them.
//!
//! The other vectors are loaded and stored through integers, which the compiler
//! joins into whole loads and stores.

use crate::Blake3Backend;
use crate::portable::{self, Block, CHUNK_LEN, Words};
use crate::tree::{Hash, Mode, Node};

/// One compression: of a chaining value, the words of a block, its counter, its
/// length and its flags.
pub(crate) type Compress<Output> = fn(&Words, &[u32; 16], u64, u32, u32) -> Output;

/// The functions of one path.
pub(crate) struct Kernel {
    pub(crate) single: Single,
    /// Compressions side by side, where the path has them.
    pub(crate) lanes: Option<Lanes>,
}

/// The functions that run one compression at a time.
pub(crate) struct Single {
    /// One compression to a chaining value.
    pub(crate) compress: Compress<Words>,
    /// One compression to all of its output.
    pub(crate) output: Compress<[u32; 16]>,
    /// The chaining value of a chunk advanced over whole blocks, none of them
    /// its last: the blocks, the number of the chunk, the flags of the mode and
    /// those that the first block has beside them.
    pub(crate) absorb: fn(&mut Words, &[Block], u64, u32, u32),
}

/// The functions that run several compressions side by side.
pub(crate) struct Lanes {
    /// The number of compressions side by side.
    pub(crate) width: usize,
    /// The most bytes for which one compression after the other is faster than
    /// a group of lanes that most of the chunks leave idle.
    pub(crate) alone: usize,
    /// What the lanes cost.
    pub(crate) cost: Cost,
    /// The two chaining values below the top of the subtree over the bytes,
    /// more than one chunk and at most [`span`](Self::span). The number is that
    /// of the first chunk. With flags, the chaining value of the top itself,
    /// whose compression takes them, in the first half.
    pub(crate) tree: fn(&[u8], u64, &Mode, Option<u32>) -> [u32; 16],
    /// The digests of up to `width` messages of at most four chunks.
    pub(crate) messages: fn(&[&[u8]], &mut [Hash], &Mode),
    /// Up to `width` blocks of root output from the numbered one on.
    pub(crate) expand: fn(&Node, u64, &mut [Block]),
}

/// The measured costs of the lanes of a path. The unit is one block compressed
/// alone.
pub(crate) struct Cost {
    /// The fewest blocks of output that gain.
    pub(crate) output: usize,
    /// The units for each block of the longest message of a group, times four.
    pub(crate) block: usize,
    /// The units for a group beside its blocks, times four. They are 4 on every
    /// other target.
    #[cfg(target_arch = "x86_64")]
    pub(crate) group: usize,
    /// The units for a message that has lanes to itself.
    pub(crate) message: usize,
}

impl Cost {
    /// Those of the sixteen lanes of x86-64.
    #[cfg(target_arch = "x86_64")]
    const X86_SIXTEEN: Self = Self {
        output: 2,
        block: 7,
        group: 6,
        message: 24,
    };

    /// Those of the four and the eight lanes of x86-64.
    #[cfg(target_arch = "x86_64")]
    const X86: Self = if cfg!(target_feature = "avx512vl") {
        Self {
            output: 2,
            block: 6,
            group: 4,
            message: 28,
        }
    } else {
        Self {
            output: 2,
            block: 9,
            group: 3,
            message: 37,
        }
    };

    /// Those of 64-bit Arm.
    #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
    const ARM: Self = Self {
        output: 3,
        block: 10,
        message: 42,
    };

    /// Those of WebAssembly.
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    const SIMD128: Self = Self {
        output: 2,
        block: 9,
        message: 37,
    };
}

impl Lanes {
    /// Whether the lanes take the subtree over `bytes` bytes and gain.
    #[inline]
    pub(crate) const fn take(&self, bytes: usize) -> bool {
        bytes > self.alone && bytes <= self.span()
    }

    /// The units, times four, for a group whose longest message has so many
    /// blocks.
    #[inline]
    pub(crate) const fn group(&self, longest: usize) -> usize {
        #[cfg(target_arch = "x86_64")]
        let start = self.cost.group;
        #[cfg(not(target_arch = "x86_64"))]
        let start = 4;
        self.cost.block * longest + start
    }

    /// The bytes of the longest subtree that `tree` takes.
    #[inline]
    pub(crate) const fn span(&self) -> usize {
        GROUPS * self.width * CHUNK_LEN
    }
}

/// The vectors of chaining values that a tree holds at most.
pub(crate) const GROUPS: usize = 16;

static PORTABLE: Kernel = Kernel {
    single: portable::SINGLE,
    lanes: None,
};

/// Whether this processor has every listed feature: as the named macro of the
/// standard library detects it with the `std` feature, as the build target
/// states without it.
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
macro_rules! has {
    ($detected:ident: $($feature:tt)+) => {{
        #[cfg(feature = "std")]
        let has = $(std::arch::$detected!($feature))&&+;
        #[cfg(not(feature = "std"))]
        let has = $(cfg!(target_feature = $feature))&&+;
        has
    }};
}

/// The functions of `backend`, if this build and processor can run them.
#[inline]
pub(crate) fn kernel(backend: Blake3Backend) -> Option<&'static Kernel> {
    match backend {
        Blake3Backend::Portable => Some(&PORTABLE),
        #[cfg(target_arch = "x86_64")]
        Blake3Backend::X86Avx512 => {
            has!(is_x86_feature_detected: "avx512f" "avx2").then_some(&avx512::KERNEL)
        }
        #[cfg(target_arch = "x86_64")]
        Blake3Backend::X86Avx2 => has!(is_x86_feature_detected: "avx2").then_some(&avx2::KERNEL),
        #[cfg(target_arch = "x86_64")]
        Blake3Backend::X86Sse2 => has!(is_x86_feature_detected: "sse2").then_some(&sse2::KERNEL),
        #[cfg(all(target_arch = "aarch64", target_endian = "little"))]
        Blake3Backend::Aarch64Neon => {
            has!(is_aarch64_feature_detected: "neon").then_some(&neon::KERNEL)
        }
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        Blake3Backend::Wasm32Simd128 => Some(&SIMD128),
        // A path of another target.
        _ => None,
    }
}

/// Defines the safe entries to the lanes of one hardware kernel, and the
/// `KERNEL` that holds them beside the single compression of `$single`.
#[cfg(any(
    target_arch = "x86_64",
    all(target_arch = "aarch64", target_endian = "little")
))]
macro_rules! detected {
    ($name:ident: $($lanes:ident)::+, $($single:ident)::+, $cost:ident) => {
        mod $name {
            use super::{Block, Cost, Hash, Kernel, Lanes, Mode, Node};
            use crate::$($lanes)::+ as lanes;
            use crate::$($single)::+ as single;

            pub(super) static KERNEL: Kernel = Kernel {
                single: single::SINGLE,
                lanes: Some(Lanes {
                    width: lanes::WIDTH,
                    alone: lanes::ALONE,
                    cost: Cost::$cost,
                    tree,
                    messages,
                    expand,
                }),
            };

            fn tree(data: &[u8], counter: u64, mode: &Mode, top: Option<u32>) -> [u32; 16] {
                // SAFETY: the function needs only the processor features it is
                // compiled for. This wrapper escapes only through `KERNEL`,
                // which `super::kernel` hands out once `has!` has established
                // every feature that the module enables.
                unsafe { lanes::tree(data, counter, mode, top) }
            }

            fn messages(inputs: &[&[u8]], out: &mut [Hash], mode: &Mode) {
                // SAFETY: as in `tree`: the features are established before
                // `KERNEL` is handed out, and the function needs nothing else.
                unsafe { lanes::messages(inputs, out, mode) }
            }

            fn expand(root: &Node, number: u64, out: &mut [Block]) {
                // SAFETY: as in `tree`: the features are established before
                // `KERNEL` is handed out, and the function needs nothing else.
                unsafe { lanes::expand(root, number, out) }
            }
        }
    };
}

#[cfg(target_arch = "x86_64")]
detected!(avx512: x86::avx512, kernel::x86_single, X86_SIXTEEN);
#[cfg(target_arch = "x86_64")]
detected!(avx2: x86::avx2, kernel::x86_single, X86);
#[cfg(target_arch = "x86_64")]
detected!(sse2: x86::sse2, kernel::x86_single, X86);
#[cfg(all(target_arch = "aarch64", target_endian = "little"))]
detected!(neon: neon, portable, ARM);

/// The single compression of the x86-64 kernels: the portable one with the
/// rotation as one instruction.
///
/// The compiler cannot look into the instruction. It then keeps more of the
/// sixteen words in registers than for the same rotation in safe code, and it
/// does not join the quarter rounds into vectors.
#[cfg(target_arch = "x86_64")]
mod x86_single {
    use super::Single;
    use crate::portable::{Rotate, single};

    pub(crate) const SINGLE: Single = single::<Ror>();

    enum Ror {}

    impl Rotate for Ror {
        #[inline]
        fn right<const N: u32>(mut value: u32) -> u32 {
            // SAFETY: `ror` is part of every x86-64 processor. It reads and
            // writes the one register given and the flags, which the compiler
            // takes as changed. It touches neither memory nor the stack.
            unsafe {
                core::arch::asm!(
                    "ror {value:e}, {count}",
                    value = inout(reg) value,
                    count = const N,
                    options(pure, nomem, nostack),
                );
            }
            value
        }
    }
}

#[cfg(any(
    all(target_arch = "aarch64", target_endian = "little"),
    all(target_arch = "wasm32", target_feature = "simd128")
))]
pub(crate) use portable::SINGLE as REGISTERS;
/// The single compression on the general registers for the code that also uses
/// lanes.
#[cfg(target_arch = "x86_64")]
pub(crate) use x86_single::SINGLE as REGISTERS;

/// WebAssembly states its features in the build, so these calls are safe.
#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
static SIMD128: Kernel = Kernel {
    single: portable::SINGLE,
    lanes: Some(Lanes {
        width: crate::simd128::WIDTH,
        alone: crate::simd128::ALONE,
        cost: Cost::SIMD128,
        tree: crate::simd128::tree,
        messages: crate::simd128::messages,
        expand: crate::simd128::expand,
    }),
};

/// A block as a 512-bit vector.
///
/// Built from eight integers in safe code, the same load leaves the compiler
/// short of registers in the rounds that follow.
#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "avx512f")]
pub(crate) fn load_512(block: &Block) -> core::arch::x86_64::__m512i {
    // SAFETY: the load reads 64 bytes at any address, and the reference is to
    // 64 readable bytes.
    unsafe { core::arch::x86_64::_mm512_loadu_si512(block.as_ptr().cast()) }
}
