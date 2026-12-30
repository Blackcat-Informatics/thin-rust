<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# Optimizing with `thin-rust-cbor`

Reading is one pass over the input. Strings are borrowed. The cost beyond
that pass comes from map keys, which are compared by value. See the
[README](README.md) for the items.

## Resources

Borrow every string from the input. Without maps, storage grows with nesting alone. Map keys take storage under a bound that the caller sets. No nesting grows the call stack, and a declared length reserves nothing.

## Automatic

- The reader and writer keep four frames inline. An ascending run of keys
  with equal encoded lengths and constant spacing needs only its start,
  width, stride and count. A change in spacing or order materializes the
  earlier ranges before duplicate checks continue.
- The validation loop checks groups of 32 unsigned integers with the same
  width inside arrays. Any irregular group resumes scalar parsing. Use
  `read_unsigned` and `write_unsigned` for caller-owned bulk buffers.
- A map whose keys arrive in ascending order costs one comparison for each
  key. Key order here is the bytewise order of the encoded key.
- Up to eight keys in another order are compared one by one. Beyond that a hash
  table holds them, at most half full. A key that visits many slots, or meets
  several unequal keys with its own hash, moves the map to a binary radix tree.
  A search of the tree visits at most one branch for each bit of the new key, so
  no choice of keys makes the time quadratic.
- A key that is a scalar or a definite string in its shortest form stays in
  the input, unless it is negative zero or legacy NaN equality requires normalization. In the
  deterministic profile every other key stays in place too, until such a float
  comes. Otherwise a tagged item, an array, a map or an indefinite string is
  copied once in its deterministic form.
- The deterministic writer sorts the pairs of a map only when they are out of
  order, and it knows without another comparison when they are in order. The
  sort copies the content of that map once and does not recurse with the
  nesting. It orders pairs by eight bytes of each key after the prefix that all
  keys share, and reads a key again only where those are equal.
- An indefinite array, map or string holds one byte for its definite head. The
  deterministic writer moves the content only when 24 or more items or bytes
  need a longer head.

## Opt-in

- Send map keys in ascending order to the deterministic writer.
- Append to a buffer that you keep with `encode_into`. The writer reserves
  space as the output grows, so a buffer with enough capacity is never moved.
- Use `Profile::Structural` where another program judges validity. A
  structural writer keeps no keys. A structural reader stops comparing keys
  at the first failure.

## Maximum throughput

Run `make bench CRATE=thin-rust-cbor` to repeat the measurements. Each figure
is the median of 11 batches of 20 ms. `validate` and `write` use the general
profile. Records are 1000 maps of four pairs. The key maps have 10,000 text
keys of 12 bytes. The integers stand in one indefinite array.

Release measurements use Rust 1.103.0-nightly, x86-64 Linux and one thread
on a shared Ryzen AI Max+ 395. Values are medians with the minimum and
maximum in parentheses. Run the benchmark on the application host before
selecting a path. Host contention makes the ranges wide.

| Input | Validate MB/s | Write MB/s | Deterministic write MB/s |
| --- | ---: | ---: | ---: |
| Records | 343 (201–435) | 270 (171–347) | 227 (179–295) |
| Ascending keys | 426 (270–477) | 457 (334–496) | 415 (258–434) |
| Descending keys | 257 (245–280) | 257 (164–273) | 212 (192–223) |
| Shuffled keys | 286 (215–304) | 265 (243–273) | 184 (164–193) |
| Integers | 16105 (11406–17765) | 261 (150–327) | 270 (193–288) |

The thread allocation probe excludes the reserved destination. Validation
and deterministic writing of the ascending map each use zero allocator
calls. For descending keys the first deterministic write requests 1,475,432
bytes over five allocations and 21 resizes. Reusing the encoder for the
same map requires no allocator calls. Use `Decoder::transcode` with a kept
encoder to reuse scratch in both directions. The convenience function `transcode_into` uses fresh state.

### Integer validation and CPU features

A one-thread caller of `Reader::new` and `finish` validates an indefinite
array of 10,000 unsigned multiples of seven, 31,235 bytes in total. Each of
seven rotating batches checks the same hot input 1,000 times after four
warm-ups. The caller uses optimization level three, the compiler above
with LLVM 23.1.8, Linux 7.3.8 and 94 GiB visible memory. The comparison
uses the workspace lockfiles at the base revision and in this checkout.
CPU settings apply to the caller, which instantiates the generic reader.
A separate hardware counter sample includes process startup.

| Reader and caller CPU | Median MB/s | Range MB/s | Instructions | Cycles |
| --- | ---: | ---: | ---: | ---: |
| Base revision `550535a`, x86-64 | 517 | 347–652 | 985,118,699 | 170,282,067 |
| Grouped, x86-64 | 7653 | 5979–7869 | 61,229,833 | 9,461,085 |
| Grouped, `x86-64-v3` | 7237 | 5277–8309 | 50,141,845 | 10,697,106 |
| Grouped, `x86-64-v4` | 8832 | 7424–9898 | 46,412,820 | 8,565,928 |

The compiler emits packed comparisons and byte shuffles from safe Rust.
The CPU ranges overlap. No one width wins for every distribution. This
measurement excludes materializing integers, writing bytes and checking
maps. It does not predict throughput for those operations.

After an unsuccessful group check the reader processes at least 32
input bytes with the scalar grammar before probing again. The writer
tries each group once. The extra reader word avoids scanning overlapping
groups when integer widths change often.

The following separate experiment uses deterministic definite arrays of
10,000 values. One holds multiples of seven. The other cycles through
1, 24, 256, 65536 and the fortieth power of two. Each of seven samples
rotates the operations and checks 70 complete results against expected
values or bytes with preallocated output.

| Operation | Long runs, MB/s | Changing widths, MB/s |
| --- | ---: | ---: |
| Validate | 3899 (2861–4347) | 454 (200–510) |
| Skip one value | 4239 (2262–4337) | 375 (209–386) |
| Decode events into integers | 319 (211–373) | 495 (265–518) |
| Bulk read | 2279 (1563–2328) | 357 (230–374) |
| Write events | 163 (136–194) | 231 (214–242) |
| Bulk write | 1861 (1282–1909) | 222 (200–242) |

Choose bulk operations for runs of equal-width integers. On the alternating
input, ordinary events give higher median throughput for both operations.

### Map layout and CPU costs

On the same host, a separate single-thread experiment normalizes 2048
permuted text keys, visiting key `(151 * i) % 2048` at index `i`. Decimal
keys are padded with zeros. The values are zero or 512-byte strings.
Seven rotating samples each transcode the map 24 times with retained
scratch, a reserved destination and a byte comparison against sorted
output. Values are median MB/s with the observed range.

| Keys and values | Prefix ranks and ranges | Full-key comparisons | Copy each pair into a separate vector |
| --- | ---: | ---: | ---: |
| 12 bytes, zero | 60 (49–74) | 52 (41–59) | 41 (35–51) |
| 60 bytes, zero | 211 (186–269) | 183 (127–256) | 178 (141–224) |
| 60 bytes, strings | 1505 (989–1820) | 1266 (1170–1681) | 1225 (891–1551) |

Checking four adjacent hash slots together reduced median validation
throughput from 152 to 132, 620 to 516 and 5268 to 4490 MB/s respectively.
The ranges overlap. At half occupancy the first probe often succeeds.
Keep the bounded scalar probe and the radix tree fallback.

### Transport and workers

Use a caller-owned pool only when the host already has independent record
ranges and enough work per range. On this host a separate experiment
compares `thin-rust-par` with and without an installed four-thread pool.
Each worker reuses a decoder to validate and extract a field from each of
256 previously framed records. The times include ordered result collection
and exclude framing and pool creation. With 11-byte records the median
falls from 27.7 to 9.4 MB/s. With 24,584-byte records containing multilingual
text it rises from 1010 to 1218 MB/s, with overlapping ranges of 949–1273
and 947–1769 MB/s. The wire libraries start no threads.

## Minimum memory

On the measured 64-bit target the reader occupies 1056 bytes and the writer
1408 bytes, including inline capacity. The base revision uses 488 and 624
bytes respectively. Keep enough stack space for each live object.

On a 64-bit host an open array, map or tag takes 32 bytes. An open map takes a
further record of fixed size, and each individually indexed key takes 24 bytes and any copy
of its deterministic form. The table adds 16 to 32 bytes for each key, and the
tree in its place 48 bytes. The deterministic writer adds 16 bytes for each pair
of an open map. A sort takes 16 bytes more for each pair, and as much again for
pairs whose keys agree in the eight bytes compared first.

`Limits::work` bounds the keys: each costs 16 bytes and the length of its
deterministic encoding, on every target. Actual storage is a small multiple of
that charge. Lower `Limits::depth` and `Limits::work` for input that you do not
trust.

## Trade-offs

- Keys are compared by value in the general profile, so a map in descending or
  random order costs more than one in ascending order. The structural
  profile leaves the verdict to a later step and has the same cost for a valid
  item.
- A compound key containing negative zero can require a second encoding.
  Legacy NaN equality also removes the sign of NaNs for comparison.
- The hash is fixed, so that every target does the same work. Keys can be chosen
  to collide. They cost the time of the tree and not that of the table.
- The branches of the tree are not balanced. Their number on a path is bounded
  by the bits of the key and not by the logarithm of the number of keys, in
  return for an insertion that compares each key in full only once.
- The portable group checks use safe Rust. Vectorization depends on the
  compiler and target features.
