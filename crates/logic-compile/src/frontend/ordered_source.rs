// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Portable RDF backing for a compiled source and its positional evidence.

use std::{borrow::Cow, sync::Arc};

use gmeow_errors::Diag;
use purrdf::{
    BlankScope, CANON_CORPUS_POLICY, CanonicalizationControl, PackBuilder, PackView, RdfDataset,
    RdfDatasetBuilder, TermId, TermRef,
};
use purrdf_core::ir::import::DatasetImporter;
use purrdf_lex::allocation::{Memory, Resident};

use super::{CompiledTheory, Diagnostic, LogicProgram, PreparedLogicSource};
use crate::error::Frontend;

#[path = "ordered_source.evidence.rs"]
mod evidence;
use evidence::{DocumentOccurrences, EmissionSnapshot};

const SNAPSHOT_VERSION: u32 = 1;

/// Original compiler IR and emission evidence paired with its exact RDF source.
/// The snapshot carries evidence for a later selection and admission.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompilerSourceSnapshot<'source> {
    version: u32,
    source: OrderedSourcePack,
    program: Cow<'source, LogicProgram>,
    diagnostics: Cow<'source, [Diagnostic]>,
    trace: EmissionSnapshot,
}

impl<'source> CompilerSourceSnapshot<'source> {
    /// Capture one original compiler invocation and borrow its immutable IR.
    ///
    /// # Errors
    /// Returns a diagnostic if the source dataset cannot be packed exactly.
    pub fn capture(theory: &'source CompiledTheory) -> Result<Self, Diag> {
        Ok(Self {
            version: SNAPSHOT_VERSION,
            source: OrderedSourcePack::capture(theory.source())?,
            program: Cow::Borrowed(theory.program()),
            diagnostics: Cow::Borrowed(theory.diagnostics()),
            trace: EmissionSnapshot::capture(theory),
        })
    }

    /// Restore compiler output from a snapshot authenticated by its containing publication.
    ///
    /// The caller independently authenticates the entire publication before restoring it.
    /// A restored compiler result still requires selection and native source admission.
    ///
    /// # Errors
    /// Refuses an incompatible format, invalid packed RDF, or invalid evidence positions.
    pub fn restore(self) -> Result<CompiledTheory, Diag> {
        if self.version != SNAPSHOT_VERSION {
            return Err(Diag::of_kind(Frontend::new(
                "incompatible compiler source snapshot schema".into(),
            )));
        }
        let source = self.source.restore()?;
        let trace = self
            .trace
            .bind(source.dataset(), &self.program, self.diagnostics.len())?;
        Ok(CompiledTheory {
            source,
            program: self.program.into_owned(),
            diagnostics: self.diagnostics.into_owned(),
            trace,
        })
    }
}

/// RDF 1.2 pack and dictionary order for replaying a prepared source's positions.
/// This payload conveys neither source admission nor execution authority.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct OrderedSourcePack {
    #[serde(with = "wire_bytes")]
    pack: Vec<u8>,
    term_order: Vec<u64>,
    detached: Vec<DetachedTerm>,
    documents: Vec<DocumentOccurrences>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
enum DetachedTerm {
    Iri(String),
    Blank { label: String, scope: u32 },
}

impl OrderedSourcePack {
    /// Capture the prepared source without lowering it again.
    ///
    /// # Errors
    /// Returns a diagnostic if packing fails or omits an original dictionary entry.
    fn capture(source: &PreparedLogicSource) -> Result<Self, Diag> {
        let dataset = source.dataset();
        let mut control = CanonicalizationControl::new(CANON_CORPUS_POLICY, None);
        let pack = PackBuilder::build_bytes(dataset, &mut control).map_err(|error| {
            Diag::of_kind(Frontend::caused_by(
                "pack the prepared source dataset".into(),
                error,
            ))
        })?;
        let view = open_pack(&pack)?;
        let mut term_order = vec![0; dataset.term_count()];
        for packed in 1..=view.dict().n_terms() {
            let original = match view.dict().resolve(packed) {
                TermRef::Iri(iri) => dataset.term_id_by_iri(iri),
                TermRef::Blank { label, scope } => dataset.term_id_by_blank(label, scope),
                TermRef::Literal {
                    lexical,
                    datatype,
                    language,
                    direction,
                } => {
                    let TermRef::Iri(datatype) = view.dict().resolve(datatype) else {
                        return Err(malformed_order());
                    };
                    dataset.term_id_by_literal(lexical, datatype, language, direction)
                }
                TermRef::Triple { .. } => dataset.term_id_by_value(&view.dict().term_value(packed)),
            };
            if let Some(original) = original {
                term_order[original.index()] = packed;
            }
        }
        let mut detached = Vec::new();
        for (index, _) in term_order
            .iter()
            .enumerate()
            .filter(|(_, packed)| **packed == 0)
        {
            let index = u32::try_from(index).map_err(|_| malformed_order())?;
            let id = TermId::from_index(index).map_err(|_| malformed_order())?;
            // Canonical composite literals can intern embedded-only IRIs and
            // blanks. The pack dictionary indexes terms reachable from RDF rows.
            detached.push(match dataset.resolve(id) {
                TermRef::Iri(iri) => DetachedTerm::Iri(iri.into()),
                TermRef::Blank { label, scope } => DetachedTerm::Blank {
                    label: label.into(),
                    scope: scope.ordinal(),
                },
                _ => return Err(malformed_order()),
            });
        }
        drop(view);
        Ok(Self {
            pack,
            term_order,
            detached,
            documents: source
                .origins()
                .iter()
                .map(DocumentOccurrences::from)
                .collect(),
        })
    }

    /// Restore the native RDF tables and document occurrences in a fresh selection.
    ///
    /// # Errors
    /// Returns a diagnostic for invalid packed RDF, impossible dictionary order,
    /// invalid document evidence, or RDF that cannot be materialized.
    fn restore(self) -> Result<PreparedLogicSource, Diag> {
        let dataset = self.restore_dataset()?;
        let origins = self
            .documents
            .into_iter()
            .map(|document| document.bind(&dataset))
            .collect::<Result<_, _>>()?;
        PreparedLogicSource::from_restored(dataset, origins)
    }

    fn restore_dataset(&self) -> Result<Arc<RdfDataset>, Diag> {
        let view = open_pack(&self.pack)?;
        let term_count = view.dict().n_terms();
        let order_len = u32::try_from(self.term_order.len()).map_err(|_| malformed_order())?;
        if u64::from(order_len).saturating_sub(self.detached.len() as u64) > term_count {
            return Err(malformed_order());
        }
        let mut builder = RdfDatasetBuilder::new();
        {
            let mut detached = self.detached.iter();
            let mut resident = Resident;
            let mut memory = Memory::new(&mut resident);
            for (index, &packed) in self.term_order.iter().enumerate() {
                let native = match packed {
                    0 => match detached.next().ok_or_else(malformed_order)? {
                        DetachedTerm::Iri(iri) => builder.intern_iri_with_memory(iri, &mut memory),
                        DetachedTerm::Blank { label, scope } => {
                            builder.intern_blank_with_memory(label, BlankScope(*scope), &mut memory)
                        }
                    },
                    packed if packed <= term_count => match view.dict().resolve(packed) {
                        TermRef::Iri(iri) => builder.intern_iri_with_memory(iri, &mut memory),
                        TermRef::Blank { label, scope } => {
                            builder.intern_blank_with_memory(label, scope, &mut memory)
                        }
                        TermRef::Literal {
                            lexical,
                            datatype,
                            language,
                            direction,
                        } => {
                            let TermRef::Iri(datatype) = view.dict().resolve(datatype) else {
                                return Err(malformed_order());
                            };
                            builder.intern_literal_parts_with_memory(
                                lexical,
                                Some(datatype),
                                language,
                                direction,
                                &mut memory,
                            )
                        }
                        TermRef::Triple { .. } => builder
                            .intern_value_with_memory(&view.dict().term_value(packed), &mut memory),
                    },
                    _ => return Err(malformed_order()),
                }
                .map_err(|error| {
                    Diag::of_kind(Frontend::caused_by(
                        "restore an ordered RDF term".into(),
                        error,
                    ))
                })?;
                if native.index() != index {
                    return Err(malformed_order());
                }
            }
            if detached.next().is_some() {
                return Err(malformed_order());
            }
        }
        DatasetImporter::try_new(&mut builder, &view)
            .and_then(|mut importer| importer.try_append())
            .map_err(|error| {
                Diag::of_kind(Frontend::caused_by(
                    "restore the packed RDF tables".into(),
                    error,
                ))
            })?;
        drop(view);
        // Freeze sorts every RDF table and graph inventory by native IDs.
        let dataset = builder.freeze().map_err(|error| {
            Diag::of_kind(Frontend::caused_by(
                "freeze the ordered RDF dataset".into(),
                error,
            ))
        })?;
        if dataset.term_count() != self.term_order.len() {
            return Err(malformed_order());
        }
        Ok(dataset)
    }
}

fn open_pack(bytes: &[u8]) -> Result<PackView<'_>, Diag> {
    PackView::from_bytes(bytes).map_err(|error| {
        Diag::of_kind(Frontend::caused_by(
            "read the prepared source pack".into(),
            error,
        ))
    })
}

fn malformed_order() -> Diag {
    Diag::of_kind(Frontend::new(
        "invalid prepared source dictionary order".into(),
    ))
}

mod wire_bytes {
    use serde::{Deserializer, Serializer, de::Visitor};

    pub(super) fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bytes(bytes)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(decoder: D) -> Result<Vec<u8>, D::Error> {
        struct Bytes;

        impl Visitor<'_> for Bytes {
            type Value = Vec<u8>;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("an RDF pack byte string")
            }

            fn visit_bytes<E: serde::de::Error>(self, bytes: &[u8]) -> Result<Self::Value, E> {
                Ok(bytes.to_vec())
            }

            fn visit_byte_buf<E: serde::de::Error>(self, bytes: Vec<u8>) -> Result<Self::Value, E> {
                Ok(bytes)
            }
        }

        decoder.deserialize_byte_buf(Bytes)
    }
}

#[cfg(test)]
#[path = "ordered_source.tests.rs"]
mod tests;
