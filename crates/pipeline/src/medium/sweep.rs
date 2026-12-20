// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The off-gate dictionary SWEEP and its committed winner table.
//!
//! Which `(strategy, target length)` a dictionary should be trained at is a
//! MEASUREMENT, not an assumption — a term table is the right guess for a payload
//! dominated by vocabulary and the wrong one for a payload dominated by repeated
//! structure, and the same is true of every target length on the grid. But the
//! measurement is expensive: it re-trains each dictionary once per grid cell and
//! re-encodes that dictionary's whole frame population against it.
//!
//! So the sweep follows the pattern this repo already uses for expensive evidence
//! (`bench/baseline.json` ← `make maint-bench-baseline`, `bench/cost-baseline.json` ←
//! `make maint-bench-cost-baseline`): it runs in a MAINTAINER lane
//! (`make maint-medium-sweep`), writes its whole grid plus the winner it selected to a
//! COMMITTED artifact ([`MEDIUM_BASELINE_PATH`]), and the build then consumes only the
//! winners. `stage-medium-dictionaries` therefore stays deterministic and
//! sweep-free — a per-build sweep would make the shipped dictionaries a function of
//! how much CPU the machine had.
//!
//! # The winner table ↔ the DECLARED registry is a bijection
//!
//! [`check_bijection`] hard-fails in BOTH directions: a declared dictionary with no
//! committed row (a dictionary nobody measured) and a committed row for a dictionary
//! the registry no longer declares (a stale winner still steering a trainer). Neither
//! is a warning.
//!
//! The measurable set ([`measurable_ids`]) is every declared dictionary, with no
//! exemption: what a training point steers is the SHIPPED bytes, and every declared
//! dictionary reaches its consumer as shipped bytes — through the bundle's own payload
//! frames, or through the in-band `"dct"` map a runtime store primes from.
//!
//! # What the split holds out, and what the overlap still is
//!
//! Each grid cell trains on the TRAINING SIDE of the dictionary's declared corpus —
//! the declared `gmeow:CorpusTrainingSplit` holds a content-addressed share of every
//! archive's members out — and scores on the WHOLE frame, which is the tar of all of
//! them. So every archive-backed cell is scored partly on members that cell never saw.
//! That is a real held-out share, and it is the precise claim: NOT that the frame is
//! held out (it is not — most of its bytes are training material), and NOT that the
//! dictionary generalizes to material outside the bundle (no experiment here could say
//! that, because the population a bundle dictionary primes IS the bundle's own
//! frames). The two-part code still charges the dictionary its own bytes, so a
//! "memorize everything" cell loses once the memorized bytes cost more than they save.
//! `bench/README.md` states the same beside the artifact.
//!
//! # The committed table is pinned to the corpus it was measured over
//!
//! A corpus is a SELECTOR, so an archive that gains or loses a member moves the corpus
//! without moving the table. Every row therefore carries `corpus_digest`, the identity
//! of the whole resolution the grid was searched over, and [`grade_dictionary`]
//! compares it with the corpus this build resolved. The declared-point check runs on
//! every build whether or not the two are equal, so a stale table still refuses a
//! declared cell that is absent from its grid, above the near-tie margin of its
//! winner, or not below the no-dictionary baseline. The corpus comparison decides only
//! whether the evidence is current. A RELEASE build refuses a mismatch (`gmeow:MediumCorpusDrift`),
//! because a release must ship dictionaries chosen by measurements of their own
//! material. An ordinary build trains at the declared point, warns, and records both
//! digests on the shipped realization (`gmeow:evidenceCorpusDigest`,
//! `gmeow:evidenceCorpusStale`), so an edit under a selected source tree does not stop
//! the build until the multi-hour sweep is re-run.
//!
//! # The declared point is held to the best cell within a near-tie margin
//!
//! [`declared_point`] requires the declared cell to be the committed winner or within
//! [`DECLARED_CELL_MARGIN_BASIS_POINTS`] of its two-part code, both read from the
//! committed grid. Above the margin, or off the grid, is a hard failure on every build.

use std::collections::BTreeSet;
use std::num::NonZeroUsize;
use std::path::Path;
use std::time::Instant;

use gmeow_validate::substrate::{PurrdfPackageIdentity, resolve_purrdf};
use purrdf_lex::json::{
    self,
    record::{FromJson, Record, ToJson},
};
use rayon::prelude::*;

#[path = "sweep/json.rs"]
mod json_codec;

#[cfg(test)]
#[path = "sweep.json.tests.rs"]
mod json_tests;

use super::measure::{DictionaryEffect, Population, encoded_len};
use super::registry::{DictionaryDef, DictionaryStrategy, MediumRegistry};
use super::{invalid_declaration, undeclared_dictionary};

/// The committed winner table + evidence — the ONE producer is
/// `make maint-medium-sweep`.
pub const MEDIUM_BASELINE_PATH: &str = "bench/medium-baseline.json";

/// The artifact's schema token, carried in band so a reader never has to guess which
/// shape it holds.
/// v3 binds every measurement to the exact PurRDF package sources and checksums.
/// Older tables do not identify their trainer and codec, so they are refused rather
/// than accepting measurements made by a different engine over the same corpus.
pub const MEDIUM_BASELINE_SCHEMA: &str = "gmeow.medium-baseline.v3";

/// The DECLARED target-length grid, in bytes.
///
/// Four points spanning two orders of magnitude rather than every power of two: each
/// cell costs one training pass plus a full re-encode of the dictionary's frame
/// population, and the response surface over target length is monotone-then-flat (a
/// dictionary stops learning once it has the corpus's repeated structure, after which
/// the extra in-band bytes are pure cost). A denser grid would multiply the lane's
/// cost to resolve differences the two-part code cannot see.
pub const SWEEP_TARGET_LENGTHS: [usize; 4] = [4096, 16384, 65536, 262_144];

/// The grid a dictionary is actually swept over: [`SWEEP_TARGET_LENGTHS`] UNION the
/// dictionary's own DECLARED target.
///
/// The incumbent is always priced. A grid that omitted the declared target would make
/// "the declaration is not the argmin" a statement about the grid rather than about
/// the declaration — the incumbent would lose by never having been measured — and the
/// build trains at the declaration, so the one cell that must be on the grid is the
/// one the shipped bytes come from.
#[must_use]
pub fn target_grid(declared: usize) -> Vec<usize> {
    let mut grid: BTreeSet<usize> = SWEEP_TARGET_LENGTHS.into_iter().collect();
    grid.insert(declared);
    grid.into_iter().collect()
}

/// The DECLARED strategy grid: every `gmeow:DictionaryStrategy` individual, so the
/// sweep can never quietly stop considering one.
pub const SWEEP_STRATEGIES: [DictionaryStrategy; 3] = [
    DictionaryStrategy::Trained,
    DictionaryStrategy::RawContent,
    DictionaryStrategy::TermTable,
];

/// The codecs the GLOBAL codec sweep compares the mandated one against.
pub const SWEEP_CODECS: [&str; 2] = ["zstd", "zstd-rsyncable"];

/// The levels the global codec sweep compares the mandated one against.
pub const SWEEP_LEVELS: [i32; 4] = [3, 9, 12, 19];

/// The committed sweep artifact.
///
/// The native JSON transport is object-only for every record; incidental Serde
/// positional arrays are not admitted. Unknown object members remain ignored,
/// while duplicate known fields, missing fields and explicit nulls are refused.
/// Declaration-order fields, vector order and the gain-fraction string are retained.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediumBaseline {
    /// [`MEDIUM_BASELINE_SCHEMA`].
    pub schema: String,
    /// Unique package identities in ascending name order, as emitted by the resolver.
    /// Exact comparison rejects missing, duplicate, reordered or stale identities.
    /// An unmeasured bootstrap seed carries an empty list.
    pub engine_identity: Vec<PurrdfPackageIdentity>,
    /// The global codec × level evidence behind the mandated Rule 6 chain.
    pub codec_sweep: CodecSweep,
    /// One row per MEASURABLE dictionary, sorted by id.
    pub dictionaries: Vec<DictionaryBaseline>,
}

/// The global codec × level sweep: the evidence that the mandated
/// `zstd-rsyncable` @ 12 chain is not dominated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodecSweep {
    /// The codec the media declare.
    pub mandated_codec: String,
    /// The level the media declare.
    pub mandated_level: i32,
    /// How many frames the sweep corpus held.
    pub corpus_frame_count: u64,
    /// The sweep corpus's uncompressed size.
    pub corpus_bytes: u64,
    /// The reps DECLARED-excluded from the sweep corpus, so the exclusion is data
    /// rather than an unstated habit.
    pub excluded_reps: Vec<String>,
    /// One row per `(codec, level)`, sorted.
    pub rows: Vec<CodecRow>,
    /// Whether the mandated chain is the smallest cell on the grid.
    ///
    /// It is `false`, and that is a PERMANENT, RECORDED fact rather than an open
    /// finding: the mandated `zstd-rsyncable` @ 12 chain costs materially more than
    /// plain `zstd` at the same level, and it is KEPT anyway. The grid prices SIZE
    /// ONLY, while GTS §8.4 rsyncable framing buys delta-transfer locality no size grid
    /// can see, and the mandated profile is normative Rule 6 doctrine. `bench/README.md`
    /// records the decision, the two facts that keep the tradeoff live, and what would
    /// have to be measured to reopen it.
    ///
    /// The flag is never silent: the sweep binary prints it on every run and
    /// `the_codec_grid_prices_the_mandated_cell_and_the_flag_matches_it` refuses a
    /// value that disagrees with the grid committed beside it.
    pub mandated_is_argmin: bool,
}

/// One cell of the codec × level grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodecRow {
    /// The wire codec name.
    pub codec: String,
    /// The zstd level.
    pub level: i32,
    /// The encoded size of the whole sweep corpus at this cell.
    pub bytes: u64,
}

/// One dictionary's committed winner + the grid it was chosen from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DictionaryBaseline {
    /// `gmeow:dictionaryId`.
    pub id: String,
    /// Which declared population the winner was selected over
    /// ([`Population::wire`]).
    pub population: String,
    /// The AUTHORED `gmeow:dictionaryStrategy`.
    pub declared_strategy: String,
    /// The AUTHORED `gmeow:dictionaryTargetLength`.
    pub declared_target_length: u64,
    /// The argmin strategy the sweep measured.
    pub winning_strategy: String,
    /// The argmin target length the sweep measured.
    pub winning_target_length: u64,
    /// Whether the AUTHORED declaration IS the measured argmin. `false` is a
    /// REPORTABLE FINDING, never a silent overwrite of the slice: the sweep prints it,
    /// and the build accepts it only while the declared cell stays within
    /// [`DECLARED_CELL_MARGIN_BASIS_POINTS`] of the winner ([`declared_point`]).
    pub declared_is_argmin: bool,
    /// The winner's `Σ_f |enc_d(f)|`.
    pub bytes_on_disk: u64,
    /// The same frames through `gmeow:mediumProfileBaselineL12`.
    pub bytes_on_disk_baseline: u64,
    /// The winner's own in-band bytes.
    pub dictionary_in_band_bytes: u64,
    /// `bytes_on_disk + dictionary_in_band_bytes`.
    pub two_part_code_bytes: u64,
    /// The bounded `[0, 1]` gain fraction, as its fixed six-decimal lexical form.
    pub dictionary_gain_fraction: String,
    /// How many samples the trainer was handed — the TRAINING side of the declared
    /// held-out split, not the whole resolved corpus.
    pub corpus_sample_count: u64,
    /// How many archive members the declared `gmeow:CorpusTrainingSplit` held out of
    /// training. They are still in the frame every grid cell was scored over, which is
    /// what makes the evaluation include material the dictionary never saw.
    pub held_out_sample_count: u64,
    /// The identity of the WHOLE resolved corpus the grid was searched over, held-out
    /// members included ([`crate::medium::corpus::CorpusResolution::digest`]).
    ///
    /// Without it the committed table can rot in silence: a corpus is a SELECTOR
    /// re-resolved every build, so an archive that gains or loses a member moves the
    /// corpus while the table sits still. The build re-derives this digest and compares
    /// ([`grade_dictionary`]): a release refuses any difference, and an ordinary build
    /// records it on the realization as stale evidence.
    pub corpus_digest: String,
    /// How many frames of the population were evaluated.
    pub evaluated_frame_count: u64,
    /// Every cell of the `(strategy, target length)` grid, sorted.
    pub grid: Vec<GridRow>,
}

impl DictionaryBaseline {
    /// The `(strategy, target length)` the build must train this dictionary at.
    ///
    /// # Errors
    /// The committed winning strategy is not a recognized
    /// `gmeow:DictionaryStrategy`, or its target length cannot be represented on
    /// this platform. No saturated target is substituted.
    pub fn winner(&self) -> Result<(DictionaryStrategy, usize), gmeow_errors::Diag> {
        let strategy = strategy_from_wire(&self.winning_strategy).ok_or_else(|| {
            invalid_declaration(format!(
                "{MEDIUM_BASELINE_PATH} row {:?} names winning strategy {:?}, which is not a \
                 recognized gmeow:DictionaryStrategy — there is no default strategy to fall back \
                 to, because the three produce different decode-side expectations",
                self.id, self.winning_strategy
            ))
        })?;
        let target = usize::try_from(self.winning_target_length).map_err(|_| {
            invalid_declaration(format!(
                "{MEDIUM_BASELINE_PATH} row {:?} winning target length {} exceeds this platform's usize range; cannot train at a substituted target",
                self.id, self.winning_target_length
            ))
        })?;
        Ok((strategy, target))
    }
}

/// One `(strategy, target length)` cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GridRow {
    /// The strategy this cell trained under.
    pub strategy: String,
    /// The target length this cell asked the trainer for.
    pub target_length: u64,
    /// What the trainer ACTUALLY returned, which may be under the target.
    pub dictionary_bytes: u64,
    /// The cell's two-part code — the quantity the argmin is taken over.
    pub two_part_code_bytes: u64,
}

/// The wire token for a strategy — the same spelling [`DictionaryStrategy`]'s
/// `Display` uses, so the artifact and the diagnostics agree.
#[must_use]
pub fn strategy_wire(strategy: DictionaryStrategy) -> String {
    strategy.to_string()
}

/// The strategy a wire token names.
#[must_use]
pub fn strategy_from_wire(token: &str) -> Option<DictionaryStrategy> {
    match token {
        "trained" => Some(DictionaryStrategy::Trained),
        "raw-content" => Some(DictionaryStrategy::RawContent),
        "term-table" => Some(DictionaryStrategy::TermTable),
        _ => None,
    }
}

impl MediumBaseline {
    /// Render the artifact as its committed bytes: pretty JSON with a trailing
    /// newline, every collection already in canonical order.
    ///
    /// # Errors
    /// The existing fallible API is retained; native writing of this closed
    /// string/integer record family is infallible.
    pub fn to_json(&self) -> Result<String, gmeow_errors::Diag> {
        let mut text = json::write_pretty(&ToJson::to_json(self));
        text.push('\n');
        Ok(text)
    }

    /// Parse the committed artifact.
    ///
    /// # Errors
    /// Malformed JSON, or a schema token this build does not know (a version skew is
    /// a HARD FAIL: reading an unknown shape leniently would steer the trainers off
    /// half-understood evidence).
    pub fn from_json(text: &str) -> Result<Self, gmeow_errors::Diag> {
        // Parse once without normalizing record members: schema admission comes
        // first, and the complete decoder sees the same duplicate-preserving value.
        let value = json::read(text).map_err(|error| {
            invalid_declaration(format!("parse {MEDIUM_BASELINE_PATH}: {error}"))
        })?;
        let probe = (|| {
            let mut fields = Record::new(&value, "medium winner table object")?;
            fields.required::<String>("schema")
        })().map_err(|error| {
            invalid_declaration(format!(
                "parse {MEDIUM_BASELINE_PATH}: {error} — the artifact does not even carry a valid `schema` token, so it is not a winner table this build can identify"
            ))
        })?;
        if probe != MEDIUM_BASELINE_SCHEMA {
            return Err(invalid_declaration(format!(
                "{MEDIUM_BASELINE_PATH} declares schema {probe:?}, but this build reads only \
                 {MEDIUM_BASELINE_SCHEMA:?} — re-run `make maint-medium-sweep` rather than \
                 reading an unknown shape leniently",
            )));
        }
        let parsed = <Self as FromJson>::from_json(&value).map_err(|error| {
            invalid_declaration(format!(
                "parse {MEDIUM_BASELINE_PATH}: {error} — re-run `make maint-medium-sweep` \
                 to regenerate measured evidence"
            ))
        })?;
        Ok(parsed)
    }

    /// The committed row for a dictionary id.
    ///
    /// # Errors
    /// No row carries that id.
    pub fn row(&self, id: &str) -> Result<&DictionaryBaseline, gmeow_errors::Diag> {
        self.dictionaries
            .iter()
            .find(|row| row.id == id)
            .ok_or_else(|| {
                undeclared_dictionary(format!(
                    "{MEDIUM_BASELINE_PATH} carries no winner row for dictionary {id:?} — the \
                     build consumes the COMMITTED winners, so a dictionary with no row has no \
                     measured (strategy, target length) to train at. Re-run \
                     `make maint-medium-sweep`"
                ))
            })
    }
}

/// Read the committed winner table from a repository root.
///
/// # Errors
/// The file is missing (the build grades its declared points against the committed table, so its
/// absence is a HARD FAIL rather than permission to fall back to the authored declaration),
/// unreadable, malformed, or measured with a different trainer/codec identity.
pub fn load(root: &Path) -> Result<MediumBaseline, gmeow_errors::Diag> {
    let path = root.join(MEDIUM_BASELINE_PATH);
    let text = std::fs::read_to_string(&path).map_err(|e| {
        undeclared_dictionary(format!(
            "cannot read the committed medium winner table {}: {e} — the build trains at the \
             COMMITTED sweep winners, and falling back to the authored declaration would ship \
             dictionaries nobody measured. Run `make maint-medium-sweep`",
            path.display()
        ))
    })?;
    let baseline = MediumBaseline::from_json(&text)?;
    let current = resolve_purrdf(&root.join("Cargo.toml"), &root.join("Cargo.lock"))?;
    if baseline.engine_identity != current.packages {
        return Err(invalid_declaration(format!(
            "{MEDIUM_BASELINE_PATH} trainer/codec identity differs from the current PurRDF \
             resolution: recorded {:?}, current {:?}. Re-run `make maint-medium-sweep`; \
             existing measurements must not be relabeled",
            baseline.engine_identity, current.packages,
        )));
    }
    Ok(baseline)
}

/// Run every check on the committed winner table that the source tree alone decides.
///
/// The table must be readable and well formed, carry the trainer/codec identity of the
/// current PurRDF resolution, and record a dictionary that pays for itself on every row.
/// None of these reads a built product, so `gmeow-dev sync` runs them before any stage
/// builds; a stale table then fails in seconds instead of after the stages that precede
/// `stage-medium-dictionaries`. That stage still runs the same checks, together with the
/// bijection against the declared registry, which needs the built carrier.
///
/// # Errors
/// Every error of [`load`] and of [`check_dictionaries_pay_for_themselves`].
pub fn check_committed_table(root: &Path) -> Result<(), gmeow_errors::Diag> {
    check_dictionaries_pay_for_themselves(&load(root)?)
}

/// Every declared dictionary the sweep is required to measure: ALL of them.
///
/// There is no exemption. Every declared dictionary reaches its consumer as SHIPPED
/// bytes — the emitted-frame dictionaries through the bundle's own payload frames, the
/// runtime-store ones through the in-band `"dct"` map a consumer primes from
/// (`gmeow:dictionaryId` → exactly one byte sequence, including the compaction lane's,
/// which hands purrdf the shipped bytes as `DictStrategy::Pinned`). So `(strategy,
/// target length)` steers real bytes for every one of them, and a dictionary with no
/// measured row would be trained at a guess.
#[must_use]
pub fn measurable_ids(registry: &MediumRegistry) -> BTreeSet<String> {
    registry
        .dictionaries()
        .values()
        .map(|def| def.id.clone())
        .collect()
}

/// The winner table ↔ the DECLARED registry is a BIJECTION, and failing in either
/// direction is a hard fail.
///
/// * a declared dictionary with no committed row would be trained at an unmeasured
///   `(strategy, target length)` — the state this whole lane exists to remove;
/// * a committed row for a dictionary the registry no longer declares is a stale
///   winner: harmless-looking, and exactly how a retired dictionary's evidence
///   outlives it and gets cited.
///
/// # Errors
/// `MediumUndeclaredDictionary` in either direction, naming the offending ids.
pub fn check_bijection(
    registry: &MediumRegistry,
    baseline: &MediumBaseline,
) -> Result<(), gmeow_errors::Diag> {
    let measurable = measurable_ids(registry);
    let committed: BTreeSet<String> = baseline
        .dictionaries
        .iter()
        .map(|row| row.id.clone())
        .collect();
    if committed.len() != baseline.dictionaries.len() {
        return Err(undeclared_dictionary(format!(
            "{MEDIUM_BASELINE_PATH} carries a duplicated dictionary id — a winner table that \
             names one dictionary twice has no single answer for what to train it at"
        )));
    }
    let missing: Vec<&String> = measurable.difference(&committed).collect();
    let stale: Vec<&String> = committed.difference(&measurable).collect();
    if missing.is_empty() && stale.is_empty() {
        return Ok(());
    }
    Err(undeclared_dictionary(format!(
        "the committed winner table and the DECLARED dictionary registry are not a bijection: \
         declared-but-unmeasured {missing:?}, committed-but-undeclared {stale:?}. Both directions \
         are hard fails — an unmeasured dictionary would be trained at a guess, and a stale row \
         would steer a trainer for a dictionary the bundle no longer ships. There is no exempt \
         dictionary: every declared one reaches its consumer as SHIPPED bytes, so every declared \
         one is measured. Re-run `make maint-medium-sweep`"
    )))
}

/// Every committed reading says its dictionary PAID FOR ITSELF.
///
/// The build-time half of the criterion, and the one that can run cheaply on every
/// build: the committed evidence is a deterministic artifact, so refusing to build
/// against evidence that says a shipped dictionary loses costs nothing and cannot be
/// confused by scale. (The emission itself does NOT refuse — it serializes fixture-scale
/// folds too, where no dictionary of any size can pay for itself over a few hundred
/// bytes, so a refusal there would red on artifacts the criterion was never about. The
/// LIVE half, over the whole DAG's real output, is `tests/medium_bundle.rs`.)
///
/// There is no threshold. A dictionary that loses is retired or re-scoped by a HUMAN —
/// retiring one orphans every artifact already primed with it — so this states the
/// numbers and stops.
///
/// # Errors
/// `MediumDictionaryRegression` naming every committed reading that does not clear the
/// two-part code.
pub fn check_dictionaries_pay_for_themselves(
    baseline: &MediumBaseline,
) -> Result<(), gmeow_errors::Diag> {
    // A BOOTSTRAP seed ([`seed_from_registry`]) carries a zero baseline on every row.
    // It is refused here — a build must never train off a table nobody measured — but
    // with its own diagnosis, because "your dictionary does not pay for itself" would
    // send a reader hunting for a regression that is really a missing measurement.
    let seeded: Vec<&str> = baseline
        .dictionaries
        .iter()
        .filter(|row| row.bytes_on_disk_baseline == 0)
        .map(|row| row.id.as_str())
        .collect();
    if !seeded.is_empty() {
        return Err(super::dictionary_regression(format!(
            "{MEDIUM_BASELINE_PATH} carries a ZERO no-dictionary baseline for {seeded:?} — that \
             is the declaration-derived BOOTSTRAP seed (`gmeow-dev medium-seed`), not evidence, and \
             a build must never train off a table nobody measured. Run `make maint-medium-sweep`, \
             which overwrites the seed with the real grid"
        )));
    }
    let losing: Vec<String> = baseline
        .dictionaries
        .iter()
        .filter(|row| row.two_part_code_bytes >= row.bytes_on_disk_baseline)
        .map(|row| {
            format!(
                "{} over `{}`: two-part {} B (= {} B of frames + {} B of in-band dictionary) vs \
                 baseline {} B over {} frame(s)",
                row.id,
                row.population,
                row.two_part_code_bytes,
                row.bytes_on_disk,
                row.dictionary_in_band_bytes,
                row.bytes_on_disk_baseline,
                row.evaluated_frame_count
            )
        })
        .collect();
    if losing.is_empty() {
        return Ok(());
    }
    Err(super::dictionary_regression(format!(
        "the committed sweep evidence says {} shipped dictionary/dictionaries do NOT pay for \
         themselves at their BEST measured cell: {losing:?}. There is no threshold to relax — \
         charging a dictionary its own in-band bytes is what makes the criterion non-vacuous. \
         Resolving it is a HUMAN decision (retire the dictionary, widen the population it primes, \
         or record why it stands), because retiring a shipped dictionary orphans every artifact \
         already primed with it. Do NOT weaken this check",
        losing.len()
    )))
}

/// How far, in basis points of the best cell's two-part code, the DECLARED cell may
/// sit above it and still pass: 100 basis points, one percent.
///
/// The exact-argmin rule flipped between near-tied cells on repeated sweeps of a
/// corpus whose design had not changed: three observed flips decided by differences of
/// 0.07, 0.16 and 0.25 percent. A difference that small is inside the sweep's own
/// reproducibility, so demanding the exact argmin made every refresh a coin toss that
/// forced a declaration edit. One percent is above every observed flip, so a
/// declaration is held to its best cell without being held to sweep noise. Every use
/// of the margin is reported, never silent, and a declared cell above it fails.
pub const DECLARED_CELL_MARGIN_BASIS_POINTS: u64 = 100;

/// One cell of a committed grid, as read for a declared-point verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellReading {
    /// The cell's strategy wire token.
    pub strategy: String,
    /// The cell's target length.
    pub target_length: u64,
    /// The cell's two-part code, read from the committed grid.
    pub two_part_code_bytes: u64,
}

impl std::fmt::Display for CellReading {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}/{} ({} B)",
            self.strategy, self.target_length, self.two_part_code_bytes
        )
    }
}

/// Where the DECLARED training point sits on the committed grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclaredPoint {
    /// The declared cell IS the committed winner.
    Winner,
    /// The declared cell is not the committed winner, but its two-part code is within
    /// [`DECLARED_CELL_MARGIN_BASIS_POINTS`] of the winner's.
    WithinMargin {
        /// The declared cell.
        declared: CellReading,
        /// The committed winner's cell.
        best: CellReading,
    },
}

/// Whether the committed evidence describes the corpus this build resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvidenceCorpus {
    /// The recorded corpus identity IS the resolved one: the table grades this build.
    Current,
    /// The recorded identity differs. Only an ordinary build reaches this state; a
    /// release build refuses it.
    Stale {
        /// The `corpus_digest` the committed row records.
        recorded: String,
        /// The digest of the corpus this build resolved.
        resolved: String,
    },
}

/// One dictionary's verdict against the committed sweep evidence: where its declared
/// point sits on the grid, and whether that grid was measured over this build's corpus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DictionaryEvidence {
    /// `gmeow:dictionaryId`.
    pub id: String,
    /// The declared point's place on the committed grid.
    pub declared_point: DeclaredPoint,
    /// Whether the committed grid describes this build's corpus.
    pub corpus: EvidenceCorpus,
    /// The corpus identity the committed row records, which the realization carries as
    /// `gmeow:evidenceCorpusDigest` whether or not it is current.
    pub evidence_corpus_digest: String,
}

impl DictionaryEvidence {
    /// Emit one warning per departure from exact, current evidence: the near-tie margin
    /// was used, or the evidence describes another corpus. Nothing is emitted for a
    /// dictionary whose declaration is the winner of a current table.
    pub fn report(&self) {
        if let DeclaredPoint::WithinMargin { declared, best } = &self.declared_point {
            tracing::warn!(
                dictionary = %self.id,
                declared = %declared,
                best = %best,
                difference = %percent_above(declared.two_part_code_bytes, best.two_part_code_bytes),
                margin_basis_points = DECLARED_CELL_MARGIN_BASIS_POINTS,
                "the declared dictionary cell is not the committed winner; it passes within the \
                 near-tie margin",
            );
        }
        if let EvidenceCorpus::Stale { recorded, resolved } = &self.corpus {
            tracing::warn!(
                dictionary = %self.id,
                recorded = %recorded,
                resolved = %resolved,
                "the committed sweep evidence is STALE: it was measured over a different corpus \
                 than this build resolved. The dictionary is trained at its declared point and the \
                 realization records both digests; a release build refuses this state. Re-run \
                 `make maint-medium-sweep`",
            );
        }
    }
}

/// `(value - base) / base` as a percentage with three decimals, computed in integers so
/// the printed figure is exact for the committed byte counts.
#[must_use]
pub fn percent_above(value: u64, base: u64) -> String {
    if base == 0 {
        return "undefined (zero best code)".to_string();
    }
    let (sign, delta) = if value >= base {
        ("", value - base)
    } else {
        ("-", base - value)
    };
    let thousandths = u128::from(delta) * 100_000 / u128::from(base);
    format!("{sign}{}.{:03}%", thousandths / 1000, thousandths % 1000)
}

/// The grid cell a `(strategy, target length)` coordinate names.
fn grid_cell(row: &DictionaryBaseline, strategy: &str, target_length: u64) -> Option<CellReading> {
    row.grid
        .iter()
        .find(|cell| cell.strategy == strategy && cell.target_length == target_length)
        .map(|cell| CellReading {
            strategy: cell.strategy.clone(),
            target_length: cell.target_length,
            two_part_code_bytes: cell.two_part_code_bytes,
        })
}

/// Place a dictionary's DECLARED training point on its committed grid.
///
/// The build trains from the declaration; a sweep never rewrites
/// `slices/core/gts/module.ttl`. This check is what keeps that declaration honest: the
/// declared cell must be the committed winner, or within
/// [`DECLARED_CELL_MARGIN_BASIS_POINTS`] of it, with both figures read from the
/// committed grid rather than re-measured. It is also what keeps the pipeline graph
/// acyclic: a stage that STEERED off the table could not run until the table existed,
/// and the sweep that produces the table runs the DAG.
///
/// The declared cell is also the cell that ships, so it is the one graded for paying its
/// way: its two-part code must be below the row's no-dictionary baseline, whatever the
/// winner's figures say.
///
/// # Errors
/// `MediumDictionaryRegression` when the declared cell, or the committed winner's cell,
/// is absent from the grid, when the declared cell does not beat the no-dictionary
/// baseline, or when it is above the margin.
pub fn declared_point(
    def: &DictionaryDef,
    row: &DictionaryBaseline,
) -> Result<DeclaredPoint, gmeow_errors::Diag> {
    let (winner_strategy, winner_target) = row.winner()?;
    let declared_strategy = strategy_wire(def.strategy);
    let declared_target = def.target_length as u64;
    let winner_strategy = strategy_wire(winner_strategy);
    let winner_target = winner_target as u64;
    let id = &def.id;
    let declared = grid_cell(row, &declared_strategy, declared_target).ok_or_else(|| {
        super::dictionary_regression(format!(
            "{id}: the declared cell {declared_strategy}/{declared_target} is not on the committed \
             grid in {MEDIUM_BASELINE_PATH}, so nothing measured it. The sweep always prices the \
             declared target; a missing cell means the table was measured for a different \
             declaration. Re-run `make maint-medium-sweep`"
        ))
    })?;
    let best = grid_cell(row, &winner_strategy, winner_target).ok_or_else(|| {
        super::dictionary_regression(format!(
            "{id}: the committed winner {winner_strategy}/{winner_target} is not on its own grid \
             in {MEDIUM_BASELINE_PATH} — the table contradicts itself. Re-run \
             `make maint-medium-sweep`"
        ))
    })?;
    if let Some(cheapest) = row.grid.iter().map(|cell| cell.two_part_code_bytes).min()
        && cheapest < best.two_part_code_bytes
    {
        return Err(super::dictionary_regression(format!(
            "{id}: the committed winner {best} is not the cheapest cell of its own grid in \
             {MEDIUM_BASELINE_PATH} ({cheapest} B is cheaper) — the table contradicts itself. \
             Re-run `make maint-medium-sweep`"
        )));
    }
    if declared.two_part_code_bytes >= row.bytes_on_disk_baseline {
        return Err(super::dictionary_regression(format!(
            "{id}: the declared cell {declared} does not pay for itself: its two-part code is not \
             below the {} B the same frames cost with no dictionary in {MEDIUM_BASELINE_PATH}. This \
             is the cell the build trains and ships, so it is graded here rather than at the \
             winner. There is no threshold to relax; reconcile the declaration with the measured \
             winner in slices/core/gts/module.ttl, or decide as a human whether the dictionary \
             stands",
            row.bytes_on_disk_baseline
        )));
    }
    if declared == best {
        return Ok(DeclaredPoint::Winner);
    }
    let within = u128::from(declared.two_part_code_bytes) * 10_000
        <= u128::from(best.two_part_code_bytes)
            * u128::from(10_000 + DECLARED_CELL_MARGIN_BASIS_POINTS);
    if within {
        return Ok(DeclaredPoint::WithinMargin { declared, best });
    }
    Err(super::dictionary_regression(format!(
        "{id}: the declared cell {declared} is {} above the committed winner {best}, outside the \
         {}.{:02}% near-tie margin. The build trains from the DECLARATION — a sweep never rewrites \
         it — so reconcile gmeow:dictionaryStrategy / gmeow:dictionaryTargetLength in \
         slices/core/gts/module.ttl with the measured winner, or re-run `make maint-medium-sweep` \
         if the corpus has moved",
        percent_above(declared.two_part_code_bytes, best.two_part_code_bytes),
        DECLARED_CELL_MARGIN_BASIS_POINTS / 100,
        DECLARED_CELL_MARGIN_BASIS_POINTS % 100,
    )))
}

/// Grade ONE dictionary against the committed sweep evidence, for the corpus this
/// build resolved. This is the per-dictionary check `stage-medium-dictionaries` runs
/// before training.
///
/// The table's verdicts are evidence about THIS build only when its recorded corpus
/// identity equals the resolved one. A `gmeow:DictionaryCorpus` is a SELECTOR
/// re-resolved every build, and the core corpus selects the whole authored
/// `slices/core/` tree, so almost every vocabulary edit moves it while the table sits
/// still; the sweep that re-measures it takes hours. What the comparison protects is
/// the claim that the shipped dictionary was chosen by measurements of the material it
/// was trained on. That claim is required of a RELEASE, which refuses a mismatch. An
/// ordinary build keeps working without it: it trains at the declared point — a cell
/// the committed grid places within the near-tie margin of its best cell — and the
/// verdict records the stale state, which the realization ships and the stage reports.
/// The size cost of stale evidence is bounded by how far the best cell moves, not by
/// correctness: a decoder resolves a dictionary by the bytes the bundle carries.
///
/// The declared-point check runs on every build, stale or not.
///
/// # Errors
/// `MediumUndeclaredDictionary` when the table has no row for the dictionary; the
/// [`declared_point`] failures; and `MediumCorpusDrift` on a release build whose
/// committed evidence describes a corpus other than the resolved one.
pub fn grade_dictionary(
    def: &DictionaryDef,
    baseline: &MediumBaseline,
    live: &super::corpus::CorpusResolution,
    profile: crate::run::BuildProfile,
) -> Result<DictionaryEvidence, gmeow_errors::Diag> {
    let row = baseline.row(&def.id)?;
    let declared_point = declared_point(def, row)?;
    let corpus = if row.corpus_digest == live.digest {
        EvidenceCorpus::Current
    } else if profile == crate::run::BuildProfile::Release {
        return Err(super::corpus_drift(format!(
            "{}: the committed sweep evidence was measured over corpus {} ({} training \
             sample(s), {} held out) but this release build resolved {} ({} training sample(s), \
             {} held out). A release ships dictionaries whose evidence describes the material \
             they were trained on, so it refuses stale evidence. Re-run `make maint-medium-sweep` \
             and commit {MEDIUM_BASELINE_PATH}",
            def.id,
            if row.corpus_digest.is_empty() {
                "<none recorded>"
            } else {
                row.corpus_digest.as_str()
            },
            row.corpus_sample_count,
            row.held_out_sample_count,
            live.digest,
            live.training.len(),
            live.held_out_count,
        )));
    } else {
        EvidenceCorpus::Stale {
            recorded: row.corpus_digest.clone(),
            resolved: live.digest.clone(),
        }
    };
    Ok(DictionaryEvidence {
        id: def.id.clone(),
        declared_point,
        corpus,
        evidence_corpus_digest: row.corpus_digest.clone(),
    })
}

/// A BOOTSTRAP winner table derived from the authored declarations alone, with every
/// measured field left at zero.
///
/// It exists to break a start-up cycle and nothing else: [`run_sweep`] runs the
/// committed-scope DAG to measure, and `stage-medium-dictionaries` refuses to run without a committed
/// table, so the very first sweep in a fresh tree (or after the file is deleted) has no
/// way in. `gmeow-dev medium-seed` writes this, the sweep immediately OVERWRITES it with
/// real numbers, and `the_committed_winner_table_carries_real_measurements` refuses a
/// seed that was ever committed — a row whose baseline is zero cannot have been
/// measured.
#[must_use]
pub fn seed_from_registry(registry: &MediumRegistry) -> MediumBaseline {
    let primed: BTreeSet<String> = registry
        .schemas()
        .values()
        .filter_map(
            |schema| match &registry.assignment_for(&schema.rep).ok()?.dictionary {
                super::registry::DictSelection::Named(iri) => {
                    registry.dictionaries().get(iri).map(|def| def.id.clone())
                }
                super::registry::DictSelection::Baseline => None,
            },
        )
        .collect();
    let dictionaries = measurable_ids(registry)
        .into_iter()
        .filter_map(|id| {
            let def = registry.dictionary_by_id(&id).ok()?;
            let population = if primed.contains(&id) {
                Population::EmittedBlobFrames
            } else {
                Population::RuntimeStoreSegments
            };
            Some(DictionaryBaseline {
                id: id.clone(),
                population: population.wire().to_string(),
                declared_strategy: strategy_wire(def.strategy),
                declared_target_length: def.target_length as u64,
                winning_strategy: strategy_wire(def.strategy),
                winning_target_length: def.target_length as u64,
                declared_is_argmin: true,
                bytes_on_disk: 0,
                bytes_on_disk_baseline: 0,
                dictionary_in_band_bytes: 0,
                two_part_code_bytes: 0,
                dictionary_gain_fraction: "0.000000".to_string(),
                corpus_sample_count: 0,
                held_out_sample_count: 0,
                // The seed resolves NO corpus (it never runs the DAG), so it records
                // no corpus identity. The empty string is not a digest and cannot
                // match one; `check_dictionaries_pay_for_themselves` refuses the seed
                // first, with the diagnosis a reader actually needs.
                corpus_digest: String::new(),
                evaluated_frame_count: 0,
                grid: Vec::new(),
            })
        })
        .collect();
    MediumBaseline {
        schema: MEDIUM_BASELINE_SCHEMA.to_string(),
        engine_identity: Vec::new(),
        codec_sweep: CodecSweep {
            mandated_codec: "zstd-rsyncable".to_string(),
            mandated_level: 12,
            corpus_frame_count: 0,
            corpus_bytes: 0,
            excluded_reps: Vec::new(),
            rows: Vec::new(),
            mandated_is_argmin: true,
        },
        dictionaries,
    }
}

// ── The sweep itself ─────────────────────────────────────────────────────────

/// Everything a grid sweep needs about ONE dictionary, grouped so the call site cannot
/// transpose its coordinates.
///
/// A struct rather than a positional list because three of the fields are the same
/// shape (`&[u8]`-ish corpora) and two more are same-typed integers: `corpus` and
/// `term_table` are both byte material but only one of them is the DECLARED corpus,
/// and `declared_target_length` and `corpus_sample_count` are both counts that mean
/// entirely different things.
pub struct DictionarySweepInputs<'a> {
    /// `gmeow:dictionaryId`.
    pub id: &'a str,
    /// The AUTHORED `gmeow:dictionaryStrategy` — the incumbent the grid prices.
    pub declared_strategy: DictionaryStrategy,
    /// The AUTHORED `gmeow:dictionaryTargetLength` — likewise always on the grid.
    pub declared_target_length: usize,
    /// The dictionary's DECLARED training corpus, already resolved against this run.
    pub corpus: &'a [&'a [u8]],
    /// The bundle's own canonical term rendering — the corpus the `term-table`
    /// strategy trains over (it differs from `raw-content` in WHAT is fed in, not in
    /// how the trainer runs).
    pub term_table: &'a [u8],
    /// How many samples `corpus` holds, recorded on every cell's reading.
    pub corpus_sample_count: u64,
    /// How many archive members the declared split held OUT of `corpus` — the members
    /// the evaluated frame still carries and no cell was trained on.
    pub held_out_sample_count: u64,
    /// The identity of the WHOLE resolved corpus (held-out members included), carried
    /// onto the committed row so a later build can prove the table is about the corpus
    /// it is grading.
    pub corpus_digest: &'a str,
}

/// The samples a cell's strategy trains over: the term table for `term-table`, the
/// dictionary's declared corpus for every other strategy.
fn cell_corpus<'a>(
    strategy: DictionaryStrategy,
    corpus: &[&'a [u8]],
    term_table: &'a [u8],
) -> Vec<&'a [u8]> {
    match strategy {
        DictionaryStrategy::TermTable => vec![term_table],
        _ => corpus.to_vec(),
    }
}

/// Prices every `(strategy, target)` cell of one dictionary's grid concurrently and
/// returns the readings in grid order: [`SWEEP_STRATEGIES`] outermost, `targets`
/// innermost.
///
/// `price` trains the cell's dictionary and measures it. It returns `None` for a cell
/// the trainer refuses (a target too small to hold the finalized header, a corpus too
/// thin for FastCOVER); such a cell is absent from the grid rather than priced as an
/// infinite code, because the grid is evidence and an invented number is worse than a
/// missing row. Beside its reading, `price` returns the instant training finished, and
/// each cell logs its training and measurement time from that split.
///
/// Concurrency comes from the calling rayon pool, so [`run_sweep`]'s grid pool bounds
/// it. The readings keep grid order whatever order the cells finish in, so the
/// caller's argmin and its tie-breaks are those of a serial scan.
///
/// # Errors
/// The first error in grid order that any cell returned.
fn price_cells<T, F>(
    id: &str,
    targets: &[usize],
    price: F,
) -> Result<Vec<(DictionaryStrategy, usize, T)>, gmeow_errors::Diag>
where
    T: Send,
    F: Fn(DictionaryStrategy, usize) -> Result<Option<(T, Instant)>, gmeow_errors::Diag> + Sync,
{
    let cells: Vec<(DictionaryStrategy, usize)> = SWEEP_STRATEGIES
        .into_iter()
        .flat_map(|strategy| targets.iter().map(move |&target| (strategy, target)))
        .collect();
    let readings: Vec<Result<Option<T>, gmeow_errors::Diag>> = cells
        .par_iter()
        .map(|&(strategy, target)| {
            let started = Instant::now();
            let Some((reading, trained)) = price(strategy, target)? else {
                return Ok(None);
            };
            let train_ms = millis(trained.saturating_duration_since(started));
            let measure_ms = millis(trained.elapsed());
            tracing::info!(
                target: "pipeline_phase",
                stage = "medium-sweep",
                dictionary = id,
                strategy = %strategy,
                target_length = target,
                train_ms,
                measure_ms,
                "medium sweep grid cell"
            );
            Ok(Some(reading))
        })
        .collect();
    let mut priced = Vec::with_capacity(cells.len());
    for ((strategy, target), reading) in cells.into_iter().zip(readings) {
        if let Some(reading) = reading? {
            priced.push((strategy, target, reading));
        }
    }
    Ok(priced)
}

/// Whole milliseconds in `elapsed`, saturating at `u64::MAX`.
fn millis(elapsed: std::time::Duration) -> u64 {
    u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
}

/// One dictionary's whole grid, and the argmin it selects.
///
/// `corpus` is the dictionary's DECLARED training corpus, already resolved; `frames`
/// are the population-A frames the dictionary primes. `term_table` is the bundle's own
/// canonical term rendering, which is the corpus the `term-table` strategy trains over
/// (that strategy differs from `raw-content` in WHAT is fed in, not in how it trains).
///
/// # Errors
/// A trainer refusal on every cell (a dictionary with no buildable cell has no
/// winner), or an encoder refusal.
pub fn sweep_dictionary(
    inputs: &DictionarySweepInputs<'_>,
    frames: &[&[u8]],
    codec: &str,
    level: i32,
) -> Result<DictionaryBaseline, gmeow_errors::Diag> {
    let DictionarySweepInputs {
        id,
        declared_strategy,
        declared_target_length,
        corpus,
        term_table,
        corpus_sample_count,
        held_out_sample_count,
        corpus_digest,
    } = *inputs;
    // The baseline arm is dictionary-INDEPENDENT, so it is computed once rather than
    // once per cell: every cell is compared against the same declared no-dictionary
    // code over the same frames.
    let baseline_bytes = frames
        .par_iter()
        .map(|frame| encoded_len(codec, level, None, frame))
        .sum::<Result<u64, gmeow_errors::Diag>>()?;

    let targets = target_grid(declared_target_length);
    let cells = price_cells(id, &targets, |strategy, target| {
        let cell_corpus = cell_corpus(strategy, corpus, term_table);
        let Ok(dict) = super::train::build(strategy, &cell_corpus, target) else {
            return Ok(None);
        };
        let trained = Instant::now();
        let encoded = frames
            .par_iter()
            .map(|frame| encoded_len(codec, level, Some(&dict), frame))
            .sum::<Result<u64, gmeow_errors::Diag>>()?;
        Ok(Some(((dict.len() as u64, encoded), trained)))
    })?;
    let mut grid: Vec<GridRow> = Vec::new();
    let mut best: Option<(DictionaryStrategy, usize, u64, u64, u64)> = None;
    for (strategy, target, (dict_len, encoded)) in cells {
        let two_part = encoded + dict_len;
        grid.push(GridRow {
            strategy: strategy_wire(strategy),
            target_length: target as u64,
            dictionary_bytes: dict_len,
            two_part_code_bytes: two_part,
        });
        // Ties break toward the SMALLER dictionary, then the earlier strategy:
        // two cells with the same code are not equally good, because the smaller
        // one raises the same reader contract for fewer in-band bytes.
        let better = match &best {
            None => true,
            Some((_, _, best_code, best_dict, _)) => {
                two_part < *best_code || (two_part == *best_code && dict_len < *best_dict)
            }
        };
        if better {
            best = Some((strategy, target, two_part, dict_len, encoded));
        }
    }

    let (strategy, target, two_part, dict_bytes, encoded) = best.ok_or_else(|| {
        undeclared_dictionary(format!(
            "no ({}) grid cell produced a buildable dictionary for {id:?} — every strategy at \
             every declared target length was refused, so there is no winner to commit",
            SWEEP_STRATEGIES.len() * targets.len()
        ))
    })?;

    let effect = DictionaryEffect {
        dictionary_id: id.to_string(),
        population: Population::EmittedBlobFrames,
        bytes_on_disk: encoded,
        bytes_on_disk_baseline: baseline_bytes,
        dictionary_in_band_bytes: dict_bytes,
        corpus_sample_count,
        evaluated_frame_count: frames.len() as u64,
    };
    let _ = two_part;

    Ok(DictionaryBaseline {
        id: id.to_string(),
        population: Population::EmittedBlobFrames.wire().to_string(),
        declared_strategy: strategy_wire(declared_strategy),
        declared_target_length: declared_target_length as u64,
        winning_strategy: strategy_wire(strategy),
        winning_target_length: target as u64,
        declared_is_argmin: declared_strategy == strategy && declared_target_length == target,
        bytes_on_disk: effect.bytes_on_disk,
        bytes_on_disk_baseline: effect.bytes_on_disk_baseline,
        dictionary_in_band_bytes: effect.dictionary_in_band_bytes,
        two_part_code_bytes: effect.two_part_code_bytes(),
        dictionary_gain_fraction: effect.gain_fraction_lexical(),
        corpus_sample_count,
        held_out_sample_count,
        corpus_digest: corpus_digest.to_string(),
        evaluated_frame_count: effect.evaluated_frame_count,
        grid,
    })
}

/// One dictionary's whole grid over population **B** — the runtime store.
///
/// Structurally the same argmin as [`sweep_dictionary`], but the "encode" step is a
/// REPLAY: each cell writes the declared corpus into a temp store primed with that
/// cell's dictionary and prices the resulting file. That is the only faithful way to
/// price a store dictionary, because its in-band cost is paid PER SEGMENT HEADER
/// rather than once per artifact, and a synthetic sum over frame payloads would
/// silently drop that term.
///
/// # Errors
/// A store refusal, or a grid with no buildable cell.
pub fn sweep_dictionary_runtime_store(
    inputs: &DictionarySweepInputs<'_>,
    replay: &[String],
    dir: &Path,
) -> Result<DictionaryBaseline, gmeow_errors::Diag> {
    let DictionarySweepInputs {
        id,
        declared_strategy,
        declared_target_length,
        corpus,
        term_table,
        corpus_sample_count,
        held_out_sample_count,
        corpus_digest,
    } = *inputs;
    let targets = target_grid(declared_target_length);
    let cells = price_cells(id, &targets, |strategy, target| {
        let cell_corpus = cell_corpus(strategy, corpus, term_table);
        let Ok(dict) = super::train::build(strategy, &cell_corpus, target) else {
            return Ok(None);
        };
        let trained = Instant::now();
        // Keyed by the DICTIONARY as well as the cell: one replay root is shared by
        // every measurable dictionary, and a store file is APPEND-ONLY. A directory
        // named by `(strategy, target)` alone would make dictionary N+1 reopen
        // dictionary N's `primed-memory.gts`, whose header pins N, and the writer
        // would refuse a frame naming N+1. Every cell is a fresh store, which is
        // also what lets cells replay concurrently.
        let cell_dir = dir.join(format!("{id}-{strategy}-{target}"));
        std::fs::create_dir_all(&cell_dir).map_err(|err| {
            invalid_declaration(format!(
                "cannot open the population-B replay directory {}: {err}",
                cell_dir.display()
            ))
        })?;
        let (primed, baseline) = replay_runtime_store(&cell_dir, id, &dict, replay)?;
        let effect = super::measure::population_b(
            id,
            &primed,
            &baseline,
            corpus_sample_count,
            replay.len() as u64,
        )?;
        Ok(Some(((dict.len() as u64, effect), trained)))
    })?;
    let mut grid: Vec<GridRow> = Vec::new();
    let mut best: Option<(DictionaryStrategy, usize, DictionaryEffect)> = None;
    for (strategy, target, (dict_len, effect)) in cells {
        grid.push(GridRow {
            strategy: strategy_wire(strategy),
            target_length: target as u64,
            dictionary_bytes: dict_len,
            two_part_code_bytes: effect.two_part_code_bytes(),
        });
        let better = match &best {
            None => true,
            Some((_, _, incumbent)) => {
                effect.two_part_code_bytes() < incumbent.two_part_code_bytes()
            }
        };
        if better {
            best = Some((strategy, target, effect));
        }
    }
    let (strategy, target, effect) = best.ok_or_else(|| {
        undeclared_dictionary(format!(
            "no grid cell produced a buildable runtime-store dictionary for {id:?}"
        ))
    })?;
    Ok(DictionaryBaseline {
        id: id.to_string(),
        population: Population::RuntimeStoreSegments.wire().to_string(),
        declared_strategy: strategy_wire(declared_strategy),
        declared_target_length: declared_target_length as u64,
        winning_strategy: strategy_wire(strategy),
        winning_target_length: target as u64,
        declared_is_argmin: declared_strategy == strategy && declared_target_length == target,
        bytes_on_disk: effect.bytes_on_disk,
        bytes_on_disk_baseline: effect.bytes_on_disk_baseline,
        dictionary_in_band_bytes: effect.dictionary_in_band_bytes,
        two_part_code_bytes: effect.two_part_code_bytes(),
        dictionary_gain_fraction: effect.gain_fraction_lexical(),
        corpus_sample_count,
        held_out_sample_count,
        corpus_digest: corpus_digest.to_string(),
        evaluated_frame_count: effect.evaluated_frame_count,
        grid,
    })
}

/// The GLOBAL codec × level sweep: is the mandated Rule 6 chain the argmin over the
/// declared grid?
///
/// # Errors
/// An encoder refusal on a cell whose codec this build claims to support.
pub fn sweep_codecs(
    frames: &[&[u8]],
    excluded_reps: &[String],
    mandated_codec: &str,
    mandated_level: i32,
) -> Result<CodecSweep, gmeow_errors::Diag> {
    let mut rows: Vec<CodecRow> = Vec::new();
    for codec in SWEEP_CODECS {
        for level in SWEEP_LEVELS {
            let bytes = frames
                .par_iter()
                .map(|frame| encoded_len(codec, level, None, frame))
                .sum::<Result<u64, gmeow_errors::Diag>>()?;
            rows.push(CodecRow {
                codec: codec.to_string(),
                level,
                bytes,
            });
        }
    }
    rows.sort_by(|a, b| a.codec.cmp(&b.codec).then(a.level.cmp(&b.level)));
    let mandated = rows
        .iter()
        .find(|row| row.codec == mandated_codec && row.level == mandated_level)
        .ok_or_else(|| {
            invalid_declaration(format!(
                "the codec sweep grid does not contain the MANDATED cell ({mandated_codec} level \
                 {mandated_level}) — a sweep that cannot price the chain the bundle actually uses \
                 is evidence about nothing"
            ))
        })?
        .bytes;
    let argmin = rows.iter().map(|row| row.bytes).min().unwrap_or(mandated);
    Ok(CodecSweep {
        mandated_codec: mandated_codec.to_string(),
        mandated_level,
        corpus_frame_count: frames.len() as u64,
        corpus_bytes: frames.iter().map(|f| f.len() as u64).sum(),
        excluded_reps: excluded_reps.to_vec(),
        rows,
        mandated_is_argmin: mandated == argmin,
    })
}

// ── Population B: the runtime-store replay ───────────────────────────────────

/// The DECLARED CEILING on the population-B replay corpus.
///
/// Fixed and declared because the answer the measurement gives DEPENDS on it: a
/// dictionary paid once per store file wins only once the records it primes outweigh
/// its own bytes, so "how many records" is part of the claim, never a fixture
/// author's taste. A reader who wants a different extent changes this constant and
/// re-runs the lane; they do not get a different answer by accident.
///
/// It is a CEILING, not an equality: [`replay_corpus`] takes at most this many lines
/// from the bundle's own statement layer, and that layer is currently shorter, so the
/// EFFECTIVE extent is whatever the bundle yields. That is why every reading records
/// its own `evaluated_frame_count` rather than citing this constant — the number the
/// verdict actually depends on is the one in the artifact, and the live gate in
/// `crates/pipeline/tests/medium_bundle.rs` pins the live corpus to exactly it.
pub const REPLAY_RECORD_COUNT: usize = 512;

/// Replay a declared, bundle-derived corpus through the REAL `Memory::store` path,
/// twice: once primed with `dictionary`, once through the declared no-dictionary
/// medium.
///
/// Both arms use `purrdf::gts::examples::agent_memory::Memory` with the production
/// authoring options (`ai-package`, `zstd-rsyncable`, level 12 — upstream's defaults,
/// which ARE the mandated profile), exactly as `gmeow-mcp` configures a runtime
/// store. The ONLY difference between the arms is the in-band dictionary, which is
/// what makes their difference attributable to it.
///
/// Returns `(primed bytes, baseline bytes)`.
///
/// # Errors
/// The store refuses a record, or either file cannot be read back.
pub fn replay_runtime_store(
    dir: &Path,
    dictionary: &str,
    dictionary_bytes: &[u8],
    corpus: &[String],
) -> Result<(Vec<u8>, Vec<u8>), gmeow_errors::Diag> {
    use purrdf::gts::examples::agent_memory::{Memory, MemoryOptions, StoreOptions};

    let write = |path: &Path, options: MemoryOptions| -> Result<Vec<u8>, gmeow_errors::Diag> {
        let memory = Memory::with_options(path, options);
        for text in corpus {
            memory.store(text, StoreOptions::default()).map_err(|err| {
                invalid_declaration(format!(
                    "the population-B replay store refused a record: {err} — a replay that \
                         dropped records would measure a corpus smaller than the one it declares"
                ))
            })?;
        }
        std::fs::read(path).map_err(|err| {
            invalid_declaration(format!(
                "cannot read back the replayed store {}: {err}",
                path.display()
            ))
        })
    };

    let primed = write(
        &dir.join("primed-memory.gts"),
        MemoryOptions {
            dicts: vec![(dictionary.to_string(), dictionary_bytes.to_vec())],
            dict: Some(dictionary.to_string()),
            ..MemoryOptions::default()
        },
    )?;
    let baseline = write(&dir.join("baseline-memory.gts"), MemoryOptions::default())?;
    Ok((primed, baseline))
}

/// The DECLARED, bundle-derived replay corpus: the first [`REPLAY_RECORD_COUNT`]
/// canonical N-Triples lines of the claim corpus's own named graph.
///
/// Bundle-derived rather than hand-written, so the records a runtime store is measured
/// over are the SAME statement-layer material the bundle's `yaml-ld-archive` frame
/// carries — and canonical, so the corpus is a pure function of the bundle rather than of a
/// traversal order. A short bundle simply yields a shorter corpus; the cardinality is
/// recorded beside the result either way.
///
/// # Errors
/// The graph does not canonicalize.
pub fn replay_corpus(dataset: &purrdf::RdfDataset) -> Result<Vec<String>, gmeow_errors::Diag> {
    let projected = dataset.project_graph(Some(&purrdf::RdfTerm::iri(
        crate::stages::carrier::GRAPH_STATEMENTS,
    )))?;
    let ntriples = purrdf::canonical_flat_nquads(
        &projected,
        &mut crate::canon_control::admitted(purrdf::CANON_CORPUS_POLICY, None),
    )
    .map_err(|err| {
        invalid_declaration(format!(
            "the population-B replay corpus does not canonicalize: {err}"
        ))
    })?;
    Ok(ntriples
        .nquads()
        .lines()
        .filter(|line| !line.trim().is_empty())
        .take(REPLAY_RECORD_COUNT)
        .map(str::to_string)
        .collect())
}

// ── The maintainer lane's driver ─────────────────────────────────────────────

/// The reps DECLARED-excluded from the GLOBAL codec sweep corpus.
///
/// The documentation/export payloads are hundreds of megabytes; pricing them at eight
/// codec × level cells (including level 19, which is several times slower than the
/// mandated 12) would dominate the lane's cost without changing which cell wins — the
/// codec question is about the CHAIN, and the chain's ordering is not a function of
/// these four payloads. The exclusion is DATA (`CodecSweep::excluded_reps`) rather
/// than a habit, so a reader sees exactly which frames were priced.
pub const CODEC_SWEEP_EXCLUDED_REPS: [&str; 4] =
    ["docs-book", "docs-print", "okf-export", "ontology-docs"];

/// The stages the sweep schedules: the committed output scope, the same selection
/// `sync --outputs generated` runs. Every frame the sweep measures and every corpus it
/// trains from comes from that scope, so the gitignored runtime exporters (whole-carrier
/// JSON-LD/YAML-LD, the flat export and OKF) are not run. The sink and
/// `stage-medium-dictionaries` are then skipped by [`run_sweep`].
///
/// # Errors
/// A stage whose implementation is not registered.
pub fn sweep_spec() -> Result<crate::loader::PipelineSpec, gmeow_errors::Diag> {
    crate::run::spec_for_scope(
        crate::full_spec(),
        crate::run::RunOutputScope::Committed,
        &crate::default_registry(),
    )
}

/// How [`run_sweep`] spends the host.
#[derive(Debug, Clone, Copy)]
pub struct SweepConfig {
    /// Scheduler width for the measured pipeline run.
    pub jobs: usize,
    /// How many dictionary-grid cells train and measure at once. Each running cell
    /// holds its own concatenated copy of its training corpus and the trainer's
    /// tables, so this width bounds the grid's memory, not its use of cores.
    pub grid_width: NonZeroUsize,
}

impl SweepConfig {
    /// The grid width a sweep uses unless it is given another.
    pub const DEFAULT_GRID_WIDTH: NonZeroUsize = NonZeroUsize::new(8).expect("8 is non-zero");
}

/// Run the whole sweep over a repository: the committed-scope DAG once ([`sweep_spec`]),
/// then the `(strategy × target length)` grid per measurable dictionary plus the global
/// codec × level grid. The DAG runs `config.jobs` wide; the dictionary grids run on one
/// pool `config.grid_width` wide.
///
/// This is the body of `make maint-medium-sweep`. It is deliberately in the library
/// rather than the binary so the grid logic is unit-testable and so the binary stays a
/// thin argument/exit-code shell.
///
/// # Errors
/// Any DAG failure, a corpus that resolves to nothing, a trainer or encoder refusal,
/// a dictionary whose grid has no buildable cell, or a grid pool that cannot start.
pub fn run_sweep(root: &Path, config: SweepConfig) -> Result<MediumBaseline, gmeow_errors::Diag> {
    let jobs = config.jobs;
    let started = Instant::now();
    let engine_identity =
        resolve_purrdf(&root.join("Cargo.toml"), &root.join("Cargo.lock"))?.packages;
    let spec = sweep_spec()?;
    let graph = spec.validate()?;
    let bound = crate::bind(&spec, &graph, &crate::default_registry())?;
    let ready_order = crate::scheduler::ReadyOrder::from_environment()?;
    let mut ctx = crate::RunContext::open_producer(root, jobs, ready_order)?;
    // Everything EXCEPT the two stages that CONSUME this lane's own output.
    //
    // `stage-medium-dictionaries` reads the committed winner table as a gate — the
    // bijection, the declared point's place on the grid, and the refusal to build against
    // evidence that says a dictionary loses — and the terminal sink emits only what
    // that stage produced. Running either here would let the gate eat its own
    // diagnosis: a sweep re-run to REPLACE a table that says a dictionary loses (or a
    // first sweep in a tree whose table is only the declaration-derived bootstrap
    // seed) could never start, because the stale table it exists to replace would
    // refuse the run.
    //
    // Skipping them is safe by construction rather than by inspection:
    // [`crate::scheduler::run_without`] hard-fails if any REMAINING stage consumes a
    // skipped one, and the only consumer of `stage-medium-dictionaries` is the sink,
    // which is skipped with it. Every product the sweep reads — the carrier, the
    // archives, the statement lane, the reasoning products — is produced upstream of
    // both.
    let skip: BTreeSet<String> = [
        crate::run::SINK_STAGE.to_string(),
        crate::stages::medium_dictionaries::STAGE_ID.to_string(),
    ]
    .into_iter()
    .collect();
    // The sweep measures the dictionaries and frames from the same inputs as
    // the skipped stages. Preserve their declared lanes until measurement.
    for stage in bound.iter().filter(|stage| skip.contains(stage.id())) {
        ctx.retain_post_run_inputs(
            stage
                .reads()
                .into_iter()
                .filter(|(producer, _)| !skip.contains(producer)),
        );
    }
    let mut products = crate::scheduler::run_without(&graph, &bound, &mut ctx, &skip)?.products;
    sweep_phase_end(started, "run-without");

    let carrier = crate::stages::carrier::snapshot_dataset(&products)?;
    sweep_phase_end(started, "snapshot-dataset");
    let replay = replay_corpus(carrier.as_ref())?;
    sweep_phase_end(started, "replay-corpus");
    let crate::stages::medium_dictionaries::ResolvedCorpora {
        registry,
        corpora,
        term_table,
    } = crate::stages::medium_dictionaries::resolved_corpora(root, &products)?;
    sweep_phase_end(started, "resolve-corpora");

    // Frame collection borrows the other products and reads the snapshot via `carrier`.
    drop(products.remove("stage-snapshot"));
    let frames = crate::stages::carrier::snapshot_frames(root, &products, carrier.as_ref())?;
    drop(carrier);
    // The frames borrow their bytes from the run's products. Every later phase reads
    // only the payload frames, so own those and release the products: the codec and
    // dictionary grids then run without the whole DAG's output resident.
    let owned_frames: Vec<gmeow_gts_profile::GmeowGtsBlob<'static>> = frames
        .payload_frames()
        .into_iter()
        .map(|blob| gmeow_gts_profile::GmeowGtsBlob {
            data: std::borrow::Cow::Owned(blob.data.to_vec()),
            media_type: blob.media_type.clone(),
            rep: blob.rep.clone(),
        })
        .collect();
    drop(frames);
    drop(products);
    crate::memory_record::keep(crate::scheduler::reclaim_allocator_slack(
        "medium-sweep",
        Some("release-products"),
    ));
    sweep_phase_end(started, "snapshot-frames");
    let payload_frames: Vec<&gmeow_gts_profile::GmeowGtsBlob<'_>> = owned_frames.iter().collect();
    let (codec, level) = super::measure::mandated_chain(&registry, &payload_frames)?;
    let by_dictionary = super::measure::frames_by_dictionary(&registry, &payload_frames)?;

    // The codec grid, over the primed population minus the four oversized reps.
    let codec_corpus: Vec<&[u8]> = payload_frames
        .iter()
        .filter(|row| !CODEC_SWEEP_EXCLUDED_REPS.contains(&row.rep.as_str()))
        .map(|row| row.data.as_ref())
        .collect();
    let excluded: Vec<String> = CODEC_SWEEP_EXCLUDED_REPS
        .iter()
        .map(|rep| (*rep).to_string())
        .collect();
    let codec_sweep = sweep_codecs(&codec_corpus, &excluded, &codec, level)?;
    sweep_phase_end(started, "codec-grid");

    let replay_dir = tempfile::tempdir().map_err(|err| {
        invalid_declaration(format!(
            "cannot open a population-B replay directory: {err}"
        ))
    })?;

    // Every dictionary and every cell of its grid is independent, so the grid runs on
    // one pool whose width is the sweep's configured grid width: the bound on how
    // many cells train and measure at once, each holding its own copy of its corpus.
    let grid_pool = rayon::ThreadPoolBuilder::new()
        .num_threads(config.grid_width.get())
        .thread_name(|index| format!("medium-grid-{index}"))
        .build()
        .map_err(|err| {
            invalid_declaration(format!(
                "cannot start the {}-wide dictionary grid pool: {err}",
                config.grid_width
            ))
        })?;
    let ids: Vec<String> = measurable_ids(&registry).into_iter().collect();
    let swept: Vec<Result<DictionaryBaseline, gmeow_errors::Diag>> = grid_pool.install(|| {
        ids.par_iter()
            .map(|id| {
                let def = registry.dictionary_by_id(id)?;
                let resolved = corpora.get(id).ok_or_else(|| {
                    undeclared_dictionary(format!(
                        "dictionary {id:?} resolved to no training corpus"
                    ))
                })?;
                let corpus: Vec<&[u8]> = resolved.training.iter().map(AsRef::as_ref).collect();
                let inputs = DictionarySweepInputs {
                    id,
                    declared_strategy: def.strategy,
                    declared_target_length: def.target_length,
                    corpus: &corpus,
                    term_table: &term_table,
                    corpus_sample_count: resolved.training.len() as u64,
                    held_out_sample_count: resolved.held_out_count,
                    corpus_digest: &resolved.digest,
                };
                let row = match by_dictionary.get(id) {
                    // Population A: the dictionary primes emitted blob frames.
                    Some(primed) => {
                        let population: Vec<&[u8]> =
                            primed.iter().map(|row| row.data.as_ref()).collect();
                        sweep_dictionary(&inputs, &population, &codec, level)?
                    }
                    // Population B: no bundle rep names it, so its frames are the ones a
                    // CONSUMER writes into a runtime store out of the shipped header.
                    None => sweep_dictionary_runtime_store(&inputs, &replay, replay_dir.path())?,
                };
                tracing::info!(
                    target: "pipeline_phase",
                    stage = "medium-sweep",
                    phase = "dictionary",
                    dictionary = id.as_str(),
                    event = "end",
                    elapsed_ms = millis(started.elapsed()),
                    "medium sweep phase boundary"
                );
                Ok(row)
            })
            .collect()
    });
    let mut rows = swept.into_iter().collect::<Result<Vec<_>, _>>()?;
    sweep_phase_end(started, "dictionary-grid");
    rows.sort_by(|a, b| a.id.cmp(&b.id));

    Ok(MediumBaseline {
        schema: MEDIUM_BASELINE_SCHEMA.to_string(),
        engine_identity,
        codec_sweep,
        dictionaries: rows,
    })
}

/// Emits one `pipeline_phase` event with the elapsed milliseconds since the sweep began.
///
/// Each serial stage of [`run_sweep`] reports its own completion, so a run that stops
/// names the last phase it finished and the time each one took.
fn sweep_phase_end(started: Instant, phase: &'static str) {
    let elapsed_ms = millis(started.elapsed());
    tracing::info!(
        target: "pipeline_phase",
        stage = "medium-sweep",
        phase,
        event = "end",
        elapsed_ms,
        "medium sweep phase boundary"
    );
}

#[path = "sweep.tests.rs"]
#[cfg(test)]
mod tests;
