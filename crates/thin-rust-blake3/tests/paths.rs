// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Every path against the portable one, streaming against one-shot, a batch
//! against single messages, and the tree in pieces against the whole. The
//! repository also holds the portable path to the official vectors.

#![forbid(unsafe_code)]
#![expect(
    clippy::expect_used,
    reason = "a helper of a test fails the test, as the test itself would"
)]

use thin_rust_blake3::{
    BatchError, Blake3Backend, DeriveKeyContext, Hash, Hasher, Join, MAX_BATCH_MESSAGE,
    RecordHasher, Streaming, UpdateError, derive_key, hash, hash_batch, hash_with_join, hash_xof,
    keyed_hash, keyed_hash_batch, left_subtree_len, merge_subtrees_non_root, merge_subtrees_root,
    subtree_chaining_value,
};

const CHUNK: usize = 1024;
const KEY: [u8; 32] = *b"0123456789abcdef0123456789abcdef";
const CONTEXT: &str = "thin-rust-blake3 2026-01-01 path tests";

/// `len` bytes without a short period.
fn message(len: usize) -> Vec<u8> {
    let mut bytes = vec![0; len];
    // A linear congruence, of which the top byte of each value is taken.
    let mut value = 1_u32;
    for byte in &mut bytes {
        value = value.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *byte = value.to_be_bytes()[0];
    }
    bytes
}

fn portable(data: &[u8]) -> Hash {
    Blake3Backend::Portable
        .hash(data)
        .expect("always available")
}

/// Every length class: each length through the first blocks, the ends of
/// blocks and chunks around every number of chunks that a kernel treats in its
/// own way, and the longest subtree of each kernel.
fn lengths() -> Vec<usize> {
    let mut lengths: Vec<usize> = (0..=200).collect();
    for chunks in 1..=34 {
        let end = chunks * CHUNK;
        lengths.extend([end - 65, end - 64, end - 63, end - 1, end, end + 1]);
        lengths.extend([end + 63, end + 64, end + 65, end + 500]);
    }
    for chunks in [48, 63, 64, 65, 127, 128, 129, 200, 256, 257, 300] {
        lengths.extend([chunks * CHUNK - 1, chunks * CHUNK, chunks * CHUNK + 1]);
    }
    lengths
}

#[test]
fn every_path_gives_the_portable_digest_at_every_length_class() {
    let data = message(302 * CHUNK);
    for len in lengths() {
        // Every start modulo 64 occurs.
        let input = &data[len % 67..][..len];
        let expected = portable(input);
        for path in Blake3Backend::all_available() {
            assert_eq!(path.hash(input), Some(expected), "{len} on {}", path.name());
        }
        assert_eq!(hash(input), expected);
    }
}

#[test]
fn every_path_gives_the_portable_digest_under_a_key_and_a_context() {
    let data = message(302 * CHUNK);
    for len in lengths().into_iter().step_by(3) {
        let input = &data[..len];
        let modes = |path: Blake3Backend| {
            let mut keyed: Hasher = path.keyed_streaming(&KEY).expect("available");
            let mut derived: Hasher = path.derive_key_streaming(CONTEXT).expect("available");
            let keyed = keyed.update(input).finalize();
            (keyed, derived.update(input).finalize())
        };
        let (keyed, derived) = modes(Blake3Backend::Portable);
        for path in Blake3Backend::all_available() {
            assert_eq!(modes(path), (keyed, derived), "{len} on {}", path.name());
        }
        assert_eq!(keyed_hash(&KEY, input), keyed);
        assert_eq!(derive_key(CONTEXT, input), *derived.as_bytes());
    }
}

fn split_as<const BUFFER: usize>(path: Blake3Backend, data: &[u8], sizes: &[usize]) -> Hash {
    let mut hasher: Streaming<BUFFER> = path.streaming().expect("available");
    let mut rest = data;
    for size in sizes.iter().cycle() {
        let (part, later) = rest.split_at(rest.len().min(*size));
        hasher.update(part);
        rest = later;
        if rest.is_empty() {
            break;
        }
    }
    hasher.finalize()
}

#[test]
fn every_split_gives_the_one_shot_digest() {
    let data = message(150_000);
    let splits: &[&[usize]] = &[
        &[63],
        &[1, 64, 1023],
        &[1024],
        &[1025, 0, 7],
        &[4096, 1],
        &[16_383, 1, 1],
        &[16_384],
        &[16_385, 40_000],
        &[65_536, 1024],
        &[100_000],
    ];
    for path in Blake3Backend::all_available() {
        for len in [
            0, 1, 1024, 1025, 2048, 5000, 16_384, 16_385, 49_152, 150_000,
        ] {
            let input = &data[..len];
            let expected = portable(input);
            for sizes in splits {
                let at = format!("{len} in {sizes:?} on {}", path.name());
                assert_eq!(split_as::<1024>(path, input, sizes), expected, "{at}");
                assert_eq!(split_as::<16384>(path, input, sizes), expected, "{at}");
            }
        }
        // Each split in two around the ends of the first chunks.
        for split in (0..=4 * CHUNK).step_by(61) {
            let input = &data[..=4 * CHUNK];
            let sizes = [split, input.len()];
            assert_eq!(split_as::<1024>(path, input, &sizes), portable(input));
        }
    }
}

#[test]
fn a_digest_a_clone_and_a_reset_keep_the_message_apart() {
    let data = message(40_000);
    let mut hasher = RecordHasher::new();
    for end in [0, 700, 1024, 2048, 2049, 8192, 40_000] {
        let mut fork = hasher.clone();
        hasher.reset();
        hasher.update(&data[..end]);
        assert_eq!(hasher.finalize(), portable(&data[..end]));
        assert_eq!(hasher.finalize(), portable(&data[..end]));
        fork.reset();
        assert_eq!(fork.update(b"abc").finalize(), portable(b"abc"));
    }
    // A digest of every prefix leaves the state as it was.
    let mut growing = Hasher::new();
    for (at, part) in data.chunks(1024).enumerate() {
        growing.update(part);
        let end = data.len().min((at + 1) * 1024);
        assert_eq!(growing.finalize(), portable(&data[..end]));
    }
    let mut keyed = Hasher::new_keyed(&KEY);
    keyed.update(b"discarded").reset();
    assert_eq!(keyed.update(b"kept").finalize(), keyed_hash(&KEY, b"kept"));
}

#[cfg(feature = "std")]
#[test]
fn a_hasher_is_a_writer() {
    use std::io::Write as _;

    let mut hasher = Hasher::new();
    hasher.write_all(b"ab").expect("a hasher takes every byte");
    hasher.flush().expect("nothing to flush");
    hasher.write_all(b"c").expect("a hasher takes every byte");
    assert_eq!(hasher.finalize(), portable(b"abc"));
}

/// Output at every position and of every length around the blocks and the
/// lanes, on every path, against the portable path read block by block.
#[test]
fn output_does_not_depend_on_how_it_is_read() {
    let data = message(3000);
    let mut whole = vec![0; 40 * 64];
    let reader = |path: Blake3Backend| {
        let mut hasher: RecordHasher = path.streaming().expect("available");
        hasher.update(&data).finalize_xof()
    };
    let mut portable = reader(Blake3Backend::Portable);
    whole.chunks_mut(64).for_each(|block| portable.fill(block));
    for path in Blake3Backend::all_available() {
        let mut reader = reader(path);
        for start in [0, 1, 63, 64, 65, 128, 200] {
            for len in (0..=140).chain((190..1200).step_by(63)).chain([2300]) {
                let mut out = vec![0; len];
                reader.set_position(start as u64);
                reader.fill(&mut out);
                assert_eq!(
                    out,
                    whole[start..start + len],
                    "{start} {len} {}",
                    path.name()
                );
                assert_eq!(reader.position(), (start + len) as u64);
            }
        }
        // The counter of a block passes 32 bits.
        let far = (1_u64 << 38) - 64 * 5 - 9;
        let mut once = vec![0; 64 * 20];
        reader.set_position(far);
        reader.fill(&mut once);
        let mut parts = vec![0; once.len()];
        portable.set_position(far);
        parts.chunks_mut(50).for_each(|part| portable.fill(part));
        assert_eq!(once, parts, "{}", path.name());
    }
    let mut out = [0; 200];
    hash_xof(&data, &mut out);
    assert_eq!(out, whole[..200]);
}

/// Cached output spans partial blocks, a run long enough to use the lanes
/// and a final partial block. A clone must keep its own position and bytes.
#[test]
fn buffered_output_tracks_keyed_bytes_across_seeks_and_clones() {
    let mut hasher = RecordHasher::new_keyed(&KEY);
    hasher.update(b"record");
    let mut expected = [0; 1200];
    hasher.finalize_xof().fill(&mut expected);
    let mut reader = hasher.finalize_xof().buffered();
    let mut first = [0; 64];
    for byte in &mut first {
        reader.fill(core::slice::from_mut(byte));
    }
    assert_eq!(first, expected[..64]);
    reader.set_position(62);
    reader.fill(&mut []);
    let mut fork = reader.clone();
    let mut across = [0; 1100];
    reader.fill(&mut across);
    assert_eq!(across, expected[62..1162]);
    assert_eq!(reader.position(), 1162);
    let mut pair = [0; 2];
    fork.fill(&mut pair);
    assert_eq!(pair, expected[62..64]);
    fork.set_position(0);
    fork.fill(&mut first);
    assert_eq!(first, expected[..64]);
    assert_eq!(
        format!("{fork:?}"),
        "BufferedOutputReader { position: 64, .. }"
    );
}

/// Key material may arrive across several chunks after its context is gone.
#[test]
fn prepared_context_streams_outlive_the_context_and_reset_under_the_same_key() {
    let data = message(2500);
    let mut stream: RecordHasher = DeriveKeyContext::new(CONTEXT).streaming();
    for part in data.chunks(333) {
        stream.update(part);
    }
    assert_eq!(*stream.finalize().as_bytes(), derive_key(CONTEXT, &data));
    stream.reset();
    assert_eq!(*stream.finalize().as_bytes(), derive_key(CONTEXT, &[]));
}

#[cfg(feature = "std")]
#[test]
fn output_ends_after_its_last_byte() {
    use std::io::Read as _;

    let mut reader = Hasher::new().finalize_xof();
    reader.set_position(u64::MAX - 100);
    let mut out = [0; 200];
    assert_eq!(reader.read(&mut out).expect("reading cannot fail"), 100);
    assert_eq!(reader.position(), u64::MAX);
    assert_eq!(reader.read(&mut out).expect("reading cannot fail"), 0);
    reader.fill(&mut []);
    let mut cached = reader.buffered();
    cached.set_position(u64::MAX - 63);
    let mut tail = [0; 64];
    cached.fill(&mut tail[..1]);
    assert_eq!(cached.read(&mut tail[1..]).expect("the rest"), 62);
    assert_eq!(tail[..63], out[37..100]);
    assert_eq!(cached.read(&mut tail).expect("end"), 0);
    assert_eq!(cached.position(), u64::MAX);
    cached.fill(&mut []);
}

/// Check the entire request before copying even the bytes already saved.
#[test]
fn a_buffered_fill_past_the_end_changes_nothing() {
    let mut reader = RecordHasher::new().finalize_xof().buffered();
    reader.set_position(u64::MAX - 65);
    reader.fill(&mut [0; 1]);
    let mut out = [0x7a; 65];
    let refused = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| reader.fill(&mut out)));
    assert!(refused.is_err());
    assert_eq!(reader.position(), u64::MAX - 64);
    assert_eq!(out, [0x7a; 65]);
}

#[test]
#[should_panic(expected = "the output of BLAKE3 ends")]
fn a_fill_past_the_end_of_the_output_panics() {
    let mut reader = Hasher::new().finalize_xof();
    reader.set_position(u64::MAX - 1);
    reader.fill(&mut [0; 2]);
}

/// Messages of every length up to four chunks in turn, so that lanes of all
/// numbers of blocks and chunks share a group, in batches of every size that
/// fills or leaves a group of any path.
#[test]
fn a_batch_gives_the_digest_of_each_message_in_order() {
    let data = message(MAX_BATCH_MESSAGE + 64);
    let count = 600;
    let inputs: Vec<&[u8]> = (0..count)
        .map(|at| &data[at % 61..][..at * 787 % (MAX_BATCH_MESSAGE + 1)])
        .chain([&data[..MAX_BATCH_MESSAGE], &data[..0], &data[..1024]])
        .collect();
    let context = DeriveKeyContext::new(CONTEXT);
    let expected: Vec<_> = inputs.iter().map(|input| portable(input)).collect();
    let keyed: Vec<_> = inputs.iter().map(|input| keyed_hash(&KEY, input)).collect();
    let mut derived = vec![Hash::ZERO; inputs.len()];
    context.derive_batch(&inputs, &mut derived).expect("fits");
    for (digest, input) in derived.iter().zip(&inputs) {
        assert_eq!(*digest.as_bytes(), derive_key(CONTEXT, input));
    }
    for size in [1, 2, 3, 4, 5, 8, 9, 15, 16, 17, 40] {
        let mut out = vec![Hash::ZERO; size];
        for (at, group) in inputs.chunks(size).enumerate() {
            let out = &mut out[..group.len()];
            let range = at * size..at * size + group.len();
            assert_eq!(hash_batch(group, out), Ok(()));
            assert_eq!(out, &expected[range.clone()]);
            assert_eq!(keyed_hash_batch(&KEY, group, out), Ok(()));
            assert_eq!(out, &keyed[range.clone()]);
            for path in Blake3Backend::all_available() {
                assert_eq!(path.hash_batch(group, out), Some(Ok(())));
                assert_eq!(out, &expected[range.clone()], "{}", path.name());
                assert_eq!(path.keyed_hash_batch(&KEY, group, out), Some(Ok(())));
                assert_eq!(out, &keyed[range.clone()], "{}", path.name());
                assert_eq!(path.derive_key_batch(&context, group, out), Some(Ok(())));
                assert_eq!(out, &derived[range.clone()], "{}", path.name());
            }
        }
    }
    assert_eq!(hash_batch(&[], &mut []), Ok(()));
}

#[test]
fn a_refused_batch_changes_no_slot() {
    let long = [0; MAX_BATCH_MESSAGE + 1];
    let mut out = [portable(b"before"); 2];
    let count = hash_batch(&[b"a"], &mut out).expect_err("two slots for one message");
    let length = hash_batch(&[b"a", &long], &mut out).expect_err("too long");
    assert_eq!(out, [portable(b"before"); 2]);
    assert_eq!(
        count,
        BatchError::OutputCount {
            messages: 1,
            slots: 2
        }
    );
    assert_eq!(
        length,
        BatchError::MessageLength {
            index: 1,
            bytes: 4097
        }
    );
    assert_eq!(
        length.to_string(),
        "BLAKE3 batch message 1 has 4097 bytes, limit 4096"
    );
}

/// The digest from the chaining values of the whole tree below it.
fn from_pieces(data: &[u8]) -> Hash {
    fn value(data: &[u8], offset: u64, least: usize) -> [u8; 32] {
        if data.len() <= least {
            return subtree_chaining_value(data, offset);
        }
        let middle = usize::try_from(left_subtree_len(data.len() as u64)).expect("a slice");
        let (left, right) = data.split_at(middle);
        let right = value(right, offset + middle as u64, least);
        let joined = merge_subtrees_non_root(&value(left, offset, least), &right);
        assert_eq!(joined, subtree_chaining_value(data, offset));
        joined
    }
    let middle = usize::try_from(left_subtree_len(data.len() as u64)).expect("a slice");
    let (left, right) = data.split_at(middle);
    merge_subtrees_root(
        &value(left, 0, CHUNK),
        &value(right, middle as u64, 2 * CHUNK),
    )
}

#[test]
fn chaining_values_join_to_the_digest() {
    let data = message(70_000);
    for len in [1025, 2048, 2049, 3073, 5000, 16_384, 33_000, 70_000] {
        assert_eq!(from_pieces(&data[..len]), portable(&data[..len]), "{len}");
    }
    let context = DeriveKeyContext::new(CONTEXT);
    let (left, right) = data[..3000].split_at(2048);
    let value = |part, offset| {
        context
            .subtree_chaining_value(part, offset)
            .expect("aligned")
    };
    let (left, right) = (value(left, 0), value(right, 2048));
    assert_eq!(
        *context.merge_subtrees_root(&left, &right).as_bytes(),
        derive_key(CONTEXT, &data[..3000])
    );
    assert_eq!(
        context.merge_subtrees_non_root(&left, &right),
        value(&data[..3000], 0)
    );
    assert_eq!(context.subtree_chaining_value(&[], 0), None);
    assert_eq!(context.subtree_chaining_value(&data[..1025], 1024), None);
}

#[test]
#[should_panic(expected = "a subtree starts at a multiple of its own size")]
fn a_subtree_at_a_wrong_offset_is_refused() {
    let _ = subtree_chaining_value(&[0; 3000], 2048);
}

struct Threads;

impl Join for Threads {
    fn join<A: Send, B: Send>(
        &self,
        left: impl FnOnce() -> A + Send,
        right: impl FnOnce() -> B + Send,
    ) -> (A, B) {
        std::thread::scope(|scope| {
            let right = scope.spawn(right);
            (left(), right.join().expect("the closure does not panic"))
        })
    }
}

#[test]
fn work_on_the_callers_threads_gives_the_same_digest() {
    let data = message(300_000);
    for len in [0, 1024, 1025, 2048, 100_000, 300_000] {
        for minimum in [30_000, 1 << 16, usize::MAX] {
            let digest = hash_with_join(&data[..len], minimum, &Threads);
            assert_eq!(digest, portable(&data[..len]), "{len} from {minimum}");
        }
    }
    // Fewer than two chunks are one piece, whatever the minimum.
    assert_eq!(
        hash_with_join(&data[..5000], 0, &Threads),
        portable(&data[..5000])
    );
}

#[test]
fn a_checkpoint_admits_each_extent_and_can_stop() {
    let data = message(3000);
    let mut hasher = RecordHasher::new();
    let mut seen = Vec::new();
    let stopped = hasher.try_update(&data, |bytes| {
        seen.push(bytes);
        if seen.len() < 3 {
            Ok(())
        } else {
            Err(BatchError::OutputCount {
                messages: 0,
                slots: 1,
            })
        }
    });
    assert!(matches!(stopped, Err(UpdateError::Progress(_))));
    assert_eq!(seen, [1024, 1024, 952]);
    assert_eq!(hasher.finalize(), portable(&data[..2048]));

    let mut charged = 0;
    let digest = hasher.try_finalize(|bytes| {
        charged = bytes;
        Ok::<_, ()>(())
    });
    assert_eq!(digest, Ok(portable(&data[..2048])));
    assert_eq!(charged, 2 * 64);
    assert_eq!(hasher.try_finalize(|_| Err("stopped")), Err("stopped"));
}

#[test]
fn an_overflow_reports_its_lengths() {
    let error = UpdateError::<BatchError>::LengthOverflow {
        before: 5,
        added: 7,
    };
    assert_eq!(
        error.to_string(),
        "BLAKE3 input length overflow: 5 + 7 bytes"
    );
}

#[test]
fn debug_output_shows_no_content() {
    let mut hasher = RecordHasher::new_keyed(&KEY);
    hasher.update(b"secret");
    assert_eq!(format!("{hasher:?}"), "Streaming { length: 6, .. }");
    assert_eq!(
        format!("{:?}", hasher.finalize_xof()),
        "OutputReader { position: 0, .. }"
    );
    assert_eq!(
        format!("{:?}", DeriveKeyContext::new(CONTEXT)),
        "DeriveKeyContext { .. }"
    );
    assert!(format!("{:?}", hash(b"abc")).starts_with("Hash(6437b3ac3846"));
}
