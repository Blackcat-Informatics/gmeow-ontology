// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! `gmeow-cli` — the consumer/wheel-only `gmeow` command surface.
//!
//! This crate is the shippable CLI a wheel installs: every subcommand it exposes
//! runs WITHOUT the repository (the `gmeow` vs `gmeow-dev` razor). It is a single
//! self-contained, repo-free binary — the canonical `generated/dist/gmeow.gts`
//! snapshot is embedded in the binary and registered with [`register_shipped_bundle`], so every command that
//! defaults to "the bundle" reads those baked-in bytes unless the user passes a
//! file or `--gts`.
//!
//! The command bodies are thin: each one marshals its inputs and delegates to an
//! already-native backend (`gmeow_docs`, `gmeow_validate`, `gmeow_pipeline`,
//! `gmeow_music`, `purrdf`). The console convention is the shared one from
//! [`gmeow_cli_core`]: product results → stdout, errors/diagnostics → stderr,
//! exit `0` on success, `1` on a handled failure, `2` for usage errors,
//! `3` for an undecided or unsupported operation, and
//! `music` / `affect` / `math` engine exits.

mod commands;
mod error;
mod gmn;
mod output;
mod passthrough;

pub use gmn::{DecodeFormat, DigestFormat};

use std::path::PathBuf;
use std::sync::OnceLock;

use gmeow_cli_core::ConsoleMode;

/// The canonical GMEOW snapshot every command defaults to: the whole ontology and
/// transforms folded into one GTS bundle.
///
/// The library does not embed the bundle. The `gmeow` binary embeds the staged
/// `generated/dist/gmeow.gts` with `include_bytes!` and passes it to
/// [`register_shipped_bundle`] before any command runs, so the shipped binary
/// stays self-contained. Library consumers that run bundle-backed commands
/// register the bytes they hold the same way.
static SHIPPED_BUNDLE: OnceLock<&'static [u8]> = OnceLock::new();

/// Registers the shipped bundle bytes. Call it once, before any command reads
/// [`shipped_bundle`].
///
/// # Panics
/// Panics when a bundle is already registered: the shipped bundle is one value
/// for the process, and a second registration would silently change which
/// snapshot the commands read.
pub fn register_shipped_bundle(bytes: &'static [u8]) {
    assert!(
        SHIPPED_BUNDLE.set(bytes).is_ok(),
        "the shipped bundle was registered twice in one process"
    );
}

/// The registered shipped bundle bytes.
///
/// # Panics
/// Panics when no bundle was registered. A command that defaults to the shipped
/// bundle cannot run without one, so the caller that owns the process registers
/// it before dispatch.
#[must_use]
pub fn shipped_bundle() -> &'static [u8] {
    #[cfg(test)]
    if SHIPPED_BUNDLE.get().is_none() {
        // Unit tests of this crate read the bundle from the staged path that
        // `build.rs` resolved, so the test binary carries no embedded copy.
        let bytes = std::fs::read(env!("GMEOW_BUNDLE_PATH")).expect(
            "read the staged bundle named by GMEOW_BUNDLE_PATH; run `make check` to materialize it",
        );
        let _ = SHIPPED_BUNDLE.set(Box::leak(bytes.into_boxed_slice()));
    }
    SHIPPED_BUNDLE
        .get()
        .copied()
        .expect("no shipped bundle is registered; the gmeow binary registers it in main")
}

/// The embedded GMN codebook the default `gmeow gmn` codec decodes, resolved by
/// `build.rs` through `GMEOW_CODEBOOK_PATH` under the same absent/empty guard as
/// the bundle. `gmeow version --verbose` digests these exact bytes.
pub const GMN_CODEBOOK: &[u8] = include_bytes!(env!("GMEOW_CODEBOOK_PATH"));

/// The GMEOW IRI namespace the discipline checks and term catalog key on.
pub(crate) const NAMESPACE: &str = "https://blackcatinformatics.ca/gmeow/";

::gmeow_cli_core::cli_choices! {
/// The `describe` output serialization — the CLI spelling of
/// [`gmeow_docs::card::CardFormat`].
#[derive(Debug, Clone, Copy, Default)]
pub enum DescribeFormat {
    /// Human-facing Markdown prose (the default).
    #[default]
    Prose = "prose",
    /// Pretty JSON of the term card (the `card.json` shape).
    Json = "json",
    /// TOON (Token-Oriented Object Notation) — compact, token-efficient output for
    /// LLM/agent consumers.
    Toon = "toon",
}
}

impl From<DescribeFormat> for gmeow_docs::card::CardFormat {
    fn from(format: DescribeFormat) -> Self {
        match format {
            DescribeFormat::Prose => gmeow_docs::card::CardFormat::Prose,
            DescribeFormat::Json => gmeow_docs::card::CardFormat::Json,
            DescribeFormat::Toon => gmeow_docs::card::CardFormat::Toon,
        }
    }
}

::gmeow_cli_core::cli_choices! {
/// The output serialization every structured `gmeow logic` reader shares
/// (`fragments`, `frontier`, `explain`, `refine`, `saga`).
///
/// ONE convention, not one per verb: a derived frontier that an agent runtime must
/// read back into a graph is the same kind of product as the decidability manifest,
/// and giving each verb its own flag name would make the machine-readable surface
/// discoverable only verb by verb.
#[derive(Debug, Clone, Copy, Default)]
pub enum OutputFormat {
    /// Deterministic, greppable human-readable text (the default).
    #[default]
    Text = "text",
    /// Pretty JSON carrying the FULL derived content — every row with its
    /// provenance split, every witness, and the run's outcome — so a derived
    /// result can flow back into a graph instead of ending at a terminal.
    Json = "json",
}
}

::gmeow_cli_core::cli_fields! {
/// The `gmeow` consumer CLI.
#[derive(Debug)]
pub struct Cli {
    /// The console output surface (flag > `GMEOW_CONSOLE` env > auto).
    pub console: Option<ConsoleMode> => ["console"; global()],

    /// Language(s) for emitted labels and definitions: a BCP-47 tag (`en`, `zh`,
    /// `fr`) or an internal tag (`x-gmeow-english`). Comma-separated for multiple.
    /// Overrides `GMEOW_LANG`; an empty value (`--lang ''`) selects the default
    /// English carrier.
    pub lang: Option<String> => ["lang"; global()],
}
@subcommand pub command: Commands;
}

::gmeow_cli_core::cli_commands! {
/// The consumer subcommands.
#[derive(Debug)]
pub enum Commands {
    /// Trace a claim's readings, arguments, measurements and evidence in each graph.
    Trace = "trace" {
        /// Full IRI of the subject to trace.
        iri: String => [;],
        /// Read this snapshot instead of the embedded bundle.
        gts: Option<PathBuf> => ["gts";],
        /// Render text or JSON.
        format: OutputFormat => ["format"; short('f'), default_value("text")],
    },
}
@flatten {
    Core(CoreCommands),
    Engine(EngineCommands),
}
}

::gmeow_cli_core::cli_commands! {
/// The inspection, validation and conversion subcommands.
#[derive(Debug)]
pub enum CoreCommands {
    /// Print the gmeow package version; `--verbose` adds the full build identity.
    Version = "version" {
        /// Also report the source revision and tree state, the purrdf version, the
        /// SHA-256 and size of the embedded bundle and codebook, and the target,
        /// CPU baseline, target features, profile and compiler of this build.
        verbose: bool => ["verbose";],
        /// Serialization of the `--verbose` identity.
        format: OutputFormat => ["format"; short('f'), default_value("text"), requires(&["verbose"])],
    },
    /// Show a summary of a GMEOW ontology snapshot (default: the bundle).
    Info = "info" {
        /// GTS snapshot to inspect (default: bundled gmeow.gts).
        file: Option<PathBuf> => [;],
    },
    /// Inspect the MEDIUM axis of a GTS artifact: the declared media, the shipped
    /// zstd dictionaries, the envelopes, and the measured cost of each dictionary.
    Medium = "medium" {
        @subcommand command: MediumCommands;
    },
    /// Verify GTS signatures, the reasoned deep-semantic pass, and the source-free
    /// ontology-completeness checks, rendered as one proof-carrying report.
    Verify = "verify" {
        /// GTS snapshot to verify (default: bundled gmeow.gts).
        file: Option<PathBuf> => [;],
        /// Out-of-band armored OpenPGP public key (overrides the embedded key).
        trusted_key: Option<PathBuf> => ["trusted-key";],
        /// Permit unsigned local snapshots.
        allow_unsigned: bool => ["allow-unsigned";],
        /// Output for the unified report: `human`, `sarif`, or `json`.
        format: String => ["format"; short('f'), default_value("human")],
        /// Opt-in Tier-2 native semantic pass (reasoning) over the bundle,
        /// mirroring `validate --deep`. Plain `verify` never reasons.
        deep: bool => ["deep";],
    },
    /// Consumer verification of a signed release bundle.
    VerifyReleaseBundle = "verify-release-bundle" {
        /// Signed release bundle; its adjacent .ingestion.cbor companion is required.
        bundle: PathBuf => ["bundle";],
        /// Optional out-of-band trusted Ed25519 OpenPGP PUBLIC certificate.
        public_key: Option<PathBuf> => ["public-key";],
        /// Also require the bundle to carry dictionary evidence records (the strict form the
        /// pre-publish check uses). Without it only a positively stale record is refused, so
        /// this command verifies an authentic earlier release that predates the records.
        /// The `gmeow medium` readers of realization records do not: they require the
        /// evidence fields and refuse such a bundle.
        require_dictionary_evidence: bool => ["require-dictionary-evidence";],
    },
    /// Report the substrate reconciliation from the embedded bundle (no repo): what
    /// engine produced this bundle, what it embeds, and whether the claim sites agree.
    Substrate = "substrate" {
        /// Read from this `.gts` package instead of the embedded bundle.
        gts: Option<PathBuf> => ["gts";],
        /// Only report this component (by canonical name, e.g. `purrdf`).
        component: Option<String> => ["component";],
        /// Only report this claim dimension (e.g. `CrateVersion`, `GitRev`).
        dimension: Option<String> => ["dimension";],
        /// Output serialization: `human` (default) or `json`.
        format: String => ["format"; short('f'), default_value("human")],
    },
    /// Describe a GMEOW term as useful prose from a GTS snapshot.
    Describe = "describe" {
        /// A GMEOW term across any grounding namespace: a registered CURIE
        /// (`gmeow:Entity`, `logic:Formula`, `math:Function`, `lang:Denotation`),
        /// the full IRI, a bare local name, or a unique case-insensitive prefix. A
        /// bare local name that names terms in more than one namespace is reported
        /// as ambiguous (never silently resolved) — qualify it with its CURIE.
        term: String => [;],
        /// Describe from this `.gts` package instead of the bundle.
        gts: Option<PathBuf> => ["gts";],
        /// Output serialization: `prose` (Markdown, default), `json`, or `toon`.
        format: DescribeFormat => ["format"; short('f'), default_value("prose")],
    },
    /// Validate RDF data against the bundle, or a JSON/YAML instance against a schema.
    Validate = "validate" {
        /// RDF data or a JSON/YAML instance.
        instance: PathBuf => [;],
        /// JSON Schema to validate against (forces JSON-Schema instance mode).
        schema: Option<PathBuf> => ["schema"; short('s')],
        /// Output for RDF conformance: `human`, `sarif`, or `json`.
        format: String => ["format"; short('f'), default_value("human")],
        /// Opt-in Tier-2 native semantic pass over your data merged with the bundle.
        deep: bool => ["deep";],
    },
    /// Build derived serializations from a GTS snapshot.
    Build = "build" {
        /// Output directory for derived serializations.
        out: PathBuf => ["out"; short('o'), default_value("dist/bundle")],
        /// GTS snapshot to serialize (default: bundled snapshot).
        gts: Option<PathBuf> => ["gts";],
    },
    /// Project GMEOW to a pure schema.org / FOAF / vCard / … profile.
    Project = "project" {
        /// A GMEOW data file (.ttl), a transpiled `.gts` to filter, or nothing
        /// for the bundled snapshot.
        source: Option<PathBuf> => [;],
        /// View/profile: `gmeow`, `all`, `maximal`, or a vocabulary profile.
        profile: String => ["profile"; default_value("gmeow")],
        /// Output directory.
        out: PathBuf => ["out"; short('o'), default_value("dist/project")],
        /// Output serialization: `turtle`, or `yaml-ld` for the bundled claim
        /// corpus's YAML-LD-star projection (the RDF 1.2 statement layer).
        format: String => ["format"; short('f'), default_value("turtle")],
    },
    /// Transpile consumer RDF → pure GMEOW → MAXIMAL multi-vocab.
    Transpile = "transpile" {
        /// A non-GMEOW source RDF file, an OKF bundle directory, or `-` for stdin.
        source: PathBuf => [;],
        /// Output directory (default `dist/transpile/<stem>/`).
        out: Option<PathBuf> => ["out"; short('o')],
        /// Projection profiles for the maximal pass: `all` or `name,…`.
        profiles: String => ["profiles"; default_value("all")],
    },
    /// Export flat consumer views from a GTS snapshot.
    Export = "export" {
        /// Output directory.
        out: PathBuf => ["out"; short('o'), default_value("dist/export")],
        /// GTS snapshot to export (default: bundled snapshot).
        gts: Option<PathBuf> => ["gts";],
    },
    /// Transcode RDF 1.2 with loss records. Conforming GTS identity preserves every blob;
    /// nonconforming blob-bearing GTS refuses, while blob-free GTS can be re-emitted.
    Convert = "convert" {
        /// Input RDF document, or `-` to read from stdin.
        source: String => [;],
        /// Source codec.
        from: String => ["from";],
        /// Target codec.
        to: String => ["to";],
        /// Output path (default: stdout).
        out: Option<PathBuf> => ["out"; short('o')],
        /// Write the realized loss ledger (JSON) here (default: stderr summary).
        loss_report: Option<PathBuf> => ["loss-report";],
        /// Base IRI for relative-IRI resolution.
        base: Option<String> => ["base";],
    },
    /// Generate CrossRef DOI deposit XML from bundled self-description data.
    Crossref = "crossref" {
        /// Output XML path.
        out: PathBuf => ["out"; short('o'), default_value("dist/crossref-deposit.xml")],
        /// GTS snapshot with self-description metadata.
        gts: Option<PathBuf> => ["gts";],
    },
    /// Explain a diagnostic witness by its stable fingerprint IRI (a finding) or
    /// anchor IRI (a cluster): print its provenance DAG plus the substrate algebra
    /// (gate verdict, minimal fatal cut, anchor cluster, and any Belnap gluts).
    Explain = "explain" {
        /// A finding fingerprint IRI or an anchor IRI from `graph/diagnostics`.
        target_iri: String => [;],
        /// GTS snapshot to read diagnostics from (default: bundled gmeow.gts).
        file: Option<PathBuf> => ["file";],
    },
    /// Start the consumer-safe GMEOW MCP server (stdio transport).
    Mcp = "mcp",
}
}

::gmeow_cli_core::cli_commands! {
/// The reasoning, domain-pack and conformance subcommands.
#[derive(Debug)]
pub enum EngineCommands {
    /// GTS container tools, run in-process (no other program is started): `info`,
    /// `verify`, `heads`, `extract-key`, `ls`, `fold`. Each reads FILE, or the
    /// embedded bundle when none is given.
    Gts = "gts" {
        @subcommand command: GtsCommands;
    },
    /// GMEOW music-package projection tools.
    Music = "music" {
        @subcommand command: MusicCommands;
    },
    /// GMEOW affect-intensity geometry tools.
    Affect = "affect" {
        @subcommand command: AffectCommands;
    },
    /// `math:` ingestion bridges: lift a REAL external mathematical artifact into the
    /// shipped `math:` codomain.
    Math = "math" {
        @subcommand command: MathCommands;
    },
    /// Exact financial calculations with authenticated recipes and native proof.
    Finance = "finance" {
        @subcommand command: FinanceCommands;
    },
    /// Conjecture-and-refutation tools over the `logic:` engine.
    Conjecture = "conjecture" {
        @subcommand command: ConjectureCommands;
    },
    /// Authoring-candidate propose/verify seam: submit a verdict-gated candidate to the
    /// append-only candidate library, withdraw one, or list what has been admitted.
    Candidate = "candidate" {
        @subcommand command: CandidateCommands;
    },
    /// Decide whether a premise RDF graph ENTAILS a conclusion (`A ⊨ C`), natively,
    /// by refutation over the DL consistency calculus. Prints `entailed`,
    /// `not-entailed`, or an honest `gap:<shape>` when the conclusion is outside the
    /// soundly-refutable fragment. Syntax is inferred from each file's extension
    /// (`.ttl`, `.nt`, `.nq`, `.rdf`/`.owl`/`.xml`, `.trig`).
    Entails = "entails" {
        /// The premise RDF graph `A`.
        premise: PathBuf => [;],
        /// The conclusion RDF graph `C`.
        conclusion: PathBuf => [;],
        /// Output serialization.
        format: OutputFormat => ["format"; short('f'), default_value("text")],
        /// Apply the typed gate-exit contract.
        gate: bool => ["gate";],
    },
    /// Decide whether an ontology has a model (OWL 2 Direct-Semantics consistency),
    /// natively over the purrdf DL reasoner. The input is read in OWL/RDFS spelling
    /// only. Asserted `logic:` predicates and types return unsupported. Use
    /// `gmeow prove` for a canonical selection. Prints the three-valued verdict
    /// (`true` / `false` / `unknown`), the completeness of the run, its measured
    /// cost, and every construct boundary the reverse mapping could not turn into a
    /// DL clause. Syntax is inferred from the file's extension (`.ttl`, `.nt`,
    /// `.nq`, `.rdf`/`.owl`/`.xml`, `.trig`).
    Consistency = "consistency" {
        /// The ontology RDF graph to test for a model.
        ontology: PathBuf => [;],
        /// Narrow the per-decision tableau step cap (clamped to the reasoner's
        /// size-derived ceiling; it can only LOWER the budget, never raise it). Exposes the
        /// deterministic budget-exhausted path: a small cap makes the reasoner report the
        /// honest `unknown` verdict (exit 0) rather than a fabricated `true`/`false`.
        step_cap: Option<u64> => ["step-cap";],
        /// Output serialization.
        format: OutputFormat => ["format"; short('f'), default_value("text")],
        /// Apply the typed gate-exit contract.
        gate: bool => ["gate";],
    },
    /// Prove a typed goal against the embedded canon, or decide the
    /// consistency of a supplied `logic:` source selection in-process.
    ///
    /// A single JSON request supplies positive ground premises and a goal.
    /// With RDF source inputs, consistency follows GMEOW native `logic:` semantics.
    /// The native rule engine reads the whole selection; the OWL 2 DL tableau reads
    /// its OWL view as a second refuter. The verdict is exactly one of
    /// `consistent`, `inconsistent` or `not-decided`: a clash found by either
    /// engine is `inconsistent`; `consistent` requires a completed native closure,
    /// a complete source admission and an empty native-accounting drop list;
    /// everything else is `not-decided`, with every construct the native engine
    /// did not decide listed as a drop. The OWL leg's own state is reported beside
    /// the verdict and never changes a native `consistent`. A native `consistent`
    /// is reproduced by re-running on the same inputs; a native `inconsistent`
    /// carries its law and witness premises. No external program is run and no
    /// wall clock is read.
    Prove = "prove" {
        /// One JSON goal request for the embedded canon or RDF source documents to compose.
        inputs: Vec<PathBuf> => [; required_unless("dir")],
        /// Recursively add `module.ttl` and `*.logic.ttl` below this corpus root.
        dir: Option<PathBuf> => ["dir";],
        /// Compose these explicit module IRIs, their actual imports and top-level obligations into one theory. Repeat for multiple roots.
        modules: Vec<String> => ["module";],
        /// Native derivation-step allowance. Reaching it yields `not-decided`.
        max_steps: Option<u64> => ["max-steps"; conflicts(&["check_proof"])],
        /// Narrow the tableau's per-decision step cap (it can only lower the
        /// size-derived ceiling). Reaching it leaves the OWL leg `not-decided`; the
        /// verdict still follows the native engine.
        step_cap: Option<u64> => ["step-cap";],
        /// Output serialization.
        format: OutputFormat => ["format"; short('f'), default_value("text")],
        /// Apply the evidence gate: native attestations exit 3, including decided
        /// verdicts. Malformed input exits 4 and execution failure exits 5.
        gate: bool => ["gate"; conflicts(&["check_proof"])],
        /// Write the complete machine-readable report regardless of stdout format.
        evidence_out: Option<PathBuf> => ["evidence-out";],
        /// Write the encoded OWL 2 DL tableau proof; the report carries its digest.
        proof_out: Option<PathBuf> => ["proof-out"; conflicts(&["check_proof"])],
        /// Replay an OWL-leg proof written by `--proof-out` against the same inputs
        /// without a new solver decision, and print the claim it certifies (for
        /// example `owl-view-consistent`). Exit 0 when it replays, 1 when it is
        /// rejected. The native engine has no proof file: re-run `gmeow prove` on
        /// the same inputs to reproduce its verdict.
        check_proof: Option<PathBuf> => ["check-proof";],
        /// Export the TPTP FOF projection of the selection to this path. No prover
        /// is run; a blocked projection writes no file and lists its blockers.
        out: Option<PathBuf> => ["out"; conflicts(&["check_proof"])],
    },
    /// Certify an ontology against the OWL 2 profiles (EL, QL, RL, DL, Full),
    /// natively over the purrdf profile checker. Prints every profile the ontology
    /// is provably in and every structural violation blocking the others. A clean
    /// certification proves membership; a violation proves only that the cheap
    /// syntactic check failed. Syntax is inferred from the file's extension.
    Profile = "profile" {
        /// The ontology RDF graph to certify.
        ontology: PathBuf => [;],
    },
    /// Classify an ontology: print the subsumption hierarchy over its named classes,
    /// natively over the purrdf DL reasoner. Emits every established subsumption
    /// (`subsumption C D`), the transitive reduction (`direct C D`), every
    /// equivalence (`equivalence C D`), every class forced empty (`unsatisfiable C`),
    /// and the run's completeness + measured cost. The transitive reduction is
    /// emitted only for a fully decided run; otherwise it is withheld with an
    /// `owl-directness-unavailable` diagnostic. Syntax is inferred from the file's
    /// extension.
    Classify = "classify" {
        /// The ontology RDF graph to classify.
        ontology: PathBuf => [;],
        /// Output serialization.
        format: OutputFormat => ["format"; short('f'), default_value("text")],
        /// Apply the typed gate-exit contract.
        gate: bool => ["gate";],
    },
    /// Realize an ontology: print the entailed types of its named individuals,
    /// natively over the purrdf DL reasoner. Emits every established type
    /// (`type a C`), the most-specific ones (`direct-type a C`), and the run's
    /// completeness + measured cost. Most-specific types are emitted only for a fully
    /// decided run; otherwise they are withheld with an `owl-directness-unavailable`
    /// diagnostic. Syntax is inferred from the file's extension.
    Realize = "realize" {
        /// The ontology RDF graph to realize.
        ontology: PathBuf => [;],
        /// Output serialization.
        format: OutputFormat => ["format"; short('f'), default_value("text")],
        /// Apply the typed gate-exit contract.
        gate: bool => ["gate";],
    },
    /// Extract the syntactic-locality module of an ontology for a seed signature,
    /// natively over the purrdf module extractor. Emits the method, the kept-axiom
    /// count, the signature the fixpoint closed to (`signature IRI`), and every
    /// triple kept conservatively rather than by exact locality
    /// (`conservative-keep S P`). Syntax is inferred from the file's extension.
    Module = "module" {
        /// The ontology RDF graph to extract a module from.
        ontology: PathBuf => [;],
        /// A seed-signature IRI (repeat for several). The module closes over these.
        seed: Vec<String> => ["seed"; required()],
        /// The locality notion: `bot` (⊥), `top` (⊤), or `star` (the smallest sound
        /// `⊥⊤*` module). Defaults to `star`.
        method: String => ["method"; default_value("star")],
    },
    /// Native `logic:` reasoning-engine tools, driven directly over authored
    /// `logic:` cells (no repository or pipeline run required).
    Logic = "logic" {
        @subcommand command: LogicCommands;
    },
    /// Inspect and execute the canonical correspondence calculus from the embedded
    /// bundle, or check a finite presentation merge from caller-owned logic source.
    Correspondence = "correspondence" {
        @subcommand command: CorrespondenceCommands;
    },
    /// GMEOW slice-quality tools: score an external slice directory against the embedded bundle.
    Slice = "slice" {
        @subcommand command: SliceCommands;
    },
    /// External documentation distribution tools: the checkout-free consumer twin
    /// of the release-time docs distribution — dogfoods the distribution catalog
    /// and verifies the content-addressed distribution.
    Docs = "docs" {
        @subcommand cmd: DocsCmd;
    },
    /// GMN-1 conformance surface: the shipped, checkout-free twin of the GMN-1
    /// codec gates. `digest`/`encode`/`decode` expose the digest + codec legs, and
    /// `verify` is the conformance driver an independent GMN-1 implementation runs
    /// against the frozen vector corpus. Every subcommand HARD-FAILS (non-zero exit)
    /// on any codec / digest / pack-root mismatch.
    Gmn = "gmn" {
        @subcommand command: GmnCommands;
    },
    /// Register an external relation provider and run a hybrid-retrieval query.
    ///
    /// Loads ordinary asserted RDF facts (Turtle or N-Triples) into an isolated
    /// query world, parses a Datalog query program that references the
    /// registered provider relation, seals a query-scoped, deterministically
    /// budgeted [`gmeow_logic::external_relation::TableRelationProvider`] over a
    /// caller-supplied candidate table, and dispatches the annotated query
    /// end-to-end. Prints every resolved answer binding (with its composed
    /// annotation) plus the query receipt: every contributing provider's
    /// identity and artifact generation, and per-invocation
    /// request/response/status evidence — the observable proof that the
    /// query-scoped external-relation engine runs on the shipped `gmeow`
    /// binary, not only inside `crates/logic`'s own test binary.
    HybridQuery = "hybrid-query" (Box<HybridQueryInputs>),
}
}

::gmeow_cli_core::cli_commands! {
/// The `gmeow medium` nested subcommands — the consumer read of the MEDIUM axis.
///
/// Every one answers from the ARTIFACT: the registry, the realizations, the envelopes
/// and the measured two-part codes are graphs the bundle carries, so a consumer holding
/// only `gmeow.gts` gets the same answers a repository checkout would give. There is no
/// verb here that re-trains, re-measures, or re-derives any of it.
#[derive(Debug)]
pub enum MediumCommands {
    /// List the declared media, the shipped dictionaries (version, content digest,
    /// zstd Dictionary_ID, in-band size), the envelope count, and the per-rep
    /// assignment — read from the artifact alone.
    List = "list" {
        /// GTS artifact to inspect (default: bundled gmeow.gts).
        file: Option<PathBuf> => [;],
    },
    /// Decode every payload frame, re-derive its in-band digest, open every medium
    /// envelope against the bytes at hand, and refuse on any opaque node or reader
    /// diagnostic. Exits non-zero with the named medium failure class on any breach.
    Verify = "verify" {
        /// GTS artifact to verify (default: bundled gmeow.gts).
        file: Option<PathBuf> => [;],
        /// The bundle whose medium registry an artifact that carries none of its own
        /// (a runtime `~/.gmeow/*.gts` store) is resolved against. Defaults to the
        /// embedded gmeow.gts — the same bundle that primed the store.
        registry: Option<PathBuf> => ["registry";],
    },
    /// Explain one shipped dictionary: its corpus selectors, its strategy, the reps it
    /// primes, and its measured MDL contribution (two-part code, baseline, bounded gain).
    Explain = "explain" {
        /// The `gmeow:dictionaryId` to explain, e.g. `gmeow-core-v1`.
        dictionary: String => [;],
        /// GTS artifact to read the declaration and measurement out of (default:
        /// bundled gmeow.gts).
        file: Option<PathBuf> => [;],
    },
}
}

::gmeow_cli_core::cli_commands! {
/// The `gmeow slice` nested subcommands.
#[derive(Debug)]
pub enum SliceCommands {
    /// Score an external slice directory against the embedded gmeow.gts bundle
    /// (no repo checkout required) and render its quality report.
    Quality = "quality" {
        /// Path to the external slice directory to score.
        dir: PathBuf => [;],
        /// Output serialization: `human` (default), `json`, or `sarif`.
        format: String => ["format"; short('f'), default_value("human")],
        /// Canonical corpus measurement profile; never inferred from missing inputs.
        profile: String => ["profile"; default_value("full")],
    },
    /// Lint an external slice directory against the embedded gmeow.gts bundle (no
    /// repo checkout): PASS if the roll-up tier meets the slice's own declared
    /// gmeow:sliceQualityTier and any --min-tier bar; advisories are emitted as
    /// graded findings but never gate. Exit 0 = met, 1 = below bar, 2 = hard fail.
    Lint = "lint" {
        /// Path to the external slice directory to lint.
        dir: PathBuf => [;],
        /// Also fail if the roll-up tier is below this rung (tier label or IRI local name).
        min_tier: Option<String> => ["min-tier";],
        /// Output serialization: `human` (default), `json`, or `sarif`.
        format: String => ["format"; short('f'), default_value("human")],
    },
    /// Assemble and render a `gmeow:AuthoringPacket` authoring brief for a slice
    /// directory, computed over the slice's OWN sources (module.ttl, mappings/,
    /// i18n/) with the SINGLE canonical, SHACL-conformance-gated exemplar tiering. The
    /// committed `generated/briefs/authoring-packets.nt` is the canonical repo projection
    /// of this brief for in-repo slices; this command is its live, checkout-free twin.
    Brief = "brief" {
        /// Path to the slice directory to brief by LIVE re-assembly over the slice's own
        /// sources (needs a checkout with `generated/shapes/`). Mutually exclusive with
        /// `--from-bundle`; exactly one of the two must be given.
        dir: Option<PathBuf> => [;],
        /// Serve the PRE-ASSEMBLED packet(s) for this slice (short-name `ai` or full slice
        /// IRI) straight from the embedded gmeow.gts bundle — checkout-free. Mutually
        /// exclusive with `dir`.
        from_bundle: Option<String> => ["from-bundle";],
        /// Restrict to the subdomain axis (defined-term local-name prefix; bundle default
        /// `whole`).
        axis: Option<String> => ["axis";],
        /// The zero-based batch index of the 25-term chunk to cover (out of range
        /// is a hard error). Omitted with no axis = the whole slice as one packet.
        batch: Option<u32> => ["batch";],
        /// Output serialization: `human` (default), `json`, or `turtle`.
        format: String => ["format"; short('f'), default_value("human")],
    },
    /// Show the committed projection-vocabulary ratchet — the guarded registry and the
    /// per-(slice, vocabulary) ceilings — straight from the embedded gmeow.gts bundle
    /// (the commitments view; projection-debt measures an explicitly supplied slice).
    ProjectionCeilings = "projection-ceilings" {
        /// Output serialization: `human` (default) or `tsv`.
        format: String => ["format"; short('f'), default_value("human")],
    },
    /// Measure an external slice's authored projection debt against the embedded
    /// registry and ceilings, without a checkout or corpus production.
    ProjectionDebt = "projection-debt" {
        /// Authored slice directory containing manifest.ttl and module.ttl.
        dir: PathBuf => [;],
        /// Output serialization: human (default) or tsv.
        format: String => ["format"; short('f'), default_value("human")],
    },
}
}

::gmeow_cli_core::cli_commands! {
/// The `gmeow docs` nested subcommands.
#[derive(Debug)]
pub enum DocsCmd {
    /// Resolve the per-format consumer-need matrix by querying the meta-level
    /// distribution-catalog named graph shipped inside the embedded `gmeow.gts`
    /// bundle (AC2) — dogfooding the distribution-catalog ontology content, never a
    /// re-authored static table.
    Matrix = "matrix",
    /// Verify a materialized documentation distribution's blake3 content digests
    /// against its DCAT manifest (`<dir>/manifest/docs-manifest.ttl`).
    Verify = "verify" {
        /// The materialized `dist/gmeow-docs/`-shaped documentation distribution root.
        dir: PathBuf => ["dir"; default_value("dist/gmeow-docs")],
        /// Restrict verification to a single distribution slug (default: every
        /// distribution the manifest declares).
        format: Option<String> => ["format";],
    },
}
}

::gmeow_cli_core::cli_commands! {
/// The `gmeow gmn` nested subcommands (the GMN-1 conformance surface over
/// `gmeow_lang_bridge`'s digest / codec / witness / pack layer).
#[derive(Debug)]
pub enum GmnCommands {
    /// Print the codebook Merkle root (`codebook_digest`) AND the input's content
    /// digest (`content_digest`, over its RDFC-1.0 canonical N-Quads).
    Digest = "digest" {
        /// The RDF (Turtle) input to digest.
        input: PathBuf => [;],
        /// Override the embedded bundle's `gmeow:gmnCodebookCurrent` + `gmeow:gmnDictV3` with a
        /// lang `module.ttl` file (default: the embedded `gmeow.gts` snapshot).
        lang_module: Option<PathBuf> => ["lang-module";],
        /// Output serialization: `text` (two labeled lines, default) or `json`.
        format: DigestFormat => ["format"; short('f'), default_value("text")],
    },
    /// Encode an RDF (Turtle) input to GMN-1 text on stdout (hard-fails with the
    /// typed `Gmn1Error` on any uncovered / out-of-domain construct).
    Encode = "encode" {
        /// The RDF (Turtle) input to encode.
        input: PathBuf => [;],
        /// Override the embedded bundle's codebook/dictionary with a lang `module.ttl` file
        /// (default: the embedded `gmeow.gts` snapshot).
        lang_module: Option<PathBuf> => ["lang-module";],
    },
    /// Decode GMN-1 text back to the reconstructed GMN-0 model on stdout.
    Decode = "decode" {
        /// The GMN-1 (`.gmn`) document to decode.
        input: PathBuf => [;],
        /// Override the embedded bundle's codebook/dictionary with a lang `module.ttl` file
        /// (default: the embedded `gmeow.gts` snapshot).
        lang_module: Option<PathBuf> => ["lang-module";],
        /// Output serialization: `nquads` (canonical, default) or `turtle`.
        format: DecodeFormat => ["format"; short('f'), default_value("nquads")],
    },
    /// The consume-path security-ring filter: canonicalize → SECURITY-RING FILTER →
    /// GMN-1 → token-budget fit. Filters a ring-tagged Turtle input to exactly the
    /// content admissible into `--ring` under the derived `gmeow:gmnRingWithin`
    /// product-order, projects it to GMN-1 on stdout, and fits it to `--budget`
    /// tokens with the elided remainder disclosed. Hard-fails (`lang:GmnRingLeak`)
    /// on any leakage violation.
    Project = "project" {
        /// The ring-tagged RDF (Turtle) input to filter and project.
        input: PathBuf => [;],
        /// The TARGET security ring: a full IRI or a `gmeow:` local name
        /// (`gmnRingCore` / `gmnRingTrusted` / `gmnRingRestricted` / `gmnRingNato`).
        ring: String => ["ring";],
        /// An optional token budget: admitted claims beyond it are elided (whole-claim,
        /// disclosed on stderr), never silently truncated.
        budget: Option<u64> => ["budget";],
        /// Override the embedded bundle's codebook/dictionary AND ring-lattice coordinates with a
        /// lang `module.ttl` file (default: the embedded `gmeow.gts` snapshot).
        lang_module: Option<PathBuf> => ["lang-module";],
    },
    /// The conformance driver: over a frozen vector corpus, prove every positive
    /// vector is byte-frozen + round-trips, every codec-tier negative raises its
    /// recorded class, and the recomputed codebook digest + pack root match the bundle's
    /// declarations. Exits non-zero on any failure.
    Verify = "verify" {
        /// The frozen vector corpus dir. Defaults to the in-repo corpus
        /// (`slices/grounding/lang/tests/gmn1-vectors`) when present; REQUIRED outside a checkout
        /// (the corpus is a test artifact, not shipped in the bundle).
        vectors: Option<PathBuf> => ["vectors";],
        /// Override the embedded bundle's codebook/dictionary with a lang `module.ttl` file
        /// (default: the embedded `gmeow.gts` snapshot).
        lang_module: Option<PathBuf> => ["lang-module";],
        /// Override the embedded bundle's grammar leaf with an authored GMN grammar file to hash
        /// (default: the `gmeow:gmnGrammarDigest` in the embedded `gmeow.gts` snapshot).
        grammar: Option<PathBuf> => ["grammar";],
        /// Override the embedded bundle's pack-root declaration with a conformance-pack projection
        /// file (default: the `gmeow:gmnPackRoot` in the embedded `gmeow.gts` snapshot).
        pack: Option<PathBuf> => ["pack";],
    },
    /// Re-emit a STORED GMN-1 document at a target dialect major across an authored
    /// inter-version correspondence (the version-migration executor's production entry
    /// point). Hard-fails with the named `lang:GmnUnbridgedGlyphDrop` class (exit 1) on an
    /// operator the target major drops with no covering rewrite — never a silent repair.
    Migrate = "migrate" {
        /// The stored source-major GMN-1 (`.gmn`) document to migrate.
        input: PathBuf => [;],
        /// The migration `logic:Correspondence` IRI (the `gmeow:gmnMigratesFrom` /
        /// `gmeow:gmnMigratesTo` leg to apply).
        correspondence: String => ["correspondence";],
        /// The Turtle file authoring the correspondence, its `gmeow:GmnMigrationRewrite`s, and the
        /// target major's `gmeow:gmnVersionDefinesOperator` native inventory.
        migrations: PathBuf => ["migrations";],
        /// Override the embedded bundle's codebook/dictionary + operator registry with a lang
        /// `module.ttl` file (default: the embedded `gmeow.gts` snapshot).
        lang_module: Option<PathBuf> => ["lang-module";],
    },
}
}

::gmeow_cli_core::cli_commands! {
/// The `gmeow conjecture` nested subcommands (native `gmeow_pipeline` engine).
#[derive(Debug)]
pub enum ConjectureCommands {
    /// Test a candidate `logic:` formula against a KB in an isolated, standpoint-scoped
    /// scenario world, print the engine verdict, and — unless `--dry-run` — APPEND it to the
    /// append-only conjecture library (`GMEOW_CONJECTURE_PATH`, else `~/.gmeow/conjectures.gts`).
    Test = "test" {
        /// Required complete binary GTS evaluation artifact, also written for dry runs.
        out: PathBuf => ["out";],
        /// A Turtle `logic:` document naming exactly one candidate formula.
        formula: PathBuf => ["formula";],
        /// A Turtle KB the candidate is tested against.
        kb: PathBuf => ["kb";],
        /// The REQUIRED reified standpoint scope IRI (Principle 9).
        standpoint: String => ["standpoint";],
        /// Optionally, the `math:Conjecture` twin IRI. When given, the statement is bridged to
        /// the runtime `logic:Conjecture` node via `math:conjectureUnderTest` (on every
        /// verdict), and a refutation's counterexample is additionally re-exposed via
        /// `math:hasCounterexample`.
        math_conjecture: Option<String> => ["math-conjecture";],
        /// Compute and print the verdict but WRITE NOTHING to the library.
        dry_run: bool => ["dry-run";],
        /// Optional derived-closure-size ceiling on the isolated scenario evaluation: when the
        /// derived (non-EDB) closure exceeds this many steps the run is stamped BudgetExhausted
        /// → lifecycle open → discharge Unknown. Omitted = unbounded.
        max_steps: Option<u64> => ["max-steps";],
        /// Optional derived-closure-size ceiling in answer bindings (the binding-count twin of
        /// `--max-steps`). Omitted = unbounded.
        max_answers: Option<usize> => ["max-answers";],
    },
}
}

::gmeow_cli_core::cli_commands! {
/// The `gmeow candidate` nested subcommands — the neurosymbolic propose/verify seam over the
/// native `gmeow_pipeline` engine (the same shared cores the MCP `submit_candidate` /
/// `withdraw_candidate` / `list_candidates` tools run: one implementation, not two).
#[derive(Debug)]
pub enum CandidateCommands {
    /// Test a candidate `logic:` formula against a KB and — ONLY if the isolated-world verdict
    /// CORROBORATES it (admissible) — APPEND it to the append-only candidate library
    /// (`GMEOW_CANDIDATE_PATH`, else `~/.gmeow/candidates.gts`). A refuted or open candidate is
    /// never admitted to the library; its complete evaluation artifact is still written.
    Submit = "submit" {
        /// Required complete GTS evaluation artifact, including refused admission.
        out: PathBuf => ["out";],
        /// A Turtle `logic:` document naming exactly one candidate formula.
        formula: PathBuf => ["formula";],
        /// A Turtle KB the candidate is tested against.
        kb: PathBuf => ["kb";],
        /// The REQUIRED reified standpoint scope IRI (Principle 9).
        standpoint: String => ["standpoint";],
        /// Optionally, the `math:Conjecture` twin IRI (as `gmeow conjecture test`).
        math_conjecture: Option<String> => ["math-conjecture";],
        /// Optional provenance: the slice IRI this candidate is proposed FOR.
        for_slice: Option<String> => ["for-slice";],
        /// Optional provenance: the `gmeow:AuthoringPacket` IRI this candidate answers.
        for_packet: Option<String> => ["for-packet";],
        /// Compute and print the verdict but WRITE NOTHING to the library.
        dry_run: bool => ["dry-run";],
        /// Optional derived-closure-size ceiling (steps). Omitted = unbounded.
        max_steps: Option<u64> => ["max-steps";],
        /// Optional derived-closure-size ceiling (answer bindings). Omitted = unbounded.
        max_answers: Option<usize> => ["max-answers";],
    },
    /// Withdraw a persisted candidate (P10 supersession, never deletion): append a compensating
    /// "withdrawn" segment. An unknown or already-withdrawn id is a hard error.
    Withdraw = "withdraw" {
        /// The candidate node IRI to withdraw.
        candidate_id: String => ["candidate-id";],
        /// An optional author reason recorded with the withdrawal.
        reason: Option<String> => ["reason";],
        /// Witness the withdrawal but WRITE NOTHING.
        dry_run: bool => ["dry-run";],
    },
    /// List every admitted candidate with its effective disposition (in-library | withdrawn) and
    /// target provenance. A missing library is an empty list.
    List = "list" {
        /// Filter by target-slice provenance (a slice IRI).
        slice: Option<String> => ["slice";],
        /// Filter by effective disposition: `in-library` or `withdrawn`.
        disposition: Option<String> => ["disposition";],
    },
}
}

::gmeow_cli_core::cli_fields! {
/// Explicit location for the witness carried by a blood pressure projection.
#[derive(Debug)]
pub struct WitnessLocation {
    /// Store or read the witness in the composition.
    embedded: bool => ["embedded";],
    /// Store or read the bound witness in this separate JSON file.
    sidecar: Option<PathBuf> => ["sidecar";],
}
groups vec![gmeow_cli_core::arguments::Group { ids: &["embedded", "sidecar"], required: true }];
}

::gmeow_cli_core::cli_commands! {
/// Operations on a Blutdruck composition and its RDF source.
#[derive(Debug)]
pub enum BloodPressureCommands {
    /// Project source Turtle into the supplied composition and write a witness.
    Get = "get" {
        /// Original observation in Turtle.
        source: PathBuf => [;],
        /// Input composition in JSON.
        prior: PathBuf => [;],
        /// Destination composition.
        output: PathBuf => [;],
        @flatten witness: WitnessLocation;
    },
    /// Recover the source Turtle from the witnessed JSON composition.
    Recover = "recover" {
        /// Witnessed composition.
        composition: PathBuf => [;],
        /// Destination Turtle.
        output: PathBuf => [;],
        @flatten witness: WitnessLocation;
    },
    /// Apply permitted magnitude edits to the witnessed source.
    Put = "put" {
        /// Prior observation in Turtle.
        source: PathBuf => [;],
        /// Original witnessed composition.
        composition: PathBuf => [;],
        /// Edited JSON composition.
        edited: PathBuf => [;],
        /// Destination Turtle.
        output: PathBuf => [;],
        @flatten witness: WitnessLocation;
    },
}
}

::gmeow_cli_core::cli_commands! {
/// The `gmeow correspondence` repo-free calculus surface.
#[derive(Debug)]
pub enum CorrespondenceCommands {
    /// Project, recover or edit a typed openEHR blood pressure observation.
    BloodPressure = "blood-pressure" {
        /// Operational template for the selected composition.
        template: PathBuf => ["template";],
        @subcommand operation: BloodPressureCommands;
    },
    /// Acquire one mapping or lens view. Only executable inverses admit edits or recovery.
    Cell = "cell" {
        /// Exact correspondence IRI from correspondence inspect, including per-profile bindings.
        correspondence: String => [;],
        /// Source RDF for acquisition.
        source: PathBuf => [;],
        /// Independent prior state for updates.
        prior: Option<PathBuf> => ["prior";],
        /// First edited view.
        edit: Option<PathBuf> => ["edit"; requires(&["prior"])],
        /// Successive edited view for PutPut.
        second_edit: Option<PathBuf> => ["second-edit"; requires(&["edit"])],
        /// Independently supplied residual for augmented recovery.
        complement: Option<PathBuf> => ["complement";],
        /// Read this snapshot instead of the embedded bundle.
        gts: Option<PathBuf> => ["gts";],
        /// Render text or JSON, including each output dataset as TriG.
        format: OutputFormat => ["format"; short('f'), default_value("text")],
    },
    /// Inspect the complete typed program and every certified physical plan.
    Inspect = "inspect" {
        /// Read the correspondence program from this GTS snapshot instead of the embedded one.
        gts: Option<PathBuf> => ["gts";],
        /// Output serialization.
        format: OutputFormat => ["format"; short('f'), default_value("text")],
    },
    /// Select and independently verify one authored composition certificate.
    Compose = "compose" {
        /// Exact `logic:CorrespondenceComposition` IRI.
        composition: String => [;],
        /// Read the correspondence program from this GTS snapshot instead of the embedded one.
        gts: Option<PathBuf> => ["gts";],
        /// Output serialization.
        format: OutputFormat => ["format"; short('f'), default_value("text")],
    },
    /// Execute one certified pure-read composition over caller-owned RDF data.
    Execute = "execute" {
        /// Exact `logic:CorrespondenceComposition` IRI.
        composition: String => [;],
        /// RDF input to process; syntax is inferred from its extension.
        input: PathBuf => [;],
        /// Read the correspondence program from this GTS snapshot instead of the embedded one.
        gts: Option<PathBuf> => ["gts";],
        /// Output serialization.
        format: OutputFormat => ["format"; short('f'), default_value("text")],
    },
    /// Explain one composition's logical stages, checks, caveats, loss and selected plan.
    Explain = "explain" {
        /// Exact `logic:CorrespondenceComposition` IRI.
        composition: String => [;],
        /// Read the correspondence program from this GTS snapshot instead of the embedded one.
        gts: Option<PathBuf> => ["gts";],
        /// Output serialization.
        format: OutputFormat => ["format"; short('f'), default_value("text")],
    },
    /// Execute checked finite-presentation pushouts authored in caller-owned logic source.
    Merge = "merge" {
        /// RDF source containing canonical presentation and merge declarations.
        input: PathBuf => [;],
        /// Require and display this exact merge IRI; all declarations are still checked.
        merge: Option<String> => ["merge";],
        /// Output serialization.
        format: OutputFormat => ["format"; short('f'), default_value("text")],
    },
    /// Project a caller-owned canonical plan to a certified prescriptive skeleton.
    ProjectPlan = "project-plan" {
        /// RDF source carrying the canonical `logic:Plan` and its action schemas.
        input: PathBuf => [;],
        /// Exact `logic:Plan` IRI.
        plan: String => ["plan";],
        /// Exact named graph containing the plan; omit only for a default-graph plan.
        graph: Option<String> => ["graph";],
        /// Maximum admitted fixed loop count. A larger authored count hard-fails.
        max_unroll: usize => ["max-unroll"; default_value("1024")],
        /// Output serialization.
        format: OutputFormat => ["format"; short('f'), default_value("text")],
    },
    /// Recover a planned skeleton from occurrences carrying both in-band witnesses.
    RecoverPlan = "recover-plan" {
        /// RDF source carrying the canonical `logic:Plan` and its action schemas.
        plan_source: PathBuf => [;],
        /// RDF record whose occurrences carry `instantiatesPlan` and `instantiatesSchema`.
        observations: PathBuf => [;],
        /// Exact `logic:Plan` IRI.
        plan: String => ["plan";],
        /// Exact named graph containing the plan; omit only for a default-graph plan.
        graph: Option<String> => ["graph";],
        /// Maximum admitted fixed loop count. A larger authored count hard-fails.
        max_unroll: usize => ["max-unroll"; default_value("1024")],
        /// Output serialization.
        format: OutputFormat => ["format"; short('f'), default_value("text")],
    },
}
}

::gmeow_cli_core::cli_commands! {
/// The `gmeow logic` nested subcommands (native `gmeow_logic` engine).
#[derive(Debug)]
pub enum LogicCommands {
    /// Evaluate all graph-local goal requests and print their evidence as JSON.
    Goals = "goals" {
        /// RDF containing goal expressions, requests and their observed paths.
        input: PathBuf => [;],
        /// Shared judgment budget. Incomplete execution returns a nonzero status.
        max_steps: Option<u64> => ["max-steps";],
    },
    /// Project a protocol to one role and print the checked JSON report.
    ProjectProtocol = "project-protocol" {
        /// RDF source with a protocol scope.
        input: PathBuf => [;],
        /// Exact protocol IRI.
        protocol: String => [;],
        /// Exact role IRI.
        role: String => [;],
    },
    /// Evaluate an attributed modal request in supplied RDF and emit its complete
    /// reasoning, proof, and diagnostic graphs as binary GTS on stdout. Redirect
    /// stdout to a .gts file. No checkout is required.
    Evaluate = "evaluate" {
        /// RDF containing a typed request, its contexts, and attributed evidence.
        input: PathBuf => [;],
        /// The IRI of the ContextualEvaluationRequest to assess.
        request: String => ["request";],
        /// Maximum committed formula/context judgments. An exhausted budget emits
        /// an incomplete result and returns a nonzero exit status.
        max_steps: Option<u64> => ["max-steps";],
    },
    /// Print the actionable frontier for an enactment: one row per entry, its label, the
    /// SOURCE of that label, and the lifecycle-axis tuple behind it.
    ///
    /// Every label is re-computed by the shipped `logic:Rule` set from the entry's axis
    /// witnesses, and the SOURCE column says what happened to it, because the three
    /// outcomes are three different things for an operator to know:
    ///
    /// - `derived` — a rule concluded this label from the witnesses. Authoritative.
    /// - a `DISAGREEMENT` marker — the input asserts a DIFFERENT label from the one the
    ///   rules derive. The derived label is printed as the row and governs; the stale
    ///   hand-written value is named in the marker rather than echoed back as fact.
    /// - `ASSERTED-UNCHECKED` — the input asserts a label and NO shipped rule derives one
    ///   for that entry, so nothing has verified it. An entry that carries too few
    ///   witnesses for any rule to reach it lands here; this is how you tell an unexamined
    ///   assertion apart from a conclusion instead of reading both as the same claim.
    ///
    /// The re-derivation is genuine: the labels the input asserts are WITHHELD from the
    /// audit run, so a rule cannot be credited with a conclusion it merely found already
    /// present. That is what makes `derived (input agrees)` a real statement about the
    /// author's label rather than a restatement of it.
    Frontier = "frontier" {
        /// An RDF file carrying the frontier entries and their axis witnesses.
        input: PathBuf => [;],
        /// Explain why ONE action is not actionable, instead of listing the whole
        /// frontier: prints its derived label, the axis witnesses behind it, and any
        /// operational capability gap and proposal bound to the step. Every part of that
        /// answer already exists in the graph; this is the surfacing an operator needs
        /// to act without reading Turtle.
        why_not: Option<String> => ["why-not";],
        /// Output serialization: `text` (default) or `json`. The JSON carries every
        /// derived row with its provenance split, so an agent runtime can fold the
        /// frontier back into a graph rather than scraping a table.
        format: OutputFormat => ["format"; short('f'), default_value("text")],
    },
    /// Explain a recommended or blocked action: the proof it rests on, its evidence, the
    /// governing policy, the cost/risk/benefit criteria weighed, and any recorded dissent.
    ///
    /// Dissent is printed rather than averaged away. A recommendation that has quietly
    /// discarded the objection to it is not one an operator can properly weigh.
    Explain = "explain" {
        /// An RDF file carrying the frontier entries and their explanations.
        input: PathBuf => [;],
        /// The action (or frontier entry) IRI to explain.
        action: String => ["action";],
        /// Output serialization: `text` (default) or `json`. The JSON carries all five
        /// R3.5 elements, the re-derived label verdict and every derived row, so a
        /// consumer never has to re-parse prose to find the dissent.
        format: OutputFormat => ["format"; short('f'), default_value("text")],
    },
    /// Run a BOUNDED means-end search over the authored logic:DecompositionMethod set
    /// and print the candidate decompositions with an honest completeness status.
    ///
    /// The status is the point. A closed roster, a roster cut short by the budget, and a
    /// method set outside the declared decidable fragment are three different answers,
    /// and only the first may be treated as exhaustive.
    Refine = "refine" {
        /// An RDF file carrying the logic:DecompositionMethod set.
        input: PathBuf => [;],
        /// The task IRI to decompose.
        task: String => ["task";],
        /// Maximum method applications. Exhausting it yields an incomplete-by-budget
        /// result, never a silently truncated roster presented as closed.
        budget: u32 => ["budget"; default_value("1000")],
        /// The declared logic:SearchFragment IRI. logic:FragmentBoundedDepth reads its
        /// maximum depth from a logic:fragmentMaxDepth on a logic:RefinementEpisode that
        /// logic:refinesStep the task, and refuses a method set that decomposes deeper.
        fragment: String => ["fragment"; default_value("https://blackcatinformatics.ca/logic/FragmentAcyclicMethod")],
        /// Output serialization: `text` (default) or `json`. The JSON carries the
        /// completeness status, every candidate and typed rejection, and each one's
        /// chase witness (rule IRI, proof height, premises).
        format: OutputFormat => ["format"; short('f'), default_value("text")],
    },
    /// Print the external-effect saga status for an enactment: what was intended, what
    /// was attempted, what came back, and — when an outcome is undetermined — what is
    /// owed before anything else may happen.
    Saga = "saga" {
        /// An RDF file carrying the enactment and its effect records.
        input: PathBuf => [;],
        /// Output serialization: `text` (default) or `json`. The JSON carries each
        /// attempt's outcome, what is owed, and every derived row with its
        /// provenance split.
        format: OutputFormat => ["format"; short('f'), default_value("text")],
    },
    /// Evaluate one or more authored `logic:ReasoningProgram` cells through the
    /// native proof-carrying SLG-WFS backward (goal-directed) engine
    /// ([`gmeow_logic::goal_directed::evaluate_reasoning_programs`]) — the SAME
    /// production path `stage-goal-directed` folds into `gmeow.gts`'s
    /// `graph/goal-directed`, run interactively over a caller-supplied cell
    /// instead of through a full pipeline regeneration. Prints every
    /// proof-checked answer (atom, bindings, derivation IRI) and every
    /// three-valued well-founded verdict, in the engine's own deterministic
    /// order. Hard-fails (never a silent empty success) on a missing
    /// `--program-file`, a cell carrying zero `logic:ReasoningProgram`
    /// individuals, or a `--program-iri` naming no program in the cell.
    Backward = "backward" {
        /// A Turtle document naming one or more `logic:ReasoningProgram`
        /// individuals, e.g. `slices/grounding/logic/examples/reasoning-programs.ttl`.
        program_file: PathBuf => ["program-file";],
        /// Evaluate only the `logic:ReasoningProgram` with this exact IRI
        /// (default: evaluate every program the cell carries). A bare CURIE
        /// (`ex:peanoAdd`) is NOT accepted — pass the program's full IRI.
        program_iri: Option<String> => ["program-iri";],
        /// An additional Turtle document whose told class-subsumption edges seed
        /// the order-sorted unification lattice — read on EITHER spelling of the
        /// subsumption predicate (the canonical `logic:subClassOf` and its
        /// `rdfs:subClassOf` projection) — e.g. `slices/grounding/math/module.ttl`,
        /// whose `math:Integer ⊑ math:RationalNumber ⊑ math:RealNumber ⊑ …` chain
        /// the engine composes into `math:Integer ⊑ math:RealNumber` internally
        /// (the engine computes its own reflexive-transitive closure over
        /// whatever covering edges it is given, so passing the told chain is
        /// sufficient — never a pre-reasoned closure). Default: use ONLY the
        /// `logic:subClassOf`/`rdfs:subClassOf` edges told in `--program-file`
        /// itself. A program whose sort obligation needs an edge absent from
        /// every source resolves to ZERO order-sorted answers for that
        /// obligation — a correct, honest gap, never a silent hardcoded
        /// fallback to some vocabulary's subsort tower.
        subsort_source: Option<PathBuf> => ["subsort-source";],
    },
    /// Drive the stable operational `gmeow_logic::runtime::ReasoningSession` façade
    /// over authored `logic:` programs and RDF EDBs: open a content-addressed
    /// session, apply content-addressed deltas, READ BACK the incrementally
    /// maintained derived closure with its proof provenance, and round-trip a
    /// content-addressed / identity-gated checkpoint to disk. This is the real
    /// production consumer of the façade — it drives AND surfaces the reasoning
    /// output, so the maintained closure is never a test-only surface.
    Session = "session" {
        @subcommand command: LogicSessionCommands;
    },
    /// Query the shipped fragment-certified decidability surface: list the construct
    /// families the native refutation kernel natively DECIDES (each with the
    /// `logic:RefutationPattern` it closes under and its completeness bound), plus
    /// their dual — the retained `logic:expressivenessBoundary` records the kernel
    /// deliberately WITHHOLDS, with their technical reasons, and the separately named
    /// source admission contracts and exact grammar requirements. Reads the decidability
    /// manifest (`logic:DecidedFragment` / `logic:RefutationPattern` /
    /// `logic:expressivenessBoundary`) straight from a graph source via graph queries:
    /// the embedded `gmeow.gts` bundle by default, or a `--bundle` override (a `.gts`
    /// snapshot, or an RDF file such as the `logic` slice `module.ttl`, chosen by
    /// extension). Output is deterministic (sorted by fragment / boundary id).
    Fragments = "fragments" {
        /// Query this graph source instead of the embedded bundle: a `.gts` snapshot,
        /// or an RDF file (`.ttl`/`.nt`/`.nq`/`.rdf`/`.owl`/`.xml`/`.trig`) carrying
        /// the `logic:DecidedFragment` / `logic:expressivenessBoundary` /
        /// `logic:SourceAdmissionContract` manifest.
        bundle: Option<PathBuf> => ["bundle";],
        /// Output serialization: `text` (default) or `json`.
        format: OutputFormat => ["format"; short('f'), default_value("text")],
    },
}
}

::gmeow_cli_core::cli_commands! {
/// The `gmeow logic session` nested subcommands — the production consumer of the
/// operational [`gmeow_logic::runtime::ReasoningSession`] façade.
///
/// Every subcommand loads the authored `logic:` program (`--program`) and the
/// authorized RDF EDB (`--edb`, Turtle/N-Triples/N-Quads/TriG, re-homed into one
/// named-graph world) through the SAME production loaders the rest of the CLI uses,
/// then drives the real façade — never a re-implementation.
#[derive(Debug)]
pub enum LogicSessionCommands {
    /// Open a session over an authorized EDB + program and print the full
    /// seven-axis `SessionIdentity` (as N-Quads), the genesis journal head, and the
    /// fixed program's fragment disposition.
    Open = "open" {
        /// The authorized RDF EDB (Turtle/N-Triples/N-Quads/TriG).
        edb: PathBuf => ["edb";],
        /// The authored `logic:`-vocabulary program Turtle.
        program: PathBuf => ["program";],
        /// The single named-graph world IRI the EDB is re-homed into (the façade
        /// maintains exactly one world). Default: the session world IRI.
        world: Option<String> => ["world";],
        /// Compose over a demand-paged world-source: page the authorized EDB back in
        /// through a `PagedDataset` and drive `ReasoningSession::open_paged`, then print
        /// the page-fault composition metrics. Implied by `--page-size`.
        paged: bool => ["paged";],
        /// Chunk the paged world into pages of this many quads (implies `--paged`); a
        /// value `>=` the quad count (or omitted) pages the whole world as one page.
        page_size: Option<usize> => ["page-size";],
    },
    /// Open a session, build a content-addressed `SessionDelta` (additions +
    /// optional retirements, anchored on the session's own data-generation and
    /// current head), apply it, and print the typed `OperationOutcome` variant with
    /// its evidence plus the advanced journal head.
    Apply = "apply" {
        /// The authorized RDF EDB.
        edb: PathBuf => ["edb";],
        /// The authored `logic:`-vocabulary program Turtle.
        program: PathBuf => ["program";],
        /// The facts to insert (RDF, re-homed into the session world).
        additions: PathBuf => ["additions";],
        /// Active state to retire/suppress (RDF, re-homed into the session world).
        retract: Option<PathBuf> => ["retract";],
        /// Optional committed-derivation step budget for the insertion.
        max_steps: Option<u64> => ["max-steps";],
    },
    /// Read the incrementally-maintained derived closure back out — the production
    /// READER that makes the maintained answer set observable. Optionally applies a
    /// delta first (`--apply`), then prints the deterministic, diffable closure with
    /// per-fact proof provenance (firing rule, premises, signed Z-weight).
    Facts = "facts" {
        /// The authorized RDF EDB.
        edb: PathBuf => ["edb";],
        /// The authored `logic:`-vocabulary program Turtle.
        program: PathBuf => ["program";],
        /// Optionally apply this additions delta before reading the closure back.
        apply: Option<PathBuf> => ["apply";],
        /// Active state to retire/suppress before reading the closure back (RDF,
        /// re-homed into the session world exactly as `--apply` additions are, via the
        /// identical suppression path `checkpoint --retract` / `apply --retract` use).
        /// Folds a NON-EMPTY suppression into the applied delta, so the read-back
        /// closure and its per-fact proof heights reflect the retraction — e.g. a
        /// surviving fact's min-proof-height RISES when its shortest proof is retired.
        retract: Option<PathBuf> => ["retract";],
        /// Read the closure back over a demand-paged world-source
        /// (`ReasoningSession::open_paged`) instead of the resident open, and print the
        /// page-fault composition metrics. Implied by `--page-size`. The maintained
        /// closure read back is identical to the resident path.
        paged: bool => ["paged";],
        /// Chunk the paged world into pages of this many quads (implies `--paged`); a
        /// value `>=` the quad count (or omitted) pages the whole world as one page.
        page_size: Option<usize> => ["page-size";],
    },
    /// Open a session (optionally applying a delta first), mint a content-addressed
    /// checkpoint, and write it to disk as JSON (identity + EDB generation + journal
    /// head + content address).
    Checkpoint = "checkpoint" {
        /// The authorized RDF EDB.
        edb: PathBuf => ["edb";],
        /// The authored `logic:`-vocabulary program Turtle.
        program: PathBuf => ["program";],
        /// Optionally apply this additions delta before checkpointing.
        apply: Option<PathBuf> => ["apply";],
        /// Active state to retire/suppress in the applied delta (RDF, re-homed into
        /// the session world exactly as the additions are). Folds a NON-EMPTY
        /// suppression into the committed delta the checkpoint persists and replays.
        retract: Option<PathBuf> => ["retract";],
        /// The path to write the checkpoint JSON to.
        out: PathBuf => ["out"; short('o')],
    },
    /// Load a checkpoint from disk and restore a session by deterministic
    /// re-materialization, printing the typed outcome — including the identity-gated
    /// `Invalid{IdentityMismatch}` rejection when the checkpoint does not match the
    /// current identity, and `Invalid{CorruptCheckpoint}` when the bytes were
    /// tampered with.
    Restore = "restore" {
        /// The checkpoint JSON to load.
        input: PathBuf => ["in";],
        /// The authorized RDF EDB to re-materialize from.
        edb: PathBuf => ["edb";],
        /// The authored `logic:`-vocabulary program Turtle.
        program: PathBuf => ["program";],
    },
    /// Restart from a checkpoint and resume at its durable journal head. If
    /// `--reapply` re-submits an already-committed delta (anchored on the stale
    /// pre-checkpoint head), print the `Invalid{PreconditionMismatch}` refusal — the
    /// structural no-double-apply guard surviving a persist→restore boundary.
    Restart = "restart" {
        /// The checkpoint JSON to load.
        input: PathBuf => ["in";],
        /// The authorized RDF EDB to re-materialize from.
        edb: PathBuf => ["edb";],
        /// The authored `logic:`-vocabulary program Turtle.
        program: PathBuf => ["program";],
        /// Re-submit this already-committed additions delta (anchored on the
        /// genesis head) to demonstrate the double-apply refusal after a restart.
        reapply: Option<PathBuf> => ["reapply";],
    },
}
}

::gmeow_cli_core::cli_choices! {
/// The metric lens for `gmeow affect classify`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClassifyMetric {
    /// Rank by exact G-distance `(x − p)ᵀG(x − p)` — nearest INCLUDING intensity.
    #[default]
    Distance = "distance",
    /// Rank by G-cosine alignment `⟨x,p⟩_G/(‖x‖‖p‖)` — nearest QUALITY / direction.
    Cosine = "cosine",
}
}

::gmeow_cli_core::cli_commands! {
/// The `gmeow affect` nested subcommands (native `gmeow_affect` engine).
#[derive(Debug)]
pub enum AffectCommands {
    /// Compute the affect-intensity geometry of derived-intensity observations
    /// in a GTS snapshot (metric-tensor norm √(xᵀGx), never a raw L²).
    Intensity = "intensity" {
        /// Source `.gts` snapshot carrying the affect-intensity observation(s).
        source: PathBuf => [;],
        /// A single `gmeow:DerivedAffectIntensityObservation` IRI to compute
        /// (default: every derived-intensity observation in the snapshot).
        observation: Option<String> => ["observation";],
        /// A second observation IRI: report the metric distance and cosine
        /// between it and `--observation` (requires `--observation`).
        to: Option<String> => ["to"; requires(&["observation"])],
    },
    /// Classify a state affect vector to its nearest named-emotion prototype(s) under
    /// an EXPLICIT vantage metric (competency Q9: "is this vector a schadenfreude?").
    /// Ranks by exact G-distance (`--metric distance`, incl. intensity) or G-cosine
    /// (`--metric cosine`, direction/quality); every squared distance is computed
    /// THROUGH the native exact-ℚ bilinear builtin, and the reported √ decimals + cosine
    /// are display-only, never selection. Defaults to the full canonical
    /// `gmeow:AffectPrototype` set; the empty set / a non-PD vantage / coincident
    /// prototypes / a zero-norm cosine vector are hard fails. Classification is a
    /// derived, vantage-relative view — never a stored label.
    Classify = "classify" {
        /// Source `.gts` snapshot carrying the state (+ optional explicit prototypes).
        source: PathBuf => [;],
        /// The state `gmeow:AffectVectorObservation` IRI to classify.
        observation: String => ["observation";],
        /// A candidate prototype observation IRI (repeatable). When omitted, classify
        /// against EVERY `gmeow:AffectPrototype` in the snapshot.
        prototype: Vec<String> => ["prototype";],
        /// The metric lens: `distance` (G-distance, incl. intensity) or `cosine`
        /// (direction / quality). Default: `distance`.
        metric: ClassifyMetric => ["metric"; default_value("distance")],
        /// The vantage `gmeow:AffectScaleProfile` IRI whose `gmeow:metricGram` is
        /// imposed on every vector. Default: the canonical `gmeow:coreAffectMetricPAD`.
        metric_profile: Option<String> => ["metric-profile";],
        /// Report only the top-`N` ranked prototypes (default: the full ranked list).
        top_k: Option<usize> => ["top-k";],
    },
    /// Ingest a captured classifier output (JSON) into attributed GMEOW evidence
    /// Turtle: a gmeow:ModelInferenceRun + one gmeow:AffectClassifierOutput per
    /// label (+ supported gmeow:AffectiveClaim / gmeow:AffectEvaluationConcluded).
    /// Evidence, never inner-affect fact. Serves every registered adapter
    /// (GoEmotions / SST-2 / CardiffNLP / j-hartmann / zero-shot), dispatched by
    /// the capture's declared label set — no per-model subcommand.
    Ingest = "ingest" {
        /// Captured run JSON — a `ClassifierRunCapture` envelope.
        source: PathBuf => [;],
        /// Output Turtle file (default: stdout).
        out: Option<PathBuf> => ["out"; short('o')],
    },
    /// Recover the captured run from attributed GMEOW evidence Turtle (the inverse
    /// of `ingest`) — the blind get leg of the losslessness round-trip. The label
    /// set is auto-detected from the evidence graph's emitted labels. Prints the
    /// reconstructed capture as JSON.
    Recover = "recover" {
        /// GMEOW evidence Turtle, as produced by `ingest`.
        source: PathBuf => [;],
    },
}
}

::gmeow_cli_core::cli_commands! {
/// Financial computations admitted against authenticated installed owner contracts.
#[derive(Debug)]
pub enum FinanceCommands {
    /// Derive exact simple interest, holding-period return or unit-price totals from a complete financial contract.
    Evaluate = "evaluate" {
        /// User Turtle input; '-' reads standard input. No checkout is needed.
        source: PathBuf => [;],
        /// Named financial calculation with complete observation context.
        subject: String => ["subject";],
        /// Required complete binary GTS result, native receipt and RDF closure.
        out: PathBuf => ["out";],
    },
}
}

::gmeow_cli_core::cli_commands! {
/// The `gmeow math` nested subcommands (native `gmeow_math_lift` ingestion bridges).
///
/// Each leaf is one of the three shipped `math:` ingestion bridges. Every one reads a REAL
/// external artifact — an R script, an `.onnx` export, a TSTP derivation — and emits the
/// `math:IngestRun` it produced together with the structured codomain that run generated:
/// the run's four mandatory frame edges (`math:parseSource`, `logic:instantiatesSchema`,
/// `logic:instantiatesPlan`, `math:ingestCorrespondence`), the `logic:Correspondence`
/// carrying the lift's law spine, and every codomain node linked back by
/// `gmeow:wasGeneratedBy`.
///
/// There is no degraded path and no partial lift. An artifact the bridge cannot FULLY
/// structure emits no triples at all and fails with a typed `math.lift.*` diagnostic — a
/// string-valued placeholder for an expression the bridge could not read would be a lie
/// about what crossed the bridge.
#[derive(Debug)]
pub enum MathCommands {
    /// Evaluate an explicitly selected dimensionless expression with exact decimals and native proof.
    Evaluate = "evaluate" {
        /// Source Turtle file; '-' reads standard input. No repository is needed.
        source: PathBuf => [;],
        /// Named canonical ApplicationExpression or SymbolReference root.
        subject: String => ["subject";],
        /// Explicit MathematicalSymbol=Quantity binding, repeatable; duplicates fail.
        bindings: Vec<String> => ["bind";],
        /// Required complete binary GTS quantity, native receipt and RDF closure.
        out: PathBuf => ["out";],
    },
    /// Project an explicitly selected canonical math source and write its mandatory loss ledger.
    Project = "project" {
        /// Source RDF Turtle file; '-' reads standard input.
        source: PathBuf => [;],
        /// Named canonical expression-rendering, expression, quantity, model or matrix.
        subject: String => ["subject";],
        /// Target: mathml, openmath, data-cube, stato or qudt.
        to: String => ["to";],
        /// Explicit symbol and classified-unit reference Turtle file.
        reference: PathBuf => ["reference";],
        /// Target artifact output path.
        out: PathBuf => ["out";],
        /// Required canonical Turtle loss-ledger output path.
        ledger: PathBuf => ["ledger";],
    },
    /// Lift a mathematical interchange artifact conservatively against explicit reference data.
    Lift = "lift" {
        /// External XML or RDF Turtle artifact; '-' reads standard input.
        source: PathBuf => [;],
        /// Target dialect of the artifact.
        from: String => ["from";],
        /// Named RDF root; XML uses the document root.
        subject: String => ["subject";],
        /// Canonical symbol and classified-unit reference Turtle file.
        reference: PathBuf => ["reference";],
        /// Canonical mathematical draft output path.
        out: PathBuf => ["out";],
    },
    /// Lift an R model/statistics script into `math:` structures: `math:ModelFormula` over
    /// indexed `math:ArgumentSlot`s, `math:FittedModel` (with both its formula and its
    /// `math:fittedToData` dataset), `math:DatasetMatrix` BY REFERENCE, `math:Distribution`,
    /// `math:Estimate`, `math:Residual`, and `math:ApplicationExpression`; general
    /// computation and control flow route to `logic:` via `math:compilesToLogicFormula`.
    ///
    /// Identical normalized subexpressions intern to ONE node, so the fact count grows with
    /// distinct structure rather than textual repetition. A syntactically malformed script,
    /// or one whose content carries no statistical structure at all, is a hard failure.
    LiftR = "lift-r" {
        /// The R source file; `-` reads standard input.
        source: PathBuf => [;],
        /// Output Turtle file (default: stdout).
        out: Option<PathBuf> => ["out"; short('o')],
    },
    /// Lift an ONNX model graph into `math:` structures: a `math:TensorComputationGraph`
    /// over its `math:computationNode`s, each node's operator grounded in the model's
    /// DECLARED opset, and its weight tensors held by reference.
    ///
    /// Weight PAYLOADS are never inlined (the blob-by-reference doctrine), so the lift is a
    /// lossy lens over a CRISP source. A byte stream that is not a well-formed protobuf
    /// `ModelProto`, or a model with no graph, no computation node, or no declared opset, is
    /// a hard failure.
    LiftOnnx = "lift-onnx" {
        /// The `.onnx` model file (BINARY protobuf); `-` reads standard input.
        source: PathBuf => [;],
        /// Output Turtle file (default: stdout).
        out: Option<PathBuf> => ["out"; short('o')],
    },
    /// Lift a TSTP derivation (a proof dependency DAG) into the `math:` proof layer:
    /// `math:ProofStep`s and `math:Axiom` leaves over their parent edges, each step's
    /// inference rule, and the derivation's conclusion expression.
    ///
    /// This is the one bridge that claims a `logic:SectionRetraction` /
    /// `logic:ExactPreservation` rung — the derivation reconstructs from the lifted graph and
    /// its retained witness alone. That claim is what makes its refusals mandatory: any TSTP
    /// construct the reader does not structure is a hard failure rather than a silently
    /// dropped field, because dropping one would make the section claim false.
    LiftProof = "lift-proof" {
        /// The TSTP derivation file; `-` reads standard input.
        source: PathBuf => [;],
        /// Output Turtle file (default: stdout).
        out: Option<PathBuf> => ["out"; short('o')],
    },
}
}

::gmeow_cli_core::cli_commands! {
/// The `gmeow gts` verbs: a closed set implemented in-process on the linked
/// `purrdf::gts` codec. Every verb reads FILE, or the embedded bundle when omitted.
#[derive(Debug)]
pub enum GtsCommands {
    /// Print the per-segment composition ledger (head, profile, row counts). Counts
    /// signature frames as present without checking them; use `verify` for that.
    Info = "info" {
        /// GTS file to inspect (default: bundled gmeow.gts).
        file: Option<PathBuf> => [;],
    },
    /// Check every signature and the frame-hash chain, and report what was checked.
    /// The exit status is the verification result of the GTS codec for the options given.
    Verify = "verify" {
        /// GTS file to verify (default: bundled gmeow.gts).
        file: Option<PathBuf> => [;],
        /// Armored OpenPGP public key to verify against, instead of the embedded
        /// `gts:transportKey`.
        key: Option<PathBuf> => ["key";],
        /// Accept a file that carries no signatures (its frame chain is still checked).
        allow_unsigned: bool => ["allow-unsigned";],
        /// Signer key id the deployment trusts; repeatable. When given, at least one
        /// valid signature from a named signer is required.
        trusted_signer: Vec<String> => ["trusted-signer" @ "KID";],
    },
    /// Print the segment heads and their aggregate digest as `gts-replication-heads-v1` JSON.
    Heads = "heads" {
        /// GTS file to inspect (default: bundled gmeow.gts).
        file: Option<PathBuf> => [;],
    },
    /// Print the embedded `gts:transportKey` as an armored OpenPGP public key.
    ExtractKey = "extract-key" {
        /// GTS file to read the key from (default: bundled gmeow.gts).
        file: Option<PathBuf> => [;],
        /// Write the key to this file instead of standard output.
        out: Option<PathBuf> => ["out"; short('o')],
    },
    /// List the content-addressed blobs: digest, decoded size and media type.
    Ls = "ls" {
        /// GTS file to list (default: bundled gmeow.gts).
        file: Option<PathBuf> => [;],
    },
    /// Print the folded dataset as N-Quads with every named graph kept. Refuses a file
    /// that suppresses reifier bindings, which this fold does not apply, and omits
    /// compaction-provenance quads.
    Fold = "fold" {
        /// GTS file to fold (default: bundled gmeow.gts).
        file: Option<PathBuf> => [;],
    },
}
}

::gmeow_cli_core::cli_commands! {
/// The `gmeow music` nested subcommands (native `gmeow_music` engine).
#[derive(Debug)]
pub enum MusicCommands {
    /// Project a GTS music-package to a notation format.
    Render = "render" {
        /// Source `.gts` music-package file.
        source: PathBuf => [;],
        /// Output format.
        to: String => ["to";],
        /// Output file.
        out: PathBuf => ["out"; short('o')],
    },
    /// Project a MusicXML file into a GTS music-package.
    Import = "import" {
        /// Source MusicXML file.
        source: PathBuf => [;],
        /// Output `.gts` file.
        out: PathBuf => ["out"; short('o')],
    },
}
}

/// Resolve the effective [`ConsoleMode`] from the flag, the `GMEOW_CONSOLE`
/// environment value, and whether stderr is a TTY.
pub(crate) fn resolve_console(flag: Option<ConsoleMode>) -> ConsoleMode {
    use std::io::IsTerminal;
    let env_val = std::env::var("GMEOW_CONSOLE").ok();
    // The consumer razor: stdout is the product stream, so `auto` resolves to a
    // human stderr surface (Pretty on a TTY, Text off it) and diagnostics never
    // interleave NDJSON into piped output. `--console jsonl` opts into the agent
    // surface deliberately.
    ConsoleMode::resolve_stderr_default(flag, env_val.as_deref(), std::io::stderr().is_terminal())
}

/// Report that the selected stage memory log could not be opened, and return the
/// process exit code.
pub fn report_stage_memory_log_failure(error: &gmeow_cli_core::StageMemoryLogError) -> i32 {
    let reporter = gmeow_cli_core::reporter_for(resolve_console(None));
    let diag =
        gmeow_errors::Diag::modeling_error("gmeow.stage-memory-log.failed", error.to_string());
    gmeow_cli_core::emit_and_exit(reporter.as_ref(), &diag, "gmeow")
}

/// Parse the arguments, dispatch to the wired backend, and return the process
/// exit code. Invalid arguments exit with status 2.
pub fn run() -> i32 {
    let cli = match gmeow_cli_core::arguments::parse::<Cli>(
        std::env::args_os().skip(1).collect(),
        &gmeow_cli_core::arguments::Meta {
            name: "gmeow",
            version: env!("CARGO_PKG_VERSION"),
            about: "The GMEOW ontology consumer CLI.",
        },
        &[],
        &[],
    ) {
        Ok(cli) => cli,
        Err(outcome) => {
            return match gmeow_cli_core::arguments::write_outcome(&outcome) {
                Ok(()) => outcome.exit_code(),
                Err(error) => {
                    let reporter = gmeow_cli_core::reporter_for(resolve_console(None));
                    gmeow_cli_core::emit_and_exit(reporter.as_ref(), &error.into(), "gmeow")
                }
            };
        }
    };
    let console = resolve_console(cli.console);
    // One boxed reporter for the whole run, chosen from the resolved console mode:
    // human stderr text, NDJSON for agents, or a silent sink. Every command emits
    // its diagnostics through this shared reporter channel, never a bare stderr line.
    let reporter = gmeow_cli_core::reporter_for(console);
    let reporter = reporter.as_ref();
    let lang = cli.lang;
    match cli.command {
        Commands::Trace { iri, gts, format } => {
            commands::trace(reporter, &iri, gts.as_deref(), format)
        }
        Commands::Core(command) => run_core(reporter, lang.as_deref(), command),
        Commands::Engine(command) => run_engine(reporter, command),
    }
}

/// Dispatch an inspection, validation or conversion subcommand.
fn run_core(
    reporter: &dyn gmeow_cli_core::Reporter,
    lang: Option<&str>,
    command: CoreCommands,
) -> i32 {
    match command {
        CoreCommands::Version { verbose, format } => commands::version(verbose, format),
        CoreCommands::Info { file } => commands::info(reporter, file.as_deref()),
        CoreCommands::Medium { command } => match command {
            MediumCommands::List { file } => commands::medium_list(reporter, file.as_deref()),
            MediumCommands::Verify { file, registry } => {
                commands::medium_verify(reporter, file.as_deref(), registry.as_deref())
            }
            MediumCommands::Explain { dictionary, file } => {
                commands::medium_explain(reporter, &dictionary, file.as_deref())
            }
        },
        CoreCommands::Verify {
            file,
            trusted_key,
            allow_unsigned,
            format,
            deep,
        } => commands::verify(
            reporter,
            file.as_deref(),
            trusted_key.as_deref(),
            allow_unsigned,
            &format,
            deep,
        ),
        CoreCommands::VerifyReleaseBundle {
            bundle,
            public_key,
            require_dictionary_evidence,
        } => commands::verify_release_bundle(
            reporter,
            &bundle,
            public_key.as_deref(),
            require_dictionary_evidence,
        ),
        CoreCommands::Substrate {
            gts,
            component,
            dimension,
            format,
        } => commands::substrate(
            reporter,
            gts.as_deref(),
            component.as_deref(),
            dimension.as_deref(),
            &format,
        ),
        CoreCommands::Describe { term, gts, format } => {
            commands::describe(reporter, &term, gts.as_deref(), lang, format.into())
        }
        CoreCommands::Validate {
            instance,
            schema,
            format,
            deep,
        } => commands::validate(reporter, &instance, schema.as_deref(), &format, deep),
        CoreCommands::Build { out, gts } => commands::build(reporter, &out, gts.as_deref()),
        CoreCommands::Project {
            source,
            profile,
            out,
            format,
        } => commands::project(reporter, source.as_deref(), &profile, &out, &format, lang),
        CoreCommands::Transpile {
            source,
            out,
            profiles,
        } => commands::transpile(reporter, &source, out.as_deref(), &profiles, lang),
        CoreCommands::Export { out, gts } => commands::export(reporter, &out, gts.as_deref(), lang),
        CoreCommands::Convert {
            source,
            from,
            to,
            out,
            loss_report,
            base,
        } => commands::convert(
            reporter,
            &source,
            &from,
            &to,
            out.as_deref(),
            loss_report.as_deref(),
            base.as_deref(),
        ),
        CoreCommands::Crossref { out, gts } => commands::crossref(reporter, &out, gts.as_deref()),
        CoreCommands::Explain { target_iri, file } => {
            commands::explain(reporter, &target_iri, file.as_deref())
        }
        CoreCommands::Mcp => commands::mcp(reporter),
    }
}

/// Dispatch a reasoning, domain-pack or conformance subcommand.
fn run_engine(reporter: &dyn gmeow_cli_core::Reporter, command: EngineCommands) -> i32 {
    match command {
        EngineCommands::Gts { command } => passthrough::gts(reporter, &command),
        EngineCommands::Music { command } => passthrough::music(reporter, &command),
        EngineCommands::Affect { command } => passthrough::affect(reporter, &command),
        EngineCommands::Math { command } => passthrough::math(reporter, &command),
        EngineCommands::Finance { command } => passthrough::finance(reporter, &command),
        EngineCommands::Conjecture { command } => match command {
            ConjectureCommands::Test {
                out,
                formula,
                kb,
                standpoint,
                math_conjecture,
                dry_run,
                max_steps,
                max_answers,
            } => commands::conjecture_test(
                reporter,
                &out,
                &formula,
                &kb,
                &standpoint,
                math_conjecture.as_deref(),
                dry_run,
                max_steps,
                max_answers,
            ),
        },
        EngineCommands::Candidate { command } => match command {
            CandidateCommands::Submit {
                out,
                formula,
                kb,
                standpoint,
                math_conjecture,
                for_slice,
                for_packet,
                dry_run,
                max_steps,
                max_answers,
            } => commands::candidate_submit(
                reporter,
                &out,
                &formula,
                &kb,
                &standpoint,
                math_conjecture.as_deref(),
                for_slice.as_deref(),
                for_packet.as_deref(),
                dry_run,
                max_steps,
                max_answers,
            ),
            CandidateCommands::Withdraw {
                candidate_id,
                reason,
                dry_run,
            } => commands::candidate_withdraw(reporter, &candidate_id, reason.as_deref(), dry_run),
            CandidateCommands::List { slice, disposition } => {
                commands::candidate_list(reporter, slice.as_deref(), disposition.as_deref())
            }
        },
        EngineCommands::Entails {
            premise,
            conclusion,
            format,
            gate,
        } => commands::entails(reporter, &premise, &conclusion, format, gate),
        EngineCommands::Consistency {
            ontology,
            step_cap,
            format,
            gate,
        } => commands::consistency(reporter, &ontology, step_cap, format, gate),
        EngineCommands::Prove {
            inputs,
            dir,
            modules,
            max_steps,
            step_cap,
            format,
            gate,
            evidence_out,
            proof_out,
            check_proof,
            out,
        } => commands::prove(
            reporter,
            &commands::ProveRequest {
                inputs: &inputs,
                dir: dir.as_deref(),
                modules: &modules,
                max_steps,
                step_cap,
                format,
                gate,
                evidence_out: evidence_out.as_deref(),
                proof_out: proof_out.as_deref(),
                check_proof: check_proof.as_deref(),
                out: out.as_deref(),
            },
        ),
        EngineCommands::Profile { ontology } => commands::profile(reporter, &ontology),
        EngineCommands::Classify {
            ontology,
            format,
            gate,
        } => commands::classify(reporter, &ontology, format, gate),
        EngineCommands::Realize {
            ontology,
            format,
            gate,
        } => commands::realize(reporter, &ontology, format, gate),
        EngineCommands::Module {
            ontology,
            seed,
            method,
        } => commands::module(reporter, &ontology, &seed, &method),
        EngineCommands::Correspondence { command } => match command {
            CorrespondenceCommands::BloodPressure {
                template,
                operation,
            } => commands::blood_pressure(reporter, &template, &operation),
            CorrespondenceCommands::Cell {
                correspondence,
                source,
                prior,
                edit,
                second_edit,
                complement,
                gts,
                format,
            } => commands::correspondence_cell(
                reporter,
                &correspondence,
                &source,
                [
                    prior.as_deref(),
                    edit.as_deref(),
                    second_edit.as_deref(),
                    complement.as_deref(),
                ],
                gts.as_deref(),
                format,
            ),
            CorrespondenceCommands::Inspect { gts, format } => {
                commands::correspondence_inspect(reporter, gts.as_deref(), format)
            }
            CorrespondenceCommands::Compose {
                composition,
                gts,
                format,
            } => commands::correspondence_compose(reporter, &composition, gts.as_deref(), format),
            CorrespondenceCommands::Execute {
                composition,
                input,
                gts,
                format,
            } => commands::correspondence_execute(
                reporter,
                &composition,
                &input,
                gts.as_deref(),
                format,
            ),
            CorrespondenceCommands::Explain {
                composition,
                gts,
                format,
            } => commands::correspondence_explain(reporter, &composition, gts.as_deref(), format),
            CorrespondenceCommands::Merge {
                input,
                merge,
                format,
            } => commands::correspondence_merge(reporter, &input, merge.as_deref(), format),
            CorrespondenceCommands::ProjectPlan {
                input,
                plan,
                graph,
                max_unroll,
                format,
            } => commands::correspondence_project_plan(
                reporter,
                &input,
                &plan,
                graph.as_deref(),
                max_unroll,
                format,
            ),
            CorrespondenceCommands::RecoverPlan {
                plan_source,
                observations,
                plan,
                graph,
                max_unroll,
                format,
            } => commands::correspondence_recover_plan(
                reporter,
                &plan_source,
                &observations,
                &plan,
                graph.as_deref(),
                max_unroll,
                format,
            ),
        },
        EngineCommands::Logic { command } => match command {
            LogicCommands::Goals { input, max_steps } => {
                commands::logic_goals(reporter, &input, max_steps)
            }
            LogicCommands::ProjectProtocol {
                input,
                protocol,
                role,
            } => commands::project_protocol(reporter, &input, &protocol, &role),
            LogicCommands::Evaluate {
                input,
                request,
                max_steps,
            } => commands::logic_evaluate(reporter, &input, &request, max_steps),
            LogicCommands::Frontier {
                input,
                why_not,
                format,
            } => commands::logic_frontier(reporter, &input, why_not.as_deref(), format),
            LogicCommands::Explain {
                input,
                action,
                format,
            } => commands::logic_explain(reporter, &input, &action, format),
            LogicCommands::Refine {
                input,
                task,
                budget,
                fragment,
                format,
            } => commands::logic_refine(reporter, &input, &task, &fragment, budget, format),
            LogicCommands::Saga { input, format } => commands::logic_saga(reporter, &input, format),
            LogicCommands::Backward {
                program_file,
                program_iri,
                subsort_source,
            } => commands::logic_backward(
                reporter,
                &program_file,
                program_iri.as_deref(),
                subsort_source.as_deref(),
            ),
            LogicCommands::Session { command } => match command {
                LogicSessionCommands::Open {
                    edb,
                    program,
                    world,
                    paged,
                    page_size,
                } => commands::logic_session_open(
                    reporter,
                    &edb,
                    &program,
                    world.as_deref(),
                    paged,
                    page_size,
                ),
                LogicSessionCommands::Apply {
                    edb,
                    program,
                    additions,
                    retract,
                    max_steps,
                } => commands::logic_session_apply(
                    reporter,
                    &edb,
                    &program,
                    &additions,
                    retract.as_deref(),
                    max_steps,
                ),
                LogicSessionCommands::Facts {
                    edb,
                    program,
                    apply,
                    retract,
                    paged,
                    page_size,
                } => commands::logic_session_facts(
                    reporter,
                    &edb,
                    &program,
                    apply.as_deref(),
                    retract.as_deref(),
                    paged,
                    page_size,
                ),
                LogicSessionCommands::Checkpoint {
                    edb,
                    program,
                    apply,
                    retract,
                    out,
                } => commands::logic_session_checkpoint(
                    reporter,
                    &edb,
                    &program,
                    apply.as_deref(),
                    retract.as_deref(),
                    &out,
                ),
                LogicSessionCommands::Restore {
                    input,
                    edb,
                    program,
                } => commands::logic_session_restore(reporter, &input, &edb, &program),
                LogicSessionCommands::Restart {
                    input,
                    edb,
                    program,
                    reapply,
                } => commands::logic_session_restart(
                    reporter,
                    &input,
                    &edb,
                    &program,
                    reapply.as_deref(),
                ),
            },
            LogicCommands::Fragments { bundle, format } => {
                commands::logic_fragments(reporter, bundle.as_deref(), format)
            }
        },
        EngineCommands::Slice { command } => match command {
            SliceCommands::Quality {
                dir,
                format,
                profile,
            } => commands::slice_quality(reporter, &dir, &format, &profile),
            SliceCommands::Lint {
                dir,
                min_tier,
                format,
            } => commands::slice_lint(reporter, &dir, min_tier.as_deref(), &format),
            SliceCommands::Brief {
                dir,
                from_bundle,
                axis,
                batch,
                format,
            } => commands::slice_brief(
                reporter,
                dir.as_deref(),
                from_bundle.as_deref(),
                axis.as_deref(),
                batch,
                &format,
            ),
            SliceCommands::ProjectionCeilings { format } => {
                commands::slice_projection_ceilings(reporter, &format)
            }
            SliceCommands::ProjectionDebt { dir, format } => {
                commands::slice_projection_debt(reporter, &dir, &format)
            }
        },
        EngineCommands::Docs { cmd } => match cmd {
            DocsCmd::Matrix => commands::docs_matrix(reporter),
            DocsCmd::Verify { dir, format } => {
                commands::docs_verify(reporter, &dir, format.as_deref())
            }
        },
        EngineCommands::Gmn { command } => match command {
            GmnCommands::Digest {
                input,
                lang_module,
                format,
            } => gmn::digest(reporter, &input, lang_module.as_deref(), format),
            GmnCommands::Encode { input, lang_module } => {
                gmn::encode(reporter, &input, lang_module.as_deref())
            }
            GmnCommands::Decode {
                input,
                lang_module,
                format,
            } => gmn::decode(reporter, &input, lang_module.as_deref(), format),
            GmnCommands::Project {
                input,
                ring,
                budget,
                lang_module,
            } => gmn::project(reporter, &input, &ring, budget, lang_module.as_deref()),
            GmnCommands::Verify {
                vectors,
                lang_module,
                grammar,
                pack,
            } => gmn::verify(
                reporter,
                vectors.as_deref(),
                lang_module.as_deref(),
                grammar.as_deref(),
                pack.as_deref(),
            ),
            GmnCommands::Migrate {
                input,
                correspondence,
                migrations,
                lang_module,
            } => gmn::migrate(
                reporter,
                &input,
                &correspondence,
                &migrations,
                lang_module.as_deref(),
            ),
        },
        EngineCommands::HybridQuery(inputs) => dispatch_hybrid_query(reporter, &inputs),
    }
}

::gmeow_cli_core::cli_fields! {
/// Owned `hybrid-query` inputs, threaded from argument parsing to the mode selector.
#[derive(Debug)]
pub struct HybridQueryInputs {
    /// RDF facts (Turtle `.ttl`/`.turtle` or N-Triples `.nt`/`.ntriples`)
    /// re-homed into an isolated query world and joined against the
    /// provider relation.
    facts: PathBuf => ["facts";],
    /// A Datalog query program (`:- prefix(...)` directives, rules, and a
    /// single `?-` goal) that references the registered provider relation
    /// IRI (`--relation`) plus any ordinary RDF predicates from `--facts`.
    program: PathBuf => ["program";],
    /// TABLE MODE. The external provider's candidate tuples: DERIVED QUERY
    /// INPUTS, never asserted ontology facts, so this is deliberately a plain
    /// line-oriented table, not RDF. One tuple per line:
    /// `<arg1-iri> <arg2-iri> annotation order-key`, whitespace-separated
    /// (tabs or spaces, repeated whitespace collapses); blank lines and
    /// lines starting with `#` are ignored. `arg1-iri`/`arg2-iri` MUST be
    /// bracketed absolute IRIs (`<https://example.org/x>`); `annotation`
    /// is a signed 64-bit ZWeight integer; `order-key` is the provider's
    /// own lexical rank key for the pushed-down ascending total order
    /// (ties break on canonical tuple order). Mutually exclusive with
    /// `--purremb`; exactly one mode must be selected.
    candidates: Option<PathBuf> => ["candidates";],
    /// PURREMB MODE. A `.purremb` artifact to open and fully verify
    /// (verify-once and source-pack certify), then expose as a query-scoped
    /// nearest-neighbour relation whose retrieved rows are RDF 1.2 identities.
    /// Requires `--source` and the full selection surface below; mutually
    /// exclusive with `--candidates`.
    purremb: Option<PathBuf> => ["purremb";],
    /// PURREMB MODE. The exact source pack the `--purremb` artifact is bound
    /// to (fully verified against exact bytes, RDF identity and ordinal hints).
    source: Option<PathBuf> => ["source";],
    /// PURREMB MODE. Target-set identity (64 hex characters).
    target_set: Option<String> => ["target-set";],
    /// PURREMB MODE. Embedding-family identity (64 hex characters).
    family: Option<String> => ["family";],
    /// PURREMB MODE. Effective vector-space identity (64 hex characters).
    vector_space: Option<String> => ["vector-space";],
    /// PURREMB MODE. Stored-matrix identity (64 hex characters).
    matrix: Option<String> => ["matrix";],
    /// PURREMB MODE. Effective-projection identity (64 hex characters);
    /// required only for the Matryoshka prefix-then-rerank policy.
    projection: Option<String> => ["projection";],
    /// PURREMB MODE. Declared distance metric: `cosine`, `negative-dot`, or
    /// `squared-euclidean`.
    metric: String => ["metric"; default_value("cosine")],
    /// PURREMB MODE. Effective (leading-prefix) dimension scored against.
    effective_dimension: u32 => ["effective-dimension"; default_value("0")],
    /// PURREMB MODE. Declared stored scalar type: `f32` or `f64`.
    dtype: String => ["dtype"; default_value("f32")],
    /// PURREMB MODE. Effective-space prefix postprocessing: `none` or
    /// `deterministic-l2`.
    postprocessing: String => ["postprocessing"; default_value("none")],
    /// PURREMB MODE. Selected retrieval branch: `exact-full-space` or
    /// `matryoshka-prefix-then-rerank`.
    retrieval_policy: String => ["retrieval-policy"; default_value("exact-full-space")],
    /// PURREMB MODE. RDF 1.2 term kind of the corpus target rows, applied to
    /// both the query and candidate columns: `iri` (default), `triple-term`,
    /// or `literal`. A `triple-term` corpus is queried with a `<<( s p o )>>`
    /// goal term and its candidates round-trip as quoted triples.
    term_kind: String => ["term-kind"; default_value("iri")],
    /// The provider relation IRI referenced by `--program` (fixed arity 2,
    /// both arguments IRIs). Table mode carries a
    /// `logic:SimilarityAnnotation`; PURREMB mode carries a
    /// `logic:DistanceAnnotation`.
    relation: String => ["relation";],
    /// Provider identity IRI (provenance only).
    provider_iri: String => ["provider-iri"; default_value("https://blackcatinformatics.ca/gmeow/hybrid-query/provider")],
    /// Model/algorithm identity IRI (provenance only).
    model_iri: String => ["model-iri"; default_value("https://blackcatinformatics.ca/gmeow/hybrid-query/model")],
    /// Artifact-generation IRI. Table mode: the immutable generation the
    /// `--candidates` table is pinned to. PURREMB mode: the BASE IRI the
    /// pinned artifact root and the explicit selection (policy + source
    /// mode) are folded into, so a differing selection is never cache-aliased.
    artifact_generation: String => ["artifact-generation"; default_value("https://blackcatinformatics.ca/gmeow/hybrid-query/generation/1")],
    /// Ordered-prefix row limit pushed into the provider on each call.
    per_call_limit: usize => ["per-call-limit"; default_value("64")],
    /// Deterministic operation-wide provider call budget.
    max_calls: u64 => ["max-calls"; default_value("64")],
    /// Deterministic operation-wide provider row budget.
    max_rows: u64 => ["max-rows"; default_value("4096")],
}
}

/// Stable diagnostic code for a mis-specified `hybrid-query` mode selection.
const HYBRID_QUERY_MODE_DIAG: &str = "gmeow-cli.hybrid-query.mode";

/// Select the table or verified-PURREMB retrieval mode from the CLI inputs. The
/// two modes are mutually exclusive and each is fully specified — a
/// half-specified request is a hard usage failure, never a silent degradation to
/// the other mode.
impl gmeow_cli_core::arguments::Node for Box<HybridQueryInputs> {
    fn args() -> Vec<gmeow_cli_core::arguments::Arg> {
        HybridQueryInputs::args()
    }

    fn build(
        parsed: &gmeow_cli_core::arguments::Parsed,
    ) -> Result<Self, gmeow_cli_core::arguments::ArgError> {
        HybridQueryInputs::build(parsed).map(Box::new)
    }
}

fn dispatch_hybrid_query(
    reporter: &dyn gmeow_cli_core::Reporter,
    inputs: &HybridQueryInputs,
) -> i32 {
    match (inputs.candidates.as_ref(), inputs.purremb.as_ref()) {
        (Some(_), Some(_)) => commands::fail_code(
            reporter,
            HYBRID_QUERY_MODE_DIAG,
            "--candidates (table mode) and --purremb (PURREMB mode) are mutually exclusive; \
             select exactly one",
            2,
        ),
        (None, None) => commands::fail_code(
            reporter,
            HYBRID_QUERY_MODE_DIAG,
            "one retrieval mode is required: pass --candidates (table mode) or --purremb + \
             --source (PURREMB mode)",
            2,
        ),
        (Some(candidates), None) => commands::hybrid_query(
            reporter,
            &inputs.facts,
            &inputs.program,
            candidates,
            &inputs.relation,
            &inputs.provider_iri,
            &inputs.model_iri,
            &inputs.artifact_generation,
            inputs.per_call_limit,
            inputs.max_calls,
            inputs.max_rows,
        ),
        (None, Some(purremb)) => {
            let Some(source) = inputs.source.as_ref() else {
                return commands::fail_code(
                    reporter,
                    HYBRID_QUERY_MODE_DIAG,
                    "PURREMB mode requires --source (the exact source pack the artifact is \
                     bound to)",
                    2,
                );
            };
            // Every selection identity is mandatory in PURREMB mode.
            let required = [
                ("--target-set", inputs.target_set.as_deref()),
                ("--family", inputs.family.as_deref()),
                ("--vector-space", inputs.vector_space.as_deref()),
                ("--matrix", inputs.matrix.as_deref()),
            ];
            for (flag, value) in required {
                if value.is_none() {
                    return commands::fail_code(
                        reporter,
                        HYBRID_QUERY_MODE_DIAG,
                        format!("PURREMB mode requires {flag} (a bound in-corpus identity)"),
                        2,
                    );
                }
            }
            // The effective (leading-prefix) dimension is a mandatory selection input; its
            // default of 0 is not a valid scored space. Reject it here with a clear
            // usage error rather than letting it fail deep inside `PurrembBinding::open`.
            if inputs.effective_dimension == 0 {
                return commands::fail_code(
                    reporter,
                    HYBRID_QUERY_MODE_DIAG,
                    "PURREMB mode requires --effective-dimension (a non-zero effective \
                     vector-space dimension)"
                        .to_owned(),
                    2,
                );
            }
            commands::hybrid_query_purremb(
                reporter,
                &commands::PurrembHybridQuery {
                    facts: &inputs.facts,
                    program: &inputs.program,
                    purremb,
                    source,
                    relation: &inputs.relation,
                    provider_iri: &inputs.provider_iri,
                    model_iri: &inputs.model_iri,
                    generation_base: &inputs.artifact_generation,
                    target_set: inputs.target_set.as_deref().unwrap_or_default(),
                    family: inputs.family.as_deref().unwrap_or_default(),
                    vector_space: inputs.vector_space.as_deref().unwrap_or_default(),
                    matrix: inputs.matrix.as_deref().unwrap_or_default(),
                    projection: inputs.projection.as_deref(),
                    metric: &inputs.metric,
                    effective_dimension: inputs.effective_dimension,
                    dtype: &inputs.dtype,
                    postprocessing: &inputs.postprocessing,
                    retrieval_policy: &inputs.retrieval_policy,
                    term_kind: &inputs.term_kind,
                    per_call_limit: inputs.per_call_limit,
                    max_calls: inputs.max_calls,
                    max_rows: inputs.max_rows,
                },
            )
        }
    }
}
