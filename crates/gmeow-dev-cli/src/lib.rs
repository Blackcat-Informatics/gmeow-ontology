// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! `gmeow-dev-cli` — the repo-maintenance `gmeow-dev` command surface.
//!
//! Unlike the consumer `gmeow` binary (which reads an embedded bundle), every
//! command here NEEDS the repository: regeneration, fanout, reasoning,
//! verification, mappings, and the i18n toolchain all operate on the working
//! tree. Each command marshals its inputs and delegates to an already-native
//! backend, following the shared console convention from [`gmeow_cli_core`]:
//! product results → stdout, diagnostics → stderr, exit `0`/`1`/`2`.
//!
//! The `Cli`/`Commands` surface and its dispatch live here; the wired
//! command bodies live in the per-area `dev_*` modules.

// Successful producer inputs are shared without flattening failed initialization.
#![feature(once_cell_try)]

mod dev_bfo_inventory;
mod dev_build;
mod dev_conformance;
mod dev_docs_measure;
mod dev_docs_package;
mod dev_docs_seal;
mod dev_feedback;
mod dev_gates;
mod dev_i18n;
mod dev_logic;
mod dev_loze_coverage;
mod dev_loze_inventory;
mod dev_loze_trace;
mod dev_medium_sweep;
mod dev_moded_builtins;
mod dev_native_receipt_vectors;
mod dev_pipeline_reads;
mod dev_pipeline_run_grade;
mod dev_pipeline_scope;
mod dev_producer;
mod dev_project;
mod dev_reason;
mod dev_shapes;
mod dev_slice_competency;
mod dev_sync;
mod dev_targets;
mod dev_term_release_authority;
mod dev_test_fixtures;
mod dev_transpile;
mod dev_validate;
pub mod feedback_bundle;

use std::path::PathBuf;

use gmeow_cli_core::ConsoleMode;
use gmeow_dev_slice_quality::dev_slice_quality;
gmeow_cli_core::cli_choices! {
/// Whether synchronization updates the worktree or verifies it read-only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncMode {
    Update = "update",
    Check = "check",
}
}

impl SyncMode {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Update => "update",
            Self::Check => "check",
        }
    }
}

gmeow_cli_core::cli_choices! {
/// Which projections the unified synchronization phase materializes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncOutput {
    /// Complete pipeline: committed/generated, runtime dist, and external docs.
    All = "all",
    /// Complete pipeline with only committed/generated outputs materialized.
    Generated = "generated",
    /// External site/book/print/snippet/model docs plus required fresh inputs.
    Docs = "docs",
}
}

gmeow_cli_core::cli_choices! {
/// Which kind of build `gmeow-dev sync` runs. A release is selected explicitly, never
/// inferred from the output scope or the environment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncProfile {
    /// An ordinary build: stale dictionary sweep evidence is recorded on the shipped
    /// realization and reported, and the build continues.
    Ordinary = "ordinary",
    /// A release build: stale dictionary sweep evidence is refused.
    Release = "release",
}
}

impl SyncProfile {
    pub(crate) const fn as_str(self) -> &'static str {
        self.build_profile().as_str()
    }

    pub(crate) const fn build_profile(self) -> gmeow_pipeline::BuildProfile {
        match self {
            Self::Ordinary => gmeow_pipeline::BuildProfile::Ordinary,
            Self::Release => gmeow_pipeline::BuildProfile::Release,
        }
    }
}

gmeow_cli_core::cli_choices! {
/// What `gmeow-dev sync` reports for a pipeline run that wrote its outputs without drift
/// and whose diagnostic ledger refuses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncVerdict {
    /// The command fails. Every caller that accepts, exports or signs the tree selects
    /// this, and it is the default.
    Enforce = "enforce",
    /// The command reports materialization alone and succeeds. The run is not accepted:
    /// no clean manifest and no run record is written, and `gmeow-dev sync-verdict`
    /// fails until a clean run writes them. Drift and a stage that cannot produce its
    /// output still fail the command. Honoured only for `--outputs generated` and only
    /// for the producer a running `make check` of this worktree starts, whose own task
    /// grades the verdict; refused anywhere else.
    Defer = "defer",
}
}

gmeow_cli_core::cli_choices! {
/// Which side of the strict pre-test fixture boundary to execute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestFixtureMode {
    /// Run the explicit producer DAG before any test process starts.
    Produce = "produce",
    /// Authenticate existing receipts and products without a producer fallback.
    Verify = "verify",
}
}

gmeow_cli_core::cli_choices! {
/// Fixture subset used by the split CI producer/archive lanes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestFixtureScope {
    All = "all",
    ProducerIndependent = "producer-independent",
    ProducerBound = "producer-bound",
    /// Complete documentation fixtures from the authenticated catalog stages.
    Docs = "docs",
    Bundle = "bundle",
    /// Exhaustive native divergence evidence, produced separately from required fixtures.
    ConformanceHeavy = "conformance-heavy",
    /// Produce only the native browser codebook closure, or verify its embedding read-only.
    WasmCodebook = "wasm-codebook",
    /// Produce or authenticate only compiler-owned module projections and callable inputs.
    CompilerOwner = "compiler-owner",
}
}

impl SyncOutput {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Generated => "generated",
            Self::Docs => "docs",
        }
    }
}

use gmeow_dev_support::dev_common::{self, project_root, snapshot_bytes};

gmeow_cli_core::cli_fields! {
/// The `gmeow-dev` repo-maintenance CLI.
#[derive(Debug)]
pub struct Cli {
    /// The console output surface (flag > `GMEOW_CONSOLE` env > auto).
    pub console: Option<ConsoleMode> => ["console"; global()],
}
@subcommand pub command: Commands;
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::ProducerBoundary`].
#[derive(Debug)]
pub struct ProducerBoundaryArgs {
    /// The `gmeow-dev` command line to classify, without the program name.
    pub argv: Vec<String> => [; required()],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::TestFixtures`].
#[derive(Debug)]
pub struct TestFixturesArgs {
    mode: TestFixtureMode => [;],
    scope: TestFixtureScope => ["scope"; default_value("all")],
    timings_json: Option<PathBuf> => ["timings-json";],
    bundle_import_cache_root: Option<PathBuf> => ["bundle-import-cache-root";],
    expected_source_digest: Option<String> => ["expected-source-digest";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::SliceSpecWorker`].
#[derive(Debug)]
pub struct SliceSpecWorkerArgs {
    kind: String => ["kind";],
    specs: Vec<PathBuf> => ["spec"; required()],
    workers: usize => ["workers"; default_value("1")],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::Sync`].
#[derive(Debug)]
pub struct SyncArgs {
    /// Update locally or verify read-only. Defaults to check in CI, update elsewhere.
    mode: Option<SyncMode> => ["mode";],
    /// Projection set. All outputs are made by default.
    outputs: SyncOutput => ["outputs"; default_value("all")],
    /// Build profile. `release` refuses stale dictionary sweep evidence; the
    /// ordinary default records it on the bundle and warns.
    profile: SyncProfile => ["profile"; default_value("ordinary")],
    /// Whether a refusing diagnostic ledger fails this command or is left to
    /// `gmeow-dev sync-verdict`.
    verdict: SyncVerdict => ["verdict"; default_value("enforce")],
    jobs: Option<usize> => ["jobs"; short('j')],
    metadata: bool => ["metadata";],
    list_paths: bool => ["list-paths";],
    lang: Option<String> => ["lang";],
    timings_json: Option<PathBuf> => ["timings-json";],
    /// Stream live DAG stages and synchronization boundaries.
    verbose: bool => ["verbose"; short('v')],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::Fanout`].
#[derive(Debug)]
pub struct FanoutArgs {
    jobs: Option<usize> => ["jobs"; short('j')],
    timings_json: Option<PathBuf> => ["timings-json";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::ConsoleAssemble`].
#[derive(Debug)]
pub struct ConsoleAssembleArgs {
    out: PathBuf => ["out"; default_value("dist/console-smoke")],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::DocsSeal`].
#[derive(Debug)]
pub struct DocsSealArgs {
    /// Verify the on-disk manifest against the finished trees instead of writing it.
    check: bool => ["check";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::DocsPackage`].
#[derive(Debug)]
pub struct DocsPackageArgs {
    out: PathBuf => ["out"; default_value("dist/gmeow-docs.tar")],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::ReleaseBundle`].
#[derive(Debug)]
pub struct ReleaseBundleArgs {
    out: PathBuf => ["out"; default_value("dist/gmeow.gts")],
    sign_key: PathBuf => ["sign-key";],
    public_key: PathBuf => ["public-key";],
    /// Source GTS; its adjacent .ingestion.cbor receipt is required and retained.
    source: PathBuf => ["source"; default_value("generated/dist/gmeow.gts")],
    issued_at: String => ["issued-at";],
    attester: String => ["attester"; default_value("https://blackcatinformatics.ca/gmeow/agent/release-lane")],
    release_subject: String => ["release-subject"; default_value("https://blackcatinformatics.ca/gmeow/release/gmeow.gts")],
    evidence: Vec<String> => ["evidence";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::GtsFrameProfile`].
#[derive(Debug)]
pub struct GtsFrameProfileArgs {
    gts: PathBuf => [; default_value("generated/dist/gmeow.gts")],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::MediumGate`].
#[derive(Debug)]
pub struct MediumGateArgs {
    gts: PathBuf => [; default_value("generated/dist/gmeow.gts")],
    /// The bundle whose medium registry an artifact that carries none of its own
    /// (a runtime store) is audited against — the bundle its dictionaries came from.
    registry: PathBuf => ["registry"; default_value("generated/dist/gmeow.gts")],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::MediumSweep`].
#[derive(Debug)]
pub struct MediumSweepArgs {
    /// Write the complete measurement evidence to this path.
    out: PathBuf => ["out"; default_value("bench/medium-baseline.json")],
    /// Scheduler width for the measured pipeline run. Defaults to every CPU.
    jobs: Option<usize> => ["jobs"; short('j')],
    /// How many dictionary-grid cells train and measure at once. Each holds a copy
    /// of its training corpus, so this bounds the grid's memory.
    grid_width: std::num::NonZeroUsize => ["grid-width"; default_value(grid_width_default())],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::PipelineReads`].
#[derive(Debug)]
pub struct PipelineReadsArgs {
    /// Write the Turtle declarations to this path.
    out: PathBuf => ["out";],
    /// Scheduler width for the recorded pipeline run. Defaults to every CPU.
    jobs: Option<usize> => ["jobs"; short('j')],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::SyncVerdict`].
#[derive(Debug)]
pub struct SyncVerdictArgs {
    /// The projection set of the synchronization whose verdict is read.
    outputs: SyncOutput => ["outputs"; default_value("generated")],
    /// The build profile of the synchronization whose verdict is read.
    profile: SyncProfile => ["profile"; default_value("ordinary")],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::PipelineRunGrade`].
#[derive(Debug)]
pub struct PipelineRunGradeArgs {
    /// The projection set of the synchronization whose run record is graded.
    outputs: SyncOutput => ["outputs"; default_value("generated")],
    /// The build profile of the synchronization whose run record is graded.
    profile: SyncProfile => ["profile"; default_value("ordinary")],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::MediumSeed`].
#[derive(Debug)]
pub struct MediumSeedArgs {
    /// Write the temporary seed table to this path; it is not measurement evidence.
    out: PathBuf => ["out"; default_value("bench/medium-baseline.json")],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::TermReleaseAuthority`].
#[derive(Debug)]
pub struct TermReleaseAuthorityArgs {
    /// Initialize the authority once; refuse to overwrite an existing authority.
    bootstrap: bool => ["bootstrap";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::Validate`].
#[derive(Debug)]
pub struct ValidateArgs {
    timings: bool => ["timings";],
    timings_json: Option<PathBuf> => ["timings-json";],
    gts: Option<PathBuf> => ["gts";],
    trust_policy: Option<PathBuf> => ["trust-policy";],
    require_signed: bool => ["require-signed";],
    trusted_key: Option<PathBuf> => ["trusted-key";],
    deep: bool => ["deep";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::Feedback`].
#[derive(Debug)]
pub struct FeedbackArgs {
    diagnostics_console: Option<String> => ["diagnostics-console";],
    diagnostics_artifacts: Option<String> => ["diagnostics-artifacts";],
    diagnostics_dir: Option<PathBuf> => ["diagnostics-dir";],
    diagnostics_stem: Option<String> => ["diagnostics-stem";],
    diagnostics_category: Option<String> => ["diagnostics-category";],
    timings: bool => ["timings";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::ExternalTool`].
#[derive(Debug)]
pub struct ExternalToolArgs {
    name: String => ["name";],
    diagnostics_console: Option<String> => ["diagnostics-console";],
    diagnostics_artifacts: Option<String> => ["diagnostics-artifacts";],
    diagnostics_dir: Option<PathBuf> => ["diagnostics-dir";],
    diagnostics_stem: Option<String> => ["diagnostics-stem";],
    diagnostics_category: Option<String> => ["diagnostics-category";],
    /// The external command to run, e.g. `-- mypy src`.
    command: Vec<String> => [;],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::Audit`].
#[derive(Debug)]
pub struct AuditArgs {
    files: Vec<PathBuf> => [;],
    json: bool => ["json";],
    strict: bool => ["strict";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::ComplianceReport`].
#[derive(Debug)]
pub struct ComplianceReportArgs {
    from_passing_check: bool => ["from-passing-check";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::Reason`].
#[derive(Debug)]
pub struct ReasonArgs {
    mode: String => ["mode"; default_value("native")],
    /// Recompute the closure instead of reusing the shipped graph/reasoning verdict.
    fresh: bool => ["fresh";],
    merge: bool => ["merge";],
    profile: String => ["profile"; default_value("DL")],
    full: bool => ["full";],
    exclude_tautologies: Option<String> => ["exclude-tautologies";],
    timings_json: Option<PathBuf> => ["timings-json";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::Verify`].
#[derive(Debug)]
pub struct VerifyArgs {
    mode: String => ["mode"; default_value("native")],
    /// Recompute the closure instead of reusing the shipped graph/reasoning verdict.
    fresh: bool => ["fresh";],
    reasoned_input: Option<PathBuf> => ["reasoned-input";],
    timings_json: Option<PathBuf> => ["timings-json";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::ReasonVerify`].
#[derive(Debug)]
pub struct ReasonVerifyArgs {
    /// Recompute the closure instead of reusing the shipped graph/reasoning verdict.
    fresh: bool => ["fresh";],
    merge: bool => ["merge";],
    timings_json: Option<PathBuf> => ["timings-json";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::Temporal`].
#[derive(Debug)]
pub struct TemporalArgs {
    query: String => [;],
    data: Option<PathBuf> => ["data";],
    focus: Option<String> => ["focus";],
    /// Zoned xsd:dateTime window start in the default UTC-Gregorian frame.
    window_start: Option<String> => ["window-start";],
    /// Zoned xsd:dateTime window end in the default UTC-Gregorian frame.
    window_end: Option<String> => ["window-end";],
    valid_at: Option<String> => ["valid-at";],
    as_of: Option<String> => ["as-of";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::Extract`].
#[derive(Debug)]
pub struct ExtractArgs {
    target: String => ["target";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::SliceCompetency`].
#[derive(Debug)]
pub struct SliceCompetencyArgs {
    /// The slice's `tests/competency.ttl`.
    path: std::path::PathBuf => [;],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::LintAlignment`].
#[derive(Debug)]
pub struct LintAlignmentArgs {
    network: bool => ["network";],
    strict: bool => ["strict";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::RefreshTargetAxioms`].
#[derive(Debug)]
pub struct RefreshTargetAxiomsArgs {
    target: String => ["target"; default_value("all")],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::LozeCoverage`].
#[derive(Debug)]
pub struct LozeCoverageArgs {
    /// Publish the derived coverage inventory to `imports/loze/coverage.json`.
    write: bool => ["write";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::LozeTrace`].
#[derive(Debug)]
pub struct LozeTraceArgs {
    /// Publish the derived trace to `imports/loze/composition-trace.json`.
    write: bool => ["write";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::LozeInventory`].
#[derive(Debug)]
pub struct LozeInventoryArgs {
    /// Publish the derived inventory to `imports/loze/inventory.json`.
    write: bool => ["write"; conflicts(&["vendor"])],
    /// Fetch the pinned files at the pinned revision, verified against the pinned digests (network).
    vendor: bool => ["vendor";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::BfoInventory`].
#[derive(Debug)]
pub struct BfoInventoryArgs {
    /// Publish the derived inventory to `imports/bfo-2020/inventory.json`.
    write: bool => ["write"; conflicts(&["vendor"])],
    /// Fetch the pinned files at the pinned revision, verified against the pinned digests (network).
    vendor: bool => ["vendor";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::Wikidata`].
#[derive(Debug)]
pub struct WikidataArgs {
    existence: bool => ["existence";],
    fixtures: bool => ["fixtures";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::WikidataCoverage`].
#[derive(Debug)]
pub struct WikidataCoverageArgs {
    json: bool => ["json";],
    threshold: f64 => ["threshold"; default_value("0.5")],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::DcCoverage`].
#[derive(Debug)]
pub struct DcCoverageArgs {
    json: bool => ["json";],
    threshold: f64 => ["threshold"; default_value("0.5")],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::UpProjectionAudit`].
#[derive(Debug)]
pub struct UpProjectionAuditArgs {
    report: Option<PathBuf> => ["report";],
    gaps: bool => ["gaps";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::Coverage`].
#[derive(Debug)]
pub struct CoverageArgs {
    gaps: bool => ["gaps";],
    min_class: Option<f64> => ["min-class";],
    min_predicate: Option<f64> => ["min-predicate";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::Project`].
#[derive(Debug)]
pub struct ProjectArgs {
    source: Option<PathBuf> => [;],
    profile: String => ["profile"; default_value("all")],
    data: String => ["data"; default_value("")],
    lang: Option<String> => ["lang"; short('l')],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::Transform`].
#[derive(Debug)]
pub struct TransformArgs {
    abox: PathBuf => [;],
    out: Option<PathBuf> => ["out"; short('o')],
    profiles: String => ["profiles"; default_value("all")],
    diff_target: Option<PathBuf> => ["diff-target";],
    report: Option<PathBuf> => ["report";],
    lang: Option<String> => ["lang"; short('l')],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::UpProject`].
#[derive(Debug)]
pub struct UpProjectArgs {
    source: PathBuf => [;],
    out: Option<PathBuf> => ["out"; short('o')],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::Acceptance`].
#[derive(Debug)]
pub struct AcceptanceArgs {
    source: Option<PathBuf> => [;],
    out: Option<PathBuf> => ["out"; short('o')],
    min_recall: Option<f64> => ["min-recall";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::Quality`].
#[derive(Debug)]
pub struct QualityArgs {
    foops_url: String => ["foops-url"; default_value("")],
    strict: bool => ["strict";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::CompileGts`].
#[derive(Debug)]
pub struct CompileGtsArgs {
    out: Option<PathBuf> => ["out"; short('o')],
    sign_key: Option<PathBuf> => ["sign-key";],
    public_key: Option<PathBuf> => ["public-key";],
    /// The build profile the snapshot is regenerated under. Signing requires `release`.
    profile: SyncProfile => ["profile"; default_value("ordinary")],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::ImportFoundation`].
#[derive(Debug)]
pub struct ImportFoundationArgs {
    jsonl: PathBuf => [;],
    out: PathBuf => ["out"; default_value("build/foundation")],
    nq: Option<PathBuf> => ["nq";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::Describe`].
#[derive(Debug)]
pub struct DescribeArgs {
    term: String => [;],
    gts: Option<PathBuf> => ["gts";],
    lang: Option<String> => ["lang"; short('l')],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::ShapeEquivalence`].
#[derive(Debug)]
pub struct ShapeEquivalenceArgs {
    /// Restrict the scan (and the exit code) to legacy `shapes.ttl` under this directory
    /// (repo-relative or absolute); default scans every slice.
    path: Option<PathBuf> => ["path";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::ConformanceBless`].
#[derive(Debug)]
pub struct ConformanceBlessArgs {
    /// The cases to refresh; at least one is required.
    cases: Vec<PathBuf> => [; required()],
    /// Seed a new case: write the full produced golden set, not only the goldens it commits.
    init: bool => ["init";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::ShapeLift`].
#[derive(Debug)]
pub struct ShapeLiftArgs {
    /// Restrict the scan (and the exit code) to legacy `shapes.ttl` under this directory
    /// (repo-relative or absolute); default scans every slice.
    path: Option<PathBuf> => ["path";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::ShapeMigrate`].
#[derive(Debug)]
pub struct ShapeMigrateArgs {
    /// Restrict the scan to legacy `shapes.ttl` under this directory (repo-relative or absolute);
    /// default scans every slice.
    path: Option<PathBuf> => ["path";],
    /// Write the changes (inject axioms, or delete blocks under `--prune`); default is dry-run.
    apply: bool => ["apply";],
    /// Prune phase: delete `shapes.ttl` blocks the projector already reproduces (run after a
    /// regenerate) instead of injecting grounding.
    prune: bool => ["prune";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::Certify`].
#[derive(Debug)]
pub struct CertifyArgs {
    input_path: PathBuf => [;],
    profile: Option<String> => ["profile";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::SliceQualitySeedFloors`].
#[derive(Debug)]
pub struct SliceQualitySeedFloorsArgs {
    /// Seed exactly one named rubric axis (its IRI local name, e.g.
    /// axisShapeMigration). Exactly one of --axis / --all-axes is required.
    axis: Option<String> => ["axis";],
    /// Seed every rubric axis that lacks a committed floor for a given slice.
    /// Exactly one of --axis / --all-axes is required.
    all_axes: bool => ["all-axes";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::SliceQualityRelocationPreview`].
#[derive(Debug)]
pub struct SliceQualityRelocationPreviewArgs {
    /// A term IRI that would move. Repeatable; at least one is required.
    term: Vec<String> => ["term"; required()],
    /// The slice IRI (or slice local name) the terms would depart.
    from: String => ["from";],
    /// The slice IRI (or slice local name) the terms would arrive at.
    to: String => ["to";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::SliceFixDeps`].
#[derive(Debug)]
pub struct SliceFixDepsArgs {
    apply: bool => ["apply";],
    slices_dir: Option<PathBuf> => ["slices-dir";],
}
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::BoxRoles`].
#[derive(Debug)]
pub struct BoxRolesArgs {

}
@subcommand command: BoxRolesCommands;
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::Logic`].
#[derive(Debug)]
pub struct LogicArgs {

}
@subcommand command: LogicCommands;
}

gmeow_cli_core::cli_fields! {
/// Arguments for [`Commands::I18n`].
#[derive(Debug)]
pub struct I18nArgs {

}
@subcommand command: I18nCommands;
}

gmeow_cli_core::cli_fields! {
/// Select the slice or repository scope and its quality report format.
#[derive(Debug)]
pub struct SliceQualityArgs {
    /// The slice directory to score (omit with --all).
    path: Option<PathBuf> => [; conflicts(&["all"])],
    /// Sweep every slice under slices/ instead of one path.
    all: bool => ["all";],
    /// Output rendering: text (default), json, sarif, or rdf.
    format: Option<String> => ["format";],
    /// Gate this run at an explicit tier: exit non-zero if the measured
    /// roll-up is below TIER (a tier local name or label, e.g. Grounded,
    /// Linked, Exemplified, Maximal, Registered). Unset = advisory (always
    /// exit 0). With --all, fails if ANY swept slice is below TIER, naming
    /// each. Render/emit still happen first; the gate only sets the exit code.
    min_tier: Option<String> => ["min-tier";],
    /// Diagnostics console surface (flag > env > auto).
    diagnostics_console: Option<String> => ["diagnostics-console";],
    /// Comma-separated diagnostics artifacts to write: json,sarif,html.
    diagnostics_artifacts: Option<String> => ["diagnostics-artifacts";],
    /// Directory the diagnostics artifacts are written under.
    diagnostics_dir: Option<PathBuf> => ["diagnostics-dir";],
    /// Filename stem for the written diagnostics artifacts.
    diagnostics_stem: Option<String> => ["diagnostics-stem";],
    /// Diagnostics category stamped into the report metadata.
    diagnostics_category: Option<String> => ["diagnostics-category";],
}
}

gmeow_cli_core::cli_commands! {
/// The developer subcommands.
#[derive(Debug)]
pub enum Commands {
    /// Print the build recipe embedded by the dedicated producer builder.
    BuildIdentity = "build-identity",
    /// Print the gmeow package version.
    Version = "version",
    /// Refresh strict native receipt references from a bounded original execution.
    NativeReceiptVectors = "native-receipt-vectors",
    /// Show a summary of the bundled GMEOW ontology snapshot.
    Info = "info",
    /// Produce or authenticate the exact pre-test fixture DAG.
    TestFixtures = "test-fixtures" (TestFixturesArgs),
    /// Private child-process executor for one producer-owned declarative-spec wave.
    SliceSpecWorker = "slice-spec-worker" (SliceSpecWorkerArgs),
    /// Run the canonical one-pass pipeline, strict gates, and output projections.
    Sync = "sync" (SyncArgs),
    /// Project the flat consumer tree back out of gmeow.gts.
    Fanout = "fanout" (FanoutArgs),
    /// Measure real, deterministic per-format documentation byte sizes and the
    /// three external-distribution design totals. The print format is the compiled
    /// PDF under `dist/gmeow-docs/pdf`, refused unless compiled from the current inputs.
    DocsMeasure = "docs-measure",
    /// Verify two independent in-memory documentation productions and their size
    /// accounting; the print PDF is read from `dist/` and checked against the source.
    DocsMeasureVerify = "docs-measure-verify",
    /// Assemble the standalone `<gmeow-console>` tree (shell + shared engine assets)
    /// into a directory, off the same bundle-backed exec the site render uses.
    ConsoleAssemble = "console-assemble" (ConsoleAssembleArgs),
    /// Package the materialized `dist/gmeow-docs/` external documentation
    /// distribution into one deterministic content-addressed release asset,
    /// alongside a `.blake3` sidecar for the DCAT release manifest.
    DocsPackage = "docs-package" (DocsPackageArgs),
    /// Content-address the materialized `dist/gmeow-docs/` trees (including the
    /// compiled `gmeow.pdf`) and write the DCAT release manifest over them.
    DocsSeal = "docs-seal" (DocsSealArgs),
    /// Fold evidence into a signed GTS output with its mandatory ingestion companion.
    ReleaseBundle = "release-bundle" (ReleaseBundleArgs),
    /// Audit the mandatory zstd-rsyncable frame profile of a GTS bundle.
    GtsFrameProfile = "gts-frame-profile" (GtsFrameProfileArgs),
    /// Audit the whole MEDIUM axis of any GMEOW-authored GTS artifact — the dist
    /// bundle, a runtime `~/.gmeow/*.gts` store, or a whole-artifact product.
    MediumGate = "medium-gate" (MediumGateArgs),
    /// Measure the complete dictionary and codec grids on the optimized producer.
    MediumSweep = "medium-sweep" (MediumSweepArgs),
    /// Run the pipeline once recording what every stage body reads through every
    /// dataflow edge, and write the declarations those reads need to the file named by
    /// `--out`.
    PipelineReads = "pipeline-reads" (PipelineReadsArgs),
    /// Grade the reads the last pipeline run recorded against the pipeline slice's
    /// recorded-read constraints. Reads the published run record, the synchronization
    /// manifest and the authored description; it never runs the pipeline, and it refuses a
    /// record that is absent, stale or incomplete.
    PipelineRunGrade = "pipeline-run-grade" (PipelineRunGradeArgs),
    /// Read the verdict of the last synchronization: succeed only when a clean run wrote
    /// the manifest of the selected output and profile and the authored inputs have not
    /// changed since. Reads the manifest and the authored inputs; it never runs the
    /// pipeline.
    SyncVerdict = "sync-verdict" (SyncVerdictArgs),
    /// Compare the authored output-scope query with every executable build profile.
    PipelineScopeCheck = "pipeline-scope-check",
    /// Write a declaration-only bootstrap table with zero measured evidence.
    MediumSeed = "medium-seed" (MediumSeedArgs),
    /// Advance the computed term-changelog authority at an accepted release boundary.
    TermReleaseAuthority = "term-release-authority" (TermReleaseAuthorityArgs),
    /// Validate Turtle syntax, term annotations, and SHACL conformance.
    Validate = "validate" (ValidateArgs),
    /// Write first-class diagnostics artifacts for the whole dev gate.
    Feedback = "feedback" (FeedbackArgs),
    /// Run an external gate tool and represent a failure as a canonical finding.
    ExternalTool = "external-tool" (ExternalToolArgs),
    /// Verify every constitutional principle has live enforcement.
    ConstitutionCheck = "constitution-check",
    /// Audit claims (ungrounded / contradicted / stale) over data files.
    Audit = "audit" (AuditArgs),
    /// Emit the RDF compliance report.
    ComplianceReport = "compliance-report" (ComplianceReportArgs),
    /// Reason over the ontology (native EL/DL, Docker-free).
    Reason = "reason" (ReasonArgs),
    /// Explain unsatisfiable classes / inconsistency.
    Explain = "explain",
    /// Run reasoned-graph negative tests (native).
    Verify = "verify" (VerifyArgs),
    /// Run native reasoning followed by reasoned-graph verify.
    ReasonVerify = "reason-verify" (ReasonVerifyArgs),
    /// Run TQL: typed placement display or scoped zoned UTC-Gregorian timestamp comparisons.
    Temporal = "temporal" (TemporalArgs),
    /// Report the import/extract policy for an alignment target.
    Extract = "extract" (ExtractArgs),
    /// Lint SSSOM property mappings for direction/domain-range mismatches.
    LintAlignment = "lint-alignment" (LintAlignmentArgs),
    /// Lint the rust-rendered ontology-docs site.
    DocLint = "doc-lint",
    /// Verify Rust crate layering and repository-static policy.
    CrateCheck = "crate-check",
    /// Print `producer` or `exempt`: whether the command line after it needs the
    /// authenticated producer. `scripts/gmeow-dev-route` asks before choosing a build.
    ProducerBoundary = "producer-boundary" (ProducerBoundaryArgs),
    /// Run every competency question of one slice's `tests/competency.ttl`, read-only.
    SliceCompetency = "slice-competency" (SliceCompetencyArgs),
    /// Re-vendor minimal target-axiom snapshots (network).
    RefreshTargetAxioms = "refresh-target-axioms" (RefreshTargetAxiomsArgs),
    /// Derive and check the BFO 2020 Common Logic inventory from the pinned upstream files.
    BfoInventory = "bfo-inventory" (BfoInventoryArgs),
    /// Derive and check the LOZE grounding-target inventory from the pinned RDF.
    LozeInventory = "loze-inventory" (LozeInventoryArgs),
    /// Derive and check the LOZE coverage inventory from the target inventory and slice manifests.
    LozeCoverage = "loze-coverage" (LozeCoverageArgs),
    /// Compose LOZE grounding through the GMEOW identity into the gUFO, BFO, DUL and process-model bridge rows.
    LozeTrace = "loze-trace" (LozeTraceArgs),
    /// Build alignment axioms + VoID linksets from SSSOM.
    Mappings = "mappings",
    /// Validate the Wikidata QIDs/PIDs used in the mappings.
    Wikidata = "wikidata" (WikidataArgs),
    /// Report Wikidata mapping coverage by domain/module.
    WikidataCoverage = "wikidata-coverage" (WikidataCoverageArgs),
    /// Report Dublin Core mapping coverage by namespace.
    DcCoverage = "dc-coverage" (DcCoverageArgs),
    /// Audit consumer→GMEOW up-projection invertibility.
    UpProjectionAudit = "up-projection-audit" (UpProjectionAuditArgs),
    /// Report how much of the vendored entity slice GMEOW covers.
    Coverage = "coverage" (CoverageArgs),
    /// Generate the CrossRef DOI deposit XML.
    Crossref = "crossref",
    /// Canonicalize the authored ontology sources.
    Normalize = "normalize",
    /// Build serializations and OWL-native syntaxes into dist/.
    Build = "build",
    /// Project GMEOW to a pure vocabulary profile.
    Project = "project" (ProjectArgs),
    /// Transpile an A-Box to MAXIMAL(G).
    Transform = "transform" (TransformArgs),
    /// Lift a consumer-vocabulary RDF file UP into pure GMEOW.
    UpProject = "up-project" (UpProjectArgs),
    /// Score the full transpile against real data.
    Acceptance = "acceptance" (AcceptanceArgs),
    /// Run OOPS! (pitfalls) and optionally FOOPS! (FAIR).
    Quality = "quality" (QualityArgs),
    /// Compile the statement-complete GTS snapshot and its ingestion companion.
    CompileGts = "compile-gts" (CompileGtsArgs),
    /// Start the GMEOW MCP server (wired in the MCP task).
    Mcp = "mcp",
    /// Import the foundation corpus.
    ImportFoundation = "import-foundation" (ImportFoundationArgs),
    /// Describe a GMEOW term as useful prose.
    Describe = "describe" (DescribeArgs),
    /// Prove legacy `shapes.ttl` blocks are reproduced by the projected validation shapes.
    ShapeEquivalence = "shape-equivalence" (ShapeEquivalenceArgs),
    /// Refresh the expected outputs of the named conformance cases from the native runner.
    /// Every case is named explicitly, by path or by its id under `conformance/logic/cases`.
    ConformanceBless = "conformance-bless" (ConformanceBlessArgs),
    /// Propose (and certify) the OWL antecedent that would ground each legacy `shapes.ttl` block.
    ShapeLift = "shape-lift" (ShapeLiftArgs),
    /// Automated shape migration: inject the lifted OWL grounding into each class's module.ttl
    /// (`--apply`), then delete the now-equivalent `shapes.ttl` blocks (`--prune`, after a
    /// regenerate). Default is a dry-run report.
    ShapeMigrate = "shape-migrate" (ShapeMigrateArgs),
    /// Statically certify a logic program against its declared profile.
    Certify = "certify" (CertifyArgs),
    /// Score a slice against the slice-quality rubric and emit ranked uplift advice.
    SliceQuality = "slice-quality" (SliceQualityArgs),
    /// Enforce the opt-in slice-quality tier ratchet (a `make check` gate).
    SliceQualityGate = "slice-quality-gate",
    /// Emit `gmeow:AxisFloorCommitment` TTL for the live measured scores, so a human
    /// can seed a NEW axis's floors at the actual measurement and paste them into
    /// `slices/core/slice-quality-rubric/module.ttl`. ONE-SHOT per axis: this seeds a
    /// new axis's floors ONCE — re-running to "refresh" an already-floored axis is
    /// forbidden (a dropped score would red monotonicity; a risen score would silently
    /// ratchet the floor up = banned auto-calibration). Raise a floor later only by a
    /// deliberate hand-edit of the individual, never a seeder re-run. Emit-only: the
    /// TTL goes to stdout for the human to commit.
    SliceQualitySeedFloors = "slice-quality-seed-floors" (SliceQualitySeedFloorsArgs),
    /// Emit `gmeow:ProjectionCeilingCommitment` TTL at the CURRENT measured
    /// ungrounded residue for every (slice, guarded-vocabulary) pair with nonzero
    /// residue, so a human can grandfather the existing residue into
    /// `slices/core/slice-quality-rubric/module.ttl`. Uses the SAME shared counter
    /// (`gmeow_slice_quality::measure_repo_residues`) the ratchet gate reads — seed
    /// and gate can never diverge. EMIT-ONLY, GRANDFATHER-ONCE: this seeds the
    /// ceiling ABox at whatever residue is live the moment it is run; re-running it
    /// to "refresh" a ceiling whose measured residue has since risen is a banned
    /// auto-calibration (the correct response to a risen residue is the gate reading,
    /// never a re-seed that raises the ceiling to match). Lowering a ceiling later,
    /// after a genuine measured migration grounds constructs out of the residue, is
    /// always a deliberate hand-edit of the individual, never a seeder re-run. The
    /// TTL goes to stdout for the human to commit.
    SliceQualitySeedCeilings = "slice-quality-seed-ceilings" {
    },
    /// Report-only migration dashboard for the projection-vocabulary ratchet: for
    /// every (slice, guarded-vocabulary) cell with either a live measured residue
    /// or a committed ceiling, print measured/ceiling/headroom. `measured` is a
    /// LIVE scan through the same shared counter the ratchet gate reads — it is
    /// NEVER persisted as a `SoundUnder` projection (a scan result is entailed by
    /// no resident individual). Always exits 0; never gates `make check`. A
    /// ceiling is never tuned to this report's numbers — lowering one is always a
    /// deliberate hand-edit after a genuine measured migration.
    SliceQualityProjectionDebt = "slice-quality-projection-debt" {
    },
    /// Report-only PREVIEW of relocating named terms between two slices: per guarded
    /// vocabulary, the transport plan (how much residue would move, what credit the
    /// source lowering would raise, what the destination would have to ask for), the
    /// residual UNPAID demand, the residue-conservation reason codes that explain why
    /// residue is not conserved across the move, and the AXIS-FLOOR COLLATERAL — the
    /// committed axis floors on both slices with their live headroom. Floors are
    /// deliberately NOT netted by relocation (an axis floor measures the documentation
    /// quality of the inventory a slice OWNS, which really is location-dependent), so a
    /// maintainer must see that cost before moving, not after. When none of the
    /// requested terms anchors residue in the source slice, it lists the terms that DO,
    /// per vocabulary, with the construct count each would carry — the discovery
    /// surface, since the relocation-invariant anchor is derived and cannot be read off
    /// the Turtle. Never gates on its findings; malformed input, rubric-load and
    /// measurement errors still fail non-zero. Its numbers are never fed back into a
    /// ceiling.
    SliceQualityRelocationPreview = "slice-quality-relocation-preview" (SliceQualityRelocationPreviewArgs),
    /// Propose manifest dependency edits as a reviewable unified diff.
    SliceFixDeps = "slice-fix-deps" (SliceFixDepsArgs),
    /// Audit graph-box role coverage in authored sources.
    BoxRoles = "box-roles" (BoxRolesArgs),
    /// Logic-stack operations.
    Logic = "logic" (LogicArgs),
    /// Internationalization toolchain.
    I18n = "i18n" (I18nArgs),
}
}

gmeow_cli_core::cli_commands! {
/// `gmeow-dev box-roles` subcommands.
#[derive(Debug)]
pub enum BoxRolesCommands {
    /// Audit explicit ABox/TBox/RBox/CBox/ConfigBox role coverage.
    Audit = "audit" {
        json: bool => ["json";],
    },
}
}

gmeow_cli_core::cli_commands! {
/// `gmeow-dev logic` subcommands.
#[derive(Debug)]
pub enum LogicCommands {
    /// Resolve a backward goal over a materialized world.
    Query = "query" {
        world: PathBuf => [;],
        query_file: PathBuf => [;],
        profile: String => ["profile"; default_value("PositiveHornProfile")],
        world_iri: Option<String> => ["world-iri";],
        max_answers: Option<usize> => ["max-answers";],
        max_steps: Option<u64> => ["max-steps";],
        json: bool => ["json";],
    },
    /// Compile logic: vocabulary → IR → canonical artifact + projections.
    Compile = "compile" {
        check: bool => ["check";],
        mode: Option<String> => ["mode"; checked(|mode| dev_logic::check_mode(mode).map_err(|error| error.to_string()))],
    },
    /// Inspect the prepared native canon in a produced bundle without executing it.
    PreparedCanon = "prepared-canon" {
        /// Path to the produced GTS bundle.
        bundle: PathBuf => [;],
    },
}
}

gmeow_cli_core::cli_commands! {
/// `gmeow-dev i18n` subcommands.
#[derive(Debug)]
pub enum I18nCommands {
    /// Extract translatable ontology strings into gettext catalogs.
    Extract = "extract" {
        root: Option<PathBuf> => ["root";],
        output_dir: Option<PathBuf> => ["output-dir"; short('o')],
        lang: Option<String> => ["lang"; short('l')],
        terms_only: bool => ["terms-only";],
    },
    /// Reject malformed, stale-risk, or mechanically corrupted translations.
    Lint = "lint" {
        root: Option<PathBuf> => ["root";],
        max_fuzzy_ratio: f64 => ["max-fuzzy-ratio"; default_value("100.0")],
    },
    /// Sync English translations from PO catalogs back to canonical sources.
    SyncEnglish = "sync-english" {
        root: Option<PathBuf> => ["root";],
        dry_run: bool => ["dry-run";],
    },
    /// Merge committed PO translations into a multilingual RDF graph.
    Merge = "merge" {
        root: Option<PathBuf> => ["root";],
        output: Option<PathBuf> => ["output"; short('o')],
        lang: Option<String> => ["lang";],
    },
    /// Export translated PO catalogs to a flat CSV file.
    ExportCsv = "export-csv" {
        root: Option<PathBuf> => ["root";],
        output: Option<PathBuf> => ["output"; short('o')],
    },
    /// Export translated PO catalogs to an XLIFF 1.2 file.
    ExportXliff = "export-xliff" {
        root: Option<PathBuf> => ["root";],
        output: Option<PathBuf> => ["output"; short('o')],
    },
}
}

/// `gmeow-dev version` — print the package version to stdout.
fn version() -> i32 {
    println!("{}", env!("CARGO_PKG_VERSION"));
    0
}

/// `gmeow-dev info` — summarize the committed GTS snapshot.
fn info() -> i32 {
    let root = project_root();
    let bytes = match snapshot_bytes(&root) {
        Ok(b) => b,
        Err(code) => return code,
    };
    let graph = purrdf::gts::reader::read(&bytes, true, None);
    println!("gmeow.gts");
    println!("  terms        {}", graph.terms.len());
    println!("  quads        {}", graph.quads.len());
    println!("  reifiers     {}", graph.reifiers.len());
    println!("  annotations  {}", graph.annotations.len());
    println!("  docs blobs   {}", graph.blobs.len());
    println!("  opaque       {}", graph.opaque.len());
    for diag in &graph.diagnostics {
        dev_common::note(
            "gmeow-dev.info.diagnostic",
            format!("{}: {}", diag.code, diag.detail),
        );
    }
    0
}

/// `gmeow-dev mcp` — serve the native, repo-anchored MCP developer surface over
/// stdio. Reads the on-disk `generated/dist/gmeow.gts` snapshot from the working
/// tree (like every other dev command) and passes the repository root to
/// [`gmeow_mcp_dev::dev_server`], which registers the four repo-reading maintenance
/// tools (validate/reason/sync/constitution) plus the Constitution resource into the
/// consumer surface through the MCP extension seam. Blocks on the JSON-RPC loop
/// until EOF.
fn mcp() -> i32 {
    let root = project_root();
    let bytes = match snapshot_bytes(&root) {
        Ok(b) => b,
        Err(code) => return code,
    };
    let server = match gmeow_mcp_dev::dev_server(&bytes, root) {
        Ok(server) => server,
        Err(e) => return dev_common::fail(format!("mcp: {e}")),
    };
    match server.run_stdio() {
        Ok(()) => 0,
        Err(e) => dev_common::fail(format!("mcp: {e}")),
    }
}

/// Report a selected allocator observation failure through the dev CLI console.
pub fn report_allocator_observation_failure(error: &std::io::Error) {
    dev_common::emit_error("gmeow-dev.allocator-observation.failed", error.to_string());
}

/// Report that the selected stage memory log could not be opened.
pub fn report_stage_memory_log_failure(error: &gmeow_cli_core::StageMemoryLogError) {
    dev_common::emit_error("gmeow-dev.stage-memory-log.failed", error.to_string());
}

/// Parse the arguments, dispatch to the wired backend, and return the exit code.
pub fn run() -> i32 {
    let cli = match Cli::parse_args(std::env::args_os().skip(1).collect()) {
        Ok(cli) => cli,
        Err(error) => {
            let status = error.exit_code();
            if let Err(print_error) = gmeow_cli_core::arguments::write_outcome(&error) {
                return dev_common::fail(format!("print CLI help or usage error: {print_error}"));
            }
            return status;
        }
    };
    if dev_producer::requires_admission(&cli.command)
        && let Err(error) = dev_producer::admit()
    {
        return dev_common::fail(format!("producer admission: {error}"));
    }
    let console = cli.console;
    match cli.command {
        Commands::Version => version(),
        Commands::NativeReceiptVectors => dev_native_receipt_vectors::run(),
        Commands::BuildIdentity => {
            println!("{}", gmeow_pipeline::cache::PRODUCER_BUILD_CONTRACT);
            0
        }
        Commands::Info => info(),
        Commands::TestFixtures(TestFixturesArgs {
            mode,
            scope,
            timings_json,
            bundle_import_cache_root,
            expected_source_digest,
        }) => dev_test_fixtures::run(
            mode,
            scope,
            timings_json.as_deref(),
            bundle_import_cache_root.as_deref(),
            expected_source_digest.as_deref(),
        ),
        Commands::SliceSpecWorker(SliceSpecWorkerArgs {
            kind,
            specs,
            workers,
        }) => dev_test_fixtures::run_slice_spec_worker(&kind, &specs, workers),
        Commands::Sync(SyncArgs {
            mode,
            outputs,
            profile,
            verdict,
            jobs,
            metadata,
            list_paths,
            lang,
            timings_json,
            verbose,
        }) => dev_sync::sync(
            mode,
            outputs,
            profile,
            verdict,
            jobs,
            lang.as_deref(),
            timings_json.as_deref(),
            metadata,
            list_paths,
            verbose,
            console,
        ),
        Commands::Fanout(FanoutArgs { jobs, timings_json }) => {
            dev_build::fanout(jobs, timings_json.as_deref(), console)
        }
        Commands::DocsMeasure => dev_docs_measure::docs_measure(),
        Commands::DocsMeasureVerify => dev_docs_measure::docs_measure_verify(),
        Commands::ConsoleAssemble(ConsoleAssembleArgs { out }) => {
            dev_project::console_assemble(&out)
        }
        Commands::DocsPackage(DocsPackageArgs { out }) => dev_docs_package::docs_package(&out),
        Commands::DocsSeal(DocsSealArgs { check }) => dev_docs_seal::docs_seal(check),
        Commands::ReleaseBundle(ReleaseBundleArgs {
            out,
            sign_key,
            public_key,
            source,
            issued_at,
            attester,
            release_subject,
            evidence,
        }) => dev_build::release_bundle(
            &out,
            &sign_key,
            &public_key,
            &source,
            &issued_at,
            &attester,
            &release_subject,
            &evidence,
        ),
        Commands::GtsFrameProfile(GtsFrameProfileArgs { gts }) => {
            dev_validate::gts_frame_profile(&gts)
        }
        Commands::MediumGate(MediumGateArgs { gts, registry }) => {
            dev_validate::medium_gate(&gts, &registry)
        }
        Commands::MediumSweep(MediumSweepArgs {
            out,
            jobs,
            grid_width,
        }) => dev_medium_sweep::run(&out, jobs, grid_width),
        Commands::MediumSeed(MediumSeedArgs { out }) => dev_medium_sweep::seed(&out),
        Commands::PipelineReads(PipelineReadsArgs { out, jobs }) => {
            dev_pipeline_reads::run(&out, jobs)
        }
        Commands::PipelineRunGrade(PipelineRunGradeArgs { outputs, profile }) => {
            dev_pipeline_run_grade::run(outputs, profile)
        }
        Commands::SyncVerdict(SyncVerdictArgs { outputs, profile }) => {
            dev_sync::sync_verdict(outputs, profile)
        }
        Commands::PipelineScopeCheck => dev_pipeline_scope::run(),
        Commands::TermReleaseAuthority(TermReleaseAuthorityArgs { bootstrap }) => {
            dev_term_release_authority::run(bootstrap)
        }
        Commands::Validate(ValidateArgs {
            timings,
            timings_json,
            gts,
            trust_policy,
            require_signed,
            trusted_key,
            deep,
        }) => dev_validate::validate(
            timings,
            timings_json.as_deref(),
            gts.as_deref(),
            trust_policy.as_deref(),
            require_signed,
            trusted_key.as_deref(),
            deep,
        ),
        Commands::Feedback(FeedbackArgs {
            diagnostics_console,
            diagnostics_artifacts,
            diagnostics_dir,
            diagnostics_stem,
            diagnostics_category,
            timings: _,
        }) => dev_feedback::feedback(
            diagnostics_console.as_deref().and_then(parse_console),
            diagnostics_artifacts.as_deref(),
            diagnostics_dir.as_deref(),
            diagnostics_stem.as_deref(),
            diagnostics_category.as_deref(),
        ),
        Commands::ExternalTool(ExternalToolArgs {
            name,
            diagnostics_console,
            diagnostics_artifacts,
            diagnostics_dir,
            diagnostics_stem,
            diagnostics_category,
            command,
        }) => dev_feedback::external_tool(
            &command,
            &name,
            diagnostics_console.as_deref().and_then(parse_console),
            diagnostics_artifacts.as_deref(),
            diagnostics_dir.as_deref(),
            diagnostics_stem.as_deref(),
            diagnostics_category.as_deref(),
        ),
        Commands::ConstitutionCheck => dev_gates::constitution_check(),
        Commands::Audit(AuditArgs {
            files,
            json,
            strict,
        }) => dev_gates::audit(&files, json, strict),
        Commands::ComplianceReport(ComplianceReportArgs { from_passing_check }) => {
            dev_project::compliance_report(from_passing_check)
        }
        Commands::Reason(ReasonArgs {
            mode,
            fresh,
            timings_json,
            ..
        }) => dev_reason::reason(&mode, fresh, timings_json.as_deref()),
        Commands::Explain => dev_reason::explain(),
        Commands::Verify(VerifyArgs {
            mode,
            fresh,
            timings_json,
            ..
        }) => dev_reason::verify(&mode, fresh, timings_json.as_deref()),
        Commands::ReasonVerify(ReasonVerifyArgs {
            fresh,
            merge: _,
            timings_json,
        }) => dev_reason::reason_verify(fresh, timings_json.as_deref()),
        Commands::Temporal(TemporalArgs {
            query,
            data,
            focus,
            window_start,
            window_end,
            valid_at,
            as_of,
        }) => dev_project::temporal(
            &query,
            data.as_deref(),
            focus.as_deref(),
            window_start.as_deref(),
            window_end.as_deref(),
            valid_at.as_deref(),
            as_of.as_deref(),
        ),
        Commands::Extract(ExtractArgs { target }) => dev_gates::extract(&target),
        Commands::SliceCompetency(SliceCompetencyArgs { path }) => {
            dev_slice_competency::slice_competency(&path)
        }
        Commands::LintAlignment(LintAlignmentArgs { network, strict }) => {
            dev_gates::lint_alignment(network, strict)
        }
        Commands::DocLint => dev_gates::doc_lint(),
        Commands::CrateCheck => dev_gates::crate_check(),
        Commands::ProducerBoundary(ProducerBoundaryArgs { argv }) => {
            dev_producer::report_boundary(&argv)
        }
        Commands::RefreshTargetAxioms(RefreshTargetAxiomsArgs { target }) => {
            dev_project::refresh_target_axioms(&target)
        }
        Commands::BfoInventory(BfoInventoryArgs { write, vendor }) => {
            let mode = match (write, vendor) {
                (_, true) => dev_bfo_inventory::Mode::Vendor,
                (true, _) => dev_bfo_inventory::Mode::Write,
                _ => dev_bfo_inventory::Mode::Check,
            };
            dev_common::report_summary(|root| dev_bfo_inventory::execute(root, mode))
        }
        Commands::LozeInventory(LozeInventoryArgs { write, vendor }) => {
            let mode = match (write, vendor) {
                (_, true) => dev_loze_inventory::Mode::Vendor,
                (true, _) => dev_loze_inventory::Mode::Write,
                _ => dev_loze_inventory::Mode::Check,
            };
            dev_common::report_summary(|root| dev_loze_inventory::execute(root, mode))
        }
        Commands::LozeCoverage(LozeCoverageArgs { write }) => {
            let mode = if write {
                dev_loze_coverage::Mode::Write
            } else {
                dev_loze_coverage::Mode::Check
            };
            dev_common::report_summary(|root| dev_loze_coverage::execute(root, mode))
        }
        Commands::LozeTrace(LozeTraceArgs { write }) => {
            let mode = if write {
                dev_loze_trace::Mode::Write
            } else {
                dev_loze_trace::Mode::Check
            };
            dev_common::report_summary(|root| dev_loze_trace::execute(root, mode))
        }
        Commands::Mappings => dev_build::mappings(),
        Commands::Wikidata(WikidataArgs {
            existence,
            fixtures,
        }) => dev_gates::wikidata(existence, fixtures),
        Commands::WikidataCoverage(WikidataCoverageArgs { json, threshold }) => {
            dev_gates::wikidata_coverage(json, threshold)
        }
        Commands::DcCoverage(DcCoverageArgs { json, threshold }) => {
            dev_gates::dc_coverage(json, threshold)
        }
        Commands::UpProjectionAudit(UpProjectionAuditArgs { report, gaps }) => {
            dev_project::up_projection_audit(report.as_deref(), gaps)
        }
        Commands::Coverage(CoverageArgs {
            gaps,
            min_class,
            min_predicate,
        }) => dev_gates::coverage(gaps, min_class, min_predicate),
        Commands::Crossref => dev_project::crossref(),
        Commands::Normalize => dev_build::normalize(),
        Commands::Build => dev_transpile::build(),
        Commands::Project(ProjectArgs {
            source,
            profile,
            data,
            lang,
        }) => dev_transpile::project(source.as_deref(), &profile, &data, lang.as_deref()),
        Commands::Transform(TransformArgs {
            abox,
            out,
            profiles,
            diff_target,
            report,
            lang,
        }) => dev_transpile::transform(
            &abox,
            out.as_deref(),
            &profiles,
            diff_target.as_deref(),
            report.as_deref(),
            lang.as_deref(),
        ),
        Commands::UpProject(UpProjectArgs { source, out }) => {
            dev_transpile::up_project(&source, out.as_deref())
        }
        Commands::Acceptance(AcceptanceArgs {
            source,
            out,
            min_recall,
        }) => dev_gates::acceptance(source.as_deref(), out.as_deref(), min_recall),
        Commands::Quality(QualityArgs { foops_url, strict }) => {
            dev_gates::quality(&foops_url, strict)
        }
        Commands::CompileGts(CompileGtsArgs {
            out,
            sign_key,
            public_key,
            profile,
        }) => dev_build::compile_gts(
            out.as_deref(),
            sign_key.as_deref(),
            public_key.as_deref(),
            profile.build_profile(),
        ),
        Commands::Mcp => mcp(),
        Commands::ImportFoundation(ImportFoundationArgs { jsonl, out, nq }) => {
            dev_project::import_foundation(&jsonl, &out, nq.as_deref())
        }
        Commands::Describe(DescribeArgs { term, gts, lang }) => {
            dev_project::describe(&term, gts.as_deref(), lang.as_deref())
        }
        Commands::ShapeEquivalence(ShapeEquivalenceArgs { path }) => {
            dev_shapes::shape_equivalence(path.as_deref())
        }
        Commands::ConformanceBless(ConformanceBlessArgs { cases, init }) => {
            dev_conformance::conformance_bless(&cases, init)
        }
        Commands::ShapeLift(ShapeLiftArgs { path }) => dev_shapes::shape_lift(path.as_deref()),
        Commands::ShapeMigrate(ShapeMigrateArgs { path, apply, prune }) => {
            if prune {
                dev_shapes::shape_prune(path.as_deref(), apply)
            } else {
                dev_shapes::shape_migrate(path.as_deref(), apply)
            }
        }
        Commands::Certify(CertifyArgs {
            input_path,
            profile,
        }) => dev_reason::certify(&input_path, profile.as_deref()),
        Commands::SliceQuality(SliceQualityArgs {
            path,
            all,
            format,
            min_tier,
            diagnostics_console,
            diagnostics_artifacts,
            diagnostics_dir,
            diagnostics_stem,
            diagnostics_category,
        }) => dev_slice_quality::slice_quality(
            path.as_deref(),
            all,
            format.as_deref(),
            min_tier.as_deref(),
            diagnostics_console.as_deref().and_then(parse_console),
            diagnostics_artifacts.as_deref(),
            diagnostics_dir.as_deref(),
            diagnostics_stem.as_deref(),
            diagnostics_category.as_deref(),
        ),
        Commands::SliceQualityGate => dev_slice_quality::slice_quality_gate(),
        Commands::SliceQualitySeedFloors(SliceQualitySeedFloorsArgs { axis, all_axes }) => {
            dev_slice_quality::slice_quality_seed_floors(axis.as_deref(), all_axes)
        }
        Commands::SliceQualitySeedCeilings {} => dev_slice_quality::slice_quality_seed_ceilings(),
        Commands::SliceQualityProjectionDebt {} => {
            dev_slice_quality::slice_quality_projection_debt()
        }
        Commands::SliceQualityRelocationPreview(SliceQualityRelocationPreviewArgs {
            term,
            from,
            to,
        }) => dev_slice_quality::slice_quality_relocation_preview(&term, &from, &to),
        Commands::SliceFixDeps(SliceFixDepsArgs { apply, slices_dir }) => {
            dev_feedback::slice_fix_deps(apply, slices_dir.as_deref())
        }
        Commands::BoxRoles(BoxRolesArgs { command }) => match command {
            BoxRolesCommands::Audit { json } => dev_gates::box_roles_audit(json),
        },
        Commands::Logic(LogicArgs { command }) => match command {
            LogicCommands::Query {
                world,
                query_file,
                profile,
                world_iri,
                max_answers,
                max_steps,
                json,
            } => dev_logic::query(
                &world,
                &query_file,
                &profile,
                world_iri.as_deref(),
                max_answers,
                max_steps,
                json,
            ),
            LogicCommands::Compile { check, mode } => dev_logic::compile(check, mode.as_deref()),
            LogicCommands::PreparedCanon { bundle } => dev_logic::prepared_canon(&bundle),
        },
        Commands::I18n(I18nArgs { command }) => match command {
            I18nCommands::Extract {
                root,
                output_dir,
                lang,
                terms_only,
            } => dev_i18n::extract(
                root.as_deref(),
                output_dir.as_deref(),
                lang.as_deref(),
                terms_only,
            ),
            I18nCommands::Lint {
                root,
                max_fuzzy_ratio,
            } => dev_i18n::lint(root.as_deref(), max_fuzzy_ratio),
            I18nCommands::SyncEnglish { root, dry_run } => {
                dev_i18n::sync_english(root.as_deref(), dry_run)
            }
            I18nCommands::Merge { root, output, lang } => {
                dev_i18n::merge(root.as_deref(), output.as_deref(), lang.as_deref())
            }
            I18nCommands::ExportCsv { root, output } => {
                dev_i18n::export_csv(root.as_deref(), output.as_deref())
            }
            I18nCommands::ExportXliff { root, output } => {
                dev_i18n::export_xliff(root.as_deref(), output.as_deref())
            }
        },
    }
}

/// Parse a `--diagnostics-console` spelling into a [`ConsoleMode`].
fn parse_console(value: &str) -> Option<ConsoleMode> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" => Some(ConsoleMode::Auto),
        "pretty" => Some(ConsoleMode::Pretty),
        "text" => Some(ConsoleMode::Text),
        "jsonl" => Some(ConsoleMode::Jsonl),
        "silent" => Some(ConsoleMode::Silent),
        _ => None,
    }
}

impl Cli {
    pub(crate) fn parse_args(
        argv: Vec<std::ffi::OsString>,
    ) -> Result<Self, gmeow_cli_core::arguments::Outcome> {
        gmeow_cli_core::arguments::parse(
            argv,
            &gmeow_cli_core::arguments::Meta {
                name: "gmeow-dev",
                version: env!("CARGO_PKG_VERSION"),
                about: "The GMEOW ontology developer/maintenance CLI.",
            },
            &["external-tool", "producer-boundary"],
            &[
                "build-identity",
                "test-fixtures",
                "slice-spec-worker",
                "producer-boundary",
            ],
        )
    }

    #[cfg(test)]
    fn try_parse_from<'a>(
        argv: impl IntoIterator<Item = &'a str>,
    ) -> Result<Self, gmeow_cli_core::arguments::Outcome> {
        Self::parse_args(argv.into_iter().skip(1).map(Into::into).collect())
    }
}

fn grid_width_default() -> &'static str {
    static DEFAULT: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        gmeow_pipeline::medium::sweep::SweepConfig::DEFAULT_GRID_WIDTH.to_string()
    });
    &DEFAULT
}
