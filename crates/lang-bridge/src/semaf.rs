// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The [`SemafBridge`]: lower a `lang:Denotation` whose `lang:denotationTarget` is a `logic:`
//! formula to an ISO-24617 SemAF / AMR meaning-graph annotation, and a `lang:CommunicativeAct`'s
//! `lang:communicativeForce` to a SemAF dialogue-act label.
//!
//! This projection is PROGRAM-DEPENDENT and DISCLOSED: the
//! preservation is whatever the SPECIFIC denotation supports, judged per emission, never treated
//! as the meaning itself. Only a `lang:denotesLogicFormula` denotation has a meaning-graph form
//! (AMR is a coarse predicate-argument surface); a denotation of any other kind — a type, a
//! query, an entity, a description — has NO AMR target and is emitted as `logic:Unsupported`
//! with the reason enumerated, never a fabricated best-effort graph. Even for the formula case,
//! AMR has no quantifier scope, no modality depth, and no vantage, and its role inventory is
//! coarser than the full FOL predicate-argument structure — so the judgment is SoundUnder and
//! those gaps are enumerated on every emission.

use gmeow_logic_compile::ir::PreservationKind;
use purrdf::{RdfDataset, TermId};

use crate::bridge::IngestDiagnostic;
use crate::emit::digest16;
use crate::rdf_scan::{
    EXAMPLE_BASE, LANG_NS, LOGIC_NS, has_type, iri_of, label_of, local_name,
    lossy_lens_correspondence, object_literal, objects, parse_lang_turtle, subjects_with_object,
    term_label, unrepresentable,
};
use crate::registry::{
    EmittedArtifact, LangEmission, LangProjectionInput, LangProjectionTarget, NamedSource,
};

/// The `logic:getLeg` program IRI: lower a logic-formula denotation into an AMR/SemAF graph.
const SEMAF_GET_LEG: &str = "https://blackcatinformatics.ca/lang/semafLowerLeg";
/// The content-address base of the carried SemAF correspondence.
const SEMAF_CORR_BASE: &str = "http://example.org/lang/semaf-correspondence/";

/// The structure AMR/SemAF cannot carry — enumerated on every meaning-graph emission.
const SEMAF_UNSUPPORTED: &[&str] = &[
    "AMR has no quantifier scope: quantifier scoping in the logic: formula is not carried",
    "AMR has no modality depth: modal operators in the denotation collapse",
    "AMR / SemAF carry no vantage: perspectival / standpoint support is dropped",
    "SemAF role inventory is coarser than the full logic: predicate-argument structure",
];

/// A parsed denotation ready to judge and (where lowerable) project.
struct Denotation {
    iri: String,
    /// Complete kind IRI. Local names can collide across vocabularies.
    kind: String,
    /// The `lang:denotationTarget` IRI (a `logic:` formula for the lowerable case).
    target: Option<String>,
    /// Whether the named target is explicitly typed as a formula.
    target_is_formula: bool,
    /// The denoted form's label, for the AMR `::snt` header.
    form_label: Option<String>,
    /// Whether the denotation is indexical (`lang:isIndexical` = true) — indexicality is not
    /// carried into a context-free AMR graph.
    indexical: bool,
    /// Preserve every declared force, including co-resident acts and unsupported IRIs.
    forces: Vec<(String, String)>,
}

impl Denotation {
    fn sole_assertion(&self) -> bool {
        matches!(self.forces.as_slice(), [(_, force)] if force.strip_prefix(LANG_NS) == Some("assertForce"))
    }
}

/// The SemAF / AMR meaning-annotation projection target.
pub struct SemafBridge;

impl LangProjectionTarget for SemafBridge {
    fn name(&self) -> &'static str {
        "semaf"
    }

    fn emit(&self, input: &LangProjectionInput) -> gmeow_errors::Result<Vec<LangEmission>> {
        let mut emissions = Vec::new();
        for source in &input.lang_models {
            emissions.extend(emit_source(source).map_err(IngestDiagnostic::into_diag)?);
        }
        Ok(emissions)
    }
}

fn emit_source(source: &NamedSource) -> Result<Vec<LangEmission>, IngestDiagnostic> {
    let ds = parse_lang_turtle(&source.bytes, &source.name)?;
    let mut emissions = Vec::new();
    for den in crate::rdf_scan::subjects_of_type(&ds, &format!("{LANG_NS}Denotation")) {
        let parsed = parse_denotation(&ds, den)?;
        emissions.push(emit_denotation(source, &parsed));
    }
    Ok(emissions)
}

/// Parse one `lang:Denotation`, or HARD FAIL if it declares no kind (an unkinded denotation
/// cannot be judged, and a silent skip is forbidden).
fn parse_denotation(ds: &RdfDataset, den: TermId) -> Result<Denotation, IngestDiagnostic> {
    let iri = iri_of(ds, den).unwrap_or_else(|| {
        format!(
            "{EXAMPLE_BASE}semaf/blank/{}",
            digest16("lang-semaf-blank", &term_label(ds, den))
        )
    });
    let single = |predicate| crate::rdf_scan::one_lang(ds, den, predicate);
    let kind = single("denotationKind")?
        .and_then(|id| iri_of(ds, id))
        .ok_or_else(|| {
            unrepresentable(format!(
                "lang:Denotation {iri} requires a named lang:denotationKind"
            ))
        })?;
    let target_id = single("denotationTarget")?;
    let target = target_id.and_then(|id| iri_of(ds, id));
    let target_is_formula = target.is_some()
        && target_id.is_some_and(|id| has_type(ds, id, &format!("{LOGIC_NS}Formula")));
    let denoted = single("denotedForm")?;
    let form_label = denoted.and_then(|f| label_of(ds, f));
    let indexical = object_literal(ds, den, &format!("{LANG_NS}isIndexical"))
        .map(|v| matches!(v.trim(), "1" | "true"))
        .unwrap_or(false);

    let mut forces = Vec::new();
    if let Some(form) = denoted {
        for act in subjects_with_object(ds, &format!("{LANG_NS}performedOn"), form) {
            if !has_type(ds, act, &format!("{LANG_NS}CommunicativeAct")) {
                continue;
            }
            for force in objects(ds, act, &format!("{LANG_NS}communicativeForce")) {
                forces.push((
                    term_label(ds, act),
                    iri_of(ds, force).ok_or_else(|| {
                        unrepresentable(format!(
                            "{} has a non-IRI communicative force",
                            term_label(ds, act)
                        ))
                    })?,
                ));
            }
        }
    }
    forces.sort();
    forces.dedup();

    Ok(Denotation {
        iri,
        kind,
        target,
        target_is_formula,
        form_label,
        indexical,
        forces,
    })
}

/// Map a `lang:communicativeForce` individual to its ISO-24617 DiAML dialogue-act class. The
/// SemAF classes are coarser than the flat force vocabulary (carried as alignment, not identity).
fn diaml_act(force: &str) -> Option<&'static str> {
    Some(match force.strip_prefix(LANG_NS)? {
        "assertForce" => "Inform",
        "askForce" => "Question",
        "orderForce" => "Instruct",
        "promiseForce" => "Commissive",
        "defineForce" => "Inform.Definition",
        // An unmapped force is NOT fabricated into Inform — the caller enumerates it as residue.
        _ => return None,
    })
}

/// Emit one denotation. A `denotesLogicFormula` denotation lowers to an AMR/SemAF graph
/// (SoundUnder); any other kind is `Unsupported` (no AMR target), the reason enumerated. The
/// preservation is JUDGED here, per emission — disclosed, never assumed.
fn emit_denotation(source: &NamedSource, d: &Denotation) -> LangEmission {
    let local = local_name(&d.iri).to_owned();
    let is_formula = d.kind == format!("{LANG_NS}denotesLogicFormula");
    // A logic:Formula target is required for the lowerable case; a formula-kind denotation whose
    // target is not a logic:Formula is treated as non-lowerable (disclosed, not faked).
    let target_is_logic = d.target_is_formula;

    if is_formula && target_is_logic && !d.indexical {
        // Lowerable: emit the coarse AMR graph + SemAF dialogue act; SoundUnder.
        let amr = render_amr(d);
        let corr = lossy_lens_correspondence(
            SEMAF_CORR_BASE,
            &format!("{}\u{1f}{amr}", d.iri),
            SEMAF_GET_LEG,
            None,
        );
        let mut residue: Vec<String> = SEMAF_UNSUPPORTED.iter().map(|s| (*s).to_owned()).collect();
        let mut dropped_iris = vec![
            format!("{LOGIC_NS}quantifiedVariable"),
            format!("{LANG_NS}loss/modality-depth"),
            format!("{}vantage", gmeow_ns::GMEOW_NS),
            format!("{LOGIC_NS}argument"),
        ];
        // A declared communicative force with no DiAML mapping is enumerated, never defaulted to
        // Inform: the dialogue-act line is omitted and the unmapped force is carried as residue.
        if !d.forces.is_empty() && !d.sole_assertion() {
            dropped_iris.push(format!("{LANG_NS}communicativeForce"));
            residue.push("The AMR body is a neutral proposition. The header records each mapped act separately.".to_owned());
        }
        for (act, force) in d
            .forces
            .iter()
            .filter(|(_, force)| diaml_act(force).is_none())
        {
            dropped_iris.push(force.clone());
            residue.push(format!(
                "{act} has lang:communicativeForce <{force}> with no SemAF DiAML dialogue-act mapping"
            ));
        }
        residue.sort();
        residue.dedup();
        let mut loss = crate::registry::LossLedger::new();
        LangEmission {
            artifacts: vec![EmittedArtifact {
                path_suffix: format!("semaf/{}.{}.amr", source.name, local),
                bytes: amr.into_bytes(),
                is_rdf: false,
            }],
            correspondence: corr,
            ledger: vec![crate::registry::emit_ledger_row(
                &mut loss,
                format!("semaf:{}#{}", source.name, local),
                String::new(),
                false,
                PreservationKind::SoundUnder,
                "n/a".to_owned(),
                &Vec::new(),
                &residue.clone(),
            )],
            loss,
            leg_pair: None,
            emitted_reading_count: None,
            source_iri: d.iri.clone(),
            dropped_iris,
            unsupported: residue,
            grammar_reparse: None,
            round_trip_holds: false,
            lossy_kind: PreservationKind::SoundUnder,
            source_rdf: Vec::new(),
        }
    } else {
        // Not lowerable: no AMR target for this denotation. Emit no artifact (a best-effort AMR
        // would be fabrication), carry Unsupported, and enumerate exactly why.
        let reason = if is_formula && !target_is_logic {
            format!(
                "lang:Denotation <{}> is lang:denotesLogicFormula but its lang:denotationTarget is \
                 not a logic: formula; no AMR/SemAF meaning graph is well-posed",
                d.iri
            )
        } else if d.indexical {
            format!(
                "lang:Denotation <{}> is indexical (lang:isIndexical true); its referent varies \
                 with a lang:IndexicalAnchor that a context-free AMR graph cannot carry",
                d.iri
            )
        } else {
            format!(
                "lang:Denotation <{}> has lang:denotationKind <{}> whose target has no AMR/SemAF \
                 meaning-graph form (only lang:denotesLogicFormula lowers)",
                d.iri, d.kind
            )
        };
        let mut residue: Vec<String> = SEMAF_UNSUPPORTED.iter().map(|s| (*s).to_owned()).collect();
        residue.insert(0, reason);
        let corr = lossy_lens_correspondence(SEMAF_CORR_BASE, &d.iri, SEMAF_GET_LEG, None);
        let mut loss = crate::registry::LossLedger::new();
        LangEmission {
            artifacts: Vec::new(),
            correspondence: corr,
            ledger: vec![crate::registry::emit_ledger_row(
                &mut loss,
                format!("semaf:{}#{}", source.name, local),
                String::new(),
                false,
                PreservationKind::Unsupported,
                "n/a".to_owned(),
                &Vec::new(),
                &residue.clone(),
            )],
            loss,
            leg_pair: None,
            emitted_reading_count: None,
            source_iri: d.iri.clone(),
            dropped_iris: vec![if d.indexical {
                format!("{LANG_NS}isIndexical")
            } else {
                d.kind.clone()
            }],
            unsupported: residue,
            grammar_reparse: None,
            round_trip_holds: false,
            lossy_kind: PreservationKind::Unsupported,
            source_rdf: Vec::new(),
        }
    }
}

/// Render a coarse deterministic PENMAN AMR fragment for a logic-formula denotation, with the
/// SemAF dialogue-act class in the header. The formula is carried by reference (its IRI), not
/// expanded — AMR is the coarse surface, and the full structure stays in logic:.
fn render_amr(d: &Denotation) -> String {
    let snt = d.form_label.as_deref().unwrap_or("(unlabelled form)");
    let target = d.target.as_deref().unwrap_or("(no target)");
    let mut out = String::new();
    out.push_str(&format!("# ::snt {snt}\n"));
    // The dialogue-act header is emitted ONLY when a mapped force is present — a missing or
    // unmapped force omits the line rather than fabricating an `Inform` judgment.
    for (act, force) in &d.forces {
        if let Some(label) = diaml_act(force) {
            out.push_str(&format!("# ::act {act} ::semaf-dialogue-act {label}\n"));
        }
    }
    out.push_str(&format!("# ::denotation {}\n", d.iri));
    // Content alone never entails assertion. Attach an assertion only when that is
    // the sole recorded force. Other uses retain their own dialogue-act headers.
    let formula = format!("(f / logic-formula :value \"{target}\")");
    if d.sole_assertion() {
        out.push_str(&format!("(a / assert-01 :ARG1 {formula})\n"));
    } else {
        out.push_str(&formula);
        out.push('\n');
    }
    out
}

#[path = "semaf.tests.rs"]
#[cfg(test)]
mod tests;
