// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

// The host of a test module on thin_rust_testkit::harness, for Node.js.
//
// createHost gives the import object of the module and the function that runs
// it. src/host.rs of the crate states the calling convention. A runner whose
// modules import other functions too joins its own import object to this one.
// tools/wasm-test-runner.mjs is the runner for modules that import no others.
//
// A process creates one host and runs one module: the seal replaces globals.
import nodeCrypto from "node:crypto";

// Equal to ABSENT, MESSAGE_SLOT and ELAPSED_SLOT in src/host.rs.
const ABSENT = 0xffffffff;
const MESSAGE_SLOT = "\0thin-rust-testkit-message\0";
const ELAPSED_SLOT = "\0thin-rust-testkit-elapsed\0";
const FAILURE_STATUS = 101;

// The harness's own clock, captured before any seal can replace it.
const clock = performance.now.bind(performance);

// ---- The seal --------------------------------------------------------------

const sealedError = (source) =>
  new Error(
    `${source} is sealed: host clocks and entropy sources are withdrawn inside ` +
      "thin_rust_testkit::harness::without_host_clock_or_entropy",
  );
const thrower = (source) =>
  function sealed() {
    throw sealedError(source);
  };

const OriginalDate = globalThis.Date;
const sealedDate = new Proxy(OriginalDate, {
  apply() {
    throw sealedError("Date()");
  },
  construct(target, argumentList, newTarget) {
    if (argumentList.length === 0) {
      throw sealedError("new Date()");
    }
    return Reflect.construct(target, argumentList, newTarget);
  },
  get(target, key, receiver) {
    return key === "now" ? thrower("Date.now") : Reflect.get(target, key, receiver);
  },
});
const sealedHrtime = thrower("process.hrtime");
sealedHrtime.bigint = thrower("process.hrtime.bigint");

// [object, property, replacement] for every clock and entropy source.
const sources = [
  [globalThis, "Date", sealedDate],
  [performance, "now", thrower("performance.now")],
  [process, "hrtime", sealedHrtime],
  [process, "uptime", thrower("process.uptime")],
  [Math, "random", thrower("Math.random")],
];
// Web Crypto's methods live on its prototype, which `globalThis.crypto` and
// `node:crypto`'s `webcrypto` share. `node:crypto.getRandomValues` is a
// non-configurable getter over that same method, so sealing the prototype
// covers all three.
const webCrypto = globalThis.crypto || nodeCrypto.webcrypto;
if (webCrypto) {
  const prototype = Object.getPrototypeOf(webCrypto);
  for (const name of ["getRandomValues", "randomUUID"]) {
    sources.push([prototype, name, thrower(`crypto.${name}`)]);
  }
}
for (const name of [
  "randomBytes",
  "randomFill",
  "randomFillSync",
  "randomInt",
  "randomUUID",
  "pseudoRandomBytes",
  "prng",
  "rng",
]) {
  if (name in nodeCrypto) {
    sources.push([nodeCrypto, name, thrower(`node:crypto.${name}`)]);
  }
}

let sealDepth = 0;
let saved = [];

function seal() {
  sealDepth += 1;
  if (sealDepth > 1) {
    return;
  }
  for (const [object, key, replacement] of sources) {
    const descriptor = Object.getOwnPropertyDescriptor(object, key);
    // A property that cannot be replaced would leave a source open while the
    // seal claims it is closed: refuse instead.
    Object.defineProperty(object, key, {
      value: replacement,
      writable: true,
      configurable: true,
      enumerable: descriptor ? descriptor.enumerable : false,
    });
    saved.push([object, key, descriptor]);
  }
}

function unsealAll() {
  for (const [object, key, descriptor] of saved.reverse()) {
    if (descriptor) {
      Object.defineProperty(object, key, descriptor);
    } else {
      delete object[key];
    }
  }
  saved = [];
  sealDepth = 0;
}

function unseal() {
  if (sealDepth === 0) {
    throw new Error("unseal without a matching seal");
  }
  sealDepth -= 1;
  if (sealDepth === 0) {
    unsealAll();
  }
}

// ---- The host --------------------------------------------------------------

const describe = (error) =>
  error instanceof Error ? error.stack || String(error) : String(error);

// `args` are the arguments that the module sees. `memory` returns the exported
// memory of the instance, which does not exist yet when the host is created.
export function createHost({ args, memory }) {
  const encoder = new TextEncoder();
  const decoder = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
  let status = null;
  let armed = null;
  let reported = false;
  let sections = null;

  // WebAssembly passes a u32 as a signed number. The memory is looked up in
  // each call, because growth detaches the earlier buffer.
  const range = (pointer, length) => {
    const start = pointer >>> 0;
    const size = length >>> 0;
    const { buffer } = memory();
    if (start + size > buffer.byteLength) {
      throw new RangeError(`${size} bytes at ${start} are outside the memory of the module`);
    }
    return new Uint8Array(buffer, start, size);
  };
  const copy = (pointer, length) => range(pointer, length).slice();
  const read = (pointer, length) => decoder.decode(range(pointer, length));
  const answer = (text, pointer, capacity) => {
    if (text === undefined) {
      return ABSENT;
    }
    const target = range(pointer, capacity);
    const bytes = encoder.encode(text);
    if (bytes.length <= target.length) {
      target.set(bytes);
    }
    return bytes.length;
  };

  // Rust orders names by UTF-8 bytes. JavaScript's default UTF-16 order
  // disagrees for supplementary characters. Sort only after a trap.
  const names = (values) => values.map((s) => Buffer.from(s))
    .sort(Buffer.compare).map((s) => `    ${s}\n`).join("");
  const failures = (message) => {
    const rows = [...sections.failed, [armed.name, message]];
    let body = "";
    for (const [name, text] of rows) {
      if (text) body += `---- ${name} stdout ----\n${text}\n`;
    }
    return "\nfailures:\n" + (body ? "\n" + body : "") +
      "\nfailures:\n" + names(rows.map(([name]) => name));
  };

  // The report that a failing case ends the run with.
  const report = (message) => {
    if (armed === null || reported) {
      return;
    }
    unsealAll();
    const elapsed = ((clock() - armed.started) / 1000).toFixed(2);
    const template = armed.report.split(ELAPSED_SLOT).join(elapsed);
    process.stdout.write(sections === null
      ? template.split(MESSAGE_SLOT).join(message)
      : template.replace(/\0(successes|failures)\0/g, (_, section) =>
          section === "successes"
            ? "\nsuccesses:\n\nsuccesses:\n" + names(sections.passed)
            : failures(message)));
    reported = true;
  };

  const imports = {
    thin_rust_testkit_host: {
      argCount: () => args.length,
      arg: (index, pointer, capacity) => answer(args[index >>> 0], pointer, capacity),
      envVar: (name, nameLength, pointer, capacity) => {
        const key = read(name, nameLength);
        if (key === "") {
          sections = { passed: [], failed: [], parent: sections, pending: armed };
          armed = null;
          return answer("sections-1", pointer, capacity);
        }
        return answer(process.env[key], pointer, capacity);
      },
      writeStdout: (pointer, length) => {
        process.stdout.write(copy(pointer, length));
      },
      writeStderr: (pointer, length) => {
        process.stderr.write(copy(pointer, length));
      },
      stdoutIsTerminal: () => (process.stdout.isTTY ? 1 : 0),
      nowMillis: () => clock(),
      seal,
      unseal,
      exit: (code) => {
        status = code;
      },
      arm: (name, nameLength, text, textLength, started) => {
        const value = read(text, textLength);
        const label = read(name, nameLength);
        if (sections !== null && value === "\0end\0") {
          armed = sections.pending;
          sections = sections.parent;
        } else if (sections !== null && value === "\0pass\0") {
          sections.passed.push(label);
        } else if (sections !== null && value.startsWith("\0fail\0")) {
          sections.failed.push([label, value.slice(6)]);
        } else {
          armed = { name: label, report: value, started };
        }
      },
      disarm: () => {
        armed = null;
      },
      fail: (pointer, length) => report(read(pointer, length)),
    },
    // Both look the global up in the call, so the seal reaches them.
    thin_rust_testkit_probe: {
      dateNow: () => Date.now(),
      mathRandom: () => Math.random(),
    },
  };

  // Call `start`, which runs `main` of the module, and return the exit status:
  // the one that the harness reported, or 101 for a module that traps, throws
  // or never reports one. A module that says nothing has proved nothing.
  const run = (start) => {
    try {
      start();
    } catch (error) {
      unsealAll();
      if (armed !== null) {
        report(`thread '${armed.name}' raised a JavaScript exception:\n${describe(error)}\n`);
      } else {
        process.stderr.write(
          `error: the module failed outside any test case:\n${describe(error)}\n`,
        );
      }
      return FAILURE_STATUS;
    }
    if (status === null) {
      process.stderr.write(
        "error: the module returned but never reported an exit status; a test binary for" +
          " this runner ends in thin_rust_testkit::harness::main\n",
      );
      return FAILURE_STATUS;
    }
    return status;
  };

  return { imports, run };
}
