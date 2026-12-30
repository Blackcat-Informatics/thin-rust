// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! The candidates for the nonce of RFC 6979, section 3.2, with HMAC-SHA-256.
//!
//! The order of both curves and the digest of SHA-256 have 256 bits, so each
//! candidate is one output of HMAC.

use thin_rust_hmac::hmac;

use crate::limbs::{self, Limb, Limbs, mask};

/// The candidates that [`Candidates::choose`] derives at each call. All of them
/// are out of range with a chance below `2^−127`.
const BATCH: usize = 4;

/// `K` and `V` of the section. Both are secret, and the stack that holds them is
/// covered by the caller.
#[derive(Clone, Copy)]
pub(crate) struct Candidates {
    k: [u8; 32],
    v: [u8; 32],
}

impl Candidates {
    /// Steps b to g, for `x`, the key as `int2octets` gives it, and `h`, the
    /// digest as `bits2octets` gives it.
    pub(crate) fn new(x: &[u8; 32], h: &[u8; 32]) -> Self {
        let mut state = Self {
            k: [0; 32],
            v: [1; 32],
        };
        let mut message = [0; 97];
        message[33..65].copy_from_slice(x);
        message[65..].copy_from_slice(h);
        for separator in [0, 1] {
            message[..32].copy_from_slice(&state.v);
            message[32] = separator;
            state.k = hmac(&state.k, &message);
            state.v = hmac(&state.k, &state.v);
        }
        state
    }

    /// The first of the next [`BATCH`] candidates that lies between 1 and
    /// `order − 1`, and one, or a number out of range and zero if none does.
    ///
    /// The sequence of candidates does not depend on which of them serve, so
    /// every call derives the whole batch and chooses by mask. The state is then
    /// that of the chosen candidate, or of the last one.
    pub(crate) fn choose(&mut self, order: &Limbs) -> (Limbs, Limb) {
        let mut next = *self;
        let (mut chosen, mut found) = (limbs::ZERO, 0);
        for round in 0..BATCH {
            if round > 0 {
                next.refuse();
            }
            let candidate = limbs::from_bytes(next.take());
            let open = mask(found ^ 1);
            chosen = limbs::select(&chosen, &candidate, open);
            self.replace(&next, open);
            found |= limbs::in_range(&candidate, order);
        }
        (chosen, found)
    }

    /// Takes the state of `other` where `mask` has every bit.
    fn replace(&mut self, other: &Self, mask: Limb) {
        let mask = mask.to_le_bytes()[0];
        for (into, from) in self.k.iter_mut().zip(other.k) {
            *into ^= mask & (*into ^ from);
        }
        for (into, from) in self.v.iter_mut().zip(other.v) {
            *into ^= mask & (*into ^ from);
        }
    }

    /// Step h.2: the next candidate.
    fn take(&mut self) -> &[u8; 32] {
        self.v = hmac(&self.k, &self.v);
        &self.v
    }

    /// The end of step h.3, after a candidate that does not serve.
    pub(crate) fn refuse(&mut self) {
        let mut message = [0; 33];
        message[..32].copy_from_slice(&self.v);
        self.k = hmac(&self.k, &message);
        self.v = hmac(&self.k, &self.v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limbs::N;

    /// The steps of RFC 6979 as written: refuse until a candidate serves.
    fn first(state: &mut Candidates, order: &Limbs, rounds: usize) -> Option<Limbs> {
        for round in 0..rounds {
            if round > 0 {
                state.refuse();
            }
            let candidate = limbs::from_bytes(state.take());
            if limbs::in_range(&candidate, order) == 1 {
                return Some(candidate);
            }
        }
        None
    }

    /// Orders far below `2^256` make refusals common, which no curve does.
    #[test]
    fn the_chosen_candidate_and_state_are_those_of_the_steps_as_written() {
        let mut seen = [0_u32; BATCH + 1];
        for shift in 0..4 {
            let mut order = [Limb::MAX; N];
            order[N - 1] >>= shift;
            for seed in 0..64_u8 {
                let mut state = Candidates::new(&[seed; 32], &[shift; 32]);
                let mut plain = state;
                let (chosen, found) = state.choose(&order);
                let expected = first(&mut plain, &order, BATCH);
                assert_eq!((found == 1).then_some(chosen), expected);
                assert_eq!((state.k, state.v), (plain.k, plain.v));

                let start = Candidates::new(&[seed; 32], &[shift; 32]);
                let serves = |rounds: &usize| first(&mut start.clone(), &order, *rounds).is_some();
                seen[(1..=BATCH).find(serves).map_or(BATCH, |rounds| rounds - 1)] += 1;
            }
        }
        assert!(seen.iter().all(|&count| count > 0), "{seen:?}");
    }
}
