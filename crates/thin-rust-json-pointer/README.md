<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-json-pointer

JSON Pointer as [RFC 6901](https://www.rfc-editor.org/rfc/rfc6901): validate a
pointer, read its reference tokens and escape or unescape one token in buffers
that the caller owns. A refusal names the byte offset of the fault and writes
nothing.

The only dependency is `thin-rust-error`. The crate links `core` only,
allocates nothing and builds for `wasm32-unknown-unknown`.

```toml
[dependencies]
thin-rust-json-pointer = "0.1.0"
```

## Example

```rust
use thin_rust_json_pointer::{PointerError, Tokens, decode_token_to_slice, validate};

let mut tokens = Tokens::new("/a~1b/m~0n").expect("a valid pointer");
let mut name = [0; 4];
let raw = tokens.next().expect("a first token");
assert_eq!(decode_token_to_slice(raw, &mut name), Ok(3));
assert_eq!(&name[..3], b"a/b");
assert_eq!(tokens.next(), Some("m~0n"));

assert_eq!(validate("/a~2"), Err(PointerError::InvalidEscape { offset: 2, byte: b'2' }));
assert_eq!(validate("a/b"), Err(PointerError::MissingSlash { offset: 0 }));
```

## What it reads and writes

| Job | Items |
| --- | --- |
| Check a pointer | `validate` |
| Read the tokens of a pointer | `Tokens` |
| Size and write a token | `encoded_token_len`, `encode_token_to_slice` |
| Write a token to a sink | `encode_token_pieces` |
| Write a pointer to a sink | `encode_pointer_pieces` |
| Size and read a token | `decoded_len`, `decode_token_to_slice` |

A token is still escaped when `Tokens` yields it: decode it with
`decode_token_to_slice` to read the name. Offsets in a refusal of a token
count from the start of that token. The empty pointer has no tokens, and `/`
has one empty token. Escapes are read from left to right, so `~01` reads as
`~1`.

`encode_token_pieces` writes the same token as `encode_token_to_slice`, in
pieces, to a sink that may refuse. The first refusal stops the writer and is
returned unchanged.

```rust
use thin_rust_json_pointer::encode_token_pieces;

let mut path = String::from("/");
encode_token_pieces::<core::convert::Infallible>("a/b", |piece| {
    path.push_str(piece);
    Ok(())
})?;
assert_eq!(path, "/a~1b");
# Ok::<(), core::convert::Infallible>(())
```

`encode_pointer_pieces` writes a whole pointer from its names, each name as
a `/` and its token. No names write the empty pointer.

```rust
use thin_rust_json_pointer::encode_pointer_pieces;

let mut pointer = String::new();
encode_pointer_pieces::<core::convert::Infallible>(["a/b", ""], |piece| {
    pointer.push_str(piece);
    Ok(())
})?;
assert_eq!(pointer, "/a~1b/");
# Ok::<(), core::convert::Infallible>(())
```
