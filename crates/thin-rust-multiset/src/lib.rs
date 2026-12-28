// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Digests of multisets of 256-bit member digests. Repeated members count, and
//! the order in which members arrive does not.
//!
//! | Question | Items |
//! |---|---|
//! | Do two stores that change all the time hold the same rows, barring an attack? | [`Multiset256`], with [`Multiset256::accounting_preimage_with`] |
//! | What is the identity of this multiset, also against an attack? | [`sorted_preimage_with`] |
//! | Check sort order on a stream or before writing | [`try_sorted_preimage_with`], [`try_sorted_slice_with`] |
//!
//! ```
//! use thin_rust_multiset::Multiset256;
//!
//! // In use, a member is the digest of one row.
//! let (red, blue) = ([0x11; 32], [0x22; 32]);
//!
//! let mut left = Multiset256::default();
//! for member in [red, blue, red] {
//!     left.insert(member)?;
//! }
//! let mut right = Multiset256::default();
//! for member in [blue, red, red] {
//!     right.insert(member)?;
//! }
//! assert_eq!(left, right);
//!
//! right.remove(red)?;
//! assert_ne!(left, right);
//! assert_eq!(right.population(), 2);
//! # Ok::<(), thin_rust_multiset::MultisetError>(())
//! ```
//!
//! # The two values
//!
//! [`Multiset256`] adds the members as integers modulo 2^256 and counts them
//! in 128 bits. A member joins or leaves in constant time and nothing is
//! stored for it. [`sorted_preimage_with`] reads every member in ascending
//! order each time.
//!
//! Both give the bytes to hash and not the hash. The digest function is a
//! parameter: a closure takes the bytes in order, and any digest with an
//! `update` method fits. The crate depends on none, so a caller that compares
//! sums takes no hash along, and stored values keep the function that made
//! them. The domain is an argument too, because its name belongs to the format
//! of the caller.
//!
//! # The bytes
//!
//! `frame(domain)` is the frame of `thin-rust-frame`: the length of the domain
//! as eight little-endian bytes, then the domain.
//!
//! ```text
//! accounting preimage = frame(domain) || u128_le(population) || sum
//! sorted preimage     = frame(domain) || member_1 || … || member_n || u128_le(n)
//! ```
//!
//! The population and `n` are 16 bytes, the least significant first. A member
//! is 32 bytes and is read as an integer with its least significant byte
//! first. The sum is 32 bytes in the same order. The members of the sorted
//! preimage ascend as arrays of bytes, the first byte deciding first. The
//! bytes are the same on every target and frozen, because stored values depend
//! on them.
//!
//! # Collisions
//!
//! **Of the sorted preimage.** For one domain, two different multisets have
//! different preimages. The frame ends at the same place in both, and the
//! length of the rest gives `n`. An equal rest gives equal sorted sequences,
//! which are equal multisets. Two domains differ within their frames.
//! Two multisets therefore have one digest only where the digest function
//! itself collides. The argument asks nothing of the members.
//!
//! **Of the sum, by chance.** Take two different multisets, and members that
//! are independent and uniform, as the digests of different rows are taken to
//! be. The sums are equal where the sum of `c · d` over the different members
//! `d` is zero modulo 2^256, with `c` the difference between the two counts of
//! `d`. Some `c` is not zero, and it is below 2^128, so 2^128 does not divide
//! it. Whatever the other members are, the equation then has at most 2^127
//! solutions among the 2^256 values of that `d`. The chance is at most
//! 2^-129, and 2^-256 where some `c` is odd.
//!
//! **Of the sum, on purpose.** A party that chooses the members makes two
//! multisets with one sum and one population at will. A party that chooses
//! only the rows needs far less work than for a collision of the digest,
//! because many sums can be combined, as in the generalized birthday problem.
//! The sum is a check against drift and lost updates. It is no identity, no
//! proof of membership and no authentication, and hashing its preimage does
//! not change that.
//!
//! **Between the two preimages.** Under one domain, the sorted preimage of one
//! member has the length of an accounting preimage and can be equal to one.
//! Use a separate domain for each construction.
//!
//! # Targets
//!
//! The crate links `core` only and has no feature. Every target runs the same
//! code, nothing allocates and no environment variable is read. It depends on
//! `thin-rust-frame` for the framed domain and on `thin-rust-error`, through
//! which a caller reads the fields of a refusal.

#![forbid(unsafe_code)]
#![no_std]

mod error;

pub use error::{MultisetError, SortedError};

use core::borrow::Borrow;
use thin_rust_frame::{Domain, frame_le_len, try_frame_le_with};

/// The sum of 256-bit member digests modulo 2^256 and their exact number.
///
/// Two values are equal where sum and population are. The
/// section on collisions of the crate states what that proves: enough
/// against chance and nothing against a party that chooses the members.
///
/// Only the population can overflow, because the sum wraps by definition. No
/// operation allocates. A slice update takes time proportional to its length.
/// A scalar update takes constant time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Multiset256 {
    sum: [u8; 32],
    population: u128,
}

impl Multiset256 {
    /// The value with this sum and population, as a stored encoding holds
    /// them. Every pair is accepted: a reader checks both against the source
    /// that they describe.
    #[must_use]
    pub const fn from_parts(sum: [u8; 32], population: u128) -> Self {
        Self { sum, population }
    }

    /// The exact number of members, repeated ones included.
    #[must_use]
    pub const fn population(&self) -> u128 {
        self.population
    }

    /// The sum modulo 2^256, the least significant byte first.
    #[must_use]
    pub const fn sum(&self) -> &[u8; 32] {
        &self.sum
    }

    /// Adds one member. A member that is already there counts once more.
    ///
    /// # Errors
    ///
    /// [`MultisetError::Overflow`] where the population is `u128::MAX`. The
    /// value is then unchanged.
    #[inline]
    pub fn insert(&mut self, member: [u8; 32]) -> Result<(), MultisetError> {
        self.combine(Self::from_parts(member, 1))
    }

    /// Takes one member out. The caller knows that it is there: the sum cannot
    /// tell, and the removal of any other value succeeds and leaves a sum that
    /// describes no such multiset.
    ///
    /// # Errors
    ///
    /// [`MultisetError::Underflow`] where the population is zero. The value is
    /// then unchanged.
    #[inline]
    pub fn remove(&mut self, member: [u8; 32]) -> Result<(), MultisetError> {
        self.subtract(Self::from_parts(member, 1))
    }

    /// Add every member in order, counting each duplicate. An empty
    /// slice leaves the value unchanged.
    ///
    /// # Errors
    /// Returns [`MultisetError::Overflow`] before changing the value if
    /// the entire slice would exceed `u128::MAX`. `added` counts the slice.
    #[inline]
    pub fn insert_slice(&mut self, members: &[[u8; 32]]) -> Result<(), MultisetError> {
        self.add(members, members.len() as u128)
    }

    /// Remove each member, including duplicates. The caller must know
    /// that each occurrence is present. The sum cannot prove membership.
    /// An empty slice leaves the value unchanged.
    ///
    /// # Errors
    /// Returns [`MultisetError::Underflow`] before changing the value if
    /// the slice exceeds the population. `removed` counts the entire slice.
    #[inline]
    pub fn remove_slice(&mut self, members: &[[u8; 32]]) -> Result<(), MultisetError> {
        self.take(members, members.len() as u128)
    }

    /// Adds all members of `other`, without a visit to any of them.
    ///
    /// ```
    /// use thin_rust_multiset::Multiset256;
    ///
    /// let mut whole = Multiset256::default();
    /// let mut parts = [Multiset256::default(); 2];
    /// for (at, member) in [[1; 32], [2; 32], [3; 32]].into_iter().enumerate() {
    ///     whole.insert(member)?;
    ///     parts[at % 2].insert(member)?;
    /// }
    /// let [mut left, right] = parts;
    /// left.combine(right)?;
    /// assert_eq!(left, whole);
    /// # Ok::<(), thin_rust_multiset::MultisetError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`MultisetError::Overflow`] where the two populations exceed
    /// `u128::MAX`. The value is then unchanged.
    #[inline]
    pub fn combine(&mut self, other: Self) -> Result<(), MultisetError> {
        self.add(core::slice::from_ref(&other.sum), other.population)
    }

    #[inline]
    fn add(&mut self, members: &[[u8; 32]], added: u128) -> Result<(), MultisetError> {
        let population = self
            .population
            .checked_add(added)
            .ok_or(MultisetError::Overflow {
                before: self.population,
                added,
            })?;
        self.update_sum(members, u64::carrying_add);
        self.population = population;
        Ok(())
    }

    /// Takes all members of `other` out. The caller knows that they are there,
    /// as for [`remove`](Self::remove).
    ///
    /// # Errors
    ///
    /// [`MultisetError::Underflow`] where `other` has the greater population.
    /// The value is then unchanged.
    #[inline]
    pub fn subtract(&mut self, other: Self) -> Result<(), MultisetError> {
        self.take(core::slice::from_ref(&other.sum), other.population)
    }

    #[inline]
    fn take(&mut self, members: &[[u8; 32]], removed: u128) -> Result<(), MultisetError> {
        let population = self
            .population
            .checked_sub(removed)
            .ok_or(MultisetError::Underflow {
                before: self.population,
                removed,
            })?;
        self.update_sum(members, u64::borrowing_sub);
        self.population = population;
        Ok(())
    }

    /// Runs the carry or the borrow from the least significant limb upward.
    /// The last one leaves the sum, which is taken modulo 2^256.
    #[inline]
    fn update_sum(&mut self, members: &[[u8; 32]], op: impl Fn(u64, u64, bool) -> (u64, bool)) {
        let (words, _) = self.sum.as_chunks_mut::<8>();
        let mut limbs: [u64; 4] = core::array::from_fn(|i| u64::from_le_bytes(words[i]));
        for member in members {
            let mut carry = false;
            for (lhs, rhs) in limbs.iter_mut().zip(member.as_chunks::<8>().0) {
                (*lhs, carry) = op(*lhs, u64::from_le_bytes(*rhs), carry);
            }
        }
        for (dst, limb) in words.iter_mut().zip(limbs) {
            *dst = limb.to_le_bytes();
        }
    }

    /// Hands `append` the preimage of the accounting check: the framed domain,
    /// the population in 16 bytes and the sum in 32, both with the least
    /// significant byte first.
    ///
    /// Its digest is one value for a log or a header to compare. It is no
    /// identity of the multiset, as the section on collisions of the crate
    /// states: [`sorted_preimage_with`] gives one.
    ///
    /// ```
    /// use thin_rust_frame::Domain;
    /// use thin_rust_multiset::Multiset256;
    ///
    /// const ROWS: Domain = Domain::new(b"example/rows/v1");
    ///
    /// let mut set = Multiset256::default();
    /// set.insert([7; 32])?;
    /// let mut preimage = Vec::new();
    /// set.accounting_preimage_with(ROWS, &mut |part| preimage.extend_from_slice(part));
    /// assert_eq!(preimage[..8], *b"\x0f\0\0\0\0\0\0\0");
    /// assert_eq!(preimage[8..23], *b"example/rows/v1");
    /// assert_eq!(preimage[23..39], 1_u128.to_le_bytes());
    /// assert_eq!(preimage[39..], [7; 32]);
    /// # Ok::<(), thin_rust_multiset::MultisetError>(())
    /// ```
    #[inline]
    pub fn accounting_preimage_with(&self, domain: Domain, append: &mut impl FnMut(&[u8])) {
        let Ok(()) = self.try_accounting_preimage_with(domain, |part| {
            append(part);
            Ok::<_, core::convert::Infallible>(())
        });
    }

    /// Emit the same bytes as [`Self::accounting_preimage_with`].
    ///
    /// # Errors
    /// Return the first sink error without sending further parts. The sink
    /// retains any prefix it accepted. The multiset is unchanged.
    #[inline]
    pub fn try_accounting_preimage_with<E>(
        &self,
        domain: Domain,
        mut append: impl FnMut(&[u8]) -> Result<(), E>,
    ) -> Result<(), E> {
        try_frame_le_with(domain.as_bytes(), &mut append)?;
        // One part of 48 bytes costs a digest less than two short ones.
        let mut value = [0; 48];
        value[..16].copy_from_slice(&self.population.to_le_bytes());
        value[16..].copy_from_slice(&self.sum);
        append(&value)
    }
}

/// Byte count for [`Multiset256::accounting_preimage_with`], or `None` on overflow.
#[must_use]
pub fn accounting_preimage_len(domain: Domain) -> Option<usize> {
    frame_le_len(domain.len())?.checked_add(48)
}

/// Byte count for [`sorted_preimage_with`], including repeated members,
/// or `None` if the result exceeds `usize`.
#[must_use]
pub fn sorted_preimage_len(domain: Domain, count: usize) -> Option<usize> {
    frame_le_len(domain.len())?
        .checked_add(count.checked_mul(32)?)?
        .checked_add(16)
}

/// Hands `append` the preimage of the identity of a multiset: the framed
/// domain, every member in ascending order, and the number of members in 16
/// bytes with the least significant first.
///
/// The caller gives the members sorted, repeated ones as often as they occur.
/// Two different multisets have one digest only where the digest function
/// collides, as the section on collisions of the crate shows.
///
/// ```
/// use thin_rust_frame::Domain;
/// use thin_rust_multiset::sorted_preimage_with;
///
/// const ROWS: Domain = Domain::new(b"example/rows/v1");
///
/// let preimage = |mut members: Vec<[u8; 32]>| {
///     members.sort_unstable();
///     let mut bytes = Vec::new();
///     sorted_preimage_with(ROWS, members, &mut |part| bytes.extend_from_slice(part));
///     bytes
/// };
/// let (red, blue) = ([0x11; 32], [0x22; 32]);
/// assert_eq!(preimage(vec![red, blue]), preimage(vec![blue, red]));
/// assert_ne!(preimage(vec![red, blue]), preimage(vec![red, blue, red]));
/// ```
///
/// # Panics
///
/// Where `members` does not ascend, in a build with debug assertions only. A
/// build without them writes the members in the order given, and the result
/// identifies that sequence.
#[inline]
pub fn sorted_preimage_with(
    domain: Domain,
    members: impl IntoIterator<Item = [u8; 32]>,
    append: &mut impl FnMut(&[u8]),
) {
    let result = write_sorted(domain, members, cfg!(debug_assertions), |part| {
        append(part);
        Ok::<_, core::convert::Infallible>(())
    });
    assert!(
        result.is_ok(),
        "the members must be in ascending order and fit the population"
    );
}

/// Write the same bytes as [`sorted_preimage_with`] from borrowed members.
/// Check lexicographic order in every build. Equal neighbors are valid.
///
/// # Errors
/// Returns [`SortedError::Descending`] at the first member below its
/// predecessor or [`SortedError::Overflow`] when the count exceeds
/// `u128::MAX`. The framed domain and preceding members may already have
/// reached the sink. Neither the offending member nor the final count is
/// written on those errors. The first sink error returns [`SortedError::Sink`]
/// immediately. The sink may retain any bytes it accepted.
pub fn try_sorted_preimage_with<'a, E>(
    domain: Domain,
    members: impl IntoIterator<Item = &'a [u8; 32]>,
    append: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<(), SortedError<E>> {
    write_sorted(domain, members, true, append)
}

/// Check the entire slice before sending any bytes to the sink. Equal
/// neighbors are valid. The encoding is that of [`sorted_preimage_with`].
///
/// # Errors
/// [`SortedError::Descending`] gives the first descending index and leaves
/// the sink untouched. [`SortedError::Sink`] returns the first sink error
/// and may leave a prefix in the sink.
pub fn try_sorted_slice_with<E>(
    domain: Domain,
    members: &[[u8; 32]],
    append: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<(), SortedError<E>> {
    if let Some(at) = members.windows(2).position(|pair| pair[0] > pair[1]) {
        return Err(SortedError::Descending {
            index: at as u128 + 1,
        });
    }
    write_sorted(domain, members, false, append)
}

#[inline]
fn write_sorted<M: Borrow<[u8; 32]>, E>(
    domain: Domain,
    members: impl IntoIterator<Item = M>,
    check_order: bool,
    mut append: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<(), SortedError<E>> {
    try_frame_le_with(domain.as_bytes(), &mut append).map_err(SortedError::Sink)?;
    let mut population = 0_u128;
    let mut previous: Option<M> = None;
    for member in members {
        if check_order
            && previous
                .as_ref()
                .is_some_and(|before| before.borrow() > member.borrow())
        {
            return Err(SortedError::Descending { index: population });
        }
        if check_order && population == u128::MAX {
            return Err(SortedError::Overflow);
        }
        append(member.borrow()).map_err(SortedError::Sink)?;
        population += 1;
        previous = Some(member);
    }
    append(&population.to_le_bytes()).map_err(SortedError::Sink)
}

/// Compiles the examples of the README as documentation tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeExamples;
