// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

// Run a Rust executable for wasm32-unknown-unknown without any host imports.
import { readFileSync } from "node:fs";

const file = process.argv[2];
if (!file) throw new Error("Pass the path to a WebAssembly executable.");
const module = new WebAssembly.Module(readFileSync(file));
const { main } = new WebAssembly.Instance(module, {}).exports;
if (typeof main !== "function") throw new Error(`Missing main in ${file}`);
const status = main(0, 0);
if (status !== 0) throw new Error(`${file} returned ${status}, expected 0`);
