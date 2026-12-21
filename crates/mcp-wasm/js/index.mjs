// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

// gmeow-mcp-wasm — the consumer GMEOW MCP engine over the wasm engine.
// The wasm-bindgen `init`/`mcp`/`version` are re-exported as-is; this wrapper adds the
// one-time async wasm instantiation the synchronous boundary cannot express.
//
// Naming: the sibling shims all call the instantiation helper `ready()`, and this module
// keeps that convention. The wasm module's OWN `ready()` export (is a gmeow.gts snapshot
// installed?) is therefore re-exported here as `loaded()` — one rename at the JS wrapper,
// rather than two different meanings for one name.

import wasmInit, { admit_artifact, install_scratch, init, mcp, ready as snapshotLoaded, version } from "./pkg/gmeow_mcp_wasm.js";

// Cache the in-flight instantiation PROMISE, not a post-resolution boolean: two
// callers that both reach `ready()` before the first `wasmInit()` resolves must share
// one instantiation, not each trigger a full wasm fetch/instantiate. On failure the
// cache is cleared so a later call can retry.
let _ready = null;

async function instantiate(wasmBytesOrUrl, scratchOpener) {
  if (wasmBytesOrUrl !== undefined) {
    await wasmInit({ module_or_path: wasmBytesOrUrl });
  } else if (typeof process !== "undefined" && process.versions?.node) {
    const { readFile } = await import("node:fs/promises");
    const { fileURLToPath } = await import("node:url");
    const wasmPath = fileURLToPath(new URL("./pkg/gmeow_mcp_wasm_bg.wasm", import.meta.url));
    await wasmInit({ module_or_path: await readFile(wasmPath) });
  } else {
    await wasmInit();
  }
  install_scratch(scratchOpener);
}

export function ready(wasmBytesOrUrl, scratchOpener = openScratch) {
  if (_ready === null) {
    _ready = instantiate(wasmBytesOrUrl, scratchOpener).catch((error) => {
      _ready = null;
      throw error;
    });
  }
  return _ready;
}

export { admit_artifact, init, install_scratch, loaded, mcp, version };

// The wasm module's own `ready()` — whether a snapshot has been installed by `init`.
function loaded() {
  return snapshotLoaded();
}

// Host-owned replay scratch. The bundle import stages its transformed frames, accepted
// rows and resolved quads here, in JavaScript memory held as fixed chunks, never in the
// module's linear memory. The module draws one object per staged stream from the opener.
const SCRATCH_CHUNK_BYTES = 1 << 20;

/** The default host scratch opener: a fresh, empty, chunked in-memory object per call. */
export function openScratch() {
  const chunks = [];
  let length = 0;
  return {
    len: () => length,
    readInto(position, view) {
      let done = 0;
      while (done < view.length && position + done < length) {
        const at = position + done;
        const offset = at % SCRATCH_CHUNK_BYTES;
        const count = Math.min(view.length - done, SCRATCH_CHUNK_BYTES - offset, length - at);
        view.set(chunks[Math.floor(at / SCRATCH_CHUNK_BYTES)].subarray(offset, offset + count), done);
        done += count;
      }
      return done;
    },
    writeAt(position, bytes) {
      let done = 0;
      while (done < bytes.length) {
        const at = position + done;
        const chunk = Math.floor(at / SCRATCH_CHUNK_BYTES);
        const offset = at % SCRATCH_CHUNK_BYTES;
        while (chunks.length <= chunk) chunks.push(new Uint8Array(SCRATCH_CHUNK_BYTES));
        const count = Math.min(bytes.length - done, SCRATCH_CHUNK_BYTES - offset);
        chunks[chunk].set(bytes.subarray(done, done + count), offset);
        done += count;
      }
      length = Math.max(length, position + bytes.length);
    },
    finish() {
      chunks.length = 0;
      length = 0;
    },
 };
}
