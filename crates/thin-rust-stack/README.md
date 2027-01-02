<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-stack

How much stack the running thread has left, and a typed refusal before a deep recursion
overflows it.

A stack overflow is not an error that a program can handle. Natively the process aborts.
In WebAssembly the instance traps with its memory in an unknown state. A recursion over
input that someone else chose therefore asks before each level, and returns an error while
there is still stack to return it with.

```toml
[dependencies]
thin-rust-stack = "0.1"
```

The default feature `std` provides the checks, scopes, budgets and threads below. They need
the standard library, for state kept per thread and for threads, and depend on
`thin-rust-error` alone. The crate reads no environment variable and builds for
`wasm32-unknown-unknown`.

Without default features the crate links `core` only, has no dependency and provides the
stack cover:

```toml
[dependencies]
thin-rust-stack = { version = "0.1.2", default-features = false }
```

## Use

```rust
use thin_rust_stack::{MarginRefusal, check_margin, on_stack};

enum Tree {
    Leaf,
    Node(Vec<Tree>),
}

fn leaves(tree: &Tree) -> Result<usize, MarginRefusal> {
    check_margin()?;
    match tree {
        Tree::Leaf => Ok(1),
        Tree::Node(children) => children.iter().map(leaves).sum(),
    }
}

let tree = Tree::Node(vec![Tree::Leaf, Tree::Node(vec![Tree::Leaf])]);
// A stack of one mebibyte, whatever the thread of the caller has.
let counted = on_stack(1024 * 1024, move || leaves(&tree)).expect("a thread");
assert_eq!(counted, Ok(2));
```

- `check_margin` and `is_low` refuse when less than `MARGIN_BYTES` are left: 128 KiB
  natively and 64 KiB on `wasm32`. The frames between two checks must fit in that.
- `remaining` and `try_remaining` give the bytes that are left.
- `walk` and `walk_is_low` serve a recursion that cannot return an error. The first level
  that runs low latches the refusal, and the scope discards the half-built result.
- `reserve` and `widen` keep stack out of reach of the checks, for a recursion of known
  depth that does not ask.
- `replace_floor` and `replace_context` serve a host that switches stacks itself, such as
  one that suspends a job on a region of its own.

## Covering the stack of secret work

`covered::<N>` runs a closure and then writes zeros over the `N` bytes of stack below its
caller, where the frames of the closure were. `cover_stack::<N>` writes the zeros alone, for
a caller that arranges the depth itself, such as a drop guard. Both work without `std`.

The store is best effort. The compiler controls the layout of the stack and can keep copies
in registers or in the frame of the caller. The caller chooses `N` for the stack its work
uses and leaves that much stack free.

```rust
let mut sum = 0_u32;
thin_rust_stack::covered::<4096>(|| {
    let secret = [3_u32; 4];
    sum = secret.iter().sum();
});
assert_eq!(sum, 12);
```

## A stack of a stated size

`on_stack` runs the closure on a new thread with a stack of the size that the caller
states, waits for it and returns its value. A panic in the closure continues in the caller.
`on_stack_scoped` does the same for a closure that borrows. Both closures and their
values are `Send`, and each closure sees the thread-local values of a new thread.

`on_stack_local` runs the closure on the calling thread, on a stack that it maps for the
call. The closure and its value need not be `Send`, and the closure sees the
thread-local values of its caller. The stack has the size asked for, rounded up to
whole pages, above one inaccessible page. An overflow in code that probes the stack as a
frame grows, as the code that rustc compiles does, is a fault. A frame larger than a
page in code built without such probes can pass over the page. The checks inside
measure that stack, and the caller has its context back on return. A panic continues in
the caller. The mapping is released before the call returns.

```rust
use std::rc::Rc;
use thin_rust_stack::{StackError, on_stack_local};

let names = Rc::new(vec!["a", "b"]);
match on_stack_local(1 << 20, || Rc::clone(&names)) {
    Ok(shared) => assert_eq!(Rc::strong_count(&shared), 2),
    // A target without the switch runs nothing and starts no thread.
    Err(StackError::Unsupported) => {}
    Err(other) => return Err(other.into()),
}
# Ok::<(), Box<dyn std::error::Error>>(())
```

The switch exists on Linux with the GNU C library on x86-64 and little-endian 64-bit
Arm, and on macOS on 64-bit Arm. On every other native target `on_stack_local` returns
`StackError::Unsupported`. A size that does not fit the address range is
`StackError::TooLarge`, and a mapping that the system refuses is `StackError::Map` with
the cause.

The closure runs under a context of its own, and a `Reserve` or a `Level` closes only in
the context that opened it. One that the closure returns changes nothing for the caller,
because its context ended with the stack. One that the closure takes from the caller and
drops stays open for the caller, so drop it in the caller.

The GNU C library places the static thread-local values of a program inside the stack that
a thread asks for. The checks count them where the crate has a platform call. On a GNU
target without one the caller adds their size to the request.

WebAssembly has no second thread. There the closure of each of the three forms runs inline and sees a stack of the
stated size, and a request for more than is left returns `StackError::ExceedsFloor`.

On every target the closure starts without the budget of levels of its caller. In
WebAssembly it still shares the engine's call stack with the caller, so a closure that
needs a count installs a budget of its own. A caller past its budget gets
`StackError::ExceedsFloor` there, whose text names 0 bytes left although the budget
refused and not the stack.

## Where the bound comes from

| Target | The floor of a thread that the crate did not start |
| --- | --- |
| Linux with the GNU C library, on x86-64 and little-endian 64-bit Arm, with 64-bit pointers | `pthread_getattr_np` |
| macOS on 64-bit Arm (`aarch64-apple-darwin`) | `pthread_get_stackaddr_np` and `pthread_get_stacksize_np` |
| Windows on x86-64 with the MSVC ABI (`x86_64-pc-windows-msvc`) | `GetCurrentThreadStackLimits` |
| `wasm32` | The low end of the shadow stack, address 0, or the floor that the host installs |
| Every other target, among them Linux with another C library, macOS on x86-64, Windows with the GNU ABI or on another processor, Android, iOS and the BSD systems | The floor that the host installs |

The first three rows use a platform call, and hosted jobs run the tests on each target
that they name. All other targets take the base path, which has no unsafe code: the floor
is installed by a host or derived by `on_stack` from the size of its request. With a
platform call `on_stack` takes the higher of the derived and the measured floor. The two
paths give the same answers for the same floor.

Where no floor is known every check refuses, and `try_remaining` returns the `FloorError`
that says why. A caller that knows how many levels its thread can hold states a budget.
`Context::on_depth` installs it, and `level` counts one level until it is dropped:

```rust
use thin_rust_stack::{Context, MarginRefusal, check_margin, level, replace_context};

fn height(levels: u32) -> Result<u32, MarginRefusal> {
    let _level = level();
    check_margin()?;
    if levels == 0 { Ok(0) } else { Ok(1 + height(levels - 1)?) }
}

let caller = replace_context(Context::on_depth(100));
assert_eq!(height(99), Ok(99));
assert_eq!(height(u32::MAX), Err(MarginRefusal::Exhausted));
replace_context(caller);
```

The count holds on every target. Where the floor is known the margin holds as well, and the
first bound that is reached refuses. A recursion that opens no level is not counted.

WebAssembly needs the count for one kind of recursion. Its engine keeps the calls on a
stack of its own, which no program can measure. Frames that hold no local in memory fill
that stack first, and the engine ends the call with an error before the margin is
reached. A budget refuses such a recursion in time.

## Errors

| Error | Code | Fields |
| --- | --- | --- |
| `FloorError::Unsupported` | `stack-floor-unsupported` | none |
| `FloorError::Read` | `stack-floor-read` | `call`, `code` |
| `MarginRefusal::Exhausted` | `stack-margin-exhausted` | none |
| `MarginRefusal::UnknownFloor` | `stack-margin-unknown-floor` | `cause` |
| `WalkRefusal` | `stack-walk-refusal` | `construct`, `cause` |
| `StackError::ExceedsFloor` | `stack-exceeds-floor` | `requested`, `available` |
| `StackError::Spawn` | `stack-spawn` | `cause` |
| `StackError::Unsupported` | `stack-unsupported` | none |
| `StackError::TooLarge` | `stack-too-large` | `requested` |
| `StackError::Map` | `stack-map` | `requested`, `cause` |

## Cost

A check is one load of a thread-local, one subtraction and one comparison. The floor is
read once per thread. The one operation that allocates is the start of a thread in
`on_stack`. The C library of Linux uses its own allocator while it reads the floor.
[OPTIMIZATIONS](OPTIMIZATIONS.md) gives the measurements.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples
in its documents. The three complete license texts accompany the crate.
