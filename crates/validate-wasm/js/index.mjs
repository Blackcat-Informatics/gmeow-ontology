// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

// gmeow-validate-wasm — the repo-free Tier-1 GMEOW validator over the wasm engine.
//
// EVERY wasm-bindgen-generated function (`bundle_dataset`/`gmn_codebook_digest`/
// `gmn_validate`/`validate`/`version`) is re-exported as-is; this wrapper adds only the
// one-time async wasm instantiation the synchronous wasm boundary cannot express,
// matching the `web` target's init contract. The re-export is TOTAL by contract — a
// shipped engine export that the package does not surface is a silent capability
// degradation, and the export-set-equality gate (`tests/exports.test.mjs` +
// `crates/gmeow-dev-cli/tests/npm_packaging_contract.rs`) refuses it.

import init, {
  bundle_dataset,
  gmn_codebook_digest,
  gmn_validate,
  install_scratch,
  validate,
  version,
} from "./pkg/gmeow_validate_wasm.js";

// Cache the in-flight instantiation PROMISE, not a post-resolution boolean: two
// callers that both reach `ready()` before the first `init()` resolves must share
// one instantiation, not each trigger a full wasm fetch/instantiate. On failure the
// cache is cleared so a later call can retry.
let _ready = null;

async function instantiate(wasmBytesOrUrl, scratchOpener) {
  if (wasmBytesOrUrl !== undefined) {
    await init({ module_or_path: wasmBytesOrUrl });
  } else if (typeof process !== "undefined" && process.versions?.node) {
    const { readFile } = await import("node:fs/promises");
    const { fileURLToPath } = await import("node:url");
    const wasmPath = fileURLToPath(
      new URL("./pkg/gmeow_validate_wasm_bg.wasm", import.meta.url),
    );
    await init({ module_or_path: await readFile(wasmPath) });
  } else {
    await init();
  }
  install_scratch(scratchOpener);
}

/**
 * Instantiate the wasm module. Idempotent and single-flighted: concurrent callers
 * share one instantiation. In Node the wasm bytes are read from the colocated file;
 * in a browser, pass the bytes/URL (or omit to fetch the colocated `.wasm`). Must be
 * awaited once before `validate` / `version` are used.
 */
export function ready(wasmBytesOrUrl, scratchOpener = openScratch) {
  if (_ready === null) {
    _ready = instantiate(wasmBytesOrUrl, scratchOpener).catch((error) => {
      _ready = null;
      throw error;
    });
  }
  return _ready;
}

export { bundle_dataset, gmn_codebook_digest, gmn_validate, install_scratch, validate, version };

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
