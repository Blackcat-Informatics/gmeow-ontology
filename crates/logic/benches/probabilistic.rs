// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Benchmark exact weighted model counting. Seventeen independent facts with
//! nonzero probabilities exercise all 131,072 choices. The evaluator shares
//! exact partial products between branches as it computes the marginal of a
//! goal that any true fact entails.

use gmeow_logic::probabilistic::evaluate;
use gmeow_logic::query_ir::parse_query_program;
use gmeow_logic::store::WorldStore;
use thin_rust_testkit::bench::Bench;
use thin_rust_testkit::{bench_group, bench_main};

const PROFILE: &str = "https://blackcatinformatics.ca/logic/ProbabilisticProfile";
const WORLD: &str = "https://example.org/prob/world";
const BASE: &str = "https://example.org/prob/";

/// Build a probabilistic program with `n` independent `probability(...)` facts
/// and a Horn rule for each fact that derives the same predicate.
fn build_program_src(n: usize) -> String {
    let mut src = format!(
        ":- prefix(ex, '{BASE}').\n\
         :- probability_model(full_independence).\n"
    );
    // Cycle from 0.30 to 0.70 in exact steps of 0.05.
    for i in 0..n {
        let hundredths = 30 + (i % 9) * 5;
        src.push_str(&format!(
            ":- probability(ex:f{i}(ex:s, ex:on), 0.{hundredths}).\n"
        ));
    }
    // wet :- f_i  for each i  → noisy-OR over all facts (every choice that
    // turns on any fact derives ex:wet, exercising the closure + binding path).
    for i in 0..n {
        src.push_str(&format!("ex:wet(S, ex:on) :- ex:f{i}(S, ex:on).\n"));
    }
    src.push_str("?- ex:wet(ex:s, X).\n");
    src
}

fn bench_evaluate(c: &mut Bench) {
    // 17 independent facts → 2^17 = 131_072 total choices.
    let n = 17usize;
    let src = build_program_src(n);
    let prog = parse_query_program(&src).expect("parse probabilistic program");
    let store = WorldStore::new().expect("an empty world store supports independent facts");

    let mut group = c.benchmark_group("probabilistic_evaluate");
    // ADVISORY-ONLY (measurement doctrine): wall-clock is report-only and NEVER gates
    // `make check`, so the reduced sample_size is a runtime economy, not a gate risk.
    group.sample_size(10);
    group.bench_function(format!("noisy_or_{n}_indep_facts"), |b| {
        b.iter(|| {
            let ans = evaluate(&store, WORLD, &prog, PROFILE, None).expect("evaluate");
            std::hint::black_box(ans)
        });
    });
    group.finish();
}

bench_group!(benches, bench_evaluate);
bench_main!(benches);
