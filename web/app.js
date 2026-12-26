import init, { build_and_inspect_tar } from "./pkg/cli_tar.js";

const statusEl = document.getElementById("wasmStatus");
const terminalEl = document.getElementById("terminalOut");
const inputEl = document.getElementById("inputText");
const mEntries = document.getElementById("mEntries");
const mBytes = document.getElementById("mBytes");
const mBlocks = document.getElementById("mBlocks");
let ready = false;

function run() {
  if (!ready) return;
  const res = JSON.parse(build_and_inspect_tar(inputEl.value));
  if (!res.ok) {
    terminalEl.textContent = `cli-tar: ${res.error}`;
    return;
  }
  mEntries.textContent = String(res.entries);
  mBytes.textContent = res.bytes.toLocaleString();
  mBlocks.textContent = String(res.blocks);
  terminalEl.textContent = res.report;
}

inputEl.addEventListener("input", run);
document.getElementById("runBtn").addEventListener("click", run);

init().then(() => {
  ready = true;
  statusEl.textContent = "Rust WASM Ready";
  statusEl.classList.add("ready");
  run();
}).catch((err) => {
  statusEl.textContent = "WASM Load Error";
  terminalEl.textContent = String(err);
});
