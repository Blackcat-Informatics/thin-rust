<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-md5

MD5 as [RFC 1321](https://www.rfc-editor.org/rfc/rfc1321) defines it, for the
formats and protocols that require it. Hash a slice at once or a message in
parts. A digest is an array of 16 bytes, and nothing allocates.

## MD5 is broken for security

Anyone can make two different messages with the same digest in seconds on an
ordinary computer. Do not use MD5 for signatures, certificates, passwords,
message authentication or any identity of data that someone else chooses. It
remains fit for:

- reading and writing a format that names it, such as the checksum files of
  `md5sum`;
- a protocol or language that names it, such as the `MD5()` function of
  SPARQL;
- finding accidental damage or repeats among data that no one chooses against
  you, such as an identifier of a record that your own program made.

`thin-rust-sha2` serves a new design.

## Use

The only dependency is `thin-rust-block`, the buffer for an incomplete block.
The crate has no feature and no unsafe code. It needs `core` only and builds
for `wasm32-unknown-unknown`.

```toml
[dependencies]
thin-rust-md5 = "0.1.1"
```

```rust
use thin_rust_md5::Md5;

// At once.
let digest = Md5::digest(b"abc");
assert_eq!(digest[..4], [0x90, 0x01, 0x50, 0x98]);

// Borrow the fragments in order, including any empty ones.
assert_eq!(Md5::digest_parts([b"a".as_slice(), b"", b"bc"]), digest);

// In parts. The split does not change the digest.
let mut hasher = Md5::new();
hasher.update(b"a");
hasher.update(b"bc");
assert_eq!(hasher.finalize_reset(), digest);

// The same hasher takes the next message.
hasher.update(b"abc");
assert_eq!(hasher.finalize(), digest);
```

The crate hashes the bytes it is given and adds no prefix, length or label.
Hashing cannot fail.

## Cost

- No operation allocates.
- Whole blocks are read where they lie. A hasher holds its state and at most
  one partial block.
- Every target runs the same code.
- The crate reads no environment variable, and does not promise constant time.
  Buffered message bytes are overwritten on drop.

[OPTIMIZATIONS](OPTIMIZATIONS.md) gives the measurements.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples
in its documents. The three complete license texts accompany the crate.
