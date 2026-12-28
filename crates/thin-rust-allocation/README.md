<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-allocation

Charge each allocation to an account before it is made, and get a typed refusal at a
limit that you set. The crate covers vectors, strings, boxes, binary heaps, an ordered
table, shared owners and shared buffers.

Its only dependency is `thin-rust-error`. It needs `alloc`, reads no environment
variable and builds for `wasm32-unknown-unknown`. Its base path is safe code, and one
[kernel module](#unsafe-code) replaces some forms on other targets. The default
feature `std` adds `StandardCause` and `retain_standard_cause`, which need a lock, and
changes nothing else.

```toml
[dependencies]
thin-rust-allocation = "0.1"
```

## Use

```rust
use thin_rust_allocation::{Ceiling, Memory, OrderedTable, StorageError};

let mut account = Ceiling(4096);
let mut memory = Memory::new(&mut account);

let mut names = Vec::new();
let name = memory.string("first")?;
memory.push(&mut names, name)?;

// A request over the ceiling is refused before anything is allocated.
let refused = memory.reserve(&mut names, 1000);
assert_eq!(refused, Err(StorageError::AdmissionFailed));
assert_eq!(names, ["first"]);

// An ordered table charges the same account.
let mut table = OrderedTable::default();
table.insert(2, "two", &mut memory)?;
table.insert(1, "one", &mut memory)?;
assert_eq!(table.first_key_value(), Some((&1, &"one")));

// Give each buffer back through the account that admitted it.
table.release(&mut memory)?;
for name in names.drain(..) {
    memory.release_string(name)?;
}
memory.release_vec(names)?;
assert_eq!(memory.admitted_bytes(), 0);
# Ok::<(), StorageError>(())
```

## Ordered tables

Use `table.reserve(additional, &mut memory)` to make room for new keys.
Vacant slots count toward that space. A refused reservation preserves the
entries and their locators. As with vector growth, the account must cover
both layouts during a replacement.

Use `OrderedTable::from_sorted(pairs, &mut memory)` for strictly increasing
keys. The first equal or decreasing key returns `SortedError::OutOfOrder`
with its zero-based index. Storage and progress refusals return
`SortedError::Storage`. A failed load drops the partial table and requests
a refund. The caller accounts separately for any storage in keys and values.

## Accounts

`Admission` is the trait of an account. `resize` receives the next total of live bytes
and accepts or refuses it. `Memory` keeps that total for one computation:

- Growth is charged first and allocated second. While a buffer is replaced, the old and
  the new one are both charged.
- A buffer is freed first and refunded second. A refund that the account refuses keeps
  the charge.
- The bytes are those of the requested layouts, not what the allocator adds to them.
- `scope` and `try_scope` refund what a failed computation charged, and return its first
  error. The computation may grow or release only the buffers that it made: a buffer of the
  caller that it grew before the failure would stay in use without its charge.
- A panic in a closure, a clone or a destructor of the caller can leave a charge without
  its buffer. Discard the `Memory` and its account after one.
- An account with progress enabled is asked for each piece of at most 256 bytes. It is asked
  before each piece of a text is copied, so it can stop a long copy. A vector that grows asks
  for all pieces first and then moves without interruption.

| Account | Accepts |
| --- | --- |
| `Resident` | Every total |
| `Ceiling` | Every total up to its limit, the limit included |
| `OwnedAdmission` | What the account inside accepts, and resizes it to zero when it is dropped |

`growth_capacity` doubles a buffer. `bounded_growth_capacity` adds a quarter, for
vectors as large as a whole data set.

## Errors

| Error | Meaning |
| --- | --- |
| `StorageError::Capacity` | A named address space is full. `CapacityError` holds the name, the attempted count and the limit |
| `StorageError::SizeOverflow` | A layout or a total does not fit the address space |
| `StorageError::AllocationFailed` | The allocator refused |
| `StorageError::AdmissionFailed` | The account refused |
| `StorageError::FormattingFailed` | A `Display` implementation failed by itself |
| `SharedAllocError` | The storage of a shared value was refused |
| `SharedCloneError` | A shared value has half of the greatest count of owners |

Each has a stable code and fields for `thin-rust-error`. The caller chooses the names of
its address spaces and passes them to `CapacityError`.

## Shared owners

- `Shared` holds a value that all owners read. `try_new_with` reserves the storage before
  it calls the factory, so a refusal loses nothing.
- `SharedOwned` keeps a value beside the owner of its charge, and `SharedText` does it for
  a string. The storage is freed first, then the value is destroyed, then the owner.
- `SharedView` is a part of a shared value that keeps the whole alive. The kernel runs the
  closure that selects the part once, when the view is made. The base path stores the
  closure and runs it once for each borrow, so keep it constant-time where a loop
  borrows. It must give the same part each time: on the base path a closure of
  `try_project` that later returns nothing makes the borrow panic. What the closure
  captures lives as long as the view on the base path, and the kernel drops it when the
  view is made. A captured `Shared` therefore stays in `strong_count` on the base path
  alone. In WebAssembly keep a view, and hold the reference that it gives while reading
  many times: such a read takes about 5 instructions, a read of the kept view 51, and
  projecting a view for the read 413.
- `SharedBuffer` is one of several destinations that are admitted together. Its sole
  handle can change it within its capacity. The kernel keeps all of them in one block,
  which is freed with the last handle to any of them.

A caller admits the layout that `allocation_layout` or `required_bytes` states. The first
is the value and one count. The second is the handles and one block: three words, and for
each destination two words and its elements. Both are the same on every path, as is the
size of each handle. The kernel requests exactly these layouts. The base path asks the
allocator for more, which no account sees:

| Owner | Kernel, words beyond the stated layout | Base path, words beyond the stated layout |
| --- | --- | --- |
| `Shared` | 0 | 2 |
| `SharedOwned`, `SharedText` | 0 | 3 |
| `SharedBuffer` | 0 | 3 for each buffer, less 3 for each array and any padding between buffers |
| `SharedView` | 0 | 2 and the captures of its closure; a nested view also 2 for the view it extends |

`clone` panics where `try_clone` refuses, at half of the greatest count of owners. The
refusal of the kernel is exact. On the base path the check and the count are two steps, so
threads that race for the last place can pass it. The count then exceeds the limit by one,
and the next of these threads stops the process, as a clone of the standard shared pointer
does there.

## Where the process can stop

A refusal is typed for every buffer, every boxed slice, every box from `try_boxed_one`, and
the storage of every shared value and shared buffer. The kernel also types the refusal of
every other box and shared owner, and its views allocate nothing. On the base path the
standard library offers no refusal for three small allocations. The process stops if
memory is exhausted at exactly one of them:

- **The control block of a shared owner**, of three or four machine words, or five for a
  `SharedBuffer`. It is allocated after the storage of the value.
- **The closure of a view**, which `into_view` and `try_project` store.
- **The box of `try_boxed`**, `Memory::boxed` and `Memory::boxed_retaining`. A reservation
  of the same layout is made and freed directly before it and gives the typed refusal.
  The box itself can still fail if another thread takes the memory in between. The
  retained causes use such a box.

On both paths `StandardCause::presentation` renders its text with the standard formatter,
which has no refusal. `OwnedText::from` copies a `String` or a borrowed text into a
standard shared string the same way.

## Unsafe code

One private module, `src/kernel.rs`, contains the only unsafe code. Each block has its proof
beside it. The base path is built on every target, and a WebAssembly build does not compile
the module. The tests run the forms of both paths in one build and compare them. The
compiler flag `--cfg thin_rust_allocation_base` builds the base path alone on any target, and
every test runs with it as well.

```sh
RUSTFLAGS='--cfg thin_rust_allocation_base' cargo test --package thin-rust-allocation
```

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples
in its documents. The three complete license texts accompany the crate.
