<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# GMEOW Mathematics — The Ingestion Bridges

[Grounding](../../README.md) · [Mathematics](../docs.md) · [Logic](../../logic/docs.md) · [Language](../../lang/docs.md)

## Purpose

The [runtime contract](MATHEMATICS-RUNTIME.md) distinguishes a source artifact,
a structural interpretation of selected constructs and the result of running the
source. The commands `gmeow math lift-r`, `lift-onnx` and `lift-proof` address
the second task. Use the [acceptance records](../examples/flagship-acceptance.ttl)
to find a concrete case for each bridge. A supported example establishes no
coverage for arbitrary programs, models or proof assistants.

## The R → `math:` bridge — the R flagship

Core classes: `math:RIngestRun` (a `gmeow:Activity`), `math:RModelLift`, and the target `math:`
objects it produces.

R distinguishes [parsing from evaluation](https://stat.ethz.ch/R-manual/R-devel/library/base/html/parse.html)<!-- cite:math-r-parse -->.
In [a model formula](https://stat.ethz.ch/R-manual/R-devel/library/stats/html/formula.html)<!-- cite:math-r-formula -->,
`y ~ a + b` specifies terms. In `y ~ I(a + b)` the sum is arithmetic. A lift
that preserves the same two identifiers while losing that distinction changes
the model. Use these intended correspondences only within the selected profile.

- data frames → `math:DatasetMatrix` descriptions held by reference; vectors/matrices → `math:Vector`/`math:Matrix`;
- a supported formula → a `math:ModelFormula` tree with explicit roles and binding context;
- `lm`/`glm`/`lmer` → source-described `math:StatisticalModel`/`math:FittedModel` resources with represented formula/data links;
- `rnorm`/`dbinom`/… → `math:Distribution` with family and parameterization;
- arithmetic/transforms → `math:ApplicationExpression`s; control flow and general computation → `logic:`.

These are source-structure lifts, not execution of an R fitting engine. The inspected dataset
emitter supplies type, label and ingest provenance without loading or authenticating the external
payload. A binder and slots alone do not establish response/predictor-role preservation, and a
formula/data link does not establish complete fitting-option identity. Those source distinctions
must be preserved or explicitly refused or accounted for under a selected loss contract, without
silently identifying different specifications. Missing supplied parameters alone establish neither
nonparametricity nor a completely specified probability law.

The [broom output roles](https://broom.tidymodels.org/)<!-- cite:math-broom-output -->
distinguish component, model and observation summaries. Candidate targets include
`math:Estimate`, `math:FittedModel` and `math:Residual`. The
R residual path emits one fit-keyed residual resource with type and `math:residualOf` linkage; it
does not compute or supply a per-observation residual inventory or preserve every requested
residual variant. Source-described linkage is not evidence of numeric differences, observation
identity, variant preservation or diagnostic execution.

## The ONNX → `math:` bridge — the AI-self-structure flagship (ingestion)

Core classes: `math:ONNXIngestRun` (a `gmeow:Activity`) producing a `math:TensorComputationGraph`
([`MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md`](MATHEMATICS-LINEAR-ALGEBRA-AND-LEARNING.md)).

The [ONNX IR specification](https://onnx.ai/onnx/repo-docs/IR.html)<!-- cite:math-onnx-input -->
assigns operator-set imports to the model. An initializer can supply a default input
value or a constant. Its presence alone establishes no learned weight.

Represent a supported node as a `math:ApplicationExpression` with ordered tensor
inputs and outputs. Preserve operator domain and version when interpreting the node.
Use `math:WeightTensor` in a `math:ParameterSpace` only with evidence for that role.
Preserve source metadata as attributed data. A description of architecture gives no
evidence of training history, numerical equivalence or predictive quality.

## Proof-as-process — the complex-proofs flagship

Core classes: `math:ProofIngestRun` (a `gmeow:Activity`), `math:ProofDependencyGraph`, binding the
proof layer of [`MATHEMATICS-EXPRESSIONS.md`](MATHEMATICS-EXPRESSIONS.md) to `logic:`'s teleology and
transaction layers.

A supported declaration graph supplies candidate steps and dependencies for
`math:Proof`, `math:ProofStep` and `math:dependsOnAxiom`. Model the search effort
separately, with goals, actions and provenance. A dependency edge records which
declaration a step uses. It cannot show that the step type-checks.

For example, [Lean’s elaboration and kernel checking](https://lean-lang.org/doc/reference/latest/Elaboration-and-Compilation/)<!-- cite:math-lean-kernel -->
distinguish producing a term from checking it. Record a `math:FormalVerificationResult`
only for an actual check, with the system, input and outcome. A graph imported without
a corresponding verification observation carries no claim of proof acceptance.

## The shared bridge contract

The [module](../module.ttl) places all three run types under `math:IngestRun`, a
`gmeow:Activity`. Require `math:parseSource`, `logic:instantiatesSchema`,
`logic:instantiatesPlan` and `math:ingestCorrespondence`. Record the output
separately from the run and from observations made about that output.

Apply the [correspondence calculus](../../logic/design/LOGIC-CORRESPONDENCE.md)
to the particular transfer. For a claimed mnemomorphism, identify the retained
information and show how the return leg uses it to recover the declared source
distinctions. A source link alone supplies neither a return operation nor a proof
of recovery. Record any admitted loss. Refuse unsupported constructs with a
diagnostic rather than publishing an opaque string as the requested structure.

## Shape and lint gates

Catalogued in [`MATHEMATICS-CONFORMANCE.md`](MATHEMATICS-CONFORMANCE.md): a bridge run is a
`gmeow:Activity`; it retains `math:parseSource` and records loss; it splits content across `math:`/
`logic:`; and it raises `math:UnliftableIngest` (never a degraded artifact) on anything it cannot
lift.

## Competency questions

1. From which R script (and at what fidelity) was this model lifted, what did it lose, and what did it
   route to `logic:`?
2. What tensor computation graph and parameter space did this ONNX model lift into?
3. What proof dependency DAG underlies this theorem, and how does its proof decompose into sub-goals
   and steps?
4. Which ingests hard-failed as unliftable, and with what diagnostic?
5. Which bridge results are held as observations, by which activity and vantage?
