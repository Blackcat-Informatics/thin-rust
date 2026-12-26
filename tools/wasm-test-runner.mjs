// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

// The Cargo runner for test modules on thin_rust_testkit::harness that are
// built for wasm32-unknown-unknown:
//
//     node wasm-test-runner.mjs <module.wasm> [test arguments...]
//
// It exits with the status that the harness reports. tools/testkit.py observes
// it failing what it must fail.
import { readFileSync } from "node:fs";
import { createHost } from "./wasm-test-host.mjs";

const [file, ...args] = process.argv.slice(2);
if (!file) throw new Error("Pass the path to a WebAssembly test binary.");
const module = new WebAssembly.Module(readFileSync(file));
let instance;
const host = createHost({ args, memory: () => instance.exports.memory });
const missing = WebAssembly.Module.imports(module)
  .filter(({ module: from, name }) => !Object.hasOwn(host.imports[from] ?? {}, name))
  .map(({ module: from, name }) => `${from}.${name}`);
if (missing.length > 0) {
  throw new Error(`${file} imports what this runner does not supply: ${missing.join(", ")}`);
}
process.exitCode = host.run(() => {
  instance = new WebAssembly.Instance(module, host.imports);
  instance.exports.main?.(0, 0);
});
