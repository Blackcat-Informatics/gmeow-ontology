// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The purrdf ingestion boundary.
//!
//! An [`RdfDiagnostic`] carries severity, code, message, and optional location;
//! conversion losses live in PurRDF's unified [`LossLedger`]. This module projects
//! both structures into the substrate: the diagnostic becomes a [`Diag`], its
//! [`RdfLocation`] becomes a [`Location`] (every GTS wire coordinate preserved),
//! and each loss becomes a `ProjectionLoss`-graded **child witness** attached to
//! the diagnostic ledger, so the loss evidence is a DAG of witnesses — not flat
//! text. This subsumes the bespoke
//! `finding_from_rdf`/`location_from_rdf` helpers that previously lived in
//! `gmeow-validate` (the orphan-rule detour is gone now that both the RDF types'
//! consumer and the diagnostics model live in one leaf crate).

use std::collections::HashSet;

use purrdf_core::{
    LossEntry, LossLedger, LossSite, LossSubject, LossTerm, RdfDiagnostic, RdfLocation, RdfSeverity,
};

use crate::code::register_code;
use crate::diag::{Diag, StageId};
use crate::grade::{FindingCategory, Grade, Severity, Standpoint};
use crate::ledger::DiagLedger;
use crate::model::Location;

/// Normalize an [`RdfSeverity`] to the canonical [`Severity`].
pub fn severity_from_rdf(severity: RdfSeverity) -> Severity {
    match severity {
        RdfSeverity::Error => Severity::Error,
        RdfSeverity::Warning => Severity::Warning,
        RdfSeverity::Note => Severity::Note,
        RdfSeverity::Info => Severity::Info,
    }
}

impl Location {
    /// Project an [`RdfLocation`] into a [`Location`], preserving every GTS wire
    /// coordinate (both sides use the portable `u64` logical
    /// anchors). Subsumes `validate::findings::location_from_rdf`.
    pub fn from_rdf(location: &RdfLocation) -> Location {
        let mut out = Location::new(
            location.path.clone(),
            location.line,
            location.column,
            location.logical.clone(),
        );
        if let Some(term_id) = location.gts_term_id {
            out = out.with_gts_term(term_id);
        }
        if let Some(quad_index) = location.gts_quad_index {
            out = out.with_gts_quad(quad_index);
        }
        if let Some(reifier_id) = location.gts_reifier_id {
            out = out.with_gts_reifier(reifier_id);
        }
        if let Some(frame_index) = location.gts_frame_index {
            out = out.with_gts_frame(frame_index);
        }
        if let Some(segment_index) = location.gts_segment_index {
            out = out.with_gts_segment(segment_index);
        }
        out
    }
}

/// The original native projection record, retained until ledger lowering.
#[derive(Debug)]
struct NativeLoss(LossEntry);

impl std::fmt::Display for NativeLoss {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} → {}: {}",
            self.0.from,
            self.0.to,
            self.0.presentation()
        )
    }
}

impl std::error::Error for NativeLoss {}

impl Diag {
    /// Carry one original native loss as a non-gating projection witness.
    /// Its source/target direction remains typed until cause lowering;
    /// every supplied source coordinate and subject is kept.
    #[track_caller]
    pub fn from_rdf_loss(loss: LossEntry) -> Diag {
        let source = NativeLoss(loss);
        let mut diag = Diag::new(
            register_code(&source.0.code),
            Grade::new(
                Severity::Note,
                FindingCategory::ProjectionLoss,
                Standpoint::Perspectival,
            ),
            source.to_string(),
        );
        let location = match &source.0.site {
            LossSite::Document { path, line, column } => {
                Location::new(path.clone(), *line, *column, None)
            }
            LossSite::Gts {
                segment,
                frame,
                term,
                quad,
                reifier,
            } => Location {
                gts_segment_index: *segment,
                gts_frame_index: *frame,
                gts_term_id: *term,
                gts_quad_index: *quad,
                gts_reifier_id: *reifier,
                ..Location::default()
            },
            LossSite::Stage { name } => Location::new(None, None, None, Some(name.clone())),
            _ => Location::default(),
        };
        if !location.is_empty() {
            diag = diag.with_location(location);
        }
        let focus = match &source.0.subject {
            LossSubject::Term(LossTerm::Iri(iri)) => Some(iri.clone()),
            other => other.text(),
        };
        if let Some(focus) = focus {
            diag = diag.with_focus(focus);
        }
        // PurRDF's versioned ledger encodes typed subjects and coordinates.
        // The diagnostic already fingerprints the code. Clear it here to
        // exclude the registry's intent classification, and omit prose notes.
        let mut occurrence = LossLedger::new();
        occurrence.record(LossEntry {
            code: "".into(),
            note: "".into(),
            ..source.0.clone()
        });
        let digest = purrdf_hash::blake3::hash(occurrence.render_json().as_bytes());
        diag.with_loss_occurrence(purrdf_hash::hex::encode(digest.as_bytes()))
            .with_source(source)
    }
    /// Ingest a native diagnostic, retaining its original typed value as the
    /// live cause and its subject as the focus. The caller attaches the parent;
    /// the original error chain is lowered only at that serialization boundary.
    #[track_caller]
    pub fn from_rdf(diagnostic: RdfDiagnostic) -> Diag {
        Diag::new(
            register_code(&diagnostic.code),
            Grade::for_external_severity(severity_from_rdf(diagnostic.severity)),
            diagnostic.message.clone(),
        )
        .with_rdf_source(diagnostic)
    }

    /// Attach an original native cause and its source anchor to a diagnostic
    /// with an explicit GMEOW code, grade and observation. Native location and
    /// subject replace the corresponding anchors when supplied; callers can
    /// then add more specific physical context. Existing causes cannot be replaced.
    pub fn with_rdf_source(mut self, diagnostic: RdfDiagnostic) -> Diag {
        if let Some(location) = &diagnostic.location {
            self = self.with_location(Location::from_rdf(location));
            if let Some(subject) = &location.subject {
                self = self.with_focus(subject.clone());
            }
        }
        self.with_source(diagnostic)
    }

    /// Project a purrdf [`RdfDiagnostic`] and its unified [`LossLedger`] into a
    /// [`Diag`]. Each loss is attached to `ledger` as a non-gating
    /// `ProjectionLoss` child witness. The returned parent references each
    /// distinct witness once, in first-seen order.
    #[track_caller]
    pub fn from_rdf_with_losses(
        diagnostic: RdfDiagnostic,
        losses: &LossLedger,
        ledger: &mut DiagLedger,
        stage: &StageId,
    ) -> Diag {
        // Losses become ProjectionLoss child witnesses, attached first so the
        // parent's antecedent handles are already resident.
        let mut antecedents = Vec::with_capacity(losses.entries().len());
        let mut seen = HashSet::with_capacity_and_hasher(
            losses.entries().len(),
            purrdf_hash::fixed::FixedState::new(),
        );
        for loss in losses.entries() {
            let child = Diag::from_rdf_loss(loss.clone());
            let witness = ledger.attach(&child, stage.clone());
            if seen.insert(witness) {
                antecedents.push(witness);
            }
        }

        Self::from_rdf(diagnostic).with_antecedents(antecedents)
    }
}

#[path = "rdf.tests.rs"]
#[cfg(test)]
mod tests;
