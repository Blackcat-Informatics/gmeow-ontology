// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * Instantiate the wasm module. Idempotent and single-flighted: concurrent callers share
 * one instantiation. In Node the wasm bytes are read from the colocated file; in a
 * browser pass the bytes/URL, or omit to fetch the colocated `.wasm`. Must be awaited
 * once before any other export is used.
 */
export function ready(wasmBytesOrUrl?: BufferSource | URL | string, scratchOpener?: () => HostScratch): Promise<void>;

/**
 * Install a `gmeow.gts` snapshot into the engine. Must be called once (after `ready()`)
 * before any frame is dispatched. Throws if the snapshot cannot be read.
 */
export function init(snapshot: Uint8Array): void;

/**
 * Whether a `gmeow.gts` snapshot has been installed by `init`. This is the wasm module's
 * OWN `ready()` export, renamed at this wrapper so `ready()` can keep the sibling shims'
 * instantiation meaning.
 */
export function loaded(): boolean;

/**
 * Dispatch ONE JSON-RPC MCP request frame and return the response frame, as strings.
 * Throws if no snapshot is installed or the frame cannot be processed.
 */
export function mcp(request_json: string): string;

/** Admit the complete native artifact before rendering or recording its facets. */
export function admit_artifact(bytes: Uint8Array): string;

/** The engine version (the crate's SemVer). */
export function version(): string;

/**
 * Scratch the JavaScript host owns. The bundle import stages its frames, rows and quads
 * in objects drawn from the host's opener, so none of that scratch occupies the module's
 * linear memory. `view` and `bytes` are valid only for the duration of the call.
 */
export interface HostScratch {
  /** Current length in bytes. */
  len(): number;
  /** Fill `view` from `position`; return the byte count, zero at the end. */
  readInto(position: number, view: Uint8Array): number;
  /** Copy `bytes` to `position`, growing the object when needed. */
  writeAt(position: number, bytes: Uint8Array): void;
  /** Release the object after a successful import. */
  finish(): void;
}

/** Install the host's scratch opener; `ready()` installs `openScratch` by default. */
export function install_scratch(opener: () => HostScratch): void;

/** The default host scratch opener: a fresh, empty, chunked in-memory object per call. */
export function openScratch(): HostScratch;
