<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-blake3

BLAKE3 as [its specification](https://github.com/BLAKE3-team/BLAKE3-specs/blob/master/blake3.pdf)
defines it: hashing, keyed hashing, key derivation and output of any length.
Hash a slice at once, a message in parts, many short messages together, or one
long message on your own workers. Nothing allocates and no thread starts.

The crate uses `thin-rust-error` for errors and `thin-rust-hex` for digest
formatting. It builds for
`wasm32-unknown-unknown`. Without its default feature it needs only `core` and
builds for `wasm32v1-none`. It does not build for x86-64 targets without
hardware floating point, such as `x86_64-unknown-none`, because the compiler
refuses the vector types of the kernels there.

```toml
[dependencies]
thin-rust-blake3 = "0.1.1"
```

## Example

```rust
use thin_rust_blake3::{
    DeriveKeyContext, Hash, Hasher, RecordHasher, derive_key, hash, hash_batch, hash_xof, keyed_hash,
};

// At once.
let digest = hash(b"abc");
assert_eq!(digest.as_bytes()[..4], [0x64, 0x37, 0xb3, 0xac]);

// In parts. The split does not change the digest.
let mut hasher = Hasher::new();
hasher.update(b"a").update(b"bc");
assert_eq!(hasher.finalize(), digest);

// Output of any length. The first 32 bytes are the digest.
let mut output = [0; 100];
hash_xof(b"abc", &mut output);
assert_eq!(output[..32], *digest.as_bytes());
let mut reader = hasher.finalize_xof().buffered();
reader.set_position(63);
let mut pair = [0; 2];
reader.fill(&mut pair[..1]);
reader.fill(&mut pair[1..]);
assert_eq!(pair, output[63..65]);

// A key for one purpose, and a digest under that key.
const CONTEXT: &str = "example.com 2026-01-01 session tokens v1";
let key = derive_key(CONTEXT, b"key material");
let tag = keyed_hash(&key, b"message");
assert_ne!(tag, hash(b"message"));

// Many keys in one context, which is hashed once.
let context = DeriveKeyContext::new(CONTEXT);
assert_eq!(context.derive(b"key material"), key);
let mut stream: RecordHasher = context.streaming();
stream.update(b"key ").update(b"material");
assert_eq!(*stream.finalize().as_bytes(), key);

// Short messages together, answered in the order they came.
let mut digests = [Hash::ZERO; 2];
hash_batch(&[b"abc", b"def"], &mut digests)?;
assert_eq!(digests, [digest, hash(b"def")]);
# Ok::<(), thin_rust_blake3::BatchError>(())
```

## Streaming

`Hasher` has a buffer of 16 KiB and suits files. `RecordHasher` has one of
1 KiB and suits short records. Both are `Streaming` with a size, and both give
the digest of the one-shot function however the message is split.

`finalize` leaves the state as it was, so you can take the digest of a prefix
and go on. `finalize_xof` gives an `OutputReader`, which reads the output at
any position. `try_update` hashes in extents that a checkpoint of yours admits,
for work with a budget.

Keep the direct reader for large aligned reads. For many short reads, call
`buffered()` to reuse one 64-byte block. Both readers can seek and clone.
A prepared `DeriveKeyContext` can start either size of stream. Each stream
keeps its own key and can outlive the context.

## One message on several workers

`hash_with_join` cuts a long message into subtrees and hands each pair to your
implementation of `Join`. You own the workers, and you choose the least number
of bytes worth a cut.

```rust
use thin_rust_blake3::{Join, hash, hash_with_join};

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

let message = vec![7; 1 << 20];
assert_eq!(hash_with_join(&message, 1 << 18, &Threads), hash(&message));
```

A caller with a schedule of its own takes `subtree_chaining_value` of each
piece and joins them with `merge_subtrees_non_root` and `merge_subtrees_root`.
The same values prove that a piece belongs to a digest.

## Batches

`hash_batch`, `keyed_hash_batch` and `DeriveKeyContext::derive_batch` take
messages of up to 4,096 bytes. A message goes in whole, with any prefix or
length that you frame it with. A refused batch returns a `BatchError` and
changes no output.

## The `std` feature

| Form | Dependency line | Paths |
| --- | --- | --- |
| Default | `thin-rust-blake3 = "0.1.1"` | Those the processor has, asked at run time |
| `core` only | `thin-rust-blake3 = { version = "0.1.1", default-features = false }` | Those the build target enables |

The feature also implements `std::io::Write` for the hashers and
`std::io::Read` for the output. Both forms give the same bytes.

## Cost

- No operation allocates. `Hasher` is about 18 KiB inline and `RecordHasher`
  about 3 KiB.
- Chunks of 1,024 bytes run side by side once that is faster than one after the
  other: sixteen with AVX-512, eight with AVX2, four with SSE2 or NEON, and four
  in WebAssembly built with `simd128`. The lengths are in
  [where the lanes start](OPTIMIZATIONS.md#where-the-lanes-start).
- `Blake3Backend` names the paths and forces one. It can gain paths, so a
  `match` on it needs a wildcard arm.
- The crate reads no environment variable, and does not promise constant time.

[OPTIMIZATIONS](OPTIMIZATIONS.md) gives the measurements.

## Secrets

Under a key, or with key material, dropping a hasher, a `DeriveKeyContext` or
either reader overwrites the key, buffered message bytes and chaining values it
holds. A `BufferedOutputReader` also overwrites saved output on replacement
and drop. The state of an unkeyed hash is not overwritten, so do not give
it a message that must leave memory. Digests, returned output, your own key and message,
values on the stack of a running function and copies the compiler makes are never
overwritten. The overwrite is best effort: Rust does not promise that a
compiler keeps the stores. BLAKE3 is fast, so do not hash passwords with it.

## Unsafe code

One private module, `src/kernel.rs`, contains the only unsafe code: the calls
that enter the functions compiled for a processor feature, the load of a 512-bit
vector and the rotation instruction of x86-64, each with its proof beside it.
The portable path is built on every target, and the tests compare each other
path with it. A WebAssembly build contains no unsafe code.
