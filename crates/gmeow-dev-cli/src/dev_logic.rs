// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The logic-stack developer commands.
//!
//! `logic query` resolves a backward `.logic` goal over a materialized world
//! through the native dispatcher (`gmeow_logic::dispatch`); `logic compile` emits
//! or drift-checks the generated logic-projection artifacts by running the
//! REAL whole-pipeline render/drift-check (`gmeow_pipeline::run::run_full`).
//! `--mode M` is a filter over that single pipeline output — the committed
//! path for the requested back-end — never a second, in-process compile, so
//! its bytes (and its `report` mode) can never diverge from what the
//! pipeline itself commits.

use std::path::Path;

use clap::builder::{StringValueParser, TypedValueParser};
use gmeow_logic::counterfactual;
use gmeow_logic::dispatch::dispatch_query;
use gmeow_logic::probabilistic::{self, Probability, SelectedModel};
use gmeow_logic::profile_gate;
use gmeow_logic::query_ir::{Budget, parse_query_program};
use gmeow_logic::seam::WorldFactSnapshot;
use gmeow_logic::store::WorldStore;
use gmeow_pipeline::run::{RunMode, run_full};
use gmeow_pipeline::stages::compile_logic::{
    CANONICAL_RDF12_PATH, CGIF_PATH, CLIF_PATH, DATALOG_PATH, GUFO_PATH, N3_PATH, OWL_DL_PATH,
    OWL_EL_PATH, PROJECTION_REPORT_PATH, XCL_PATH,
};

use crate::dev_sync::accept_pipeline_report;
use gmeow_dev_support::dev_common::{
    fail, note, project_root, reporter_for, resolve_console, resolve_jobs,
};
use gmeow_dev_support::error;

/// One resolved answer binding, `var → canonical-value`, plus an optional weight.
struct Answer {
    vars: Vec<(String, String)>,
    probability: Option<Probability>,
}

/// `gmeow-dev logic query WORLD QUERY_FILE …` — resolve a backward goal over a
/// materialized world, routing through the native dispatcher.
#[allow(clippy::too_many_arguments)]
pub fn query(
    world: &Path,
    query_file: &Path,
    profile: &str,
    world_iri: Option<&str>,
    max_answers: Option<usize>,
    max_steps: Option<u64>,
    as_json: bool,
) -> i32 {
    if !world.is_file() {
        return fail(format!("world N-Quads file not found: {}", world.display()));
    }
    if !query_file.is_file() {
        return fail(format!("query file not found: {}", query_file.display()));
    }
    let nquads = match std::fs::read_to_string(world) {
        Ok(s) => s,
        Err(e) => return fail(format!("cannot read {}: {e}", world.display())),
    };
    let program_src = match std::fs::read_to_string(query_file) {
        Ok(s) => s,
        Err(e) => return fail(format!("cannot read {}: {e}", query_file.display())),
    };

    match resolve_query(
        &nquads,
        &program_src,
        profile,
        world_iri,
        max_answers,
        max_steps,
    ) {
        Ok((answers, status, model)) => render_query(&answers, &status, model.as_ref(), as_json),
        Err(e) => fail(format!("query failed: {e}")),
    }
}

/// The native resolution path — a faithful Rust twin of the `gmeow_logic.query`
/// PyO3 surface (probabilistic / counterfactual / plain backward-goal routing).
///
/// The third element is the model artifact the query selected, present only on the
/// probabilistic path and only when the query names one.
fn resolve_query(
    nquads: &str,
    program_src: &str,
    profile: &str,
    world_iri: Option<&str>,
    max_answers: Option<usize>,
    max_steps: Option<u64>,
) -> gmeow_errors::Result<(Vec<Answer>, String, Option<SelectedModel>)> {
    let store = WorldStore::new()?;
    store.load_nquads(nquads).map_err(error::logic)?;

    let world = match world_iri {
        Some(w) => w.to_owned(),
        None => {
            let worlds = store.worlds();
            if worlds.len() != 1 {
                return Err(error::logic(format!(
                    "world_iri not given and the store has {} named graphs (need exactly 1): {worlds:?}",
                    worlds.len()
                )));
            }
            worlds.into_iter().next().expect("len == 1")
        }
    };

    let program = parse_query_program(program_src).map_err(error::logic)?;

    // Probabilistic marginal inference (the only path that emits a per-binding weight).
    if profile_gate::is_probabilistic_profile(profile) {
        let answer = probabilistic::evaluate(&store, &world, &program, profile, None)
            .map_err(error::logic)?;
        let status = answer.status_str().to_owned();
        let answers = answer
            .bindings
            .into_iter()
            .map(|b| Answer {
                vars: b.vars.into_iter().collect(),
                probability: Some(b.probability),
            })
            .collect();
        return Ok((answers, status, answer.selected_model));
    }

    let budget = Budget {
        max_answers,
        max_steps,
    };

    let (bindings, status): (Vec<gmeow_logic::query_ir::Binding>, String) =
        if counterfactual::is_counterfactual(&program) {
            let depth = program
                .counterfactual
                .as_ref()
                .and_then(|c| c.depth_budget)
                .unwrap_or(counterfactual::DEFAULT_DEPTH_BUDGET);
            let cf = counterfactual::construct_and_resolve(
                &store, &program, profile, &budget, depth, None,
            )
            .map_err(error::logic)?;
            let status = cf.status_str().to_owned();
            (cf.bindings, status)
        } else {
            let foreign =
                WorldFactSnapshot::from_world(&store, &world, profile).map_err(error::logic)?;
            let answer = dispatch_query(&foreign, &world, &program, profile, &budget)
                .map_err(error::logic)?;
            (answer.bindings, answer.status.as_str().to_owned())
        };

    let answers = bindings
        .into_iter()
        .map(|vars| Answer {
            vars: vars.into_iter().collect(),
            probability: None,
        })
        .collect();
    Ok((answers, status, None))
}

/// Complete compact response; the caller supplies its stdout newline.
fn query_json(
    answers: &[Answer],
    status: &str,
    model: Option<&SelectedModel>,
) -> std::io::Result<String> {
    use purrdf_lex::json::{self, Object, Value};
    let bindings = answers
        .iter()
        .map(|answer| {
            let mut row = Object::new();
            for (name, value) in &answer.vars {
                row.insert(name.clone(), value.as_str());
            }
            if let Some(probability) = &answer.probability {
                let fraction = Object::new()
                    .with("numerator", probability.value().numerator().to_string())
                    .with("denominator", probability.value().denominator().to_string());
                row.insert("probability", Value::Object(fraction));
            }
            Value::Object(row)
        })
        .collect::<Vec<_>>();
    let mut response = Object::new()
        .with("bindings", bindings)
        .with("status", status);
    // The selected model is retained in the response only when the query selected one.
    if let Some(model) = model {
        let identity: Value = Object::new()
            .with("artifact", model.artifact.as_str())
            .with("kind", model.kind.as_str())
            .with("digest", model.digest.as_str())
            .into();
        response = response.with("model", identity);
    }
    let mut response: Value = response.into();
    json::record::sorted_last_wins(&mut response);
    let mut resident = purrdf_lex::allocation::Resident;
    let mut memory = purrdf_lex::allocation::Memory::new(&mut resident);
    json::write_with_memory(&response, json::Format::COMPACT, &mut memory)
        .map_err(std::io::Error::other)
}

/// Product results → stdout: a JSON `{bindings,status}` blob, or a per-answer table.
fn render_query(
    answers: &[Answer],
    status: &str,
    model: Option<&SelectedModel>,
    as_json: bool,
) -> i32 {
    if as_json {
        match query_json(answers, status, model) {
            Ok(s) => println!("{s}"),
            Err(e) => return fail(format!("cannot serialize JSON: {e}")),
        }
        return 0;
    }

    if answers.is_empty() {
        println!("no answers");
    } else {
        for a in answers {
            let mut vars = a.vars.clone();
            vars.sort();
            let mut rendered: Vec<String> =
                vars.iter().map(|(k, v)| format!("{k} = {v}")).collect();
            if let Some(probability) = &a.probability {
                rendered.push(format!("probability = {probability}"));
            }
            if rendered.is_empty() {
                println!("(true)");
            } else {
                println!("{}", rendered.join(", "));
            }
        }
    }
    if let Some(model) = model {
        note(
            "gmeow-dev.logic-query.model",
            format!(
                "model={} kind={} digest={}",
                model.artifact, model.kind, model.digest
            ),
        );
    }
    note(
        "gmeow-dev.logic-query.status",
        format!("{} answer(s); status={status}", answers.len()),
    );
    0
}

/// The ten `logic compile --mode` back-ends, in the Python `_LOGIC_MODES` order.
pub const LOGIC_MODES: &[&str] = &[
    "owl-dl",
    "owl-el",
    "datalog",
    "n3",
    "gufo",
    "canonical-rdf12",
    "clif",
    "cgif",
    "xcl",
    "report",
];

/// Validate a selected projection before admitting a corpus-producing command.
pub fn parse_mode(mode: &str) -> gmeow_errors::Result<String> {
    if LOGIC_MODES.contains(&mode) {
        Ok(mode.to_owned())
    } else {
        Err(error::logic(format!(
            "unknown --mode {mode:?} (valid: {})",
            LOGIC_MODES.join(", ")
        )))
    }
}

/// Adapt the typed diagnostic to Clap's external parsing-error boundary.
pub fn mode_parser() -> impl TypedValueParser<Value = String> {
    StringValueParser::new().try_map(|mode| {
        parse_mode(&mode).map_err(|diagnostic| {
            clap::Error::raw(clap::error::ErrorKind::InvalidValue, diagnostic.to_string())
        })
    })
}

/// `gmeow-dev logic compile [--check] [--mode M]` — emit or drift-check the
/// generated logic artifacts.
pub fn compile(check: bool, mode: Option<&str>) -> i32 {
    if let Some(mode) = mode
        && let Err(error) = parse_mode(mode)
    {
        return fail(error);
    }
    let root = project_root();

    let jobs = match resolve_jobs(None) {
        Ok(jobs) => jobs,
        Err(code) => return code,
    };
    let run_mode = if check {
        RunMode::Check
    } else {
        RunMode::Update
    };
    // A mode selects the reported projection, while the single producer's whole
    // diagnostic and drift contract remains mandatory before accepting its output.
    let report = match run_full(
        &root,
        jobs,
        run_mode,
        gmeow_pipeline::BuildProfile::Ordinary,
    ) {
        Ok(report) => report,
        Err(error) => return fail(format!("logic compile failed: {error}")),
    };
    let reporter = reporter_for(resolve_console(None));
    if let Err(code) = accept_pipeline_report(reporter.as_ref(), &report, false) {
        return code;
    }
    match (check, mode) {
        (true, Some(mode)) => println!("--mode {mode}: no drift"),
        (true, None) => println!("logic: committed artifacts match source (no drift)"),
        (false, Some(mode)) => println!("{}", mode_path(mode)),
        (false, None) => println!("logic: artifacts compiled"),
    }
    0
}

/// The single committed path (relative to root) that `--mode M` narrows the
/// whole-pipeline output to. This `&str` constant, imported from the pipeline
/// stage that actually produces it, is the SINGLE authority for where each
/// back-end lands — there is no second path table and no in-process compile.
fn mode_path(mode: &str) -> &'static str {
    match mode {
        "owl-dl" => OWL_DL_PATH,
        "owl-el" => OWL_EL_PATH,
        "datalog" => DATALOG_PATH,
        "n3" => N3_PATH,
        "gufo" => GUFO_PATH,
        "canonical-rdf12" => CANONICAL_RDF12_PATH,
        "clif" => CLIF_PATH,
        "cgif" => CGIF_PATH,
        "xcl" => XCL_PATH,
        _ => PROJECTION_REPORT_PATH,
    }
}

/// Inspect the producer's portable native lowering without admitting it for proof.
pub fn prepared_canon(path: &Path) -> i32 {
    use std::io::Read as _;

    use gmeow_gts_profile::archive::{MAX_PREPARED_CANON_BYTES, read_prepared_canon};
    use gmeow_logic::reason::prepared_canon::PreparedCanonProof;
    use purrdf::gts::reader::GtsReadLimits;
    use purrdf_hash::hex::Digest32;

    // Production bundles can exceed the generic encoded and aggregate limits.
    // Bound their whole read separately from the smaller selected proof payload.
    const LIMITS: GtsReadLimits = GtsReadLimits {
        encoded_input_bytes: 512 * 1024 * 1024,
        encoded_frame_bytes: 256 * 1024 * 1024,
        decoded_frame_bytes: 1024 * 1024 * 1024,
        decoded_blob_bytes: 1024 * 1024 * 1024,
        total_decoded_bytes: 3 * 1024 * 1024 * 1024,
        terms: 8_000_000,
        rows: 32_000_000,
        work: 4_000_000_000,
        ..GtsReadLimits::DEFAULT
    };

    let report = match (|| {
        let input = std::fs::File::open(path)
            .map_err(|error| fail(format!("open {}: {error}", path.display())))?;
        let mut bytes = Vec::new();
        input
            .take(LIMITS.encoded_input_bytes as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| fail(format!("read {}: {error}", path.display())))?;
        let bundle_digest = Digest32::new(*purrdf_hash::blake3::hash(&bytes).as_bytes());
        let payload = read_prepared_canon(&bytes, LIMITS).map_err(fail)?;
        drop(bytes);
        let prepared =
            PreparedCanonProof::decode(&payload, MAX_PREPARED_CANON_BYTES).map_err(fail)?;
        let report = serde_json::json!({
            "bundle_blake3": bundle_digest.to_hex(),
            "prepared_blake3": Digest32::new(*purrdf_hash::blake3::hash(&payload).as_bytes()).to_hex(),
            "prepared_bytes": payload.len(),
            "producer_preparation": prepared.preparation_identity().to_hex(),
            "binding": prepared.binding(),
            "incomplete_formulas": prepared.incomplete_formulas().len(),
            "execution_authority": false,
        });
        Ok::<_, i32>(report)
    })() {
        Ok(report) => report,
        Err(code) => return code,
    };
    println!("{report}");
    0
}

#[path = "dev_logic.query_tests.rs"]
#[cfg(test)]
mod query_tests;

#[path = "dev_logic.compile_tests.rs"]
#[cfg(test)]
mod compile_tests;
