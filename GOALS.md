<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust goals

Build the best general-purpose Rust libraries we can, with the least code,
fewest dependencies and simplest licensing obligations a user needs to take
on. A library earns its place by solving a real problem well enough that
someone outside our projects would choose it on its own merits.

These goals govern every crate, dependency and release. The
[implementation plan](PLAN.md) sets out how to deliver them.

## The project is

### Greenfield first, state of the art

Start from the problem, the standards and the best available research.
Explore what a new implementation can do with today's Rust and hardware.
Preserve the behavior that matters to callers. Give every design decision
an independent justification.

- Compare the strongest practical algorithms on representative workloads,
  including small inputs, adverse inputs and the limits of available memory.
- Choose among designs by correctness, utility, speed, memory use,
  portability and the cost of building and maintaining them. State the
  trade-off when no design wins on every measure.
- Revisit a choice when better algorithms, language support or measurements
  change the result.

### Rust first, WebAssembly throughout

Implement every library in Rust. Use stable language features and make
ownership, lifetimes and invariants explicit in the types. A binding
adapts the calling convention and data ownership. The Rust implementation
decides the result.

- Every library builds for `wasm32-unknown-unknown`. Design for that target
  from the first public interface.
- Prefer `core`, use `alloc` when ownership requires storage and use `std`
  where it serves the contract. Keep allocation-free operations available
  to callers that supply their own buffers.
- Leave files, terminals, networks, clocks, entropy and worker resources
  under host control. A parser takes arguments. A decoder takes bytes.
  The application decides where they come from and where the result goes.

### Verified origin

Every line has an origin that the project can prove. Move source that
Blackcat Informatics wrote into thin-rust and remove it from the repository
it came from. Write anew any part whose origin is in doubt.

- Review the origin before a move. Check the copyright and license notice
  on every file, the notices and license inventory of the donor repository,
  its revision history and the source itself for signs of translation from
  another implementation. Record the donor repository, revision and paths.
- A part that fails the review is written in a clean room from
  specifications, mathematical definitions, research and independently
  described observable behavior. Keep its existing source, translated code,
  patches, reference implementations and upstream tests out of that work,
  for people and automated sessions alike.
- Keep one copy. A moved part has its home here, and each project that
  used the earlier copy depends on the thin-rust crate. Census fails a
  repository that keeps or reintroduces a second body.
- When the origin of material cannot be established, exclude it.

### One verified license regime

Offer all code under **`MIT OR Apache-2.0 OR MulanPSL-2.0`**. The recipient
chooses any one of the three. This covers library code, tools, generators,
tests, benchmarks and executable examples. License documentation under
**`CC-BY-4.0`**.

Verify the right to make the full offer for every contribution and every
generated output. Check the files and dependencies that actually ship.
Keep separately licensed data and derived tables outside the base crates.
The one exception is the [tables generated from Unicode data](LICENSING.md#generated-tables-from-unicode-data)
in the crates that the policy names.
A release with incomplete provenance or another licensing obligation
fails verification.

### Thin by construction

Make the cost of a capability visible at the crate boundary. Someone who
needs hexadecimal decoding should be able to take it without a hashing
engine, a text parser or a word list.

- Keep leaf crates dependency-free. A shipped package may depend only on
  the Rust toolchain libraries and the thin-rust crates its work requires.
  Apply the same rule to build dependencies and procedural macros.
- Give each shared operation one home in an acyclic dependency graph.
  Publish crates individually. Keep repository tooling, test harnesses
  and benchmarks outside consumers' production builds.
- Measure how much source a caller takes on, what Cargo builds, what the
  operation allocates and which obligations reach the recipient. Reduce
  each cost without weakening the contract.

### Subsume, extend, enhance

When a dependency limits what a caller can do, take responsibility for the
whole useful operation. Establish its obligations, implement it here
and improve on it. A streaming interface, a precise refusal or the ability
to work in a caller's memory budget can matter as much as raw throughput.

PurRDF, EntailKit, Isotrip and GMEOW supply real workloads. Keep their
domain decisions in those projects. Design the shared interfaces so that
unrelated applications can use them directly.

### Low optionality and hard failures

Each published crate delivers its full declared behavior. Express meaningful
choices through explicit inputs, profiles and limits. Keep semantics
independent of Cargo features, installed software and the host processor.
A crate may have one feature, `std`, that adds the items and the
implementations for standard-library types. It changes no item of the
form without it.

Missing requirements stop the build or operation with an actionable
diagnosis. Return typed errors with the relevant position, limit and cause.
Never silently discard information, weaken validation or pass off a partial
result as complete.

### Strengthen the ecosystem

Give the community an independent implementation against which others can
test their own. Two implementations can agree on a standard, expose an
ambiguity or uncover a defect that a shared implementation reproduces
everywhere.

Publish precise contracts, original conformance cases and reproducible
comparisons. Test interoperability in both directions. When results differ,
reduce the disagreement to a small example and establish what the governing
standard requires. Make that evidence useful to other implementations.

## The three maximums

### Maximal utility

Support the broadest useful behavior consistent with the contract. Make
the common operation straightforward and give demanding callers control
over storage, streaming, limits and diagnostics. A caller should be able
to understand a failure and decide what to do next.

### Maximal performance

Pursue the fastest correct Rust implementation. Improve algorithms, data
layout, ownership and memory traffic before tuning individual instructions.
Measure the complete operation as well as its hot loops. Report throughput,
latency, work and memory under reproducible conditions.

Use a safe portable implementation to define the result. Add specialized
kernels when measurement shows a gain in the calling operation. Prove that
every execution path preserves the same outputs, errors and bounds.

A shipped crate may contain unsafe code only where it is the optimal way to
do the task and the base path, which WebAssembly uses, does the same task
without it and to the same effect. Unsafe code is never required. Vector
and cryptographic instructions, a platform call and a thread pool can
qualify. The rule:

- One named kernel module holds all of it. Everything outside that module
  is safe.
- Each unsafe block has a comment directly above it that proves it sound.
  An unsafe implementation has the same comment. An unsafe function states
  what its caller must hold under `# Safety` in its documentation.
  Use a safe operation wherever one gives the same machine code.
- The base path is always built and is sufficient by itself.
- Tests compare each unsafe path with the base path: an input that fits
  both gives the same result on both.
- The crate's `OPTIMIZATIONS.md` records the measured gain in speed. Without
  a gain the unsafe code goes.

Optimize the main code for present hardware and better hardware. The
WebAssembly path gives the same results and may be slower and hold less
data. Its limits in speed or memory never limit the size, speed or design
of the native path, and none of them appears in the common interface.

A development tool, such as the allocation probe, may contain unsafe code
at a documented boundary and never enters a production build.

### Maximal portability

Deliver the same capabilities and results on native hosts and in
WebAssembly. Use the full capacity of a 64-bit host while respecting the
address space and resources of smaller targets. Check conversions at those
boundaries. A resource limit produces a precise refusal.

Keep deterministic output independent of byte order, pointer width,
processor features and worker count. Demonstrate portability by executing
the target-specific behavior as well as compiling the library.
