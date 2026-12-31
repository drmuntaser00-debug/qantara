// Minimal WASI shim + WebAssembly runner used by tests/wasm.rs and the docs.
// Usage: node scripts/wasm_run.js file.wasm
const fs = require('fs');

const file = process.argv[2];
if (!file) {
  console.error('usage: node wasm_run.js <file.wasm>');
  process.exit(2);
}
const buf = fs.readFileSync(file);
let memory = null;

const imports = {
  wasi_snapshot_preview1: {
    fd_write(fd, iovs, iovs_len, nwritten) {
      const view = new DataView(memory.buffer);
      let written = 0;
      for (let i = 0; i < iovs_len; i++) {
        const ptr = view.getUint32(iovs + i * 8, true);
        const len = view.getUint32(iovs + i * 8 + 4, true);
        if (len > 0) {
          process.stdout.write(Buffer.from(new Uint8Array(memory.buffer, ptr, len)));
        }
        written += len;
      }
      view.setUint32(nwritten, written, true);
      return 0;
    },
  },
};

(async () => {
  const mod = await WebAssembly.compile(buf);
  const inst = await WebAssembly.instantiate(mod, imports);
  memory = inst.exports.memory;
  const entry = inst.exports._start || inst.exports.main;
  if (!entry) {
    throw new Error('module exports neither _start nor main');
  }
  entry();
})().catch((e) => {
  console.error('wasm error: ' + (e && e.message ? e.message : String(e)));
  process.exit(1);
});
