<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# CI fixture production and transfer

Corpus production uses the authenticated O3/full-LTO producer. Test compilation
starts independently and cannot produce corpus fixtures. The hosted lane runs two cold
generations on pushes to `main`, on the nightly schedule and on pull requests labelled
`generation`; neither generation restores an action cache. Each independent `generation`
job has a 240-minute whole-job budget. The
`fixture-prefix` job has a 180-minute budget because it owns the cold 30-action
producer-independent prefix before it can publish reusable receipts. On the hosted
lane that job is disabled (`if: ${{ false }}`), so the jobs that need its receipts do not run there.

| Job | Required inputs | Responsibility |
| --- | --- | --- |
| `rust-prebuild` | Canonical Rust sources | Compile the producer-independent workspace test inventory. |
| `fixture-prefix` | Authenticated producer executable and receipt | Produce the selected stable-stage receipts and compact source-artifact actions, then publish the prefix once. |
| `fixture-complete` | Prefix selector and action artifact; authenticated generated tree and bundle | Produce slice-specification, docs, and bundle-derived actions, then finalize the selector. |
| `rust-archive` | Rust build products; complete selector and action artifact; exact bundle import | Verify the selected corpus read-only, finish consumer compilation, and authenticate one nextest archive. |

Slice specifications consume the generated validation and constraint shapes, so
they run after the authenticated generated tree arrives. Their completed actions
remain independently reusable; moving their job earlier cannot remove that input
dependency.

An action cache accelerates a producer. Its absence means that producer computes
the requested actions. A fixture artifact transfers the exact output required by
a downstream consumer. Its absence is an error. Neither archive construction nor
a test runner may turn a missing artifact into another corpus production pass
(Principles 4, 7, and 17).

Each fixture producer exports the SHA-256 of its finalized selector as a job
output. The next job requires that exact digest before loading any selected
action. Read-only verification then authenticates the recorded action contexts,
receipts, blobs, source identity, and producer profile. The final nextest archive
receipt binds the same selector and the optimized executable's receipt. Cache
keys never stand in for those checks.

Source-artifact exports bind the exact parent stage action, receipt, product,
implementation and artifact commitment. Prefix completion retains those selected
exports alongside documentation and bundle actions. Every selected operation,
including exhaustive conformance production, prepares its complete selector in
memory and publishes once after all work and requested telemetry succeed. A failed
phase preserves the previous selector bytes. Lazy bundle-artifact admissions reuse
authenticated hits without hydration; misses share the producer's native dataset
and decoded archive bodies. Tests have no extraction or production fallback.

Successful update runs record reusable closure receipts in
`.cache/gmeow-sync/stage-fixture-candidate-v2.json`. This candidate is separate
from the finalized test selector; only the explicit fixture producer publishes
that selector. Ordinary synchronization cannot replace its bundle-import or docs
or source-artifact actions or invalidate a digest already handed to a runner. Before reusing a
candidate, the producer rebinds the current DAG, rehashes every declared raw input,
rederives action contexts, and authenticates the recorded stable products.
Retaining these small closure receipts avoids reconstructing uncached cumulative
carriers merely to discover reusable outputs. A candidate miss causes explicit
production; the runner selector is never used as a candidate fallback.

Only producer jobs restore candidates. Their action caches contain the candidate
and bounded actions, never a finalized selector. The completion job downloads the
required current-run prefix artifact after restoring its cache; that artifact
also carries the prefix's current candidate for the completed producer cache.
Archive and test jobs consume the final required artifact and its exact selector
digest. They never restore the producer candidate.

GitHub caches are immutable. Prefix and complete producers therefore restore
reusable stores and explicitly save under separate, fresh run/attempt keys.
Restore order prefers complete stores before prefix stores at the current source
revision, then complete and prefix stores from compatible revisions. This keeps
work from an interrupted current revision reachable even when an older revision
has a complete cache. Each action's own content key determines admissible reuse.
A newly completed action is published atomically by its producer, and CI saves
these bounded receipts even if a later action fails. Only a successful producer
can publish its finalized selector artifact. Cumulative carrier snapshots are
never transferred or cached.

The cold generations, fixture producers, archive, and test shards retain separate
timing evidence. A warm action hit must authenticate the same product identity;
changed inputs recompute only their dependent actions, while corruption fails.
The cache is bounded by the shared action store's quota and reachability rules.
