/* tslint:disable */
/* eslint-disable */

/**
 * The identifier of the segment this image defers, as it appears in the
 * `mcp.segment-not-loaded` signal's `segment` field.
 *
 * A host maps this to the module it must load; exporting it means the mapping keys off
 * the engine's own constant rather than a string the JS layer hard-codes.
 */
export function deferred_segment(): string;

/**
 * The segment that serves `tool`, as it appears in the `mcp.segment-not-loaded` signal.
 *
 * There is more than one tier below core now: the whole-bundle CHASE is its own, because a
 * 32-bit host cannot finish it for any input. A host routing a deferral must key off the
 * tool it asked for, not off a single name — [`deferred_segment`] answers for the reasoning
 * tier alone and cannot speak for the chase.
 */
export function deferred_segment_for(tool: string): string;

/**
 * The tools a NAMED segment serves — what a host gets by loading that one module.
 *
 * Narrower than [`deferred_tools`], which is everything this image defers across every tier.
 */
export function deferred_segment_tools(segment: string): string;

/**
 * The tool names this image DEFERS, as a JSON array of strings.
 *
 * The host reads this ONCE, at load, so it can decide to pre-fetch the reasoning segment
 * (say, because the user's first click is a proof) instead of discovering the need
 * mid-frame. It is the same list the deferral signal names, read off the engine's single
 * declaration ([`gmeow_mcp::REASONING_SEGMENT_TOOLS`]) rather than restated here — a
 * second copy in JS would be the exact drift this crate must not introduce.
 */
export function deferred_tools(): string;

/**
 * Load a `gmeow.gts` snapshot and build the LEAN core MCP engine over it.
 *
 * `snapshot` is the raw bundle bytes — the identical artifact the native `gmeow mcp`
 * embeds, the docs site serves, and the full browser segment loads. The bytes are parsed
 * to the carrier dataset, the bundle view is folded, and the builtin tool/resource
 * surface is assembled exactly as [`gmeow_mcp::McpServer::from_snapshot`] does natively;
 * the ONLY difference is [`SegmentSet::core`], which routes the reasoning-segment tools
 * to the deferral signal.
 *
 * Calling this again REPLACES the engine wholesale (a new bundle is a new session).
 *
 * The replacement is ORDERED: the installed engine is dropped BEFORE the new one is
 * built, so a failed load leaves no engine at all — [`ready`] reports `false` and [`mcp`]
 * refuses frames — rather than leaving the PREVIOUS session's bundle serving. The
 * alternative ordering (build, then install on success) reads as safer and is the exact
 * opposite: it makes a failed re-`init` invisible, and the caller who asked for a new
 * bundle keeps getting answers from the old one's data.
 *
 * # Errors
 *
 * Throws a JS exception if the snapshot does not read as a GTS bundle, if the startup
 * language is unresolvable, or if the builtin surface does not assemble.
 */
export function init(snapshot: Uint8Array | number[]): void;

/**
 * Install the JavaScript host's scratch opener before any bundle is read.
 *
 * `opener` is a function returning a fresh host-owned scratch object on every call; the
 * bundle import stages its frames, rows and quads in those objects, so none of that
 * scratch occupies linear memory. The package entry installs the host's opener from
 * `ready`.
 *
 * # Errors
 *
 * Throws a JS exception when `opener` is not a function, or when called outside the
 * WebAssembly build, which has no JavaScript host.
 */
export function install_scratch(opener: any): void;

/**
 * Handle ONE JSON-RPC 2.0 frame and return the response frame.
 *
 * `request_json` is a single MCP request object (`initialize`, `tools/list`,
 * `resources/list`, `tools/call`, `resources/read`, `shutdown`, or a
 * `notifications/*` notification). The return is the serialized response frame — or
 * the EMPTY string for a notification, which by protocol has no response. Protocol
 * and tool errors are reported IN the frame (a JSON-RPC `error` member, or a tool
 * envelope with `isError: true`), exactly as native, and are therefore not JS
 * exceptions: a tool that fails is a successful protocol exchange.
 *
 * A frame naming a deferred tool likewise comes back IN the frame, as the structured
 * `mcp.segment-not-loaded` envelope — the host's cue to load the reasoning segment and
 * send this very string to the full engine.
 *
 * # Errors
 *
 * Throws a JS exception only when no snapshot has been loaded — the one condition
 * that is not expressible as a protocol response, since without a bundle there is no
 * server to answer for. Call [`init`] first; [`ready`] reports whether that happened.
 */
export function mcp(request_json: string): string;

/**
 * Whether a snapshot has been loaded and the engine is ready to take frames.
 *
 * `false` before the first successful [`init`] (and after an [`init`] that failed —
 * a failed load leaves NO engine installed rather than a half-built one).
 */
export function ready(): boolean;

/**
 * The engine version (the crate's SemVer), exposed to JS as `version()`.
 *
 * A liveness probe for the wasm build: importing the module and calling `version()`
 * proves it instantiated and the MCP engine linked. It does NOT require [`init`] —
 * version is a property of the image, not of a loaded bundle.
 */
export function version(): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly deferred_segment: (a: number) => void;
    readonly deferred_segment_for: (a: number, b: number, c: number) => void;
    readonly deferred_segment_tools: (a: number, b: number, c: number) => void;
    readonly deferred_tools: (a: number) => void;
    readonly init: (a: number, b: number, c: number) => void;
    readonly install_scratch: (a: number, b: any) => void;
    readonly install_sparql_host: () => void;
    readonly mcp: (a: number, b: number, c: number) => void;
    readonly ready: () => number;
    readonly version: (a: number) => void;
    readonly __wbindgen_export: (a: number, b: number) => number;
    readonly __wbindgen_export2: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_export3: (a: number, b: number, c: number) => void;
    readonly __wbindgen_export4: (a: number) => void;
    readonly __wbindgen_export5: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_add_to_stack_pointer: (a: number) => number;
    readonly __wbindgen_export6: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
