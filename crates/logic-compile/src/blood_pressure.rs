// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! A two-reading openEHR Blutdruck correspondence over an RDF 1.2 graph and
//! an existing RM composition. Only the two selected magnitudes are editable.
//! All other RDF, including competing claims, stays in the recovery witness.
//! The template check covers the selected paths, unit and magnitude intervals.

mod graph;
mod rm;

use gmeow_errors::{Diag, Result};
use purrdf_lex::json::{self, Value};

use crate::error::BloodPressure;
use crate::openehr_opt::{MagnitudeInterval, read_magnitude_interval};
use graph::Source;
use rm::Composition;

const TEMPLATE: &str = "d693f52cb66f0914c198ed9a048cc34b2e4b8d48db1d020ecf7d633e8da21523";
const VALIDATOR: &str = "gmeow:Blutdruck-rm-paths-and-magnitudes/v1";

fn invalid(detail: impl Into<String>) -> Diag {
    Diag::of_kind(BloodPressure::new(detail.into()))
}

fn cause(error: impl std::error::Error + Send + Sync + 'static) -> Diag {
    Diag::of_kind(BloodPressure::caused_by(error.to_string(), error))
}

/// The explicitly selected location for the RDF complement.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Carrier {
    /// An unoccupied `feeder_audit.original_content` slot receives a DV_PARSABLE.
    Embedded,
    /// A separate JSON file binds the complement to the exact composition bytes.
    Sidecar,
}

/// Recovery input for the selected carrier. Neither choice searches the other.
#[derive(Clone, Copy, Debug)]
pub enum Witness<'a> {
    /// Read the bound Turtle document from `feeder_audit.original_content`.
    Embedded,
    /// Read the hash-bound JSON sidecar supplied with the composition.
    Sidecar(&'a [u8]),
}

/// Identities of one bounded validation. No external RM or ADL check is implied.
#[derive(Debug, serde::Serialize)]
pub struct Evidence {
    /// Name and version of the executed checks.
    pub validator: &'static str,
    /// SHA-256 of the accepted OPT bytes.
    pub template_sha256: &'static str,
    /// SHA-256 of the canonical correspondence program content key.
    pub program_sha256: String,
    /// The selected complement carrier.
    pub carrier: Carrier,
    /// SHA-256 of the emitted RM file.
    pub composition_sha256: String,
    /// SHA-256 of the canonical complement graph.
    pub complement_sha256: String,
}

/// An RM view, its selected recovery material and the scope of the checks.
#[must_use]
#[derive(Debug)]
pub struct Projection {
    /// Serialized openEHR COMPOSITION.
    pub composition: Vec<u8>,
    /// Serialized witness, present exactly for [`Carrier::Sidecar`].
    pub sidecar: Option<Vec<u8>>,
    /// Validation and content identities for this projection.
    pub evidence: Evidence,
}

#[derive(Clone, Copy)]
enum Role {
    Systolic,
    Diastolic,
}

const ROLES: [Role; 2] = [Role::Systolic, Role::Diastolic];

impl Role {
    fn node(self) -> &'static str {
        match self {
            Self::Systolic => "at0004",
            Self::Diastolic => "at0005",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Systolic => "Systolisch",
            Self::Diastolic => "Diastolisch",
        }
    }
}

/// The validated two-quantity profile of the GECCO Blutdruck template.
pub struct Blutdruck {
    template_sha256: &'static str,
}

impl Blutdruck {
    /// Bind the correspondence to the exact OPT and check both quantity bounds.
    ///
    /// # Errors
    /// Refuses other templates, invalid XML or different magnitude intervals.
    pub fn from_opt(template: &[u8]) -> Result<Self> {
        if purrdf_hash::hex::encode(&purrdf_hash::sha2::Sha256::digest(template)) != TEMPLATE {
            return Err(invalid(format!(
                "expected Blutdruck OPT SHA-256 {TEMPLATE}"
            )));
        }
        let xml = std::str::from_utf8(template).map_err(cause)?;
        let expected = MagnitudeInterval {
            lower: 0.0,
            upper: 1000.0,
            lower_included: true,
            upper_included: false,
            units: "mm[Hg]".into(),
        };
        for role in ROLES {
            if read_magnitude_interval(xml, role.node()).map_err(cause)? != expected {
                return Err(invalid(format!(
                    "{} requires [0, 1000) mm[Hg]",
                    role.node()
                )));
            }
        }
        Ok(Self {
            template_sha256: TEMPLATE,
        })
    }

    /// Project a Turtle graph onto a caller-supplied RM envelope. Preserve its
    /// feeder history, unrelated attributes and element ordering.
    ///
    /// # Errors
    /// Refuses invalid or ambiguous paths, quantities, claims, source attribution
    /// and an occupied embedded carrier. Propagates RDF and JSON failures.
    pub fn get(&self, source: &[u8], prior: &[u8], carrier: Carrier) -> Result<Projection> {
        let mut view = Composition::parse(prior)?;
        let source = Source::parse(source, &view)?;
        let program_sha256 = source.program_sha256.clone();
        let complement = source.project(&mut view)?;
        let sidecar = match carrier {
            Carrier::Embedded => {
                let binding = self.binding(&view.bytes(), &complement);
                view.embed(&format!("# Blutdruck-SHA256 {binding}\n{complement}"))?;
                None
            }
            Carrier::Sidecar => {
                let binding = self.binding(&view.bytes(), &complement);
                let sidecar =
                    Value::object([("binding", binding.as_str()), ("turtle", &complement)]);
                Some(json::write_compact(&sidecar).into_bytes())
            }
        };
        let composition = view.bytes();
        let evidence = Evidence {
            validator: VALIDATOR,
            template_sha256: self.template_sha256,
            program_sha256,
            carrier,
            composition_sha256: purrdf_hash::hex::encode(&purrdf_hash::sha2::Sha256::digest(
                &composition,
            )),
            complement_sha256: purrdf_hash::hex::encode(&purrdf_hash::sha2::Sha256::digest(
                complement.as_bytes(),
            )),
        };
        Ok(Projection {
            composition,
            sidecar,
            evidence,
        })
    }

    /// Reconstruct the original RDF 1.2 graph as Turtle from a sealed projection.
    ///
    /// # Errors
    /// Refuses a missing, malformed, substituted or stale witness, malformed
    /// source coordinates, or an RM composition outside the selected profile.
    pub fn recover(&self, composition: &[u8], witness: Witness<'_>) -> Result<Vec<u8>> {
        let (complement, view) = self.open(composition, witness)?;
        complement.restore(&view)
    }

    /// Apply an edited RM view to its nonempty prior RDF source. Each selected
    /// quantity keeps its identity. Only the two magnitudes may change.
    ///
    /// # Errors
    /// Refuses a stale prior source, an invalid original projection, any other
    /// changed RM field or a magnitude outside the template interval.
    pub fn put(
        &self,
        prior: &[u8],
        original: &[u8],
        witness: Witness<'_>,
        edited: &[u8],
    ) -> Result<Vec<u8>> {
        let (complement, view) = self.open(original, witness)?;
        let prior = Source::parse(prior, &view)?;
        if prior.canonical()? != complement.restore(&view)? {
            return Err(invalid(
                "prior RDF source does not match the original witnessed view",
            ));
        }
        let edited = Composition::parse(edited)?;
        view.require_magnitude_edit(&edited)?;
        complement.restore(&edited)
    }

    fn binding(&self, rm: &[u8], turtle: &str) -> String {
        purrdf_hash::hex::encode(&purrdf_hash::sha2::Sha256::digest(
            format!(
                "{VALIDATOR}\n{}\n{}\n{}",
                self.template_sha256,
                purrdf_hash::hex::encode(&purrdf_hash::sha2::Sha256::digest(rm)),
                purrdf_hash::hex::encode(&purrdf_hash::sha2::Sha256::digest(turtle.as_bytes()))
            )
            .as_bytes(),
        ))
    }

    fn open(&self, bytes: &[u8], witness: Witness<'_>) -> Result<(Source, Composition)> {
        let view = Composition::parse(bytes)?;
        let complement = match witness {
            Witness::Embedded => {
                let (payload, bare) = view.extract()?;
                let (header, turtle) = payload
                    .split_once('\n')
                    .ok_or_else(|| invalid("missing embedded binding"))?;
                if header.strip_prefix("# Blutdruck-SHA256 ")
                    != Some(self.binding(&bare, turtle).as_str())
                {
                    return Err(invalid(
                        "embedded witness does not match composition and complement",
                    ));
                }
                Source::parse(turtle.as_bytes(), &view)?
            }
            Witness::Sidecar(sidecar) => {
                let document = rm::read(sidecar)?;
                let turtle = document["turtle"]
                    .as_str()
                    .ok_or_else(|| invalid("missing sidecar Turtle"))?;
                if document.as_object().map(|object| object.len()) != Some(2)
                    || document["binding"].as_str() != Some(self.binding(bytes, turtle).as_str())
                {
                    return Err(invalid("sidecar does not match composition and complement"));
                }
                Source::parse(turtle.as_bytes(), &view)?
            }
        };
        Ok((complement, view))
    }
}
