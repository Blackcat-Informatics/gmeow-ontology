// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Original compiler source and native lowering for the complete canon.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};

use gmeow_errors::DiagKind as _;
use gmeow_gts_profile::archive::{
    MAX_PREPARED_CANON_BYTES, PREPARED_CANON_BUNDLE_LIMITS, read_prepared_canon,
};
use gmeow_logic_compile::frontend::{
    CompiledTheory, CompilerSourceSnapshot, MAX_FORMULA_SOURCE_DEPTH, SourceSelection,
};
use gmeow_logic_compile::ir::TheorySelection;
use gmeow_logic_compile::source_inventory::{SourceInventory, TheorySelectionObservation};
use purrdf_hash::hex::Digest32;
use purrdf_lex::cbor::{Limits, StructuralItem};
use serde::{Deserialize, Serialize};

use crate::native_semantics::SourceAdmissionProfile;
use crate::program_analysis::{
    PreparedProgram, preparation_identity, selected_source_proof_profile,
};

use super::SelectedProgram;

#[path = "prepared_canon.request.rs"]
mod request;
pub use request::{CanonGoalResult, CanonGoalVerdict, CanonProofRequest};

/// The compiler-owned native proof artifact before projection augmentation.
pub const CHANNEL: &str = "pipeline/prepared-native-canon.cbor";

const VERSION: u32 = 2;
// An until-left edge can introduce five nested formula constructors, each
// encoded as an enum and a payload container. Reserve additional frames for
// the record envelope and the terminal terms.
const MAX_NESTING: usize = 10 * MAX_FORMULA_SOURCE_DEPTH + 64;
const DECODER_STACK_BYTES: usize = 16 * 1024 * 1024;
const SOURCE_OBLIGATIONS_DOMAIN: purrdf_hash::Domain =
    purrdf_hash::Domain::new(b"gmeow-prepared-canon-source-obligations-v1\0");

/// Portable identities for one lowering. These do not admit a source or a proof.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparedCanonBinding {
    /// Exact authored owner and formula lowering trace.
    pub compiler_trace: String,
    /// Ordered original source obligations, including their document membership.
    pub source_obligations: String,
    /// Source, program, import closure and execution masks of the resolution.
    pub selection: TheorySelectionObservation,
    /// Exact native reasoning kernel and substrate.
    pub native_contract: String,
}

type Denials = BTreeMap<String, String>;
type FormulaIndices = BTreeSet<usize>;
type AuthoredFormulas = BTreeMap<usize, BTreeSet<String>>;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record<'source, P, D, I, A> {
    version: u32,
    binding: PreparedCanonBinding,
    compiler: CompilerSourceSnapshot<'source>,
    lowering: P,
    // These are intentionally not part of the shared operator-rules codec.
    denial_owners: D,
    incomplete_formulas: I,
    authored_formulas: A,
}

/// The decoded lowering and its evidence, not an executable selected program.
#[derive(Debug)]
pub struct PreparedCanonProof {
    record: Record<'static, PreparedProgram, Denials, FormulaIndices, AuthoredFormulas>,
}

struct CanonLowering {
    binding: PreparedCanonBinding,
    prepared: PreparedProgram,
    authored: AuthoredFormulas,
}

impl CanonLowering {
    fn bind(self, inventory: &SourceInventory<'_>) -> gmeow_errors::Result<SelectedProgram> {
        let selection = inventory.resolve_theory_selection(&TheorySelection::complete_source())?;
        let profile = selected_source_proof_profile(inventory, &selection);
        if inventory.compiler_trace_digest() != self.binding.compiler_trace
            || selection.observation().identity != self.binding.selection.identity
            || obligations_digest(inventory).to_hex() != self.binding.source_obligations
            || self.prepared.identity
                != preparation_identity(inventory.theory().program(), &profile)?
        {
            return Err(super::reason_err(
                "prepared native canon does not bind its restored compiler source and selection"
                    .into(),
            ));
        }
        Ok(SelectedProgram {
            prepared: std::sync::Arc::new(self.prepared),
            selection,
            authored: self.authored,
        })
    }
}

/// Native canon whose containing bundle matches the caller's trusted identity.
#[derive(Debug)]
pub struct AuthenticatedPreparedCanon {
    proof: PreparedCanonProof,
    bundle: Digest32,
    payload: Digest32,
    payload_bytes: usize,
}

impl AuthenticatedPreparedCanon {
    /// Authenticate the bundle and open its required native proof representation.
    ///
    /// The expected digest comes from the caller's trusted bundle identity.
    ///
    /// # Errors
    /// Refuses a foreign bundle, invalid representation or incompatible native canon.
    pub fn open(bundle: &[u8], expected: Digest32) -> gmeow_errors::Result<Self> {
        if purrdf_hash::blake3::hash(bundle).as_bytes() != expected.as_bytes() {
            return Err(super::reason_err(
                "bundle does not match the trusted canon identity".into(),
            ));
        }
        Self::load(bundle, expected)
    }

    /// Open immutable canon bytes supplied by the trusted consumer build.
    ///
    /// # Errors
    /// Refuses invalid bundle framing, representation or native proof preparation.
    pub fn open_embedded(bundle: &'static [u8]) -> gmeow_errors::Result<Self> {
        Self::load(
            bundle,
            Digest32::new(*purrdf_hash::blake3::hash(bundle).as_bytes()),
        )
    }

    fn load(bundle: &[u8], bundle_digest: Digest32) -> gmeow_errors::Result<Self> {
        let bytes = read_prepared_canon(bundle, PREPARED_CANON_BUNDLE_LIMITS)?;
        let proof = PreparedCanonProof::decode(&bytes, MAX_PREPARED_CANON_BYTES)?;
        Ok(Self {
            proof,
            bundle: bundle_digest,
            payload: Digest32::new(*purrdf_hash::blake3::hash(&bytes).as_bytes()),
            payload_bytes: bytes.len(),
        })
    }

    /// Exact embedded-bundle and prepared-representation identities and byte count.
    #[must_use]
    pub fn identities(&self) -> (Digest32, Digest32, usize) {
        (self.bundle, self.payload, self.payload_bytes)
    }

    /// Producer-recorded native preparation binding.
    #[must_use]
    pub fn preparation(&self) -> &PreparedCanonProof {
        &self.proof
    }
}

impl PreparedCanonProof {
    /// Prepare the complete original native selection once and encode its lowering.
    /// This does not ingest facts or issue a source completion.
    ///
    /// # Errors
    /// Refuses a narrowed source inventory, unresolved imports, lowering failure,
    /// or an encoded artifact exceeding the selected byte budget.
    pub fn encode(
        inventory: &SourceInventory<'_>,
        max_bytes: usize,
    ) -> gmeow_errors::Result<Vec<u8>> {
        if *inventory.selection() != SourceSelection::all_classical_roots(inventory.theory()) {
            return Err(super::reason_err(
                "prepared native canon requires the complete original source inventory".into(),
            ));
        }
        let selection = inventory.resolve_theory_selection(&TheorySelection::complete_source())?;
        let profile = selected_source_proof_profile(inventory, &selection);
        let selected = super::prepare_selected_with_profile(inventory, &selection, profile)?;
        let prepared = selected.prepared.as_ref();
        let record = Record {
            version: VERSION,
            binding: PreparedCanonBinding {
                compiler_trace: inventory.compiler_trace_digest().to_owned(),
                source_obligations: obligations_digest(inventory).to_hex(),
                selection: selection.observation().clone(),
                native_contract: super::native_contract_hash(),
            },
            compiler: CompilerSourceSnapshot::capture(inventory.theory())?,
            lowering: prepared,
            denial_owners: &prepared.denial_owners,
            incomplete_formulas: &prepared.incomplete_formulas,
            authored_formulas: &selected.authored,
        };
        let mut output = BoundedOutput(Vec::new(), max_bytes);
        ciborium::ser::into_writer(&record, &mut output)
            .map_err(|cause| codec_error("encode prepared native canon", cause))?;
        // A text unit variant costs the typed decoder one frame even though it
        // opens no CBOR container. Leave that frame available.
        StructuralItem::parse(
            &output.0,
            Limits {
                max_depth: MAX_NESTING - 1,
            },
        )
        .map_err(|cause| codec_error("check prepared native canon nesting", cause))?;
        Ok(output.0)
    }

    /// Decode a bounded native artifact without granting execution authority.
    ///
    /// # Errors
    /// Refuses oversized, malformed, trailing, or incompatible data.
    pub fn decode(bytes: &[u8], max_bytes: usize) -> gmeow_errors::Result<Self> {
        if bytes.len() > max_bytes {
            return Err(super::reason_err(format!(
                "prepared native canon exceeds {max_bytes} bytes"
            )));
        }
        std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(DECODER_STACK_BYTES)
                .spawn_scoped(scope, || Self::decode_record(bytes))
                .map_err(|cause| codec_error("start prepared native canon decoder", cause))?
                .join()
                .map_err(|_| super::reason_err("prepared native canon decoder panicked".into()))?
        })
    }

    fn decode_record(bytes: &[u8]) -> gmeow_errors::Result<Self> {
        let mut remaining = bytes;
        let record: Record<'static, PreparedProgram, Denials, FormulaIndices, AuthoredFormulas> =
            ciborium::de::from_reader_with_recursion_limit(&mut remaining, MAX_NESTING)
                .map_err(|cause| codec_error("decode prepared native canon", cause))?;
        if !remaining.is_empty()
            || record.version != VERSION
            || record.binding.native_contract != super::native_contract_hash()
            || !record.binding.selection.includes_top_level
            || ![
                &record.binding.compiler_trace,
                &record.binding.source_obligations,
                &record.binding.selection.source_digest,
                &record.binding.selection.program_digest,
                &record.binding.selection.document_selection_digest,
                &record.binding.selection.effective_masks_digest,
            ]
            .into_iter()
            .all(|digest| Digest32::from_hex(digest).is_some())
            || !matches!(
                &record.lowering.admission.profile,
                SourceAdmissionProfile::SelectedSourceProofV2 {
                    theory, execution_identity, compiler_trace,
                } if *theory == TheorySelection::complete_source()
                    && theory == &record.binding.selection.request
                    && execution_identity == &record.binding.selection.identity
                    && compiler_trace == &record.binding.compiler_trace
            )
        {
            return Err(super::reason_err(
                "prepared native canon has trailing bytes or an incompatible schema, contract or selection".into(),
            ));
        }
        record.binding.selection.verify_identity()?;
        Ok(Self { record })
    }

    fn restore_compiler(self) -> gmeow_errors::Result<(CompiledTheory, CanonLowering)> {
        let Record {
            binding,
            compiler,
            mut lowering,
            denial_owners,
            incomplete_formulas,
            authored_formulas,
            ..
        } = self.record;
        let theory = compiler.restore()?;
        lowering.denial_owners = denial_owners;
        lowering.incomplete_formulas = incomplete_formulas;
        Ok((
            theory,
            CanonLowering {
                binding,
                prepared: lowering,
                authored: authored_formulas,
            },
        ))
    }

    /// Inspect the immutable lowering identities without authorizing a proof.
    #[must_use]
    pub fn binding(&self) -> &PreparedCanonBinding {
        &self.record.binding
    }

    /// Producer-recorded preparation key, not a new proof of source authority.
    #[must_use]
    pub fn preparation_identity(&self) -> Digest32 {
        Digest32::new(self.record.lowering.identity)
    }

    /// Named source owner for a denial retained in the payload.
    #[must_use]
    pub fn denial_owner(&self, rule: &str) -> Option<&str> {
        self.record.denial_owners.get(rule).map(String::as_str)
    }

    /// Original formula positions with incomplete lowering.
    #[must_use]
    pub fn incomplete_formulas(&self) -> &BTreeSet<usize> {
        &self.record.incomplete_formulas
    }
}

fn obligations_digest(inventory: &SourceInventory<'_>) -> Digest32 {
    let mut hash = purrdf_hash::blake3::Hasher::new();
    hash.update(SOURCE_OBLIGATIONS_DOMAIN.as_bytes());
    for obligation in inventory.obligations() {
        hash.update(obligation.identity().as_str().as_bytes());
    }
    Digest32::new(*hash.finalize().as_bytes())
}

struct BoundedOutput(Vec<u8>, usize);

impl Write for BoundedOutput {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let available = self.1 - self.0.len();
        if available < bytes.len() {
            return Err(io::Error::other(format!(
                "prepared native canon exceeds {} bytes",
                self.1
            )));
        }
        let end = self.0.len() + bytes.len();
        let capacity = self.0.capacity();
        if end > capacity {
            let target = capacity.saturating_mul(2).max(end).min(self.1);
            self.0
                .try_reserve_exact(target - self.0.len())
                .map_err(io::Error::other)?;
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn codec_error(
    operation: &str,
    cause: impl std::error::Error + Send + Sync + 'static,
) -> gmeow_errors::Diag {
    let kind = crate::error::Reason {
        detail: format!("{operation}: {cause}"),
    };
    gmeow_errors::Diag::new(kind.code(), kind.grade(), kind.to_string()).with_source(cause)
}

#[cfg(test)]
#[path = "prepared_canon.tests.rs"]
mod tests;
