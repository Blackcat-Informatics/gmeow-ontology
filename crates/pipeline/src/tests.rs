// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Unit tests. P1: DAG validation (cycle / completeness / sink), registry
//! binding agreement (capabilities / consumes / resources), the dogfooded-DAG
//! Turtle round-trip. P2: the self-verifying cache, provenance stamping, and
//! scheduler determinism.

/// The unit tests run on the producer allocator so the memory records and the purge they
/// exercise read the allocator that serves them.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[global_allocator]
static TEST_ALLOCATOR: crate::allocator_observation::ProducerAllocator =
    crate::allocator_observation::ProducerAllocator;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::cache::{
    PipelineCache, RawInputDigest, ReceiptOutputSelection, StageInputDigest, StageKeyContext,
    stage_key,
};
use crate::loader::{PipelineSpec, StageSpec, bind};
use crate::node::{
    CachePolicy, ENGINE_RESOURCE, OutputFamily, SINK_CAPABILITY, SOURCE_ORIGIN, Stage, StageInput,
    StageOutput, StageProduct, StageStability,
};
use crate::provenance::register_stage_unit;
use crate::registry::StageRegistry;
use crate::scheduler::{RunContext, dependency_closure, run, run_targets};
use gmeow_cli_core::Reporter;
use gmeow_errors::Report;

/// The resources / capabilities a stage with id `id` declares, mirroring the real
/// stage impls so bind's agreement holds in fixtures: `r` (the reasoner) requires the
/// exclusive engine resource, `source` holds [`SOURCE_ORIGIN`], `sink` holds
/// [`SINK_CAPABILITY`], everything else declares neither.
fn resources_for(id: &str) -> Vec<String> {
    if id == "r" {
        vec![ENGINE_RESOURCE.to_string()]
    } else {
        Vec::new()
    }
}

fn capabilities_for(id: &str) -> Vec<String> {
    match id {
        "source" => vec![SOURCE_ORIGIN.to_string()],
        "sink" => vec![SINK_CAPABILITY.to_string()],
        _ => Vec::new(),
    }
}

fn spec(id: &str, consumes: &[&str]) -> StageSpec {
    StageSpec {
        id: id.to_string(),
        capabilities: capabilities_for(id),
        impl_key: format!("impl:{id}"),
        consumes: consumes.iter().map(|s| s.to_string()).collect(),
        resources: resources_for(id),
        memory_budget_bytes: None,
        stability: StageStability::StablePrefix,
        cache_disposition: CachePolicy::Persistent,
        output_family: OutputFamily::Generated,
        dataflow_entities: Vec::new(),
        // These synthetic stages fold only the identity of what they consume.
        reads: consumes
            .iter()
            .map(|producer| {
                (
                    (*producer).to_string(),
                    std::iter::once(crate::reads::Read::Identity).collect(),
                )
            })
            .collect(),
        formats: Vec::new(),
        attaches_graphs: Vec::new(),
        attaches_blob_reps: Vec::new(),
        produces_committed_outputs: Vec::new(),
    }
}

/// A diamond: source → (a, b) → sink.
fn diamond() -> PipelineSpec {
    PipelineSpec {
        id: "pipeline-build".to_string(),
        stages: vec![
            spec("source", &[]),
            spec("a", &["source"]),
            spec("b", &["source"]),
            spec("sink", &["a", "b"]),
        ],
    }
}

#[test]
fn valid_diamond_levels_producers_first() {
    let g = diamond().validate().expect("diamond is valid");
    assert_eq!(g.levels[0], vec!["source"]);
    assert_eq!(g.levels[1], vec!["a", "b"]); // sorted within level
    assert_eq!(g.levels[2], vec!["sink"]);
    assert_eq!(g.len(), 4);
}

#[test]
fn cycle_is_rejected() {
    let mut s = diamond();
    // Make `source` consume `sink`: source → a/b → sink → source.
    s.stages[0].consumes = vec!["sink".to_string()];
    match s.validate() {
        Ok(_) => panic!("expected cycle rejection"),
        Err(d) => {
            assert_eq!(d.code(), crate::error::InvalidDag::register(), "{d}");
            assert!(d.to_string().contains("cycle"), "{d}");
        }
    }
}

#[test]
fn dangling_dependency_is_rejected() {
    let mut s = diamond();
    s.stages[1].consumes = vec!["ghost".to_string()];
    s.stages[1].reads.clear();
    match s.validate() {
        Ok(_) => panic!("expected dangling-dependency rejection"),
        Err(d) => {
            assert_eq!(d.code(), crate::error::InvalidDag::register(), "{d}");
            assert!(d.to_string().contains("ghost"), "{d}");
        }
    }
}

#[test]
fn unknown_consumes_edge_errors_instead_of_panicking() {
    // A `consumes` map whose CONSUMER KEY is not a declared node would once have
    // panicked at `index[stage]` in the public `StageGraph::build`. It must now
    // return an InvalidDag error.
    use crate::graph::StageGraph;
    use std::collections::{BTreeMap, BTreeSet};

    let nodes: BTreeSet<String> = ["source".to_string(), "sink".to_string()]
        .into_iter()
        .collect();
    let mut consumes: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    // `ghost` is not a node, yet it declares a dependency (a malformed adjacency).
    consumes.insert(
        "ghost".to_string(),
        ["source".to_string()].into_iter().collect(),
    );
    match StageGraph::build(&nodes, &consumes) {
        Ok(_) => panic!("expected InvalidDag for an unknown consumer key"),
        Err(d) => {
            assert_eq!(d.code(), crate::error::InvalidDag::register(), "{d}");
            assert!(d.to_string().contains("ghost"), "{d}");
        }
    }
}

#[test]
fn missing_sink_is_rejected() {
    let mut s = diamond();
    s.stages[3].capabilities.clear(); // strip SINK_CAPABILITY from the only sink
    match s.validate() {
        Ok(_) => panic!("expected missing-sink rejection"),
        Err(d) => {
            assert_eq!(d.code(), crate::error::InvalidDag::register(), "{d}");
            assert!(d.to_string().contains("no Sink"), "{d}");
        }
    }
}

#[test]
fn multiple_sinks_are_rejected() {
    let mut s = diamond();
    // Give `a` SINK_CAPABILITY too: now `a` and `sink` are both sinks.
    s.stages[1].capabilities = vec![SINK_CAPABILITY.to_string()];
    match s.validate() {
        Ok(_) => panic!("expected multiple-sink rejection"),
        Err(d) => {
            assert_eq!(d.code(), crate::error::InvalidDag::register(), "{d}");
            assert!(d.to_string().contains("Sink stages"), "{d}");
        }
    }
}

#[test]
fn typed_dataflow_from_non_consumed_producer_is_rejected() {
    // `a` consumes only `source`; a typed-dataflow narrowing from `b` (a real stage
    // it does NOT consume) would key `a`'s cache on a graph the scheduler never feeds
    // it — the validator HARD-fails (no-optionality).
    let mut s = diamond();
    let a = s.stages.iter_mut().find(|st| st.id == "a").unwrap();
    a.dataflow_entities = vec![("b".to_string(), vec!["https://example.org/g".to_string()])];
    match s.validate() {
        Ok(_) => panic!("expected typed-dataflow rejection"),
        Err(d) => {
            assert_eq!(d.code(), crate::error::InvalidDag::register(), "{d}");
            assert!(
                d.to_string().contains("does not gmeow:dataflowConsumes"),
                "{d}"
            );
        }
    }
}

// ── Binding agreement ────────────────────────────────────────────────────────

struct FakeStage {
    id: String,
    capabilities: Vec<String>,
    consumes: Vec<String>,
    carrier_consumes: Option<Vec<String>>,
    resources: Vec<String>,
    memory_budget_bytes: Option<u64>,
}

impl Stage for FakeStage {
    fn id(&self) -> &str {
        &self.id
    }
    fn output_family(&self) -> crate::node::OutputFamily {
        crate::node::OutputFamily::Generated
    }
    fn consumes(&self) -> &[String] {
        &self.consumes
    }
    fn carrier_consumes(&self) -> &[String] {
        self.carrier_consumes.as_deref().unwrap_or(&self.consumes)
    }
    fn capabilities(&self) -> &[String] {
        &self.capabilities
    }
    fn resources(&self) -> &[String] {
        &self.resources
    }
    fn memory_budget_bytes(&self) -> Option<u64> {
        self.memory_budget_bytes
    }
    fn impl_version(&self) -> &str {
        "v1"
    }
    fn run(&self, _input: StageInput<'_>) -> Result<StageOutput, gmeow_errors::Diag> {
        Ok(StageOutput::new(StageProduct::new(
            self.id.clone(),
            "deadbeef",
        )))
    }
}

fn fake(id: &str, consumes: &[&str]) -> Arc<dyn Stage> {
    fake_with_budget(id, consumes, None)
}

fn fake_with_budget(id: &str, consumes: &[&str], budget: Option<u64>) -> Arc<dyn Stage> {
    Arc::new(FakeStage {
        id: id.to_string(),
        capabilities: capabilities_for(id),
        consumes: consumes.iter().map(|s| s.to_string()).collect(),
        carrier_consumes: None,
        resources: resources_for(id),
        memory_budget_bytes: budget,
    })
}

fn registry_for(spec: &PipelineSpec, stages: Vec<Arc<dyn Stage>>) -> StageRegistry {
    let mut r = StageRegistry::new();
    for (s, st) in spec.stages.iter().zip(stages) {
        r.register(s.impl_key.clone(), st);
    }
    r
}

#[test]
fn bind_succeeds_when_rust_agrees() {
    let s = diamond();
    let g = s.validate().unwrap();
    let reg = registry_for(
        &s,
        vec![
            fake("source", &[]),
            fake("a", &["source"]),
            fake("b", &["source"]),
            fake("sink", &["a", "b"]),
        ],
    );
    let bound = bind(&s, &g, &reg).expect("binds");
    // Bound in topological order.
    assert_eq!(bound.first().unwrap().id(), "source");
    assert_eq!(bound.last().unwrap().id(), "sink");
}

/// An explicit zero estimate is not the same declaration as an absent memory axis.
#[test]
fn bind_refuses_an_authored_memory_budget_missing_from_rust() {
    let mut pipeline = diamond();
    pipeline
        .stages
        .iter_mut()
        .find(|stage| stage.id == "a")
        .expect("diamond declares stage a")
        .memory_budget_bytes = Some(0);
    let graph = pipeline.validate().expect("diamond graph");
    let registry = registry_for(
        &pipeline,
        vec![
            fake("source", &[]),
            fake("a", &["source"]),
            fake("b", &["source"]),
            fake("sink", &["a", "b"]),
        ],
    );
    let Err(refusal) = bind(&pipeline, &graph, &registry) else {
        panic!("an absent executable declaration must not admit an authored budget");
    };
    assert!(
        refusal
            .message()
            .contains("gmeow:budgetMaxMemoryBytes Some(0)")
    );
}

/// An authored memory budget must equal the Rust twin's declared budget. Equal values bind;
/// a differing value is refused at bind time, so the scheduler never runs on a budget the
/// RDF model did not declare.
#[test]
fn bind_requires_the_authored_memory_budget_to_equal_the_rust_twin() {
    let mut pipeline = diamond();
    pipeline
        .stages
        .iter_mut()
        .find(|stage| stage.id == "a")
        .expect("diamond declares stage a")
        .memory_budget_bytes = Some(8);
    let graph = pipeline.validate().expect("diamond graph");

    let agreeing = registry_for(
        &pipeline,
        vec![
            fake("source", &[]),
            fake_with_budget("a", &["source"], Some(8)),
            fake("b", &["source"]),
            fake("sink", &["a", "b"]),
        ],
    );
    bind(&pipeline, &graph, &agreeing).expect("equal budgets bind");

    let disagreeing = registry_for(
        &pipeline,
        vec![
            fake("source", &[]),
            fake_with_budget("a", &["source"], Some(9)),
            fake("b", &["source"]),
            fake("sink", &["a", "b"]),
        ],
    );
    let Err(refusal) = bind(&pipeline, &graph, &disagreeing) else {
        panic!("a Rust twin budget that differs from the RDF budget must be refused");
    };
    assert!(
        refusal.message().contains(
            "budgetMaxMemoryBytes Some(8) disagrees with the Rust executable twin Some(9)"
        ),
        "{}",
        refusal.message()
    );
}

#[test]
fn bind_rejects_consumes_disagreement() {
    let s = diamond();
    let g = s.validate().unwrap();
    // `a`'s Rust impl forgets it consumes `source`.
    let reg = registry_for(
        &s,
        vec![
            fake("source", &[]),
            fake("a", &[]),
            fake("b", &["source"]),
            fake("sink", &["a", "b"]),
        ],
    );
    match bind(&s, &g, &reg).map(|v| v.len()) {
        Ok(_) => panic!("expected consumes mismatch"),
        Err(d) => {
            let k = d
                .downcast_ref::<crate::error::ConsumesMismatch>()
                .unwrap_or_else(|| panic!("expected consumes mismatch, got {d}"));
            assert_eq!(k.stage, "a");
        }
    }
}

/// A stage is bound only to the implementation that carries its id. Two implementations
/// whose declarations are otherwise equal (`a` and `b` both consume only `source`) would
/// each run the other's body under the other's id if the swap were accepted; this protects
/// the check that refuses it.
#[test]
fn bind_rejects_swapped_implementations() {
    let s = diamond();
    let g = s.validate().unwrap();
    let reg = registry_for(
        &s,
        vec![
            fake("source", &[]),
            fake("b", &["source"]),
            fake("a", &["source"]),
            fake("sink", &["a", "b"]),
        ],
    );
    let diag = bind(&s, &g, &reg)
        .map(|bound| bound.len())
        .expect_err("swapped implementations are refused");
    assert!(diag.is::<crate::error::InvalidDeclaration>(), "{diag}");
    let text = diag.to_string();
    assert!(
        text.contains(
            "stage a: gmeow:stageImpl \"impl:a\" names an implementation whose own id is \"b\""
        ),
        "{text}"
    );
}

#[test]
fn bind_rejects_resource_disagreement() {
    // A Reason spec declares the engine resource, but its Rust impl forgets it —
    // bind HARD-fails, because a divergence would break the scheduler's
    // serialization (single source of truth).
    let s = PipelineSpec {
        id: "p".to_string(),
        stages: vec![
            spec("source", &[]),
            spec("r", &["source"]),
            spec("sink", &["r"]),
        ],
    };
    let g = s.validate().unwrap();
    let mut reg = StageRegistry::new();
    reg.register("impl:source".to_string(), fake("source", &[]));
    // The reason impl declares NO resources, disagreeing with the spec.
    reg.register(
        "impl:r".to_string(),
        Arc::new(FakeStage {
            id: "r".to_string(),
            capabilities: Vec::new(),
            consumes: vec!["source".to_string()],
            carrier_consumes: None,
            resources: Vec::new(),
            memory_budget_bytes: None,
        }) as Arc<dyn Stage>,
    );
    reg.register("impl:sink".to_string(), fake("sink", &["r"]));
    match bind(&s, &g, &reg).map(|v| v.len()) {
        Ok(_) => panic!("expected resource mismatch"),
        Err(d) => {
            let k = d
                .downcast_ref::<crate::error::ResourceMismatch>()
                .unwrap_or_else(|| panic!("expected resource mismatch, got {d}"));
            assert_eq!(k.stage, "r");
            assert_eq!(k.rdf, vec![ENGINE_RESOURCE.to_string()]);
            assert!(k.rust.is_empty());
        }
    }
}

/// A read set names a producer the stage consumes: one on any other stage could never
/// be served, so the description is refused before binding.
#[test]
fn a_read_set_on_a_stage_that_is_not_consumed_is_refused() {
    let mut s = diamond();
    let a = s.stages.iter_mut().find(|stage| stage.id == "a").unwrap();
    a.reads.insert(
        "b".to_string(),
        std::iter::once(crate::reads::Read::Dataset).collect(),
    );
    let diag = s
        .validate()
        .expect_err("a read set on a non-dependency is refused");
    assert!(diag.is::<crate::error::InvalidDag>(), "{diag}");
    assert!(
        diag.to_string()
            .contains("stage a declares reads of b but does not gmeow:dataflowConsumes it"),
        "{diag}"
    );
}

/// A stage that reads a typed handle of `source` which its dataflow edge does not declare.
struct UndeclaredHandleReader {
    id: String,
    consumes: Vec<String>,
}

impl Stage for UndeclaredHandleReader {
    fn id(&self) -> &str {
        &self.id
    }
    fn output_family(&self) -> crate::node::OutputFamily {
        crate::node::OutputFamily::Generated
    }
    fn consumes(&self) -> &[String] {
        &self.consumes
    }
    fn impl_version(&self) -> &str {
        "v1"
    }
    fn run(&self, input: StageInput<'_>) -> Result<StageOutput, gmeow_errors::Diag> {
        let _ = input.upstream["source"].handle("https://example.org/undeclared");
        Ok(StageOutput::new(StageProduct::new(
            self.id.clone(),
            "deadbeef",
        )))
    }
}

/// A stage that reads what its dataflow edge does not declare fails the run, and the
/// run goes on first so that one pass names every such stage, not only the first.
#[test]
fn a_run_names_every_stage_whose_reads_differ_from_its_declared_dataflow() {
    let s = diamond();
    let g = s.validate().unwrap();
    let reader = |id: &str| {
        Arc::new(UndeclaredHandleReader {
            id: id.to_string(),
            consumes: vec!["source".to_string()],
        }) as Arc<dyn Stage>
    };
    let reg = registry_for(
        &s,
        vec![
            fake("source", &[]),
            reader("a"),
            reader("b"),
            fake("sink", &["a", "b"]),
        ],
    );
    let bound = bind(&s, &g, &reg).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut ctx = RunContext::open_uncached(dir.path(), 2);
    let error = run(&g, &bound, &mut ctx)
        .map(|result| result.products.len())
        .expect_err("undeclared reads fail the run");
    let text = error.to_string();
    assert!(
        text.contains("2 stage(s) read differently from their declared dataflow"),
        "{text}"
    );
    for stage in ["a:", "b:"] {
        assert!(text.contains(stage), "{text}");
    }
    assert!(text.contains("https://example.org/undeclared"), "{text}");
}

/// How a stage that consumes `source` through an identity-only edge misbehaves.
#[derive(Clone, Copy)]
enum Misbehaviour {
    /// Reads the dataset of a product the scheduler has already released.
    DatasetRead,
    /// Reads a typed handle of the released product, then fails with its own message.
    HandleReadThenFail,
    /// Panics in the body.
    Panic,
}

struct MisbehavingStage {
    id: String,
    consumes: Vec<String>,
    resources: Vec<String>,
    how: Misbehaviour,
}

impl Stage for MisbehavingStage {
    fn id(&self) -> &str {
        &self.id
    }
    fn output_family(&self) -> crate::node::OutputFamily {
        crate::node::OutputFamily::Generated
    }
    fn consumes(&self) -> &[String] {
        &self.consumes
    }
    fn resources(&self) -> &[String] {
        &self.resources
    }
    fn impl_version(&self) -> &str {
        "v1"
    }
    fn run(&self, input: StageInput<'_>) -> Result<StageOutput, gmeow_errors::Diag> {
        match self.how {
            Misbehaviour::DatasetRead => {
                let _ = input.upstream["source"].dataset();
            }
            Misbehaviour::HandleReadThenFail => {
                let _ = input.upstream["source"].handle("https://example.org/undeclared");
                return Err(gmeow_errors::Diag::of_kind(crate::error::StageFailed {
                    cause: None,
                    stage: self.id.clone(),
                    message: "its own message: the product carries no such handle".to_string(),
                }));
            }
            Misbehaviour::Panic => panic!("deliberate stage panic"),
        }
        Ok(StageOutput::new(StageProduct::new(
            self.id.clone(),
            "deadbeef",
        )))
    }
}

fn run_diamond_with_a(a: Arc<dyn Stage>) -> Result<usize, gmeow_errors::Diag> {
    let mut s = diamond();
    let replacement = s
        .stages
        .iter_mut()
        .find(|stage| stage.id == "a")
        .expect("the diamond contains stage a");
    replacement.resources = a.resources().to_vec();
    let g = s.validate().unwrap();
    let reg = registry_for(
        &s,
        vec![
            fake("source", &[]),
            a,
            fake("b", &["source"]),
            fake("sink", &["a", "b"]),
        ],
    );
    let bound = bind(&s, &g, &reg).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut ctx = RunContext::open_uncached(dir.path(), 2);
    run(&g, &bound, &mut ctx).map(|result| result.products.len())
}

/// Run the diamond with `a` misbehaving as `how`, and return the error the run ends with.
fn run_diamond_with_misbehaving_a(how: Misbehaviour) -> String {
    run_diamond_with_a(Arc::new(MisbehavingStage {
        id: "a".to_owned(),
        consumes: vec!["source".to_owned()],
        resources: Vec::new(),
        how,
    }))
    .expect_err("the misbehaving stage fails the run")
    .to_string()
}

/// An undeclared dataset read of a released producer is reported as a read difference
/// naming the stage, the producer and the declaration to add. The release asserts before
/// the read returns, so the run must still fail, but with the report and not a lost panic.
#[test]
fn an_undeclared_dataset_read_of_a_released_product_is_reported() {
    let text = run_diamond_with_misbehaving_a(Misbehaviour::DatasetRead);
    assert!(
        text.contains("1 stage(s) read differently from their declared dataflow"),
        "{text}"
    );
    assert!(
        text.contains(
            "a read the dataset of source but its dataflow edge does not declare it; \
             declare `gmeow:flowReadsLane gmeow:laneDataset`"
        ),
        "{text}"
    );
}

/// A handle read of a released product returns nothing and the stage then fails with its
/// own message; the undeclared read is reported beside that message, never lost with it.
#[test]
fn a_failing_stage_still_reports_its_undeclared_reads() {
    let text = run_diamond_with_misbehaving_a(Misbehaviour::HandleReadThenFail);
    assert!(
        text.contains("https://example.org/undeclared"),
        "the read difference is missing: {text}"
    );
    assert!(
        text.contains("its own message: the product carries no such handle"),
        "the stage's own failure is missing: {text}"
    );
}

/// A panicking stage fails its run and releases its process-wide permit for the next run.
#[test]
fn a_panicking_stage_fails_the_run_and_releases_its_resource() {
    let resources = vec!["https://example.test/panic-recovery".to_owned()];
    let text = run_diamond_with_a(Arc::new(MisbehavingStage {
        id: "a".to_owned(),
        consumes: vec!["source".to_owned()],
        resources: resources.clone(),
        how: Misbehaviour::Panic,
    }))
    .expect_err("the panicking stage fails the run")
    .to_string();
    assert!(
        text.contains("stage body panicked: deliberate stage panic"),
        "{text}"
    );
    run_diamond_with_a(Arc::new(FakeStage {
        id: "a".to_owned(),
        capabilities: capabilities_for("a"),
        consumes: vec!["source".to_owned()],
        carrier_consumes: None,
        resources,
        memory_budget_bytes: None,
    }))
    .expect("the next run can acquire the failed stage's permit");
}

#[test]
fn live_product_and_authenticated_receipt_build_the_same_action_context() {
    let dir = tempfile::tempdir().unwrap();
    let consumer = fake("a", &["source"]);
    let product = StageProduct::new("source", "source-product-digest");
    let product_upstream =
        std::collections::BTreeMap::from([("source".to_string(), product.clone())]);
    let receipt = PipelineCache::receipt_only(
        &StageKeyContext::new("source", "source-v1", Vec::new(), Vec::new()),
        StageStability::StablePrefix.iri(),
        CachePolicy::Persistent.iri(),
        &ReceiptOutputSelection::default(),
        &product,
    )
    .expect("source receipt");
    let receipt_upstream = std::collections::BTreeMap::from([("source".to_string(), receipt)]);

    let live =
        crate::scheduler::action_key_context(consumer.as_ref(), dir.path(), &product_upstream)
            .expect("live-product action context");
    let receipt = crate::scheduler::action_key_context_from_receipts(
        consumer.as_ref(),
        dir.path(),
        &receipt_upstream,
    )
    .expect("receipt action context");
    assert_eq!(live, receipt);
    assert_eq!(stage_key(&live), stage_key(&receipt));
}

#[test]
fn bind_rejects_unknown_impl() {
    let s = diamond();
    let g = s.validate().unwrap();
    let reg = StageRegistry::new(); // empty
    assert!(
        bind(&s, &g, &reg)
            .map(|v| v.len())
            .unwrap_err()
            .is::<crate::error::UnknownStageImpl>()
    );
}

// ── Dogfooded-DAG Turtle round-trip ──────────────────────────────────────────

const DAG_TTL: &str = r#"
@prefix gmeow: <https://blackcatinformatics.ca/gmeow/> .

gmeow:pipeline-test a gmeow:Pipeline ;
    gmeow:hasStage gmeow:stageSource , gmeow:stageReason , gmeow:stageSink .

gmeow:stageSource a gmeow:PipelineStage ;
    gmeow:stageOutputFamily gmeow:outputGenerated ;
    gmeow:hasCapability gmeow:sourceOrigin ;
    gmeow:stageStability gmeow:stabilityStablePrefix ;
    gmeow:stageCacheDisposition gmeow:cachePersistentContribution ;
    gmeow:stageImpl "source_load" .

gmeow:stageReason a gmeow:PipelineStage ;
    gmeow:stageOutputFamily gmeow:outputGenerated ;
    gmeow:stageImpl "reason" ;
    gmeow:stageStability gmeow:stabilityStablePrefix ;
    gmeow:stageCacheDisposition gmeow:cacheRecomputeAggregate ;
    gmeow:dataflowConsumes gmeow:stageSource ;
    gmeow:requiresResource gmeow:engineResource .

gmeow:stageSink a gmeow:PipelineStage ;
    gmeow:stageOutputFamily gmeow:outputGenerated ;
    gmeow:hasCapability gmeow:sinkCapability ;
    gmeow:stageImpl "gts_sink" ;
    gmeow:stageStability gmeow:stabilityStablePrefix ;
    gmeow:stageCacheDisposition gmeow:cachePersistentContribution ;
    gmeow:dataflowConsumes gmeow:stageReason ;
    gmeow:producesFormat "gts" .
"#;

#[test]
fn turtle_dag_round_trips_and_validates() {
    let spec = PipelineSpec::from_turtle(&[DAG_TTL]).expect("parses");
    assert_eq!(spec.id, "pipeline-test");
    assert_eq!(spec.stages.len(), 3);

    let reason = spec.stage("stageReason").expect("reason stage");
    assert!(reason.capabilities.is_empty());
    assert_eq!(reason.impl_key, "reason");
    assert_eq!(reason.resources, vec![ENGINE_RESOURCE.to_string()]);
    assert_eq!(reason.consumes, vec!["stageSource"]);

    let source = spec.stage("stageSource").expect("source stage");
    assert_eq!(source.capabilities, vec![SOURCE_ORIGIN.to_string()]);

    let sink = spec.stage("stageSink").expect("sink stage");
    assert_eq!(sink.capabilities, vec![SINK_CAPABILITY.to_string()]);
    assert_eq!(sink.formats, vec!["gts"]);

    let g = spec.validate().expect("DAG is valid");
    assert_eq!(g.order(), vec!["stageSource", "stageReason", "stageSink"]);
}

/// Native string/token admission preserves each machine field's supplied lexical bytes.
#[test]
fn pipeline_machine_strings_admit_native_string_and_token_without_rewriting() {
    for datatype in ["string", "token"] {
        let literal = format!("\"source_load\"^^<http://www.w3.org/2001/XMLSchema#{datatype}>");
        let dag = DAG_TTL.replacen("\"source_load\"", &literal, 1);
        let labels = format!(
            "@prefix gmeow: <https://blackcatinformatics.ca/gmeow/> .\n\
             gmeow:stageSource gmeow:producesFormat {literal} ; \
             gmeow:attachesBlobRep {literal} ."
        );
        let spec = PipelineSpec::from_turtle(&[&dag, &labels]).expect("valid machine literals");
        let source = spec.stage("stageSource").expect("source stage");
        assert_eq!(source.impl_key, "source_load");
        assert_eq!(source.formats, vec!["source_load"]);
        assert_eq!(source.attaches_blob_reps, vec!["source_load"]);
    }

    let labels = r#"
@prefix gmeow: <https://blackcatinformatics.ca/gmeow/> .
gmeow:stageSource gmeow:producesFormat " raw format " ;
    gmeow:attachesBlobRep " raw representation " .
"#;
    let spec =
        PipelineSpec::from_turtle(&[DAG_TTL, labels]).expect("string whitespace is retained");
    let source = spec.stage("stageSource").expect("source stage");
    assert_eq!(source.formats, vec![" raw format "]);
    assert_eq!(source.attaches_blob_reps, vec![" raw representation "]);
}

/// Every supplied field value validates, including invalid companions of valid labels.
#[test]
fn pipeline_machine_strings_reject_each_invalid_native_declaration() {
    for property in ["stageImpl", "producesFormat", "attachesBlobRep"] {
        for value in [
            "\"7\"^^<http://www.w3.org/2001/XMLSchema#integer>",
            "\"source_load\"@en",
            "\"source_load\"@en--ltr",
            "<urn:invalid:machine-literal>",
            "\" source_load \"^^<http://www.w3.org/2001/XMLSchema#token>",
        ] {
            let dag = if property == "stageImpl" {
                DAG_TTL.replacen("\"source_load\"", value, 1)
            } else {
                format!("{DAG_TTL}\ngmeow:stageSource gmeow:{property} {value} .\n")
            };
            let err = PipelineSpec::from_turtle(&[&dag])
                .expect_err("invalid machine declaration must fail");
            assert!(
                err.is::<crate::error::InvalidDeclaration>(),
                "{property}: {err}"
            );
            assert!(err.to_string().contains("stageSource"), "{err}");
            assert!(err.to_string().contains(property), "{err}");
        }
    }

    for property in ["producesFormat", "attachesBlobRep"] {
        let dag = format!(
            "{DAG_TTL}\ngmeow:stageSource gmeow:{property} \
             \"valid\", <urn:invalid:machine-literal> .\n"
        );
        let err = PipelineSpec::from_turtle(&[&dag])
            .expect_err("a valid declaration must not hide an invalid companion");
        assert!(err.is::<crate::error::InvalidDeclaration>(), "{err}");
        assert!(err.to_string().contains(property), "{err}");
    }
}

/// Implementation cardinality counts distinct RDF terms before extracting their text.
#[test]
fn pipeline_implementation_counts_native_terms_before_lexical_projection() {
    let missing = DAG_TTL.replacen(
        "gmeow:stageImpl \"source_load\"",
        "gmeow:producesFormat \"source_load\"",
        1,
    );
    let err = PipelineSpec::from_turtle(&[&missing]).expect_err("implementation is required");
    assert!(err.is::<crate::error::InvalidDeclaration>(), "{err}");
    assert!(err.to_string().contains("stageImpl; found 0"), "{err}");

    for values in [
        "\"source_load\", \"other\"",
        "\"source_load\", \"source_load\"^^<http://www.w3.org/2001/XMLSchema#token>",
        "\"source_load\", <urn:invalid:machine-literal>",
    ] {
        let dag = DAG_TTL.replacen("\"source_load\"", values, 1);
        let err = PipelineSpec::from_turtle(&[&dag])
            .expect_err("multiple native implementation objects must fail");
        assert!(err.is::<crate::error::InvalidDeclaration>(), "{err}");
        assert!(err.to_string().contains("stageImpl; found 2"), "{err}");
    }
}

/// Optional labels retain their existing sorted, deduplicated lexical sets.
#[test]
fn pipeline_optional_machine_labels_keep_their_sorted_lexical_sets() {
    let original = PipelineSpec::from_turtle(&[DAG_TTL]).expect("base DAG");
    let source = original.stage("stageSource").expect("source stage");
    assert!(source.formats.is_empty());
    assert!(source.attaches_blob_reps.is_empty());

    let labels = r#"
@prefix gmeow: <https://blackcatinformatics.ca/gmeow/> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
gmeow:stageSource gmeow:producesFormat "z", "a", "a"^^xsd:token, ""^^xsd:token ;
    gmeow:attachesBlobRep "z", "a", "a"^^xsd:token, ""^^xsd:token .
"#;
    let spec = PipelineSpec::from_turtle(&[DAG_TTL, labels]).expect("valid optional label sets");
    let source = spec.stage("stageSource").expect("source stage");
    assert_eq!(source.formats, vec!["", "a", "z"]);
    assert_eq!(source.attaches_blob_reps, vec!["", "a", "z"]);
}

/// An admitted unknown key reaches registry failure with its exact lexical bytes.
#[test]
fn native_admitted_unknown_implementation_keys_reach_registry_binding() {
    for (key, datatype) in [
        ("not_registered", "token"),
        ("", "token"),
        (" source_load ", "string"),
    ] {
        let literal = format!("\"{key}\"^^<http://www.w3.org/2001/XMLSchema#{datatype}>");
        let dag = DAG_TTL.replacen("\"source_load\"", &literal, 1);
        let spec = PipelineSpec::from_turtle(&[&dag]).expect("native-valid key");
        assert_eq!(
            spec.stage("stageSource").expect("source stage").impl_key,
            key
        );
        let graph = spec.validate().expect("declared DAG remains valid");
        let err = bind(&spec, &graph, &StageRegistry::new())
            .map(|stages| stages.len())
            .expect_err("an unknown key must retain the registry binding failure");
        let failure = err
            .downcast_ref::<crate::error::UnknownStageImpl>()
            .expect("registry binding failure");
        assert_eq!(failure.impl_key, key);
        assert_eq!(failure.stage, "stageSource");
    }
}

#[test]
fn stage_cache_declarations_fail_closed() {
    let missing = DAG_TTL.replacen(
        "    gmeow:stageCacheDisposition gmeow:cachePersistentContribution ;\n",
        "",
        1,
    );
    let err = PipelineSpec::from_turtle(&[&missing]).expect_err("missing disposition must fail");
    assert!(
        err.to_string()
            .contains("must declare exactly one gmeow:stageCacheDisposition; found 0")
    );

    let unknown = DAG_TTL.replacen("gmeow:cachePersistentContribution", "gmeow:cacheUnknown", 1);
    let err = PipelineSpec::from_turtle(&[&unknown]).expect_err("unknown disposition must fail");
    assert!(
        err.to_string()
            .contains("unknown gmeow:stageCacheDisposition value")
    );

    let multiple = DAG_TTL.replacen(
        "gmeow:stageCacheDisposition gmeow:cachePersistentContribution ;",
        "gmeow:stageCacheDisposition gmeow:cachePersistentContribution, gmeow:cacheRecomputeAggregate ;",
        1,
    );
    let err = PipelineSpec::from_turtle(&[&multiple]).expect_err("multiple dispositions must fail");
    assert!(
        err.to_string()
            .contains("must declare exactly one gmeow:stageCacheDisposition; found 2")
    );

    let missing_stability = DAG_TTL.replacen(
        "    gmeow:stageStability gmeow:stabilityStablePrefix ;\n",
        "",
        1,
    );
    let err =
        PipelineSpec::from_turtle(&[&missing_stability]).expect_err("missing stability must fail");
    assert!(
        err.to_string()
            .contains("must declare exactly one gmeow:stageStability; found 0")
    );
}

/// Scope selection cannot guess a family from absent, malformed or conflicting RDF.
#[test]
fn stage_output_family_declarations_fail_closed() {
    let declaration = "    gmeow:stageOutputFamily gmeow:outputGenerated ;\n";
    for (replacement, expected) in [
        ("", "found 0"),
        (
            "    gmeow:stageOutputFamily gmeow:unknown ;\n",
            "unknown gmeow:stageOutputFamily",
        ),
        (
            "    gmeow:stageOutputFamily \"generated\" ;\n",
            "must name a closed-vocabulary IRI",
        ),
        (
            "    gmeow:stageOutputFamily [] ;\n",
            "must name a closed-vocabulary IRI",
        ),
        (
            "    gmeow:stageOutputFamily gmeow:outputGenerated, gmeow:outputRuntimeProjection ;\n",
            "found 2",
        ),
        (
            "    gmeow:stageOutputFamily gmeow:outputGenerated, \"generated\" ;\n",
            "found 2",
        ),
    ] {
        let ttl = DAG_TTL.replacen(declaration, replacement, 1);
        let error = PipelineSpec::from_turtle(&[&ttl])
            .expect_err("invalid family must fail before scope selection")
            .to_string();
        assert!(error.contains("stageSource"), "{error}");
        assert!(error.contains("stageOutputFamily"), "{error}");
        assert!(error.contains(expected), "{error}");
    }
}

/// Budget admission rejects ambiguity and out-of-range bytes before scheduling.
#[test]
fn stage_memory_budget_declarations_fail_closed() {
    let prefix = r#"
        @prefix gmeow: <https://blackcatinformatics.ca/gmeow/> .
        @prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
        gmeow:stageSource gmeow:hasStageBudget gmeow:budget .
    "#;
    let budget = |value: &str| {
        format!("{prefix} gmeow:budget a gmeow:StageBudget ; gmeow:budgetMaxMemoryBytes {value} .")
    };
    let zero = budget(r#""0"^^xsd:nonNegativeInteger"#);
    let pipeline =
        PipelineSpec::from_turtle(&[DAG_TTL, &zero]).expect("zero is an authored budget");
    assert_eq!(
        pipeline
            .stage("stageSource")
            .expect("source stage")
            .memory_budget_bytes,
        Some(0)
    );
    for value in [
        "6",
        r#""-1"^^xsd:nonNegativeInteger"#,
        r#""18446744073709551616"^^xsd:nonNegativeInteger"#,
        r#""1"^^xsd:nonNegativeInteger, "2"^^xsd:nonNegativeInteger"#,
    ] {
        let error = PipelineSpec::from_turtle(&[DAG_TTL, &budget(value)])
            .expect_err("malformed or ambiguous budget must fail");
        assert!(
            error
                .message()
                .contains("stage stageSource gmeow:budgetMaxMemoryBytes"),
            "{error}"
        );
    }
    let duplicate = format!("{zero} gmeow:stageSource gmeow:hasStageBudget gmeow:other .");
    let error = PipelineSpec::from_turtle(&[DAG_TTL, &duplicate])
        .expect_err("multiple budget records must be refused");
    assert!(
        error
            .message()
            .contains("stage stageSource gmeow:hasStageBudget"),
        "{error}"
    );
}

// ── Cache key ─────────────────────────────────────────────────────────────────

#[test]
fn stage_key_is_deterministic_and_structurally_sensitive() {
    let input = |producer: &str, entity: Option<&str>, digest: &str| StageInputDigest {
        producer: producer.to_string(),
        entity: entity.map(str::to_owned),
        digest: digest.to_string(),
    };
    let context = |version: &str, upstream: Vec<StageInputDigest>, raw_inputs| {
        StageKeyContext::new("s", version, upstream, raw_inputs)
    };
    let c1 = context(
        "v1",
        vec![input("left", None, "aa"), input("right", None, "bb")],
        Vec::new(),
    );
    let k1 = stage_key(&c1);
    let k2 = stage_key(&c1);
    assert_eq!(k1, k2, "same inputs → same key");

    let reordered = context(
        "v1",
        vec![input("right", None, "bb"), input("left", None, "aa")],
        Vec::new(),
    );
    assert_eq!(k1, stage_key(&reordered), "typed rows sort canonically");

    let swapped = context(
        "v1",
        vec![input("left", None, "bb"), input("right", None, "aa")],
        Vec::new(),
    );
    assert_ne!(
        k1,
        stage_key(&swapped),
        "swapping digests between producers changes the key"
    );
    let entity = context(
        "v1",
        vec![
            input("left", Some("http://example.org/entity"), "aa"),
            input("right", None, "bb"),
        ],
        Vec::new(),
    );
    assert_ne!(k1, stage_key(&entity), "entity marker changes the key");

    let k4 = stage_key(&context(
        "v2",
        vec![input("left", None, "aa"), input("right", None, "bb")],
        Vec::new(),
    ));
    assert_ne!(k1, k4, "impl version bump changes the key");

    let k5 = stage_key(&context(
        "v1",
        vec![input("left", None, "aa"), input("right", None, "bb")],
        vec![RawInputDigest {
            path: "source.ttl".to_string(),
            digest: "src".to_string(),
        }],
    ));
    assert_ne!(k1, k5, "source digest changes the key");

    let mut changed = c1.clone();
    changed.schema_version += 1;
    assert_ne!(k1, stage_key(&changed), "receipt schema changes the key");

    let mut changed = c1.clone();
    changed.codec.push_str("-changed");
    assert_ne!(k1, stage_key(&changed), "codec changes the key");

    let mut changed = c1.clone();
    changed.build.fingerprint.push_str("-changed");
    assert_ne!(
        k1,
        stage_key(&changed),
        "implementation fingerprint changes the key"
    );

    let mut changed = c1.clone();
    changed.build.toolchain.push_str("-changed");
    assert_ne!(k1, stage_key(&changed), "toolchain changes the key");

    let mut changed = c1.clone();
    changed.build.target.push_str("-changed");
    assert_ne!(k1, stage_key(&changed), "target changes the key");

    let mut changed = c1.clone();
    changed.build.profile.push_str("-changed");
    assert_ne!(k1, stage_key(&changed), "profile changes the key");

    let mut changed = c1.clone();
    changed.build.features.push("new-feature".to_string());
    assert_ne!(k1, stage_key(&changed), "feature set changes the key");

    let mut reordered_features = c1.clone();
    reordered_features.build.features = vec!["z".to_string(), "a".to_string()];
    let mut canonical_features = c1.clone();
    canonical_features.build.features = vec!["a".to_string(), "z".to_string()];
    assert_eq!(
        stage_key(&reordered_features),
        stage_key(&canonical_features),
        "feature order is canonical"
    );
}

// ── P2: content-addressed self-verifying cache ───────────────────────────────

#[test]
fn cache_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let c = PipelineCache::open(dir.path().join("c")).unwrap();
    assert!(c.is_empty());
    let p = StageProduct::new("s", "abc123");
    let context = StageKeyContext::new("s", "v1", Vec::new(), Vec::new());
    c.put(
        &context,
        "stable",
        "persistent",
        &ReceiptOutputSelection::default(),
        &p,
    )
    .unwrap();
    assert_eq!(c.len(), 1);
    // `StageProduct`'s carrier (`Arc<PipelineBundle>`) has no value equality, so
    // compare by the persisted fields: id, digest, and the byte-artifact lane.
    let got = c
        .get(&context)
        .unwrap()
        .expect("cached product round-trips");
    assert_eq!(got.product.stage_id, p.stage_id);
    assert_eq!(got.product.digest, p.digest);
    assert_eq!(got.product.artifacts(), p.artifacts());
    let absent = StageKeyContext::new("absent", "v1", Vec::new(), Vec::new());
    assert!(c.get(&absent).unwrap().is_none());

    // Reopening the same dir recovers the immutable receipt (persistence).
    let c2 = PipelineCache::open(dir.path().join("c")).unwrap();
    assert_eq!(c2.get(&context).unwrap().unwrap().product.digest, "abc123");
}

#[test]
fn cache_hard_fails_on_corruption() {
    let dir = tempfile::tempdir().unwrap();
    let cdir = dir.path().join("c");
    let c = PipelineCache::open(&cdir).unwrap();
    let context = StageKeyContext::new("s", "v1", Vec::new(), Vec::new());
    c.put(
        &context,
        "stable",
        "persistent",
        &ReceiptOutputSelection::default(),
        &StageProduct::new("s", "abc123"),
    )
    .unwrap();

    // Corrupt the blob: append a byte so its re-hash no longer matches the index.
    // Every action domain shares the action-store layout version; the pipeline's
    // product codec version is carried in its key and serialized manifest instead.
    let blobs = cdir
        .join(format!("v{}", gmeow_action_cache::STORE_FORMAT_VERSION))
        .join("blobs");
    for entry in std::fs::read_dir(&blobs).unwrap() {
        let path = entry.unwrap().path();
        let mut bytes = std::fs::read(&path).unwrap();
        bytes.push(b'!');
        std::fs::write(&path, bytes).unwrap();
    }
    // No silent repair — a corrupt entry is a hard failure.
    assert!(
        c.get(&context)
            .unwrap_err()
            .is::<crate::error::CacheMismatch>()
    );
}

// ── P2: provenance stamping ──────────────────────────────────────────────────

#[test]
fn provenance_stamps_capability_derived_origin() {
    use purrdf::provenance::{DatasetProvenance, OriginKind};
    let mut prov = DatasetProvenance::new();
    let source_caps = [SOURCE_ORIGIN.to_string()];
    let load = register_stage_unit(&mut prov, "stage-source-load", &source_caps).unwrap();
    // A stage holding no SOURCE_ORIGIN capability (e.g. the reasoner) stamps Generated.
    let reason = register_stage_unit(&mut prov, "stage-reason", &[]).unwrap();
    assert_eq!(prov.unit_kind(load), Some(&OriginKind::Source));
    assert_eq!(prov.unit_kind(reason), Some(&OriginKind::Generated));
    // Idempotent: re-registering the same id returns the same unit.
    let load2 = register_stage_unit(&mut prov, "stage-source-load", &source_caps).unwrap();
    assert_eq!(load, load2);
}

// ── P2: scheduler — a stage that hashes its upstream (deterministic) ─────────

/// A synthetic stage whose product digest is a pure function of its id and its
/// (sorted) upstream digests, with a run counter to observe cache hits.
struct ComputeStage {
    id: String,
    capabilities: Vec<String>,
    consumes: Vec<String>,
    resources: Vec<String>,
    stability: StageStability,
    cache_policy: CachePolicy,
    runs: Arc<AtomicUsize>,
}

impl Stage for ComputeStage {
    fn id(&self) -> &str {
        &self.id
    }
    fn output_family(&self) -> crate::node::OutputFamily {
        crate::node::OutputFamily::Generated
    }
    fn consumes(&self) -> &[String] {
        &self.consumes
    }
    fn capabilities(&self) -> &[String] {
        &self.capabilities
    }
    fn resources(&self) -> &[String] {
        &self.resources
    }
    fn stability(&self) -> StageStability {
        self.stability
    }
    fn cache_policy(&self) -> CachePolicy {
        self.cache_policy
    }
    fn impl_version(&self) -> &str {
        "v1"
    }
    fn run(&self, input: StageInput<'_>) -> Result<StageOutput, gmeow_errors::Diag> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        let mut ups: Vec<String> = input.upstream.values().map(|p| p.digest.clone()).collect();
        ups.sort();
        let mut fields: Vec<&[u8]> = vec![self.id.as_bytes()];
        for u in &ups {
            fields.push(u.as_bytes());
        }
        let digest = crate::cache::content_digest(&fields);
        Ok(StageOutput::new(StageProduct::new(self.id.clone(), digest)))
    }
}

fn compute_registry(spec: &PipelineSpec, runs: &Arc<AtomicUsize>) -> StageRegistry {
    let mut r = StageRegistry::new();
    for s in &spec.stages {
        r.register(
            s.impl_key.clone(),
            Arc::new(ComputeStage {
                id: s.id.clone(),
                capabilities: s.capabilities.clone(),
                consumes: s.consumes.clone(),
                resources: s.resources.clone(),
                stability: s.stability,
                cache_policy: CachePolicy::Persistent,
                runs: Arc::clone(runs),
            }) as Arc<dyn Stage>,
        );
    }
    r
}

/// A diamond with a Reason node, exercising engine-resource serialization +
/// parallel levels.
fn reason_diamond() -> PipelineSpec {
    PipelineSpec {
        id: "p".to_string(),
        stages: vec![
            spec("source", &[]),
            spec("a", &["source"]),
            spec("r", &["source"]),
            spec("sink", &["a", "r"]),
        ],
    }
}

#[derive(Default)]
struct RecordingReporter {
    starts: Mutex<Vec<String>>,
    ends: Mutex<Vec<String>>,
}

impl Reporter for RecordingReporter {
    fn report(&self, _report: &Report) {}

    fn stage_start(&self, stage: &str) {
        self.starts.lock().unwrap().push(stage.to_string());
    }

    fn stage_end(&self, stage: &str, _elapsed: Duration) {
        self.ends.lock().unwrap().push(stage.to_string());
    }

    fn summary(&self, _report: &Report) {}
}

struct CompletionProbeStage {
    id: String,
    capabilities: Vec<String>,
    consumes: Vec<String>,
    resources: Vec<String>,
    delay: Duration,
    started: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
    observe_running: Option<(Arc<AtomicBool>, Arc<AtomicBool>, Arc<AtomicBool>)>,
}

impl Stage for CompletionProbeStage {
    fn id(&self) -> &str {
        &self.id
    }
    fn output_family(&self) -> crate::node::OutputFamily {
        crate::node::OutputFamily::Generated
    }

    fn consumes(&self) -> &[String] {
        &self.consumes
    }

    fn capabilities(&self) -> &[String] {
        &self.capabilities
    }

    fn resources(&self) -> &[String] {
        &self.resources
    }

    fn impl_version(&self) -> &str {
        "completion-probe-v1"
    }

    fn run(&self, _input: StageInput<'_>) -> Result<StageOutput, gmeow_errors::Diag> {
        self.started.store(true, Ordering::SeqCst);
        if let Some((observed_started, observed_finished, observation)) = &self.observe_running {
            let deadline = std::time::Instant::now() + Duration::from_secs(1);
            while !observed_started.load(Ordering::SeqCst) && std::time::Instant::now() < deadline {
                std::thread::yield_now();
            }
            observation.store(
                observed_started.load(Ordering::SeqCst)
                    && !observed_finished.load(Ordering::SeqCst),
                Ordering::SeqCst,
            );
        }
        std::thread::sleep(self.delay);
        self.finished.store(true, Ordering::SeqCst);
        Ok(StageOutput::new(StageProduct::new(
            self.id.clone(),
            crate::cache::content_digest(&[self.id.as_bytes()]),
        )))
    }
}

#[test]
fn completed_stage_publishes_before_an_unrelated_sibling_finishes() {
    // `fast-child` is level 2 because it consumes `fast`, while `slow` is an unrelated
    // level-1 sibling. A level barrier forces `fast-child` to observe `slow` complete;
    // completion-driven readiness starts it as soon as `fast` publishes.
    let pipeline = PipelineSpec {
        id: "completion-driven".to_string(),
        stages: vec![
            spec("source", &[]),
            spec("fast", &["source"]),
            spec("slow", &["source"]),
            spec("fast-child", &["fast"]),
            spec("sink", &["fast-child", "slow"]),
        ],
    };
    let graph = pipeline.validate().expect("completion probe DAG");
    let slow_started = Arc::new(AtomicBool::new(false));
    let slow_finished = Arc::new(AtomicBool::new(false));
    let child_saw_slow_running = Arc::new(AtomicBool::new(false));
    let mut registry = StageRegistry::new();
    for stage in &pipeline.stages {
        let delay = if stage.id == "slow" {
            Duration::from_millis(200)
        } else if stage.id == "fast" {
            Duration::from_millis(10)
        } else {
            Duration::ZERO
        };
        registry.register(
            stage.impl_key.clone(),
            Arc::new(CompletionProbeStage {
                id: stage.id.clone(),
                capabilities: stage.capabilities.clone(),
                consumes: stage.consumes.clone(),
                resources: stage.resources.clone(),
                delay,
                started: if stage.id == "slow" {
                    Arc::clone(&slow_started)
                } else {
                    Arc::new(AtomicBool::new(false))
                },
                finished: if stage.id == "slow" {
                    Arc::clone(&slow_finished)
                } else {
                    Arc::new(AtomicBool::new(false))
                },
                observe_running: (stage.id == "fast-child").then(|| {
                    (
                        Arc::clone(&slow_started),
                        Arc::clone(&slow_finished),
                        Arc::clone(&child_saw_slow_running),
                    )
                }),
            }),
        );
    }
    let bound = bind(&pipeline, &graph, &registry).expect("bind completion probe");
    let dir = tempfile::tempdir().expect("scratch");
    let mut context = RunContext::open_uncached(dir.path(), 4);

    run(&graph, &bound, &mut context).expect("completion-driven run");

    assert!(slow_finished.load(Ordering::SeqCst));
    assert!(
        child_saw_slow_running.load(Ordering::SeqCst),
        "a completed fast branch must publish without waiting for an unrelated slow sibling"
    );
}

#[test]
fn resource_waiter_does_not_occupy_a_worker_needed_by_unrelated_ready_work() {
    const RESOURCE: &str = "https://example.test/exclusive";
    let mut pipeline = PipelineSpec {
        id: "resource-ready-frontier".to_string(),
        stages: vec![
            spec("source", &[]),
            spec("a-resource", &["source"]),
            spec("b-resource", &["source"]),
            spec("z-free", &["source"]),
            spec("sink", &["a-resource", "b-resource", "z-free"]),
        ],
    };
    for stage in &mut pipeline.stages {
        if matches!(stage.id.as_str(), "a-resource" | "b-resource") {
            stage.resources = vec![RESOURCE.to_string()];
        }
    }
    let graph = pipeline.validate().expect("resource frontier DAG");
    let a_started = Arc::new(AtomicBool::new(false));
    let a_finished = Arc::new(AtomicBool::new(false));
    let free_saw_a_running = Arc::new(AtomicBool::new(false));
    let mut registry = StageRegistry::new();
    for stage in &pipeline.stages {
        registry.register(
            stage.impl_key.clone(),
            Arc::new(CompletionProbeStage {
                id: stage.id.clone(),
                capabilities: stage.capabilities.clone(),
                consumes: stage.consumes.clone(),
                resources: stage.resources.clone(),
                delay: if stage.id == "a-resource" {
                    Duration::from_millis(200)
                } else {
                    Duration::ZERO
                },
                started: if stage.id == "a-resource" {
                    Arc::clone(&a_started)
                } else {
                    Arc::new(AtomicBool::new(false))
                },
                finished: if stage.id == "a-resource" {
                    Arc::clone(&a_finished)
                } else {
                    Arc::new(AtomicBool::new(false))
                },
                observe_running: (stage.id == "z-free").then(|| {
                    (
                        Arc::clone(&a_started),
                        Arc::clone(&a_finished),
                        Arc::clone(&free_saw_a_running),
                    )
                }),
            }),
        );
    }
    let bound = bind(&pipeline, &graph, &registry).expect("bind resource frontier");
    let dir = tempfile::tempdir().expect("scratch");
    let mut context = RunContext::open_uncached(dir.path(), 2);

    run(&graph, &bound, &mut context).expect("resource-aware run");

    assert!(
        free_saw_a_running.load(Ordering::SeqCst),
        "the second resource waiter must stay off-pool while unrelated ready work runs"
    );
}

struct FailureProbeStage {
    id: String,
    capabilities: Vec<String>,
    consumes: Vec<String>,
    delay: Duration,
    fail: bool,
    runs: Arc<AtomicUsize>,
}

impl Stage for FailureProbeStage {
    fn id(&self) -> &str {
        &self.id
    }
    fn output_family(&self) -> crate::node::OutputFamily {
        crate::node::OutputFamily::Generated
    }

    fn consumes(&self) -> &[String] {
        &self.consumes
    }

    fn capabilities(&self) -> &[String] {
        &self.capabilities
    }

    fn impl_version(&self) -> &str {
        "failure-probe-v1"
    }

    fn run(&self, _input: StageInput<'_>) -> Result<StageOutput, gmeow_errors::Diag> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(self.delay);
        if self.fail {
            return Err(gmeow_errors::Diag::of_kind(crate::error::StageFailed {
                cause: None,
                stage: self.id.clone(),
                message: "intentional synthetic failure".to_string(),
            }));
        }
        Ok(StageOutput::new(StageProduct::new(
            self.id.clone(),
            crate::cache::content_digest(&[self.id.as_bytes()]),
        )))
    }
}

#[test]
fn successful_sibling_receipt_survives_a_later_stage_failure() {
    let pipeline = PipelineSpec {
        id: "failure-retention".to_string(),
        stages: vec![
            spec("source", &[]),
            spec("a-good", &["source"]),
            spec("b-bad", &["source"]),
            spec("sink", &["a-good", "b-bad"]),
        ],
    };
    let graph = pipeline.validate().expect("failure retention DAG");
    let source_runs = Arc::new(AtomicUsize::new(0));
    let good_runs = Arc::new(AtomicUsize::new(0));
    let bad_runs = Arc::new(AtomicUsize::new(0));
    let sink_runs = Arc::new(AtomicUsize::new(0));
    let mut registry = StageRegistry::new();
    for stage in &pipeline.stages {
        let runs = match stage.id.as_str() {
            "source" => Arc::clone(&source_runs),
            "a-good" => Arc::clone(&good_runs),
            "b-bad" => Arc::clone(&bad_runs),
            "sink" => Arc::clone(&sink_runs),
            _ => unreachable!(),
        };
        registry.register(
            stage.impl_key.clone(),
            Arc::new(FailureProbeStage {
                id: stage.id.clone(),
                capabilities: stage.capabilities.clone(),
                consumes: stage.consumes.clone(),
                delay: if stage.id == "b-bad" {
                    Duration::from_millis(100)
                } else {
                    Duration::ZERO
                },
                fail: stage.id == "b-bad",
                runs,
            }),
        );
    }
    let bound = bind(&pipeline, &graph, &registry).expect("bind failure retention");
    let dir = tempfile::tempdir().expect("scratch");
    let mut failed_context = RunContext::open(dir.path(), 2).expect("cache");

    let error = run(&graph, &bound, &mut failed_context).expect_err("bad stage fails");
    assert!(error.to_string().contains("intentional synthetic failure"));
    assert_eq!(source_runs.load(Ordering::SeqCst), 1);
    assert_eq!(good_runs.load(Ordering::SeqCst), 1);
    assert_eq!(bad_runs.load(Ordering::SeqCst), 1);
    assert_eq!(sink_runs.load(Ordering::SeqCst), 0);

    let mut replay_context = RunContext::open(dir.path(), 2).expect("reopen cache");
    let target = std::collections::BTreeSet::from(["a-good".to_string()]);
    let replay = run_targets(&graph, &bound, &mut replay_context, &target) // gmeow-test-input: synthetic-only
        .expect("completed prefix replays from exact receipts");
    assert!(replay.stage_timings.iter().all(|timing| timing.cached));
    assert_eq!(
        good_runs.load(Ordering::SeqCst),
        1,
        "the successful sibling must not recompute after a later failure"
    );
}

#[test]
fn scheduler_streams_each_stage_to_an_explicit_progress_sink() {
    let spec = reason_diamond();
    let graph = spec.validate().unwrap();
    let runs = Arc::new(AtomicUsize::new(0));
    let registry = compute_registry(&spec, &runs);
    let bound = bind(&spec, &graph, &registry).unwrap();
    let reporter = Arc::new(RecordingReporter::default());
    let dir = tempfile::tempdir().unwrap();
    let mut ctx = RunContext::open(dir.path(), 4)
        .unwrap()
        .with_progress(reporter.clone());

    run(&graph, &bound, &mut ctx).unwrap();

    let mut starts = reporter.starts.lock().unwrap().clone();
    let mut ends = reporter.ends.lock().unwrap().clone();
    starts.sort();
    ends.sort();
    assert_eq!(starts, vec!["a", "r", "sink", "source"]);
    assert_eq!(ends, starts, "every successful stage emits an end event");
}

#[test]
fn target_run_executes_exactly_the_declared_dependency_closure() {
    use std::collections::BTreeSet;

    let spec = reason_diamond();
    let graph = spec.validate().unwrap();
    let runs = Arc::new(AtomicUsize::new(0));
    let registry = compute_registry(&spec, &runs);
    let bound = bind(&spec, &graph, &registry).unwrap();
    let targets = BTreeSet::from(["a".to_string()]);
    assert_eq!(
        dependency_closure(&bound, &targets).unwrap(),
        BTreeSet::from(["a".to_string(), "source".to_string()])
    );

    let dir = tempfile::tempdir().unwrap();
    let mut ctx = RunContext::open(dir.path(), 4).unwrap();
    let result = run_targets(&graph, &bound, &mut ctx, &targets).unwrap(); // gmeow-test-input: synthetic-only
    assert_eq!(
        result.products.keys().cloned().collect::<BTreeSet<_>>(),
        dependency_closure(&bound, &targets).unwrap()
    );
    assert_eq!(runs.load(Ordering::SeqCst), 2);

    let unknown = BTreeSet::from(["ghost".to_string()]);
    assert!(dependency_closure(&bound, &unknown).is_err());
    assert!(dependency_closure(&bound, &BTreeSet::new()).is_err());
}

#[test]
fn scheduler_runs_diamond_and_caches() {
    let s = reason_diamond();
    let g = s.validate().unwrap();
    let runs = Arc::new(AtomicUsize::new(0));
    let reg = compute_registry(&s, &runs);
    let bound = bind(&s, &g, &reg).unwrap();

    let dir = tempfile::tempdir().unwrap();
    let mut ctx = RunContext::open(dir.path(), 4).unwrap();

    let first = run(&g, &bound, &mut ctx).unwrap();
    assert_eq!(first.products.len(), 4);
    assert_eq!(
        runs.load(Ordering::SeqCst),
        4,
        "cold cache runs every stage"
    );

    // Provenance stamped one unit per stage.
    // Second run with the warm cache recomputes nothing.
    let second = run(&g, &bound, &mut ctx).unwrap();
    assert_eq!(
        runs.load(Ordering::SeqCst),
        4,
        "warm cache short-circuits every stage"
    );
    assert_eq!(
        first.combined_digest, second.combined_digest,
        "warm-cache run is identical"
    );
    assert_eq!(
        first.stage_receipts, second.stage_receipts,
        "hit/miss observations never enter immutable receipts"
    );
    assert_eq!(
        first.receipt_root, second.receipt_root,
        "cold and warm topological receipt roots are identical"
    );
}

#[test]
fn recompute_policy_reruns_the_stage_but_keeps_downstream_cache_hits() {
    let mut source = spec("source", &[]);
    source.cache_disposition = CachePolicy::Recompute;
    let spec = PipelineSpec {
        id: "recompute-policy".to_owned(),
        stages: vec![source, spec("sink", &["source"])],
    };
    let graph = spec.validate().unwrap();
    let runs = Arc::new(AtomicUsize::new(0));
    let mut registry = StageRegistry::new();
    for stage in &spec.stages {
        registry.register(
            stage.impl_key.clone(),
            Arc::new(ComputeStage {
                id: stage.id.clone(),
                capabilities: stage.capabilities.clone(),
                consumes: stage.consumes.clone(),
                resources: stage.resources.clone(),
                stability: stage.stability,
                cache_policy: if stage.id == "source" {
                    CachePolicy::Recompute
                } else {
                    CachePolicy::Persistent
                },
                runs: Arc::clone(&runs),
            }) as Arc<dyn Stage>,
        );
    }
    let bound = bind(&spec, &graph, &registry).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut ctx = RunContext::open(dir.path(), 2).unwrap();

    let cold = run(&graph, &bound, &mut ctx).unwrap();
    let warm = run(&graph, &bound, &mut ctx).unwrap();

    assert_eq!(runs.load(Ordering::SeqCst), 3, "source reruns; sink hits");
    assert_eq!(cold.combined_digest, warm.combined_digest);
    assert_eq!(
        warm.stage_timings
            .iter()
            .map(|timing| (timing.stage_id.as_str(), timing.cached))
            .collect::<Vec<_>>(),
        vec![("source", false), ("sink", true)]
    );
}

#[test]
fn unstable_stage_never_reads_or_writes_the_persistent_cache() {
    let mut source = spec("source", &[]);
    source.stability = StageStability::PerTurnVariance;
    let spec = PipelineSpec {
        id: "unstable-policy".to_owned(),
        stages: vec![source, spec("sink", &["source"])],
    };
    let graph = spec.validate().unwrap();
    let runs = Arc::new(AtomicUsize::new(0));
    let registry = compute_registry(&spec, &runs);
    let bound = bind(&spec, &graph, &registry).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut ctx = RunContext::open(dir.path(), 2).unwrap();

    let cold = run(&graph, &bound, &mut ctx).unwrap();
    let warm = run(&graph, &bound, &mut ctx).unwrap();

    assert_eq!(runs.load(Ordering::SeqCst), 3, "source reruns; sink hits");
    assert_eq!(cold.combined_digest, warm.combined_digest);
    assert_eq!(
        warm.stage_timings
            .iter()
            .map(|timing| {
                (
                    timing.stage_id.as_str(),
                    timing.cached,
                    timing.cache_outcome.as_str(),
                )
            })
            .collect::<Vec<_>>(),
        vec![("source", false, "bypass:unstable"), ("sink", true, "hit")]
    );
}

/// A leaf that reads a raw source file and declares it via `input_files` — its
/// cache key must reflect the file's CONTENT so an edit busts the cache.
struct FileReadingStage {
    file: std::path::PathBuf,
    runs: Arc<AtomicUsize>,
}

impl Stage for FileReadingStage {
    fn id(&self) -> &str {
        "file-leaf"
    }
    fn output_family(&self) -> crate::node::OutputFamily {
        crate::node::OutputFamily::Generated
    }
    fn consumes(&self) -> &[String] {
        &[]
    }
    fn impl_version(&self) -> &str {
        "v1"
    }
    fn input_files(
        &self,
        _root: &std::path::Path,
    ) -> Result<Vec<std::path::PathBuf>, gmeow_errors::Diag> {
        Ok(vec![self.file.clone()])
    }
    fn run(&self, _input: StageInput<'_>) -> Result<StageOutput, gmeow_errors::Diag> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        let bytes = std::fs::read(&self.file)?;
        // A committed artifact makes the leaf an exit, not a dead product.
        let artifacts =
            std::collections::BTreeMap::from([("generated/file-leaf.txt".to_owned(), bytes)]);
        Ok(StageOutput::new(StageProduct::from_artifacts(
            "file-leaf",
            artifacts,
        )?))
    }
}

#[test]
fn input_files_content_busts_the_cache() {
    // A leaf declaring `input_files` is served from cache while the file is
    // unchanged, and RE-RUNS (different cache key) once the file's bytes change —
    // the cache-soundness guarantee for source-reading leaves.
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("source.txt");
    std::fs::write(&file, b"v1").unwrap();

    let runs = Arc::new(AtomicUsize::new(0));
    let spec = PipelineSpec {
        id: "p".to_string(),
        stages: vec![spec("file-leaf", &[]), spec("sink", &[])],
    };
    let graph = spec.validate().unwrap();
    let mut reg = StageRegistry::new();
    reg.register(
        "impl:file-leaf".to_string(),
        Arc::new(FileReadingStage {
            file: file.clone(),
            runs: Arc::clone(&runs),
        }) as Arc<dyn Stage>,
    );
    reg.register("impl:sink".to_string(), fake("sink", &[]));
    let bound = bind(&spec, &graph, &reg).unwrap();

    let mut ctx = RunContext::open(dir.path().join("cache"), 2).unwrap();
    run(&graph, &bound, &mut ctx).unwrap();
    assert_eq!(runs.load(Ordering::SeqCst), 1, "cold cache runs the leaf");

    // Same file → warm cache hit, no re-run.
    run(&graph, &bound, &mut ctx).unwrap();
    assert_eq!(
        runs.load(Ordering::SeqCst),
        1,
        "unchanged input file ⇒ cache hit"
    );

    // Edit the file → the input-files digest changes ⇒ the cache key changes ⇒ re-run.
    std::fs::write(&file, b"v2-changed").unwrap();
    run(&graph, &bound, &mut ctx).unwrap();
    assert_eq!(
        runs.load(Ordering::SeqCst),
        2,
        "a changed input file busts the cache"
    );
}

#[test]
fn scheduler_is_order_independent() {
    let s = reason_diamond();
    let g = s.validate().unwrap();

    // jobs=1 (sequential) vs jobs=8 (parallel), each with a FRESH cold cache so
    // every stage actually computes — the combined digest must be identical.
    let run_with = |jobs: usize| {
        let runs = Arc::new(AtomicUsize::new(0));
        let reg = compute_registry(&s, &runs);
        let bound = bind(&s, &g, &reg).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = RunContext::open(dir.path(), jobs).unwrap();
        run(&g, &bound, &mut ctx).unwrap().combined_digest
    };

    assert_eq!(
        run_with(1),
        run_with(8),
        "the combined digest is independent of completion order / parallelism"
    );
}

// ── P2: artifact-level (typed-dataflow) incremental rebuild ──────────────────

/// IRIs of the two named graphs the synthetic producer emits.
const G1: &str = "https://example.org/g1";
const G2: &str = "https://example.org/g2";

/// A producer whose dataset carries TWO named graphs: `g1`'s content tracks an input
/// file, `g2` is constant. Editing the file changes ONLY g1's canonical digest.
struct TwoGraphProducer {
    file: std::path::PathBuf,
    runs: Arc<AtomicUsize>,
    /// The two named graphs it attaches ([`G1`], [`G2`]) — declared so the scheduler's
    /// attach-drift check (delta == declaration) passes.
    attaches: Vec<String>,
}

impl Stage for TwoGraphProducer {
    fn id(&self) -> &str {
        "producer"
    }
    fn output_family(&self) -> crate::node::OutputFamily {
        crate::node::OutputFamily::Generated
    }
    fn consumes(&self) -> &[String] {
        &[]
    }
    fn attaches_graphs(&self) -> &[String] {
        &self.attaches
    }
    fn impl_version(&self) -> &str {
        "v1"
    }
    fn input_files(
        &self,
        _root: &std::path::Path,
    ) -> Result<Vec<std::path::PathBuf>, gmeow_errors::Diag> {
        Ok(vec![self.file.clone()])
    }
    fn run(&self, _input: StageInput<'_>) -> Result<StageOutput, gmeow_errors::Diag> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        let content = std::fs::read_to_string(&self.file)?;
        // g1's object tracks the file; g2 is constant. So an edit moves g1's digest
        // while g2's stays put — the artifact-level distinction the consumers exploit.
        let nq = format!(
            "<https://example.org/s> <https://example.org/p> \"{content}\" <{G1}> .\n\
             <https://example.org/s> <https://example.org/p> \"const\" <{G2}> .\n"
        );
        let dataset =
            purrdf::parse_dataset(nq.as_bytes(), "application/n-quads", None).map_err(|e| {
                gmeow_errors::Diag::of_kind(crate::error::Parse {
                    message: format!("producer dataset: {e}"),
                })
            })?;
        Ok(StageOutput::new(
            StageProduct::from_artifacts_over(
                "producer",
                dataset,
                std::collections::BTreeMap::new(),
            )
            .expect("the stage carrier digests"),
        ))
    }
}

/// A consumer that declares (via typed dataflow) it reads ONLY one named graph from
/// the producer. Its run counter shows whether it was recomputed.
struct EntityConsumer {
    id: String,
    entities: Vec<(String, Vec<String>)>,
    runs: Arc<AtomicUsize>,
}

/// An RDF projection is intentionally weaker than its typed Logic payload. Both
/// entity-selected and whole-product consumers must invalidate on payload changes,
/// and receipt-only admission must make the same decision without hydration.
#[test]
fn typed_payload_changes_invalidate_selected_and_whole_action_keys() {
    use std::collections::BTreeMap;

    use crate::bundle::{PipelineHandle, bundle_from_artifacts_over};
    use gmeow_logic_compile::ir::LogicProgram;
    use purrdf::provenance::DatasetProvenance;

    const GRAPH: &str = "https://example.org/graph#logic";
    let dir = tempfile::tempdir().unwrap();
    let dataset = purrdf::parse_dataset(
        b"<https://example.org/s> <https://example.org/p> <https://example.org/o> <https://example.org/graph#logic> .",
        "application/n-quads", None,
    ).unwrap();
    let selected = EntityConsumer {
        id: "selected".to_string(),
        entities: vec![("source".to_string(), vec![GRAPH.to_string()])],
        runs: Arc::new(AtomicUsize::new(0)),
    };
    let whole = fake("whole", &["source"]);
    let selection = ReceiptOutputSelection {
        graphs: vec![GRAPH.to_string()],
        handles: vec![GRAPH.to_string()],
        ..Default::default()
    };
    let mut selected_keys = Vec::new();
    let mut whole_keys = Vec::new();
    let mut graph_digests = Vec::new();
    let mut previous = None;
    for source in [None, Some(""), Some("https://example.org/source")] {
        let mut bundle =
            bundle_from_artifacts_over(dataset.clone(), BTreeMap::new(), DatasetProvenance::new());
        let pin = bundle
            .graph_digest(
                GRAPH,
                &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
            )
            .unwrap();
        graph_digests.push(pin);
        bundle
            .pin_handle(
                GRAPH,
                PipelineHandle::Logic(Arc::new(LogicProgram::new(
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                    source.map(str::to_string),
                ))),
                pin,
                &mut purrdf::CanonicalizationControl::new(purrdf::CANON_CORPUS_POLICY, None),
            )
            .unwrap();
        let product = StageProduct::from_bundle("source", Arc::new(bundle))
            .expect("the stage carrier digests");
        if let Some(prior) = previous {
            let upstream = BTreeMap::from([("source".to_string(), prior)]);
            let mut output = product.clone();
            output.stage_id = selected.id.clone();
            let delta = crate::scheduler::verify_attach_drift(&selected, &upstream, &output)
                .expect("changed typed payload on an inherited graph is an output contribution");
            assert_eq!(delta.handles, vec![GRAPH.to_string()]);
            assert!(
                delta.graphs.is_empty(),
                "the backing RDF graph is unchanged"
            );
        }
        previous = Some(product.clone());
        let receipt = PipelineCache::receipt_only(
            &StageKeyContext::new("source", "test-v1", Vec::new(), Vec::new()),
            StageStability::StablePrefix.iri(),
            CachePolicy::Persistent.iri(),
            &selection,
            &product,
        )
        .unwrap();
        let live = BTreeMap::from([("source".to_string(), product)]);
        let receipts = BTreeMap::from([("source".to_string(), receipt)]);
        for (consumer, keys) in [
            (&selected as &dyn Stage, &mut selected_keys),
            (whole.as_ref(), &mut whole_keys),
        ] {
            let live_context =
                crate::scheduler::action_key_context(consumer, dir.path(), &live).unwrap();
            let receipt_context =
                crate::scheduler::action_key_context_from_receipts(consumer, dir.path(), &receipts)
                    .unwrap();
            assert_eq!(live_context, receipt_context);
            keys.push(stage_key(&live_context));
        }
    }
    assert!(graph_digests.windows(2).all(|pair| pair[0] == pair[1]));
    assert!(selected_keys.windows(2).all(|pair| pair[0] != pair[1]));
    assert!(whole_keys.windows(2).all(|pair| pair[0] != pair[1]));
    assert_eq!(
        selected.runs.load(Ordering::SeqCst),
        0,
        "admission never runs a stage"
    );
}

impl Stage for EntityConsumer {
    fn id(&self) -> &str {
        &self.id
    }
    fn output_family(&self) -> crate::node::OutputFamily {
        crate::node::OutputFamily::Generated
    }
    fn consumes(&self) -> &[String] {
        std::slice::from_ref(&self.entities[0].0)
    }
    fn consumed_entities(&self) -> &[(String, Vec<String>)] {
        &self.entities
    }
    fn impl_version(&self) -> &str {
        "v1"
    }
    fn run(&self, input: StageInput<'_>) -> Result<StageOutput, gmeow_errors::Diag> {
        // The consumer reads the graphs its typed dataflow narrows it to.
        for product in input.upstream.values() {
            let _ = product.dataset();
        }
        self.runs.fetch_add(1, Ordering::SeqCst);
        Ok(StageOutput::new(StageProduct::new(
            self.id.clone(),
            "deadbeef",
        )))
    }
}

#[test]
fn artifact_level_invalidation_reruns_only_the_changed_graphs_consumer() {
    // producer → {cg1 reads only g1, cg2 reads only g2} → sink.
    // Editing the file changes g1 (not g2): cg1 must re-run, cg2 must CACHE-HIT, even
    // though the producer itself re-ran and its WHOLE-product digest changed. This is
    // the artifact-level (not stage-level) invalidation the typed dataflow buys.
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("g1-source.txt");
    std::fs::write(&file, b"v1").unwrap();

    let prod_runs = Arc::new(AtomicUsize::new(0));
    let cg1_runs = Arc::new(AtomicUsize::new(0));
    let cg2_runs = Arc::new(AtomicUsize::new(0));

    let mut s = PipelineSpec {
        id: "p".to_string(),
        stages: vec![
            spec("producer", &[]),
            spec("cg1", &["producer"]),
            spec("cg2", &["producer"]),
            spec("sink", &["cg1", "cg2"]),
        ],
    };
    // Declare the typed dataflow on the consumer specs (Rust/RDF agreement at bind).
    for st in &mut s.stages {
        if st.id == "cg1" {
            st.dataflow_entities = vec![("producer".to_string(), vec![G1.to_string()])];
            st.reads.insert(
                "producer".to_string(),
                std::iter::once(crate::reads::Read::Dataset).collect(),
            );
        } else if st.id == "cg2" {
            st.dataflow_entities = vec![("producer".to_string(), vec![G2.to_string()])];
            st.reads.insert(
                "producer".to_string(),
                std::iter::once(crate::reads::Read::Dataset).collect(),
            );
        } else if st.id == "producer" {
            // The producer attaches g1 + g2; declare them so the attach-drift check passes.
            st.attaches_graphs = vec![G1.to_string(), G2.to_string()];
        }
    }
    let g = s.validate().unwrap();

    let mut reg = StageRegistry::new();
    reg.register(
        "impl:producer".to_string(),
        Arc::new(TwoGraphProducer {
            file: file.clone(),
            runs: Arc::clone(&prod_runs),
            attaches: vec![G1.to_string(), G2.to_string()],
        }) as Arc<dyn Stage>,
    );
    reg.register(
        "impl:cg1".to_string(),
        Arc::new(EntityConsumer {
            id: "cg1".to_string(),
            entities: vec![("producer".to_string(), vec![G1.to_string()])],
            runs: Arc::clone(&cg1_runs),
        }) as Arc<dyn Stage>,
    );
    reg.register(
        "impl:cg2".to_string(),
        Arc::new(EntityConsumer {
            id: "cg2".to_string(),
            entities: vec![("producer".to_string(), vec![G2.to_string()])],
            runs: Arc::clone(&cg2_runs),
        }) as Arc<dyn Stage>,
    );
    reg.register("impl:sink".to_string(), fake("sink", &["cg1", "cg2"]));
    let bound = bind(&s, &g, &reg).expect("binds (resource + dataflow agreement hold)");

    let mut ctx = RunContext::open(dir.path().join("cache"), 4).unwrap();
    run(&g, &bound, &mut ctx).unwrap();
    assert_eq!(cg1_runs.load(Ordering::SeqCst), 1, "cold: cg1 runs");
    assert_eq!(cg2_runs.load(Ordering::SeqCst), 1, "cold: cg2 runs");

    // Warm, unchanged: nothing recomputes (determinism / soundness).
    run(&g, &bound, &mut ctx).unwrap();
    assert_eq!(cg1_runs.load(Ordering::SeqCst), 1, "warm: cg1 cache-hits");
    assert_eq!(cg2_runs.load(Ordering::SeqCst), 1, "warm: cg2 cache-hits");

    // Edit the file: g1 changes, g2 unchanged. The producer re-runs (its input-file
    // and whole digest change), cg1 re-runs (its consumed graph g1 changed), but cg2
    // CACHE-HITS — it depends only on g2, which is byte-identical.
    std::fs::write(&file, b"v2-different").unwrap();
    run(&g, &bound, &mut ctx).unwrap();
    assert!(
        prod_runs.load(Ordering::SeqCst) >= 2,
        "producer re-runs on the file edit"
    );
    assert_eq!(
        cg1_runs.load(Ordering::SeqCst),
        2,
        "artifact-level: cg1 re-runs because g1 (the graph it reads) changed"
    );
    assert_eq!(
        cg2_runs.load(Ordering::SeqCst),
        1,
        "artifact-level: cg2 CACHE-HITS — g2 is unchanged though the producer re-ran"
    );
}

// ── Attach-drift verification (gmeow:attachesGraph run-time contract) ─────────

fn lane_test_stage(id: &str, consumes: &[&str]) -> FakeStage {
    FakeStage {
        id: id.to_string(),
        capabilities: Vec::new(),
        consumes: consumes.iter().map(|value| (*value).to_string()).collect(),
        carrier_consumes: None,
        resources: Vec::new(),
        memory_budget_bytes: None,
    }
}

fn lane_product(
    stage_id: &str,
    nquads: &[u8],
    with_provenance: bool,
    with_content: bool,
) -> StageProduct {
    use purrdf::provenance::{DatasetProvenance, OriginKind};
    use purrdf::{
        ContentStore, PipelineBundle, QuadHandle, RdfLookaside, RdfLookasideKind,
        RdfLookasideResource,
    };

    let dataset = purrdf::parse_dataset(nquads, "application/n-quads", None).unwrap();
    let mut provenance = DatasetProvenance::new();
    if with_provenance {
        let unit = provenance
            .register_unit("lane-source", OriginKind::Source)
            .unwrap();
        let artifact = provenance.register_artifact("lane-source.ttl").unwrap();
        provenance.record_occurrence(QuadHandle::from_index(0), unit, artifact, Some("1".into()));
    }
    let mut lookaside = RdfLookaside::default();
    let mut store = ContentStore::new();
    if with_content {
        let digest = store.insert(b"lane-content".to_vec());
        lookaside.resources.push(
            RdfLookasideResource::new(RdfLookasideKind::Blob)
                .with_name("generated/lane.bin")
                .with_digest(digest.to_hex()),
        );
    }
    StageProduct::from_bundle(
        stage_id,
        Arc::new(PipelineBundle::new(
            dataset,
            lookaside,
            Arc::new(store),
            provenance,
        )),
    )
    .expect("the stage carrier digests")
}

#[test]
fn persistent_source_root_may_own_every_bounded_lane() {
    let source = lane_test_stage("source", &[]);
    let product = lane_product(
        "source",
        b"<https://example.org/s> <https://example.org/p> <https://example.org/o> .\n",
        true,
        true,
    );
    let selection = crate::scheduler::verify_attach_drift(
        &source,
        &std::collections::BTreeMap::new(),
        &product,
    )
    .expect("an empty-upstream source owns its complete bounded contribution");
    assert!(selection.default_graph.is_some());
    assert!(selection.provenance.is_some());
    assert!(selection.content_store.is_some());
}

#[test]
fn persistent_stage_does_not_inspect_released_artifact_only_carriers() {
    let stage = FakeStage {
        id: "consumer".to_string(),
        capabilities: Vec::new(),
        consumes: vec!["source".to_string()],
        carrier_consumes: Some(Vec::new()),
        resources: Vec::new(),
        memory_budget_bytes: None,
    };
    let whole = lane_product(
        "source",
        b"<https://example.org/s> <https://example.org/p> <https://example.org/o> .\n",
        true,
        true,
    );
    let released = whole
        .clone()
        .into_carrier_released()
        .expect("release artifact-only upstream carrier");
    assert!(released.carrier_released);
    // What the scheduler hands an artifact-only consumer: a view of the still-whole
    // product, which carries no transport lane of its own.
    let view = whole.consumer_artifact_view(
        crate::reads::EdgeAccess::new("consumer", "source", crate::reads::ReadSet::new()),
        Arc::new(std::collections::BTreeSet::new()),
    );
    assert!(view.carrier_released);
    assert_eq!(
        view.artifact_records(),
        released.artifact_records(),
        "the verifier sees the same artifact records through the view as through the release"
    );

    for upstream_product in [released, view] {
        let upstream = std::collections::BTreeMap::from([("source".to_string(), upstream_product)]);
        crate::scheduler::verify_attach_drift(
            &stage,
            &upstream,
            &StageProduct::new("consumer", "empty"),
        )
        .expect("artifact-only inputs contribute no transport lane to bounded-unit verification");
    }
}

#[test]
fn persistent_stage_rejects_inherited_default_provenance_and_content_lanes() {
    fn rejects_lane(lane: &str, source: StageProduct, product: StageProduct) {
        let stage = lane_test_stage("consumer", &["source"]);
        let upstream = std::collections::BTreeMap::from([("source".to_string(), source)]);
        let error = crate::scheduler::verify_attach_drift(&stage, &upstream, &product)
            .expect_err("a persistent non-root stage cannot retain an upstream carrier lane");
        assert!(error.is::<crate::error::StageFailed>(), "{error}");
        assert!(error.to_string().contains(lane), "{error}");
    }

    const DEFAULT: &[u8] =
        b"<https://example.org/s> <https://example.org/p> <https://example.org/o> .\n";
    rejects_lane(
        "default graph",
        lane_product("source", DEFAULT, false, false),
        lane_product("consumer", DEFAULT, false, false),
    );

    const NAMED: &[u8] = b"<https://example.org/s> <https://example.org/p> \
        <https://example.org/o> <https://example.org/g> .\n";
    rejects_lane(
        "provenance",
        lane_product("source", NAMED, true, false),
        lane_product("consumer", NAMED, true, false),
    );

    rejects_lane(
        "content store",
        lane_product("source", b"", false, true),
        lane_product("consumer", b"", false, true),
    );
}

/// A synthetic stage that ATTACHES `attach_graph` (a real named graph in its product)
/// when `Some`, and DECLARES `declared` via `attaches_graphs()`. The scheduler compares
/// the actual attach delta against the declaration and HARD-fails on any divergence.
struct AttachTestStage {
    id: String,
    attach_graph: Option<String>,
    declared: Vec<String>,
    consumes: Vec<String>,
    entities: Vec<(String, Vec<String>)>,
}

impl Stage for AttachTestStage {
    fn id(&self) -> &str {
        &self.id
    }
    fn output_family(&self) -> crate::node::OutputFamily {
        crate::node::OutputFamily::Generated
    }
    fn consumes(&self) -> &[String] {
        &self.consumes
    }
    fn consumed_entities(&self) -> &[(String, Vec<String>)] {
        &self.entities
    }
    fn attaches_graphs(&self) -> &[String] {
        &self.declared
    }
    fn impl_version(&self) -> &str {
        "v1"
    }
    fn run(&self, input: StageInput<'_>) -> Result<StageOutput, gmeow_errors::Diag> {
        // A stage that consumes a producer under a typed narrowing reads its dataset.
        for product in input.upstream.values() {
            let _ = product.dataset();
        }
        match &self.attach_graph {
            Some(g) => {
                let nq = format!("<https://example.org/s> <https://example.org/p> \"x\" <{g}> .\n");
                let dataset = purrdf::parse_dataset(nq.as_bytes(), "application/n-quads", None)
                    .map_err(|e| {
                        gmeow_errors::Diag::of_kind(crate::error::Parse {
                            message: format!("attach-test dataset: {e}"),
                        })
                    })?;
                Ok(StageOutput::new(
                    StageProduct::from_artifacts_over(
                        self.id.clone(),
                        dataset,
                        std::collections::BTreeMap::new(),
                    )
                    .expect("the stage carrier digests"),
                ))
            }
            None => Ok(StageOutput::new(StageProduct::new(
                self.id.clone(),
                "empty",
            ))),
        }
    }
}

/// Build a two-stage DAG (the attach-test producer → a fake sink) and RUN it, returning
/// the scheduler result so a test can assert the attach-drift HARD-fail (or clean pass).
fn run_attach_case(
    attach_graph: Option<&str>,
    declared: &[&str],
) -> Result<(), gmeow_errors::Diag> {
    let dir = tempfile::tempdir().unwrap();
    let declared: Vec<String> = declared.iter().map(|s| s.to_string()).collect();
    let mut s = PipelineSpec {
        id: "p".to_string(),
        stages: vec![spec("producer", &[]), spec("sink", &["producer"])],
    };
    // The RDF/spec attach declaration must match the Rust impl for bind to pass — this
    // isolates the scheduler's RUN-TIME drift check from the loader's LOAD-time agreement.
    for st in &mut s.stages {
        if st.id == "producer" {
            st.attaches_graphs = declared.clone();
        }
    }
    let g = s.validate().unwrap();
    let mut reg = StageRegistry::new();
    reg.register(
        "impl:producer".to_string(),
        Arc::new(AttachTestStage {
            id: "producer".to_string(),
            attach_graph: attach_graph.map(|s| s.to_string()),
            declared: declared.clone(),
            consumes: Vec::new(),
            entities: Vec::new(),
        }) as Arc<dyn Stage>,
    );
    reg.register("impl:sink".to_string(), fake("sink", &["producer"]));
    let bound = bind(&s, &g, &reg).expect("binds (attach declaration agrees Rust↔spec)");
    let mut ctx = RunContext::open(dir.path().join("cache"), 2).unwrap();
    run(&g, &bound, &mut ctx).map(|_| ())
}

#[test]
fn attach_drift_hard_fails_when_declared_graph_is_not_attached() {
    // Declares it attaches G but attaches NOTHING → declared-but-not-attached drift.
    const G: &str = "https://example.org/graph/declared-not-attached";
    let err = run_attach_case(None, &[G]).expect_err("declared-but-not-attached must HARD-fail");
    assert_eq!(err.code(), crate::error::AttachDrift::register());
    assert!(
        format!("{err}").contains(&format!("declared-but-not-attached [{G:?}]")),
        "the drift diagnostic must report the unfulfilled declaration: {err}"
    );
}

#[test]
fn attach_drift_hard_fails_when_attached_graph_is_not_declared() {
    // Attaches G but declares NOTHING → attached-but-undeclared drift (the inverse).
    const G: &str = "https://example.org/graph/attached-not-declared";
    let err = run_attach_case(Some(G), &[]).expect_err("attached-but-undeclared must HARD-fail");
    assert_eq!(err.code(), crate::error::AttachDrift::register());
    assert!(
        format!("{err}").contains(&format!("attached-but-undeclared [{G:?}]")),
        "the drift diagnostic must report the undeclared attachment: {err}"
    );
}

#[test]
fn attach_drift_clean_when_declaration_matches_the_attach_delta() {
    // Attaches exactly G and declares exactly G → no drift, the run completes.
    const G: &str = "https://example.org/graph/matched";
    run_attach_case(Some(G), &[G]).expect("a matching attach declaration must not drift");
}

#[test]
fn attach_drift_honors_typed_entity_inputs() {
    // The producer carries G1 + G2, but the consumer's typed edge reads ONLY G1.
    // When the consumer emits G2, G2 is therefore a real attachment: its mere presence
    // elsewhere in the producer carrier must not hide the consumer's attach delta.
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("typed-attach-source.txt");
    std::fs::write(&file, b"v1").unwrap();

    let mut s = PipelineSpec {
        id: "p".to_string(),
        stages: vec![
            spec("producer", &[]),
            spec("consumer", &["producer"]),
            spec("sink", &["consumer"]),
        ],
    };
    for st in &mut s.stages {
        match st.id.as_str() {
            "producer" => st.attaches_graphs = vec![G1.to_string(), G2.to_string()],
            "consumer" => {
                st.dataflow_entities = vec![("producer".to_string(), vec![G1.to_string()])];
                st.reads.insert(
                    "producer".to_string(),
                    std::iter::once(crate::reads::Read::Dataset).collect(),
                );
                st.reads.insert(
                    "producer".to_string(),
                    std::iter::once(crate::reads::Read::Dataset).collect(),
                );
                st.attaches_graphs = vec![G2.to_string()];
            }
            _ => {}
        }
    }
    let graph = s.validate().unwrap();

    let mut registry = StageRegistry::new();
    registry.register(
        "impl:producer".to_string(),
        Arc::new(TwoGraphProducer {
            file,
            runs: Arc::new(AtomicUsize::new(0)),
            attaches: vec![G1.to_string(), G2.to_string()],
        }) as Arc<dyn Stage>,
    );
    registry.register(
        "impl:consumer".to_string(),
        Arc::new(AttachTestStage {
            id: "consumer".to_string(),
            attach_graph: Some(G2.to_string()),
            declared: vec![G2.to_string()],
            consumes: vec!["producer".to_string()],
            entities: vec![("producer".to_string(), vec![G1.to_string()])],
        }) as Arc<dyn Stage>,
    );
    registry.register("impl:sink".to_string(), fake("sink", &["consumer"]));
    let bound = bind(&s, &graph, &registry).expect("typed attach fixture binds");
    let mut ctx = RunContext::open(dir.path().join("cache"), 2).unwrap();

    run(&graph, &bound, &mut ctx)
        .expect("typed entity narrowing exposes the consumer's real G2 attachment");
}

/// A synthetic producer/consumer that attaches one content-addressed record under a
/// shared blob-representation label. Different payloads must be distinct attachments
/// even when an upstream product already carries that representation label.
struct AttachBlobStage {
    id: String,
    consumes: Vec<String>,
    representation: String,
    payload: Vec<u8>,
    declared: Vec<String>,
}

impl Stage for AttachBlobStage {
    fn id(&self) -> &str {
        &self.id
    }
    fn output_family(&self) -> crate::node::OutputFamily {
        crate::node::OutputFamily::Generated
    }
    fn consumes(&self) -> &[String] {
        &self.consumes
    }
    fn attaches_blob_reps(&self) -> &[String] {
        &self.declared
    }
    fn impl_version(&self) -> &str {
        "v1"
    }
    fn run(&self, _input: StageInput<'_>) -> Result<StageOutput, gmeow_errors::Diag> {
        let dataset = purrdf::parse_dataset(b"", "application/n-quads", None).map_err(|e| {
            gmeow_errors::Diag::of_kind(crate::error::Parse {
                message: format!("attach-blob empty dataset: {e}"),
            })
        })?;
        let bundle = crate::bundle::bundle_from_artifacts_over_with_rep_blob(
            dataset,
            std::collections::BTreeMap::new(),
            purrdf::provenance::DatasetProvenance::new(),
            &self.representation,
            "application/octet-stream",
            self.payload.clone(),
        );
        Ok(StageOutput::new(
            StageProduct::from_bundle(self.id.clone(), Arc::new(bundle))
                .expect("the stage carrier digests"),
        ))
    }
}

#[test]
fn attach_drift_distinguishes_shared_blob_rep_by_content() {
    const REP: &str = "diagnostics:nodes";
    let dir = tempfile::tempdir().unwrap();
    let mut s = PipelineSpec {
        id: "p".to_string(),
        stages: vec![
            spec("producer", &[]),
            spec("consumer", &["producer"]),
            spec("sink", &["consumer"]),
        ],
    };
    for st in &mut s.stages {
        if st.id == "producer" || st.id == "consumer" {
            st.attaches_blob_reps = vec![REP.to_string()];
        }
    }
    let graph = s.validate().unwrap();

    let stage = |id: &str, consumes: &[&str], payload: &[u8]| {
        Arc::new(AttachBlobStage {
            id: id.to_string(),
            consumes: consumes
                .iter()
                .map(|producer| (*producer).to_string())
                .collect(),
            representation: REP.to_string(),
            payload: payload.to_vec(),
            declared: vec![REP.to_string()],
        }) as Arc<dyn Stage>
    };
    let mut registry = StageRegistry::new();
    registry.register(
        "impl:producer".to_string(),
        stage("producer", &[], b"compile"),
    );
    registry.register(
        "impl:consumer".to_string(),
        stage("consumer", &["producer"], b"reason"),
    );
    registry.register("impl:sink".to_string(), fake("sink", &["consumer"]));
    let bound = bind(&s, &graph, &registry).expect("shared blob-rep fixture binds");
    let mut ctx = RunContext::open(dir.path().join("cache"), 2).unwrap();

    run(&graph, &bound, &mut ctx)
        .expect("content-distinct records on one representation lane are both attachments");
}

// ── Bounded carrier retention (drop-after-last-consumer, generalized) ─────────

/// The shared registry the retention fixture uses to OBSERVE, live and mid-run,
/// whether a stage's carrier dataset is still resident: each stage publishes a
/// [`std::sync::Weak`] to the `Arc<RdfDataset>` it emitted, and every later stage
/// records which of those weaks still upgrade at the moment it runs.
#[derive(Default)]
struct CarrierWatch {
    /// stage id → weak handle on the dataset that stage's product carries.
    published: Mutex<std::collections::BTreeMap<String, std::sync::Weak<purrdf::RdfDataset>>>,
    /// stage id → the set of stage ids whose dataset was STILL LIVE when it ran.
    observed: Mutex<std::collections::BTreeMap<String, std::collections::BTreeSet<String>>>,
    /// (consumer id, artifact path) → the address of the bytes an artifact-only consumer
    /// read through its view, to compare with the bytes the producer's product holds.
    artifact_reads: Mutex<std::collections::BTreeMap<(String, String), usize>>,
}

impl CarrierWatch {
    /// The ids whose published dataset is still resident right now.
    fn live(&self) -> std::collections::BTreeSet<String> {
        self.published
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, weak)| weak.upgrade().is_some())
            .map(|(id, _)| id.clone())
            .collect()
    }
}

/// A synthetic stage that emits a REAL carrier exercising all three lanes
/// [`crate::bundle::release_carrier`] treats differently: one named graph of its own,
/// committed byte artifacts, and one internal `pipeline/`-prefixed byte artifact.
struct CarrierStage {
    id: String,
    cache_policy: CachePolicy,
    empty: Vec<String>,
    capabilities: Vec<String>,
    consumes: Vec<String>,
    carrier_consumes: Vec<String>,
    internal_reads: Vec<(&'static str, &'static str)>,
    attaches: Vec<String>,
    watch: Arc<CarrierWatch>,
}

/// The named graph `id`'s carrier stage attaches.
fn watch_graph(id: &str) -> String {
    format!("https://example.org/retention/graph/{id}")
}

/// The one quad `id`'s carrier stage emits, in its own named graph.
fn watch_nquads(id: &str) -> String {
    format!(
        "<https://example.org/retention/s/{id}> <https://example.org/retention/p> \
         <https://example.org/retention/o> <{}> .\n",
        watch_graph(id)
    )
}

impl Stage for CarrierStage {
    fn id(&self) -> &str {
        &self.id
    }
    fn output_family(&self) -> crate::node::OutputFamily {
        crate::node::OutputFamily::Generated
    }
    fn consumes(&self) -> &[String] {
        &self.consumes
    }
    fn carrier_consumes(&self) -> &[String] {
        &self.carrier_consumes
    }
    fn internal_artifact_reads(&self) -> Vec<(String, String)> {
        self.internal_reads
            .iter()
            .map(|(producer, artifact)| ((*producer).to_owned(), (*artifact).to_owned()))
            .collect()
    }
    fn capabilities(&self) -> &[String] {
        &self.capabilities
    }
    fn resources(&self) -> &[String] {
        &self.empty
    }
    fn attaches_graphs(&self) -> &[String] {
        &self.attaches
    }
    fn impl_version(&self) -> &str {
        "v1"
    }
    fn cache_policy(&self) -> CachePolicy {
        self.cache_policy
    }
    fn run(&self, input: StageInput<'_>) -> Result<StageOutput, gmeow_errors::Diag> {
        // Record what is STILL RESIDENT at this stage's execution instant — the live
        // half of the bounded-retention proof.
        self.watch
            .observed
            .lock()
            .unwrap()
            .insert(self.id.clone(), self.watch.live());
        // Read every declared upstream so the consumes edge is a real read, not a
        // decoration: a stage that never touches its upstream would make the drop
        // trivially safe and prove nothing.
        for dep in &self.consumes {
            let up = input
                .upstream
                .get(dep)
                .expect("declared upstream product is present");
            if self.carrier_consumes.iter().any(|producer| producer == dep) {
                assert!(
                    !up.carrier_released,
                    "stage {} read upstream {dep} whose carrier was already released",
                    self.id
                );
                assert_eq!(
                    up.dataset().owned_quads().count(),
                    1,
                    "upstream {dep} still carries its quad when its carrier consumer runs"
                );
            } else {
                assert!(
                    up.carrier_released,
                    "stage {} expected artifact-only upstream {dep} to be released",
                    self.id
                );
                assert_eq!(
                    up.raw_bundle().dataset().owned_quads().count(),
                    0,
                    "the released product's physical tombstone carries no dataset"
                );
                let raw = up.raw_bundle();
                assert!(
                    raw.handles().is_empty()
                        && raw.lookaside().blobs.is_empty()
                        && raw.lookaside().resources.is_empty(),
                    "an artifact-only view's own carrier holds no handle, blob record or \
                     artifact resource"
                );
                let committed = format!("generated/retention/{dep}.txt");
                assert_eq!(
                    up.artifact(&committed),
                    Some(dep.as_bytes()),
                    "artifact-only upstream {dep} keeps its committed bytes"
                );
                self.watch.artifact_reads.lock().unwrap().insert(
                    (self.id.clone(), committed.clone()),
                    up.artifact(&committed)
                        .map_or(0, |bytes| bytes.as_ptr() as usize),
                );
                let internal = format!("pipeline/{dep}.nq");
                let declared = self
                    .internal_reads
                    .iter()
                    .any(|(producer, artifact)| producer == dep && *artifact == internal);
                // A declared internal artifact is read through the edge; an undeclared
                // one is only inspected here, to prove the release dropped it.
                let kept = if declared {
                    self.watch.artifact_reads.lock().unwrap().insert(
                        (self.id.clone(), internal.clone()),
                        up.artifact(&internal)
                            .map_or(0, |bytes| bytes.as_ptr() as usize),
                    );
                    up.artifact(&internal).is_some()
                } else {
                    crate::bundle::bundle_artifact(up.raw_bundle(), &internal).is_some()
                };
                assert_eq!(
                    kept, declared,
                    "artifact-only upstream {dep} keeps internal {internal} exactly when \
                     stage {} declares the read",
                    self.id
                );
            }
        }
        let nq = watch_nquads(&self.id);
        let dataset = purrdf::parse_dataset(nq.as_bytes(), "application/n-quads", None)?;
        self.watch
            .published
            .lock()
            .unwrap()
            .insert(self.id.clone(), Arc::downgrade(&dataset));
        let mut artifacts = std::collections::BTreeMap::from([
            (
                format!("generated/retention/{}.txt", self.id),
                self.id.clone().into_bytes(),
            ),
            (
                format!("generated/retention/{}.metadata", self.id),
                format!("metadata for {}", self.id).into_bytes(),
            ),
            (
                format!("generated/retention/{}.report", self.id),
                format!("report for {}", self.id).into_bytes(),
            ),
            (format!("pipeline/{}.nq", self.id), nq.into_bytes()),
        ]);
        if self.id == "late" && self.consumes.iter().any(|producer| producer == "source") {
            artifacts.insert(
                "generated/retention/source.metadata".to_owned(),
                b"metadata for source".to_vec(),
            );
        }
        Ok(StageOutput::new(
            StageProduct::from_artifacts_over(self.id.clone(), dataset, artifacts)
                .expect("the stage carrier digests"),
        ))
    }
}

/// The read sets a [`CarrierStage`] with these dependencies makes: the dataset of each
/// carrier dependency, and of each artifact-only dependency its committed artifact plus
/// the internal artifacts it declares.
fn carrier_stage_reads(
    consumes: &[String],
    carrier_consumes: &[String],
    internal_reads: &[(&'static str, &'static str)],
) -> std::collections::BTreeMap<String, crate::reads::ReadSet> {
    use crate::reads::Read;
    consumes
        .iter()
        .map(|dep| {
            let reads = if carrier_consumes.contains(dep) {
                std::iter::once(Read::Dataset).collect()
            } else {
                std::iter::once(Read::Artifact(format!("generated/retention/{dep}.txt")))
                    .chain(
                        internal_reads
                            .iter()
                            .filter(|(producer, _)| producer == dep)
                            .map(|(_, artifact)| Read::Artifact((*artifact).to_owned())),
                    )
                    .collect()
            };
            (dep.clone(), reads)
        })
        .collect()
}

/// A four-level CHAIN — `source → a → b → late` — so each stage's last consumer sits
/// in a different level and the retention schedule is a non-trivial function of the
/// levelling. `late` is the only stage nothing consumes.
fn retention_chain() -> PipelineSpec {
    let carrier_spec = |id: &str, consumes: &[&str]| StageSpec {
        id: id.to_string(),
        // `late` is the chain's terminal: the DAG validator requires exactly one Sink.
        capabilities: capabilities_for(if id == "late" { "sink" } else { id }),
        impl_key: format!("impl:{id}"),
        consumes: consumes.iter().map(|s| s.to_string()).collect(),
        resources: Vec::new(),
        memory_budget_bytes: None,
        stability: StageStability::StablePrefix,
        // This fixture isolates carrier lifetime. Its Rust twin intentionally
        // recomputes, so the RDF half must make the same declaration and let the
        // binding parity gate remain load-bearing.
        cache_disposition: CachePolicy::Recompute,
        output_family: OutputFamily::Generated,
        dataflow_entities: Vec::new(),
        // Every chain stage reads the dataset of what it consumes.
        reads: {
            let consumes: Vec<String> = consumes.iter().map(|s| s.to_string()).collect();
            carrier_stage_reads(&consumes, &consumes, &[])
        },
        formats: Vec::new(),
        attaches_graphs: vec![watch_graph(id)],
        attaches_blob_reps: Vec::new(),
        produces_committed_outputs: Vec::new(),
    };
    PipelineSpec {
        id: "retention".to_string(),
        stages: vec![
            carrier_spec("source", &[]),
            carrier_spec("a", &["source"]),
            carrier_spec("b", &["a"]),
            carrier_spec("late", &["b"]),
        ],
    }
}

fn retention_registry(spec: &PipelineSpec, watch: &Arc<CarrierWatch>) -> StageRegistry {
    let mut r = StageRegistry::new();
    for s in &spec.stages {
        r.register(
            s.impl_key.clone(),
            Arc::new(CarrierStage {
                id: s.id.clone(),
                cache_policy: s.cache_disposition,
                empty: Vec::new(),
                capabilities: s.capabilities.clone(),
                consumes: s.consumes.clone(),
                carrier_consumes: s.consumes.clone(),
                internal_reads: Vec::new(),
                attaches: s.attaches_graphs.clone(),
                watch: Arc::clone(watch),
            }) as Arc<dyn Stage>,
        );
    }
    r
}

/// Run the retention chain under `retention`, returning the run result and the watch.
fn run_retention_chain(
    retention: crate::scheduler::CarrierRetention,
) -> (crate::scheduler::RunResult, Arc<CarrierWatch>) {
    let dir = tempfile::tempdir().unwrap();
    let spec = retention_chain();
    let graph = spec.validate().expect("retention chain validates");
    let watch = Arc::new(CarrierWatch::default());
    let bound = bind(&spec, &graph, &retention_registry(&spec, &watch)).expect("binds");
    let mut ctx = RunContext::open_uncached(dir.path(), 4);
    ctx.carrier_retention = retention;
    let result = run(&graph, &bound, &mut ctx).expect("retention chain runs");
    (result, watch)
}

#[path = "scheduler.order_tests.rs"]
mod scheduling_order;

#[path = "scheduler.handle_retention_tests.rs"]
mod handle_retention;

#[path = "scheduler.blob_retention_tests.rs"]
mod blob_retention;

#[path = "scheduler.snapshot_release_tests.rs"]
mod snapshot_release;

#[test]
fn last_consumer_level_is_total_over_consumed_stages_and_absent_for_outputs() {
    let spec = retention_chain();
    let graph = spec.validate().unwrap();
    let watch = Arc::new(CarrierWatch::default());
    let bound = bind(&spec, &graph, &retention_registry(&spec, &watch)).unwrap();
    let by_id: std::collections::BTreeMap<&str, &Arc<dyn Stage>> =
        bound.iter().map(|s| (s.id(), s)).collect();

    let levels = crate::scheduler::last_consumer_levels(&graph, &by_id);
    assert_eq!(
        levels,
        std::collections::BTreeMap::from([
            ("source".to_string(), 1),
            ("a".to_string(), 2),
            ("b".to_string(), 3),
        ]),
        "each consumed stage's drop point is the level of its LAST consumer"
    );
    assert!(
        !levels.contains_key("late"),
        "a stage nothing consumes is a run OUTPUT and has no drop point"
    );
}

/// A two-stage `source -> late` graph in which `late` reads `source` artifact-only and
/// declares its internal reads, with the result of binding it.
struct ArtifactOnlyPair {
    graph: crate::graph::StageGraph,
    bound: Result<Vec<Arc<dyn Stage>>, gmeow_errors::Diag>,
    watch: Arc<CarrierWatch>,
}

fn artifact_only_pair(
    internal_reads: Vec<(&'static str, &'static str)>,
    source_cache_policy: CachePolicy,
) -> ArtifactOnlyPair {
    let chain = retention_chain();
    let mut source = chain
        .stages
        .iter()
        .find(|stage| stage.id == "source")
        .unwrap()
        .clone();
    source.cache_disposition = source_cache_policy;
    let mut late = chain
        .stages
        .iter()
        .find(|stage| stage.id == "late")
        .unwrap()
        .clone();
    late.consumes = vec!["source".to_string()];
    late.reads = carrier_stage_reads(&late.consumes, &[], &internal_reads);
    let spec = PipelineSpec {
        id: "artifact-only-retention".to_string(),
        stages: vec![source, late],
    };
    let graph = spec.validate().expect("artifact-only graph validates");
    let watch = Arc::new(CarrierWatch::default());
    let mut registry = StageRegistry::new();
    for stage in &spec.stages {
        registry.register(
            stage.impl_key.clone(),
            Arc::new(CarrierStage {
                id: stage.id.clone(),
                cache_policy: stage.cache_disposition,
                empty: Vec::new(),
                capabilities: stage.capabilities.clone(),
                consumes: stage.consumes.clone(),
                carrier_consumes: Vec::new(),
                internal_reads: if stage.id == "late" {
                    internal_reads.clone()
                } else {
                    Vec::new()
                },
                attaches: stage.attaches_graphs.clone(),
                watch: Arc::clone(&watch),
            }),
        );
    }
    let bound = bind(&spec, &graph, &registry);
    ArtifactOnlyPair {
        graph,
        bound,
        watch,
    }
}

#[test]
fn artifact_only_dependency_releases_at_the_producers_own_level() {
    let ArtifactOnlyPair {
        graph,
        bound,
        watch,
    } = artifact_only_pair(Vec::new(), CachePolicy::Recompute);
    let bound = bound.expect("artifact-only graph binds");
    let by_id: std::collections::BTreeMap<&str, &Arc<dyn Stage>> =
        bound.iter().map(|stage| (stage.id(), stage)).collect();
    assert_eq!(
        crate::scheduler::last_consumer_levels(&graph, &by_id),
        std::collections::BTreeMap::from([("source".to_string(), 0)]),
        "an artifact-only dependency can drop after its own production level"
    );

    let dir = tempfile::tempdir().unwrap();
    let mut ctx = RunContext::open_uncached(dir.path(), 2);
    ctx.carrier_retention = crate::scheduler::CarrierRetention::DropAfterLastConsumer;
    let result = run(&graph, &bound, &mut ctx).expect("artifact-only graph runs");
    assert!(result.products["source"].carrier_released);
    assert_eq!(
        watch
            .observed
            .lock()
            .unwrap()
            .get("late")
            .cloned()
            .unwrap_or_default(),
        std::collections::BTreeSet::new(),
        "the source carrier is already gone when its artifact-only consumer runs"
    );
}

/// Cache hydration preserves the generated inventory and pending keyed reads: a path
/// stays served until its keyed reader completes, then expires with the reader.
/// Identical downstream publication remains inherited after the upstream payload expires.
#[test]
fn carrier_release_preserves_fanout_inventory_and_pending_reads() {
    let ArtifactOnlyPair { graph, bound, .. } = artifact_only_pair(
        vec![("source", "pipeline/source.nq")],
        CachePolicy::Persistent,
    );
    let bound = bound.expect("the artifact-only graph binds");
    let dir = tempfile::tempdir().expect("create isolated workspace");
    let mut check_ctx = RunContext::open(dir.path(), 2).expect("open the shared stage cache");
    check_ctx.carrier_retention = crate::scheduler::CarrierRetention::DropAfterLastConsumer;
    let check = run(&graph, &bound, &mut check_ctx).expect("byte reconciliation retains the lane");
    assert!(check.stage_timings.iter().all(|timing| !timing.cached));

    let released = "generated/retention/source.metadata";
    let pending = "generated/retention/source.txt";
    let mut ctx = RunContext::open(dir.path(), 2).expect("reopen the shared stage cache");
    ctx.carrier_retention = crate::scheduler::CarrierRetention::DropAfterLastConsumer;
    ctx.fanout_paths = [released.to_owned(), pending.to_owned()].into();
    let update = run(&graph, &bound, &mut ctx).expect("the keyed reader runs after release");
    assert!(
        update
            .stage_timings
            .iter()
            .any(|timing| timing.stage_id == "source" && timing.cached),
        "the producer must hydrate its output from the stage cache"
    );
    let mut expired = update.released_fanout_paths.clone();
    expired.sort();
    assert_eq!(expired, [released, pending]);
    assert_eq!(update.combined_digest, check.combined_digest);
    assert_eq!(update.receipt_root, check.receipt_root);
    let downstream_receipt = update
        .stage_receipts
        .iter()
        .find(|receipt| receipt.context.stage_id == "late")
        .expect("the downstream receipt is present");
    assert!(
        downstream_receipt
            .logical_artifacts
            .iter()
            .all(|artifact| artifact.identity != released),
        "an independently republished identical artifact remains inherited"
    );
    assert_eq!(
        update.products["late"].artifact(released),
        Some(b"metadata for source".as_slice())
    );
    assert!(check.products["source"].artifact(released).is_some());
    assert!(update.products["source"].artifact(released).is_none());
    assert!(update.products["source"].artifact(pending).is_none());
    assert_eq!(
        update.products["source"].artifact("generated/retention/source.report"),
        Some(b"report for source".as_slice())
    );
}

/// An artifact-only consumer is served an internal artifact only when it declares the
/// read. The declared bytes reach it whether the producer is whole or was released, and
/// survive the producer's own release, under either retention policy; the undeclared
/// case is the previous test, where the consumer asserts the artifact is absent.
#[test]
fn a_declared_internal_read_survives_every_release_of_its_producer() {
    for retention in [
        crate::scheduler::CarrierRetention::DropAfterLastConsumer,
        crate::scheduler::CarrierRetention::RetainAll,
    ] {
        let ArtifactOnlyPair { graph, bound, .. } = artifact_only_pair(
            vec![("source", "pipeline/source.nq")],
            CachePolicy::Recompute,
        );
        let bound = bound.expect("a declared internal read binds");
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = RunContext::open_uncached(dir.path(), 2);
        ctx.carrier_retention = retention;
        let result = run(&graph, &bound, &mut ctx).expect("the declared read is served");
        if retention == crate::scheduler::CarrierRetention::DropAfterLastConsumer {
            let source = &result.products["source"];
            assert!(source.carrier_released);
            assert!(source.artifact("pipeline/source.nq").is_some());
        }
    }
}

/// In a memory-ordered producer run, a skipped sink's declared internal input
/// stays available after carrier release with the same bytes and digest as
/// the retain-all control.
#[test]
fn a_declared_post_run_artifact_stays_borrowable_after_carrier_release() {
    let ArtifactOnlyPair { graph, bound, .. } = artifact_only_pair(
        vec![("source", "pipeline/source.nq")],
        CachePolicy::Recompute,
    );
    let bound = bound.expect("the artifact-only graph binds");
    let sink = bound
        .iter()
        .find(|stage| stage.id() == "late")
        .expect("the graph includes its sink");
    let skip = std::collections::BTreeSet::from(["late".to_owned()]);
    let dir = tempfile::tempdir().expect("fixture directory");
    let mut ctx = RunContext::open_uncached(dir.path(), 2);
    let reference = crate::scheduler::run_without(&graph, &bound, &mut ctx, &skip)
        .expect("retain-all control completes");

    let mut ctx = RunContext::open_producer(dir.path(), 2, crate::scheduler::ReadyOrder::Memory)
        .expect("open memory-ordered producer");
    ctx.retain_post_run_inputs(sink.reads());
    let released = crate::scheduler::run_without(&graph, &bound, &mut ctx, &skip)
        .expect("the post-run input survives");
    assert_eq!(released.combined_digest, reference.combined_digest);
    let source = &released.products["source"];
    assert!(source.carrier_released);
    let expected = reference.products["source"]
        .artifact("pipeline/source.nq")
        .expect("the control published the selected artifact");
    assert_eq!(source.artifact("pipeline/source.nq"), Some(expected));
    assert!(released.retained_artifacts.is_empty());
}

/// Handing a product to an artifact-only consumer copies no byte: the consumer reads the
/// producer's committed and declared internal artifacts at the very address the
/// producer's product holds, whether that product was still whole when the consumer was
/// dispatched (the default retention) or already swapped for its residue (the producer
/// has no carrier reader, so it is released as soon as it is published).
#[test]
fn an_artifact_only_consumer_reads_the_producers_own_bytes() {
    for retention in [
        crate::scheduler::CarrierRetention::RetainAll,
        crate::scheduler::CarrierRetention::DropAfterLastConsumer,
    ] {
        let ArtifactOnlyPair {
            graph,
            bound,
            watch,
        } = artifact_only_pair(
            vec![("source", "pipeline/source.nq")],
            CachePolicy::Recompute,
        );
        let bound = bound.expect("a declared internal read binds");
        let dir = tempfile::tempdir().unwrap();
        let mut ctx = RunContext::open_uncached(dir.path(), 2);
        ctx.carrier_retention = retention;
        let result = run(&graph, &bound, &mut ctx).expect("the declared read is served");
        let source = &result.products["source"];
        assert_eq!(
            source.carrier_released,
            retention == crate::scheduler::CarrierRetention::DropAfterLastConsumer
        );
        let reads = watch.artifact_reads.lock().unwrap();
        for path in ["generated/retention/source.txt", "pipeline/source.nq"] {
            let held = source
                .artifact(path)
                .expect("the producer holds the artifact");
            assert_eq!(
                reads.get(&("late".to_owned(), path.to_owned())).copied(),
                Some(held.as_ptr() as usize),
                "{path} under {retention:?}: the consumer read a copy, not the producer's bytes"
            );
        }
    }
}

#[test]
fn explicit_keep_set_preserves_only_the_named_intermediate_carrier() {
    let dir = tempfile::tempdir().unwrap();
    let spec = retention_chain();
    let graph = spec.validate().expect("retention chain validates");
    let watch = Arc::new(CarrierWatch::default());
    let bound = bind(&spec, &graph, &retention_registry(&spec, &watch)).expect("binds");
    let mut ctx = RunContext::open_uncached(dir.path(), 4);
    ctx.carrier_retention = crate::scheduler::CarrierRetention::DropAfterLastConsumer;
    ctx.retain_carriers(["source"]);

    let result = run(&graph, &bound, &mut ctx).expect("retained-carrier run succeeds");
    assert!(!result.products["source"].carrier_released);
    assert!(result.products["a"].carrier_released);
    assert!(result.products["b"].carrier_released);
    assert!(!result.products["late"].carrier_released);
}

#[test]
fn unknown_retained_carrier_hard_fails_before_execution() {
    let dir = tempfile::tempdir().unwrap();
    let spec = retention_chain();
    let graph = spec.validate().expect("retention chain validates");
    let watch = Arc::new(CarrierWatch::default());
    let bound = bind(&spec, &graph, &retention_registry(&spec, &watch)).expect("binds");
    let mut ctx = RunContext::open_uncached(dir.path(), 4);
    ctx.carrier_retention = crate::scheduler::CarrierRetention::DropAfterLastConsumer;
    ctx.retain_carriers(["stage-typo"]);

    let diag = run(&graph, &bound, &mut ctx).expect_err("unknown keep-set id must fail");
    assert!(
        diag.to_string()
            .contains("retained product `stage-typo` does not name an executed production stage"),
        "{diag}"
    );
    assert!(watch.published.lock().unwrap().is_empty());
}

#[test]
fn skipped_retained_carrier_hard_fails_before_partial_dag_execution() {
    let dir = tempfile::tempdir().unwrap();
    let spec = retention_chain();
    let graph = spec.validate().expect("retention chain validates");
    let watch = Arc::new(CarrierWatch::default());
    let bound = bind(&spec, &graph, &retention_registry(&spec, &watch)).expect("binds");
    let mut ctx = RunContext::open_uncached(dir.path(), 4);
    ctx.carrier_retention = crate::scheduler::CarrierRetention::DropAfterLastConsumer;
    ctx.retain_carriers(["late"]);

    let diag = crate::scheduler::run_targets(
        // gmeow-test-input: synthetic-only
        &graph,
        &bound,
        &mut ctx,
        &std::collections::BTreeSet::from(["source".to_string()]),
    )
    .expect_err("a keep-set stage outside the selected closure must fail");
    assert!(
        diag.to_string()
            .contains("retained product `late` does not name an executed production stage"),
        "{diag}"
    );
    assert!(watch.published.lock().unwrap().is_empty());
}

#[test]
fn selected_post_run_artifact_survives_without_its_carrier() {
    let (reference, _) = run_retention_chain(crate::scheduler::CarrierRetention::RetainAll);
    let dir = tempfile::tempdir().unwrap();
    let spec = retention_chain();
    let graph = spec.validate().unwrap();
    let watch = Arc::new(CarrierWatch::default());
    let bound = bind(&spec, &graph, &retention_registry(&spec, &watch)).unwrap();
    let mut ctx = RunContext::open_uncached(dir.path(), 4);
    ctx.carrier_retention = crate::scheduler::CarrierRetention::DropAfterLastConsumer;
    let selected = ("source".to_owned(), "pipeline/source.nq".to_owned());
    ctx.retained_artifacts.insert(selected.clone());
    let result = run(&graph, &bound, &mut ctx).unwrap();
    assert_eq!(result.combined_digest, reference.combined_digest);
    assert_eq!(result.retained_artifacts.len(), 1);
    assert_eq!(
        result.retained_artifacts[&selected],
        reference.products["source"]
            .artifact("pipeline/source.nq")
            .unwrap()
    );
    assert!(result.products["source"].carrier_released);
    assert!(
        result.products["source"]
            .artifact("pipeline/source.nq")
            .is_none()
    );
    assert_eq!(
        watch.observed.lock().unwrap()["b"],
        std::collections::BTreeSet::from(["a".to_owned()])
    );
}

#[test]
fn selected_post_run_artifact_missing_from_product_hard_fails() {
    let dir = tempfile::tempdir().unwrap();
    let spec = retention_chain();
    let graph = spec.validate().unwrap();
    let watch = Arc::new(CarrierWatch::default());
    let bound = bind(&spec, &graph, &retention_registry(&spec, &watch)).unwrap();
    let mut ctx = RunContext::open_uncached(dir.path(), 4);
    ctx.retained_artifacts
        .insert(("source".to_owned(), "pipeline/missing.json".to_owned()));
    let error = run(&graph, &bound, &mut ctx).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("required post-run artifact `pipeline/missing.json` is missing")
    );
}

#[test]
fn selected_post_run_artifact_requires_an_executed_stage() {
    let dir = tempfile::tempdir().unwrap();
    let spec = retention_chain();
    let graph = spec.validate().unwrap();
    let watch = Arc::new(CarrierWatch::default());
    let bound = bind(&spec, &graph, &retention_registry(&spec, &watch)).unwrap();
    for stage in ["unknown", "late"] {
        let mut ctx = RunContext::open_uncached(dir.path(), 4);
        ctx.retained_artifacts
            .insert((stage.to_owned(), "pipeline/report.json".to_owned()));
        let error = crate::scheduler::run_targets(
            // gmeow-test-input: synthetic-only
            &graph,
            &bound,
            &mut ctx,
            &std::collections::BTreeSet::from(["source".to_owned()]),
        )
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("does not name an executed production stage")
        );
        assert!(watch.published.lock().unwrap().is_empty());
    }
}

#[test]
fn carrier_retention_is_bounded_by_the_live_frontier() {
    let (result, watch) =
        run_retention_chain(crate::scheduler::CarrierRetention::DropAfterLastConsumer);

    // ── The LIVE bound: at every stage's execution instant, the only carriers still
    //    resident are those with a consumer that has not yet run. Recorded from inside
    //    the run, so it pins the drop's TIMING, not merely its end state. A regression
    //    to the one-off `stage-source-load` span special case reds here: `source` would
    //    still be live when `b` runs and `a` when `late` runs.
    let observed = watch.observed.lock().unwrap().clone();
    assert_eq!(
        observed.get("a").cloned().unwrap_or_default(),
        std::collections::BTreeSet::from(["source".to_string()]),
        "when `a` runs, only its own upstream `source` has been published and it is live"
    );
    assert_eq!(
        observed.get("b").cloned().unwrap_or_default(),
        std::collections::BTreeSet::from(["a".to_string()]),
        "when `b` runs, `source` (last consumer `a`, level 1) is ALREADY released"
    );
    assert_eq!(
        observed.get("late").cloned().unwrap_or_default(),
        std::collections::BTreeSet::from(["b".to_string()]),
        "when `late` runs, both `source` and `a` are released; only `b` is still live"
    );

    // ── The end state: exactly the consumed stages are released; the output is not.
    let released: std::collections::BTreeSet<&str> = result
        .products
        .values()
        .filter(|p| p.carrier_released)
        .map(|p| p.stage_id.as_str())
        .collect();
    assert_eq!(
        released,
        std::collections::BTreeSet::from(["source", "a", "b"]),
        "every stage with a consumer is released; a run output never is"
    );
    assert_eq!(
        watch.live(),
        std::collections::BTreeSet::from(["late".to_string()]),
        "only the run output's dataset survives the run"
    );

    // ── What a released product still owes the post-run reconcile, and what it does not.
    for id in ["source", "a", "b"] {
        let product = &result.products[id];
        assert_eq!(
            product.bundle().dataset().owned_quads().count(),
            0,
            "{id}: the released product's physical tombstone has no frozen dataset"
        );
        assert!(
            product.artifact(&format!("pipeline/{id}.nq")).is_none(),
            "{id}: the INTERNAL dataflow artifact is released"
        );
        assert_eq!(
            product.artifact(&format!("generated/retention/{id}.txt")),
            Some(id.as_bytes()),
            "{id}: the COMMITTED artifact survives for the reconcile, byte-exact"
        );
    }
    let late = &result.products["late"];
    assert_eq!(
        late.dataset().owned_quads().count(),
        1,
        "the run output keeps its whole carrier"
    );
    assert!(
        late.artifact("pipeline/late.nq").is_some(),
        "the run output keeps even its internal artifacts"
    );

    // ── The memory record: a hosted run that dies part-way is read from these, so
    //    every executed stage must have a dispatch and a publication record, every
    //    released producer a release record naming what the release removed, and the
    //    run output none.
    use crate::memory_record::MemoryEvent;
    let events = |stage: &str, event: MemoryEvent| -> Vec<&crate::memory_record::MemoryRecord> {
        result
            .memory
            .iter()
            .filter(|made| made.stage_id == stage && made.event == event)
            .collect()
    };
    assert!(
        result
            .memory
            .windows(2)
            .all(|pair| pair[0].seq < pair[1].seq),
        "records are returned in the order they were made"
    );
    for id in ["source", "a", "b", "late"] {
        let dispatch = events(id, MemoryEvent::Dispatch);
        let complete = events(id, MemoryEvent::Complete);
        assert_eq!(dispatch.len(), 1, "{id}: one dispatch record");
        assert_eq!(complete.len(), 1, "{id}: one publication record");
        assert!(dispatch[0].seq < complete[0].seq, "{id}: dispatched first");
        let published = complete[0]
            .product
            .expect("a published product is measured");
        assert_eq!(published.quads, 1, "{id}: the published carrier's dataset");
        if id == "late" {
            // The run output is never released, so its dataset is still the published one.
            assert_eq!(
                published.dataset_payload_bytes,
                u64::try_from(late.dataset().rdf_payload_bytes()).unwrap(),
                "the record carries the dataset's own payload accounting"
            );
        }
        assert!(!published.carrier_released);
        assert!(published.committed_lane_bytes > 0 && published.internal_lane_bytes > 0);
    }
    for id in ["source", "a", "b"] {
        let release = events(id, MemoryEvent::Release);
        assert_eq!(release.len(), 1, "{id}: one release record");
        let freed = release[0]
            .released
            .expect("a release names what it removed");
        assert_eq!(freed.quads, 1, "{id}: the released dataset is counted");
        assert!(freed.internal_lane_bytes > 0, "{id}: internal artifacts go");
        assert_eq!(
            freed.committed_lane_bytes, 0,
            "{id}: committed artifacts stay"
        );
        let residue = release[0].product.expect("the residue is measured");
        assert!(residue.carrier_released && residue.quads == 0);
    }
    assert!(
        events("late", MemoryEvent::Release).is_empty(),
        "a run output is never released"
    );
    // Freed pages are returned once for each stage, after its publication and after
    // every release its completion caused, and the record carries the resident size on
    // both sides of the return. It measures the process only, never a product.
    for id in ["source", "a", "b", "late"] {
        let reclaim = events(id, MemoryEvent::Reclaim);
        assert_eq!(reclaim.len(), 1, "{id}: one return of freed pages");
        let made = reclaim[0];
        assert!(events(id, MemoryEvent::Complete)[0].seq < made.seq);
        let returned = made
            .reclaim
            .expect("a return names its resident size before");
        assert_eq!(
            returned.rss_before_kib.is_some(),
            made.process.rss_kib.is_some(),
            "{id}: the resident size is read on both sides of the return, or on neither"
        );
        assert!(made.phase.is_none() && made.product.is_none() && made.released.is_none());
    }
    let last_release = result
        .memory
        .iter()
        .rposition(|made| made.event == MemoryEvent::Release)
        .expect("the chain releases carriers");
    assert_eq!(
        (
            result.memory[last_release + 1].stage_id.as_str(),
            result.memory[last_release + 1].event
        ),
        ("late", MemoryEvent::Reclaim),
        "the return follows the releases the same completion caused"
    );
    assert!(
        result
            .memory
            .iter()
            .filter(|made| made.event != MemoryEvent::Reclaim)
            .all(|made| made.reclaim.is_none()),
        "only a return of freed pages carries its figures"
    );
}

#[test]
fn releasing_carriers_changes_no_byte_the_run_produces() {
    let (dropped, _) =
        run_retention_chain(crate::scheduler::CarrierRetention::DropAfterLastConsumer);
    let (retained, retained_watch) =
        run_retention_chain(crate::scheduler::CarrierRetention::RetainAll);

    // The SAME fixture under RetainAll observes the opposite: every published carrier
    // is still live at every later stage's instant, and all four survive the run. This
    // is what makes the drop profile's live-frontier assertions load-bearing rather
    // than an artefact of the fixture (a weak that died for some other reason).
    let retained_observed = retained_watch.observed.lock().unwrap().clone();
    assert_eq!(
        retained_observed.get("late").cloned().unwrap_or_default(),
        std::collections::BTreeSet::from(["source".to_string(), "a".to_string(), "b".to_string()]),
        "under RetainAll every upstream carrier is still resident when `late` runs"
    );
    assert_eq!(
        retained_watch.live(),
        std::collections::BTreeSet::from([
            "source".to_string(),
            "a".to_string(),
            "b".to_string(),
            "late".to_string(),
        ]),
        "under RetainAll every carrier survives the whole run"
    );
    assert!(
        retained
            .memory
            .iter()
            .all(|made| made.event != crate::memory_record::MemoryEvent::Release),
        "RetainAll makes no release record"
    );

    assert_eq!(
        dropped.combined_digest, retained.combined_digest,
        "the determinism witness is identical under both retention profiles"
    );
    assert!(
        retained.products.values().all(|p| !p.carrier_released),
        "RetainAll releases nothing"
    );
    for (id, retained_product) in &retained.products {
        let dropped_product = &dropped.products[id];
        assert_eq!(
            dropped_product.digest, retained_product.digest,
            "{id}: a released product keeps its digest verbatim — it is the identity \
             witness of the carrier that was released, never a fold over the residue"
        );
        let committed = |p: &StageProduct| -> std::collections::BTreeMap<String, Vec<u8>> {
            p.artifacts()
                .into_iter()
                .filter(|(path, _)| !path.starts_with(crate::bundle::INTERNAL_ARTIFACT_PREFIX))
                .collect()
        };
        assert_eq!(
            committed(dropped_product),
            committed(retained_product),
            "{id}: every committed artifact byte survives the release"
        );
    }
}

/// A declared dataset read that the consumer never makes fails the run, and the message
/// names the consumer, the producer and the declaration to remove.
#[test]
fn a_declared_input_that_a_stage_ignores_fails_the_run() {
    let mut s = diamond();
    let a = s
        .stages
        .iter_mut()
        .find(|stage| stage.id == "a")
        .expect("the diamond contains stage a");
    a.reads.insert(
        "source".to_owned(),
        std::iter::once(crate::reads::Read::Dataset).collect(),
    );
    let g = s.validate().unwrap();
    let reg = registry_for(
        &s,
        vec![
            fake("source", &[]),
            fake("a", &["source"]),
            fake("b", &["source"]),
            fake("sink", &["a", "b"]),
        ],
    );
    let bound = bind(&s, &g, &reg).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut ctx = RunContext::open_uncached(dir.path(), 2);
    let text = run(&g, &bound, &mut ctx)
        .map(|result| result.products.len())
        .expect_err("an ignored declared input fails the run")
        .to_string();
    assert!(
        text.contains("a declares it reads the dataset of source and never did"),
        "{text}"
    );
}

/// A product that no stage declares an edge from, that holds no committed artifact and
/// attaches no graph fails the run as a dead product; the terminal sink is an exit.
#[test]
fn a_product_nothing_reads_fails_as_a_dead_product() {
    let s = PipelineSpec {
        id: "pipeline-build".to_string(),
        stages: vec![
            spec("source", &[]),
            spec("orphan", &["source"]),
            spec("sink", &["source"]),
        ],
    };
    let g = s.validate().unwrap();
    let reg = registry_for(
        &s,
        vec![
            fake("source", &[]),
            fake("orphan", &["source"]),
            fake("sink", &["source"]),
        ],
    );
    let bound = bind(&s, &g, &reg).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut ctx = RunContext::open_uncached(dir.path(), 2);
    let text = run(&g, &bound, &mut ctx)
        .map(|result| result.products.len())
        .expect_err("a dead product fails the run")
        .to_string();
    assert!(text.contains("1 dead product(s)"), "{text}");
    assert!(text.contains("orphan is a dead product"), "{text}");
    assert!(!text.contains("sink is a dead product"), "{text}");
}

/// A validation gate holds no artifact and nothing reads it, yet it is an exit: the
/// verdict is its output, so it is not reported as a dead product.
struct GateStage;

impl Stage for GateStage {
    fn id(&self) -> &str {
        "gate"
    }
    fn output_family(&self) -> crate::node::OutputFamily {
        crate::node::OutputFamily::Generated
    }
    fn consumes(&self) -> &[String] {
        &[]
    }
    fn verdict_gate(&self) -> bool {
        true
    }
    fn impl_version(&self) -> &str {
        "v1"
    }
    fn run(&self, _input: StageInput<'_>) -> Result<StageOutput, gmeow_errors::Diag> {
        Ok(StageOutput::new(StageProduct::new("gate", "ok")))
    }
}

#[test]
fn a_validation_gate_is_an_exit_not_a_dead_product() {
    let s = PipelineSpec {
        id: "pipeline-build".to_string(),
        stages: vec![spec("gate", &[]), spec("sink", &[])],
    };
    let g = s.validate().unwrap();
    let mut reg = StageRegistry::new();
    reg.register(
        "impl:gate".to_string(),
        Arc::new(GateStage) as Arc<dyn Stage>,
    );
    reg.register("impl:sink".to_string(), fake("sink", &[]));
    let bound = bind(&s, &g, &reg).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut ctx = RunContext::open_uncached(dir.path(), 2);
    run(&g, &bound, &mut ctx).expect("a gate with no reader is an exit");
}
