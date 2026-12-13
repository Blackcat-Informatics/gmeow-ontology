// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Native bounded domains for resolved correspondence programs. A direction
//! selected by the caller always executes the independently resolved body.

use std::collections::BTreeMap;
use std::sync::Arc;

use gmeow_logic_compile::ir::{
    Correspondence, CorrespondenceLaw, DischargeCondition, DischargeVerdict, Formula, LegPath,
    MorphismClass, MorphismKind, ReasoningContract, RecoveryCaseIr, SemanticProfileId, Term,
};
use gmeow_logic_compile::projections::correspondence::CorrespondenceProgram;
use gmeow_logic_compile::projections::correspondence_gates::{
    CorrespondenceVerdicts, ExecutedCorrespondenceLaws, ExecutedLaw,
};
use purrdf::backend::DatasetHandle;
use purrdf::{RdfDataset, ViewLimits};
use purrdf_lex::json::{Object, Value, record::ToJson};
use serde::Serialize;

use super::atomic_lens::{AtomicLensState, AtomicPropertyLens, RDF_REIFIES};
use super::physical_plan::{program_digest, required_get, unique_correspondence};
use super::stable_digest::StableDigest;
use super::{
    ATOMIC_SEED_OBJECT, ATOMIC_SEED_SUBJECT, CarrierAtoms, DischargeOutcome, PreparedRecoveryLegs,
    RECOVERY_SEED_NS, SeedGraph, VIEW_PREDICATE, atomic_path, compare_graphs, comparison_marker,
    discharge_cases, exec_error, is_reserved_recovery_iri,
};

/// The RDF carriers for one acquisition, independent prior and successive edits.
/// Edits must use the same blank-node scope authority as the prior state.
#[derive(Debug)]
pub struct CellInputs {
    pub source: Arc<RdfDataset>,
    pub prior: Option<Arc<RdfDataset>>,
    pub first_edit: Option<Arc<RdfDataset>>,
    pub second_edit: Option<Arc<RdfDataset>>,
    /// Supplied witness to check against the residual selected by acquisition.
    pub complement: Option<Arc<RdfDataset>>,
}

/// A law observation, scoped to the exact program, execution context and inputs.
/// The program identity includes both leg bodies, caveats, endpoints and losses.
#[derive(Clone, Debug, Serialize)]
pub struct LawReceipt {
    pub correspondence: String,
    pub program_digest: String,
    pub engine_digest: String,
    pub contract_digest: String,
    pub standpoint: Option<String>,
    pub law: CorrespondenceLaw,
    pub condition: Option<DischargeCondition>,
    pub domain: String,
    pub carriers: BTreeMap<String, String>,
    pub outcome: DischargeOutcome,
}

/// Per-cell reports retain every separately executed law and countermodel.
#[derive(Debug)]
pub struct ProgramExecution {
    pub verdicts: CorrespondenceVerdicts,
    pub receipts: BTreeMap<String, Vec<LawReceipt>>,
}

::purrdf_lex::json_record!(impl ToJson for LawReceipt {
    "correspondence" => correspondence,
    "program_digest" => program_digest,
    "engine_digest" => engine_digest,
    "contract_digest" => contract_digest,
    "standpoint" => standpoint,
    "law" => law,
    "condition" => condition,
    "domain" => domain,
    "carriers" => carriers,
    "outcome" => outcome,
});

impl ToJson for ProgramExecution {
    fn to_json(&self) -> Value {
        Object::new()
            .with("verdicts", self.verdicts.to_json())
            .with("receipts", self.receipts.to_json())
            .into()
    }
}

/// Branch selected on the actual source. Prism pass-through has no editable
/// focus. An affine projection returns only the named common component.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub enum Acquisition {
    Isomorphism,
    Section,
    Lens,
    Lossy,
    PrismMatch,
    PrismPassThrough,
    AffineComponent,
    BridgeRead,
    RecoveryFormula,
    /// Forward acquisition from one admitted projection mapping. No update or
    /// recovery law follows from evaluating a CONSTRUCT.
    ProjectionBinding {
        mapping: String,
        profile: String,
        profile_program: String,
        binding: String,
        preservation: gmeow_logic_compile::ir::PreservationKind,
        lossy_drops: Vec<String>,
    },
}

/// Portable observations of one bounded operation, without authority to rewrite.
#[derive(Debug, Serialize)]
pub struct CellReport {
    pub correspondence: String,
    pub acquisition: Acquisition,
    pub program_digest: String,
    pub carriers: BTreeMap<String, String>,
    pub laws: Vec<LawReceipt>,
}

impl CellReport {
    /// Identify the source and view observed by an admitted projection binding.
    /// A forward observation supplies no lens-law receipts.
    ///
    /// # Errors
    /// Refuses an unresolved cell or a carrier that cannot be canonicalized.
    pub fn projection(
        program: &CorrespondenceProgram,
        binding: &gmeow_logic_compile::projections::profile_program::ProjectionBindingProgram,
        profile_program: &str,
        source: &RdfDataset,
        view: &RdfDataset,
    ) -> gmeow_errors::Result<Self> {
        let cell = unique_correspondence(program, &binding.correspondence)?;
        Ok(Self {
            correspondence: cell.iri.clone(),
            acquisition: Acquisition::ProjectionBinding {
                mapping: binding.source_mapping.clone(),
                profile: binding.profile.clone(),
                profile_program: profile_program.to_owned(),
                binding: binding.id.clone(),
                preservation: cell.preservation.unwrap_or(program.preservation),
                lossy_drops: binding.lossy_drops.clone(),
            },
            program_digest: program_digest(program),
            carriers: BTreeMap::from([
                ("source".into(), carrier_digest(source)?),
                ("view".into(), carrier_digest(view)?),
            ]),
            laws: Vec::new(),
        })
    }
}

/// Output datasets retain RDF 1.2 terms and graph catalogues in native form.
/// Refuted equalities remain visible in the report with the actual result.
#[derive(Debug)]
pub struct CellExecution {
    pub report: CellReport,
    pub view: DatasetHandle,
    pub complement: DatasetHandle,
    pub recovered: Option<DatasetHandle>,
    pub updated: Option<DatasetHandle>,
}

/// Include declaration-only graphs in the same canonical comparison as the
/// assertions. This keeps a graph name shared with an object in a single scope.
fn carrier_digest(dataset: &RdfDataset) -> gmeow_errors::Result<String> {
    let marker = comparison_marker(dataset, dataset)?;
    let atoms = CarrierAtoms::canonical(dataset, &marker)?;
    let mut digest = StableDigest::new("gmeow-correspondence-law-carrier-v1");
    for graph in atoms.graphs {
        digest.text("graph", &graph);
    }
    for (s, p, o, g) in atoms.assertions {
        digest.text("subject", &s);
        digest.text("predicate", &p);
        digest.text("object", &o);
        if let Some(graph) = g {
            digest.text("scope", &graph);
        }
    }
    Ok(digest.finish())
}

struct Scope<'a> {
    cell: &'a Correspondence,
    program: &'a str,
    contract: &'a ReasoningContract,
    engine: &'a str,
}

impl Scope<'_> {
    fn receipt(
        &self,
        law: CorrespondenceLaw,
        domain: &str,
        carriers: &BTreeMap<String, String>,
        outcome: DischargeOutcome,
    ) -> LawReceipt {
        LawReceipt {
            correspondence: self.cell.iri.clone(),
            program_digest: self.program.into(),
            engine_digest: self.engine.into(),
            contract_digest: self.contract.content_digest(),
            standpoint: self.cell.according_to.clone(),
            law,
            condition: ExecutedLaw::bounded(outcome.verdict).condition,
            domain: domain.into(),
            carriers: carriers.clone(),
            outcome,
        }
    }
}

fn put_body<'a>(
    program: &'a CorrespondenceProgram,
    cell: &Correspondence,
) -> gmeow_errors::Result<Option<&'a LegPath>> {
    let Some(name) = cell.put_leg.as_deref() else {
        return Ok(None);
    };
    let mut definitions = program.leg_programs.iter().filter(|leg| leg.iri == name);
    let leg = definitions
        .next()
        .ok_or_else(|| exec_error(format!("unresolved put <{name}>")))?;
    if definitions.next().is_some() {
        return Err(exec_error(format!("ambiguous put <{name}>")));
    }
    Ok(Some(&leg.body))
}

fn validate_inputs(inputs: &CellInputs) -> gmeow_errors::Result<()> {
    if inputs.second_edit.is_some() && inputs.first_edit.is_none() {
        return Err(exec_error("a second edit requires a first edit"));
    }
    if inputs.first_edit.is_some() && inputs.prior.is_none() {
        return Err(exec_error(
            "a selected edit requires an explicit prior source",
        ));
    }
    Ok(())
}

/// Execute a cell under the positive relational contract with exact RDF-set
/// comparison. Each selected update consumes its own prior and independent edit.
///
/// # Errors
/// Rejects missing or ambiguous programs, unsupported operations, invalid
/// witness substitutions, incompatible edits and native admission failures.
pub fn execute_cell(
    program: &CorrespondenceProgram,
    iri: &str,
    inputs: CellInputs,
) -> gmeow_errors::Result<CellExecution> {
    validate_inputs(&inputs)?;
    let cell = unique_correspondence(program, iri)?;
    let (_, get) = required_get(program, cell)?;
    let put = put_body(program, cell)?;
    let scope = Scope {
        cell,
        program: &program_digest(program),
        contract: &ReasoningContract::from_preset(SemanticProfileId::PositiveHorn),
        engine: &crate::runtime::EngineContract::current().descriptor_hash,
    };
    if !cell.recovery_cases.is_empty() {
        return execute_formula(&scope, get, put, inputs);
    }
    execute_atomic(&scope, get, put, inputs)
}

fn empty() -> gmeow_errors::Result<Arc<RdfDataset>> {
    purrdf::RdfDatasetBuilder::new()
        .freeze()
        .map_err(gmeow_errors::Diag::from)
}

fn report(
    scope: &Scope<'_>,
    inputs: &CellInputs,
    acquisition: Acquisition,
    view: &RdfDataset,
    complement: &RdfDataset,
) -> gmeow_errors::Result<CellReport> {
    let mut carriers = BTreeMap::new();
    for (role, dataset) in [
        ("source", Some(inputs.source.as_ref())),
        ("prior", inputs.prior.as_deref()),
        ("first-edit", inputs.first_edit.as_deref()),
        ("second-edit", inputs.second_edit.as_deref()),
        ("view", Some(view)),
        ("complement", Some(complement)),
    ] {
        if let Some(dataset) = dataset {
            carriers.insert(role.to_owned(), carrier_digest(dataset)?);
        }
    }
    Ok(CellReport {
        correspondence: scope.cell.iri.clone(),
        acquisition,
        program_digest: scope.program.into(),
        carriers,
        laws: Vec::new(),
    })
}

fn compare(
    case: &str,
    law: CorrespondenceLaw,
    actual: &RdfDataset,
    expected: &RdfDataset,
) -> gmeow_errors::Result<DischargeOutcome> {
    compare_graphs(
        &SeedGraph {
            label: case.into(),
            quads: Vec::new(),
        },
        law.as_str(),
        actual,
        expected,
    )
}

fn checked_complement(
    selected: Option<&Arc<RdfDataset>>,
    acquired: Arc<RdfDataset>,
) -> gmeow_errors::Result<Arc<RdfDataset>> {
    if let Some(selected) = selected {
        // A separately relabelled residual can break a blank identity shared
        // with the focus. Require equality in the acquired native identity space.
        if CarrierAtoms::read(selected) != CarrierAtoms::read(&acquired) {
            return Err(exec_error(
                "supplied complement differs from the acquired residual",
            ));
        }
        return Ok(Arc::clone(selected));
    }
    Ok(acquired)
}

fn execute_atomic(
    scope: &Scope<'_>,
    get: &LegPath,
    put: Option<&LegPath>,
    inputs: CellInputs,
) -> gmeow_errors::Result<CellExecution> {
    let cell = scope.cell;
    let focus = atomic_path(get).ok_or_else(|| {
        exec_error("a composite path requires an authored recovery transform or a relation plan")
    })?;
    let target = cell.target_endpoint.as_deref().unwrap_or(VIEW_PREDICATE);
    if is_reserved_recovery_iri(focus.predicate)
        || cell
            .target_endpoint
            .as_deref()
            .is_some_and(is_reserved_recovery_iri)
    {
        return Err(exec_error(
            "atomic predicate collides with an execution namespace",
        ));
    }
    let get = AtomicPropertyLens::new(
        focus.predicate,
        target,
        focus.inverse,
        ViewLimits::default(),
    )?;
    let acquired = get.acquire(Arc::clone(&inputs.source))?.get();
    let bridge = cell.morphism_kind == MorphismKind::CommitmentShiftingBridge
        || cell.morphism_class == MorphismClass::BridgeView;
    let acquisition = if bridge {
        Acquisition::BridgeRead
    } else {
        match cell.morphism_class {
            MorphismClass::Isomorphism => Acquisition::Isomorphism,
            MorphismClass::SectionRetraction => Acquisition::Section,
            MorphismClass::WellBehavedLens => Acquisition::Lens,
            MorphismClass::LossyLens => Acquisition::Lossy,
            MorphismClass::Prism if acquired.dataset().rdf_row_count() == 0 => {
                Acquisition::PrismPassThrough
            }
            MorphismClass::Prism => Acquisition::PrismMatch,
            MorphismClass::AffineCorrespondence => Acquisition::AffineComponent,
            MorphismClass::BridgeView => Acquisition::BridgeRead,
        }
    };
    let pass = acquisition == Acquisition::PrismPassThrough;
    let view = if pass {
        Arc::clone(&inputs.source)
    } else {
        Arc::clone(acquired.dataset())
    };
    let complement = checked_complement(inputs.complement.as_ref(), acquired.residual()?)?;
    let mut report = report(scope, &inputs, acquisition, &view, &complement)?;
    if bridge || pass || put.is_none() {
        if inputs.prior.is_some() || inputs.first_edit.is_some() || inputs.complement.is_some() {
            return Err(exec_error(
                "the selected read-only branch has no applicable put",
            ));
        }
        return Ok(CellExecution {
            report,
            view: view.into(),
            complement: complement.into(),
            recovered: None,
            updated: None,
        });
    }
    let put = put
        .ok_or_else(|| exec_error("missing atomic update leg"))?
        .invert();
    let output =
        atomic_path(&put).ok_or_else(|| exec_error("atomic get requires an atomic put"))?;
    if is_reserved_recovery_iri(output.predicate) {
        return Err(exec_error(
            "put predicate collides with an execution namespace",
        ));
    }
    let candidate = AtomicPropertyLens::new(
        output.predicate,
        target,
        output.inverse,
        ViewLimits::default(),
    )?;
    let apply = |prior: &Arc<RdfDataset>, edit: &Arc<RdfDataset>| {
        candidate
            .acquire(Arc::clone(prior))?
            .put_shared_scopes(Arc::clone(edit))?
            .carrier()
            .materialize()
            .map_err(gmeow_errors::Diag::from)
    };
    let project = |source: &Arc<RdfDataset>| -> gmeow_errors::Result<_> {
        Ok(Arc::clone(get.acquire(Arc::clone(source))?.get().dataset()))
    };
    let prior = inputs.prior.as_ref().unwrap_or(&inputs.source);
    let prior_view = if Arc::ptr_eq(prior, &inputs.source) {
        Arc::clone(&view)
    } else {
        project(prior)?
    };
    if cell.morphism_class == MorphismClass::Prism && prior_view.rdf_row_count() == 0 {
        return Err(exec_error(
            "prism update requires the matching prior variant",
        ));
    }
    let stable = apply(prior, &prior_view)?;
    let domain = if inputs.prior.is_some() {
        "prior"
    } else {
        "source"
    };
    let law = CorrespondenceLaw::GetPut;
    report.laws.push(scope.receipt(
        law,
        domain,
        &report.carriers,
        compare(domain, law, &stable, prior)?,
    ));
    if inputs.complement.is_some() && !cell.mnemomorphic {
        return Err(exec_error(
            "the correspondence does not select an augmented recovery carrier",
        ));
    }
    // Never acquire the original source in place of the initial recovery state.
    let initial = if cell.mnemomorphic {
        Arc::clone(&complement)
    } else {
        super::atomic_lens::graph_catalogue_dataset(&inputs.source)?
    };
    let recovered = apply(&initial, &view)?;
    report
        .carriers
        .insert("recovered".into(), carrier_digest(&recovered)?);
    let law = CorrespondenceLaw::SectionLaw;
    let domain = if cell.mnemomorphic {
        "empty-with-complement"
    } else {
        "empty"
    };
    report.laws.push(scope.receipt(
        law,
        domain,
        &report.carriers,
        compare(domain, law, &recovered, &inputs.source)?,
    ));
    let mut updated = None;
    if let Some(first) = inputs.first_edit.as_ref() {
        let intermediate = apply(prior, first)?;
        let actual = project(&intermediate)?;
        report
            .carriers
            .insert("first-update".into(), carrier_digest(&intermediate)?);
        let law = CorrespondenceLaw::PutGet;
        report.laws.push(scope.receipt(
            law,
            "first-edit",
            &report.carriers,
            compare("first-edit", law, &actual, first)?,
        ));
        if let Some(second) = inputs.second_edit.as_ref() {
            let successive = apply(&intermediate, second)?;
            let direct = apply(prior, second)?;
            report
                .carriers
                .insert("successive-update".into(), carrier_digest(&successive)?);
            report
                .carriers
                .insert("direct-update".into(), carrier_digest(&direct)?);
            let law = CorrespondenceLaw::PutPut;
            report.laws.push(scope.receipt(
                law,
                "successive-edits",
                &report.carriers,
                compare("successive-edits", law, &successive, &direct)?,
            ));
            updated = Some(successive);
        } else {
            updated = Some(intermediate);
        }
    }
    Ok(CellExecution {
        report,
        view: view.into(),
        complement: complement.into(),
        recovered: Some(recovered.into()),
        updated: updated.map(DatasetHandle::from),
    })
}

fn execute_formula(
    scope: &Scope<'_>,
    get: &LegPath,
    put: Option<&LegPath>,
    inputs: CellInputs,
) -> gmeow_errors::Result<CellExecution> {
    let [case] = scope.cell.recovery_cases.as_slice() else {
        return Err(exec_error(
            "a caller-supplied domain requires a single recovery transform",
        ));
    };
    if inputs.complement.is_some() {
        return Err(exec_error(
            "an in-band recovery transform has no external complement",
        ));
    }
    let put = put.ok_or_else(|| exec_error("recovery transform requires a resolved put"))?;
    let fixed = inputs
        .prior
        .as_ref()
        .map(|_| {
            FixedValueCase::resolve(scope.cell, case, get, put).ok_or_else(|| {
                exec_error("the recovery transform has no supported stateful edit program")
            })
        })
        .transpose()?;
    let legs = PreparedRecoveryLegs::new(get, put)?;
    let observation = legs.evaluate(case, Some(Arc::clone(&inputs.source)))?;
    let complement = empty()?;
    let mut report = report(
        scope,
        &inputs,
        Acquisition::RecoveryFormula,
        &observation.view,
        &complement,
    )?;
    report
        .carriers
        .insert("recovered".into(), carrier_digest(&observation.recovered)?);
    report.laws.push(scope.receipt(
        CorrespondenceLaw::SectionLaw,
        &case.iri,
        &report.carriers,
        observation.outcome,
    ));
    let updated = match fixed {
        Some(fixed) => fixed.execute_edits(scope, &inputs, &mut report)?,
        None => None,
    };
    Ok(CellExecution {
        report,
        view: observation.view,
        complement: complement.into(),
        recovered: Some(observation.recovered),
        updated,
    })
}

struct FixedValueCase<'a> {
    predicate: &'a str,
    source_object: &'a str,
    view_object: &'a str,
}

fn fixed_value_atom<'a>(formula: &'a Formula, subject: &str) -> Option<(&'a str, &'a str)> {
    let Formula::Atom {
        relation: Term::Iri(predicate),
        args,
    } = formula
    else {
        return None;
    };
    let [Term::Var(bound), Term::Iri(object)] = args.as_slice() else {
        return None;
    };
    (bound == subject).then_some((predicate, object))
}

impl<'a> FixedValueCase<'a> {
    fn resolve(
        cell: &Correspondence,
        case: &'a RecoveryCaseIr,
        get: &LegPath,
        put: &LegPath,
    ) -> Option<Self> {
        if cell.morphism_class != MorphismClass::Isomorphism
            || cell.morphism_kind != MorphismKind::InstitutionMorphism
        {
            return None;
        }
        let Formula::Forall { vars, body } = &case.transform else {
            return None;
        };
        let [subject] = vars.as_slice() else {
            return None;
        };
        let Formula::Implies(source, view) = body.as_ref() else {
            return None;
        };
        let (predicate, source_object) = fixed_value_atom(source, subject)?;
        let (view_predicate, view_object) = fixed_value_atom(view, subject)?;
        let get = atomic_path(get)?;
        let put = atomic_path(put)?;
        // The resolved relations witness the same source predicate in opposite
        // directions. The formula supplies the source and view values.
        (predicate != RDF_REIFIES
            && predicate == view_predicate
            && predicate == get.predicate
            && predicate == put.predicate
            && !get.inverse
            && put.inverse)
            .then_some(Self {
                predicate,
                source_object,
                view_object,
            })
    }

    fn execute_edits(
        &self,
        scope: &Scope<'_>,
        inputs: &CellInputs,
        report: &mut CellReport,
    ) -> gmeow_errors::Result<Option<DatasetHandle>> {
        let Some(prior) = inputs
            .prior
            .as_ref()
            .filter(|prior| prior.rdf_row_count() > 0)
        else {
            return Err(exec_error(
                "fixed-value edits require a nonempty prior source",
            ));
        };
        let lens = AtomicPropertyLens::fixed_value(
            self.predicate,
            self.source_object,
            self.view_object,
            ViewLimits::default(),
        )?;
        let materialize = |state: &AtomicLensState| {
            state
                .carrier()
                .materialize()
                .map_err(gmeow_errors::Diag::from)
        };
        let state = lens.acquire(Arc::clone(prior))?;
        let current = state.get();
        report.carriers.insert(
            "prior-complement".into(),
            carrier_digest(current.residual()?.as_ref())?,
        );
        report
            .carriers
            .insert("prior-view".into(), carrier_digest(current.dataset())?);
        let stable = materialize(&state.put_shared_scopes(Arc::clone(current.dataset()))?)?;
        let law = CorrespondenceLaw::GetPut;
        report.laws.push(scope.receipt(
            law,
            "prior",
            &report.carriers,
            compare("prior", law, &stable, prior)?,
        ));
        drop(stable);
        let Some(first) = inputs.first_edit.as_ref() else {
            return Ok(None);
        };
        let next = state.put_shared_scopes(Arc::clone(first))?;
        let updated = materialize(&next)?;
        let projected = lens.project(&updated)?;
        report
            .carriers
            .insert("first-update".into(), carrier_digest(&updated)?);
        let law = CorrespondenceLaw::PutGet;
        report.laws.push(scope.receipt(
            law,
            "first-edit",
            &report.carriers,
            compare("first-edit", law, &projected, first)?,
        ));
        drop(projected);
        let Some(second) = inputs.second_edit.as_ref() else {
            return Ok(Some(updated.into()));
        };
        drop(updated);
        let successive = materialize(&next.put_shared_scopes(Arc::clone(second))?)?;
        let direct = materialize(&state.put_shared_scopes(Arc::clone(second))?)?;
        report
            .carriers
            .insert("successive-update".into(), carrier_digest(&successive)?);
        report
            .carriers
            .insert("direct-update".into(), carrier_digest(&direct)?);
        let law = CorrespondenceLaw::PutPut;
        report.laws.push(scope.receipt(
            law,
            "successive-edits",
            &report.carriers,
            compare("successive-edits", law, &successive, &direct)?,
        ));
        Ok(Some(successive.into()))
    }

    fn bounded_receipts(
        &self,
        scope: &Scope<'_>,
        source: Arc<RdfDataset>,
        view: &RdfDataset,
    ) -> gmeow_errors::Result<Vec<LawReceipt>> {
        let prior_subject = format!("{RECOVERY_SEED_NS}fixed/prior");
        let prior = SeedGraph::from_iri_atoms(
            "fixed-prior",
            vec![
                (
                    prior_subject.clone(),
                    self.predicate.to_owned(),
                    self.source_object.to_owned(),
                ),
                (
                    prior_subject,
                    self.predicate.to_owned(),
                    format!("{RECOVERY_SEED_NS}fixed/unselected"),
                ),
            ],
        )
        .dataset()?;
        let edit = SeedGraph::from_iri_atoms(
            "fixed-edit",
            vec![(
                format!("{RECOVERY_SEED_NS}fixed/edited"),
                self.predicate.to_owned(),
                self.view_object.to_owned(),
            )],
        )
        .dataset()?;
        let inputs = CellInputs {
            source,
            prior: Some(prior),
            first_edit: Some(edit),
            second_edit: None,
            complement: None,
        };
        let mut report = report(
            scope,
            &inputs,
            Acquisition::RecoveryFormula,
            view,
            empty()?.as_ref(),
        )?;
        self.execute_edits(scope, &inputs, &mut report)?;
        Ok(report.laws)
    }
}

fn synthetic(
    scope: &Scope<'_>,
    get: &LegPath,
    put: &LegPath,
) -> gmeow_errors::Result<Vec<LawReceipt>> {
    let Some(path) = atomic_path(get) else {
        return Ok(Vec::new());
    };
    if atomic_path(put).is_none() {
        return Ok(Vec::new());
    }
    let predicate = scope
        .cell
        .target_endpoint
        .as_deref()
        .unwrap_or(VIEW_PREDICATE);
    let graph = |label: &str, property: &str, object: &str| {
        SeedGraph::from_iri_atoms(
            label,
            vec![(ATOMIC_SEED_SUBJECT.into(), property.into(), object.into())],
        )
        .dataset()
    };
    let inputs = CellInputs {
        source: graph("atomic-source", path.predicate, ATOMIC_SEED_OBJECT)?,
        prior: Some(graph(
            "atomic-prior",
            path.predicate,
            &format!("{RECOVERY_SEED_NS}atomic/prior"),
        )?),
        first_edit: Some(graph(
            "atomic-edit-1",
            predicate,
            &format!("{RECOVERY_SEED_NS}atomic/first"),
        )?),
        second_edit: Some(graph(
            "atomic-edit-2",
            predicate,
            &format!("{RECOVERY_SEED_NS}atomic/second"),
        )?),
        complement: None,
    };
    Ok(execute_atomic(scope, get, Some(put), inputs)?.report.laws)
}

fn formula_receipts(
    scope: &Scope<'_>,
    get: &LegPath,
    put: &LegPath,
) -> gmeow_errors::Result<Vec<LawReceipt>> {
    let legs = PreparedRecoveryLegs::new(get, put)?;
    let mut cases: Vec<_> = scope.cell.recovery_cases.iter().collect();
    cases.sort_by(|left, right| left.iri.cmp(&right.iri));
    let fixed = if let [case] = cases.as_slice() {
        FixedValueCase::resolve(scope.cell, case, get, put)
    } else {
        None
    };
    let mut receipts = Vec::new();
    let mut checked_inputs = None;
    let outcome = discharge_cases(cases.into_iter().map(|case| {
        let result = legs.evaluate(case, None).and_then(|observation| {
            let carriers = BTreeMap::from([
                ("source".into(), carrier_digest(&observation.source)?),
                ("augmented-view".into(), carrier_digest(&observation.view)?),
                ("recovered".into(), carrier_digest(&observation.recovered)?),
            ]);
            receipts.push(scope.receipt(
                CorrespondenceLaw::SectionLaw,
                &case.iri,
                &carriers,
                observation.outcome.clone(),
            ));
            if fixed.is_some()
                && observation.outcome.verdict == DischargeVerdict::ObligationDischarged
            {
                checked_inputs = Some((observation.source, observation.view));
            }
            Ok(observation.outcome)
        });
        (case.iri.clone(), result)
    }))?;
    if !outcome.prior_failures.is_empty()
        && let Some(last) = receipts.last_mut()
    {
        last.outcome = outcome;
    }
    if let (Some(fixed), Some((source, view))) = (fixed, checked_inputs) {
        receipts.extend(fixed.bounded_receipts(scope, source, &view)?);
    }
    Ok(receipts)
}

fn summaries(receipts: &[LawReceipt]) -> ExecutedCorrespondenceLaws {
    let law = |law| {
        let mut verdict = None;
        for receipt in receipts.iter().filter(|receipt| receipt.law == law) {
            let observed = receipt.outcome.verdict;
            if observed == DischargeVerdict::ObligationViolated {
                return ExecutedLaw::bounded(observed);
            }
            if verdict.is_none() || observed == DischargeVerdict::ObligationUnknown {
                verdict = Some(observed);
            }
        }
        ExecutedLaw::bounded(verdict.unwrap_or(DischargeVerdict::ObligationUnknown))
    };
    ExecutedCorrespondenceLaws {
        get_put: law(CorrespondenceLaw::GetPut),
        put_get: law(CorrespondenceLaw::PutGet),
        put_put: law(CorrespondenceLaw::PutPut),
        section: law(CorrespondenceLaw::SectionLaw),
    }
}

/// Execute all authored recovery transforms and independently prepared atomic
/// domains. Missing unselected laws remain unknown. The result records only
/// bounded executions and cannot authorize optimizer rewriting.
///
/// # Errors
/// Returns diagnostics for ambiguous definitions, missing required legs or
/// native execution failures. No partial verdict map is published on refusal.
pub fn program_execution(
    program: &CorrespondenceProgram,
) -> gmeow_errors::Result<ProgramExecution> {
    let digest = program_digest(program);
    let engine = crate::runtime::EngineContract::current();
    let contract = ReasoningContract::from_preset(SemanticProfileId::PositiveHorn);
    let mut legs = BTreeMap::new();
    for leg in &program.leg_programs {
        if legs.insert(leg.iri.as_str(), &leg.body).is_some() {
            return Err(exec_error(format!("duplicate leg identity <{}>", leg.iri)));
        }
    }
    let mut execution = ProgramExecution {
        verdicts: BTreeMap::new(),
        receipts: BTreeMap::new(),
    };
    for cell in &program.correspondences {
        let scope = Scope {
            cell,
            program: &digest,
            contract: &contract,
            engine: &engine.descriptor_hash,
        };
        let resolve = |iri: &str| legs.get(iri).copied();
        let get = cell.get_leg.as_deref().and_then(resolve);
        let put = cell.put_leg.as_deref().and_then(resolve);
        let receipts = match (cell.recovery_cases.is_empty(), get, put) {
            (false, Some(get), Some(put)) => formula_receipts(&scope, get, put)?,
            (false, _, _) => {
                return Err(
                    exec_error("recovery evidence has no executable resolved leg pair")
                        .with_focus(cell.iri.clone()),
                );
            }
            (true, Some(get), Some(put))
                if cell.morphism_kind == MorphismKind::InstitutionMorphism
                    && cell.morphism_class != MorphismClass::BridgeView =>
            {
                synthetic(&scope, get, put)?
            }
            _ => Vec::new(),
        };
        if execution
            .verdicts
            .insert(cell.iri.clone(), summaries(&receipts))
            .is_some()
        {
            return Err(exec_error(format!(
                "duplicate correspondence identity <{}>",
                cell.iri
            )));
        }
        execution.receipts.insert(cell.iri.clone(), receipts);
    }
    Ok(execution)
}
