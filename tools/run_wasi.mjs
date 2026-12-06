// Run a wasm32-wasip1 binary under Node's built-in WASI (V8 = Chrome's
// engine, single-threaded, no browser timer coarsening). Used for the
// headless CPU simulation benchmark:
//   cargo build --release -p antsim --bin simbench --target wasm32-wasip1
//   node tools/run_wasi.mjs target/wasm32-wasip1/release/simbench.wasm --ants=1000,10000
// The binary gets its arguments only: no environment, no file system.
import { readFile } from "node:fs/promises";
import { WASI } from "node:wasi";
import { argv, exit } from "node:process";

const [path, ...args] = argv.slice(2);
if (!path) {
  console.error("usage: node tools/run_wasi.mjs <file.wasm> [args...]");
  exit(2);
}
const wasi = new WASI({ version: "preview1", args: [path, ...args], env: {}, returnOnExit: true });
const module = await WebAssembly.compile(await readFile(path));
const instance = await WebAssembly.instantiate(module, wasi.getImportObject());
exit(wasi.start(instance));
