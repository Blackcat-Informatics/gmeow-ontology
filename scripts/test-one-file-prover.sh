#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
# SPDX-License-Identifier: AGPL-3.0-only

set -euo pipefail

repo_root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
staged=$(realpath "${1:-$repo_root/dist/bin/gmeow}")
if [[ ! -x "$staged" ]]; then
    printf 'Stage the portable gmeow binary before running this test: %s\n' "$staged" >&2
    exit 1
fi
for tool in bwrap jq; do
    if ! command -v "$tool" >/dev/null; then
        printf 'The portable CLI test requires %s.\n' "$tool" >&2
        exit 1
    fi
done
test -r "$repo_root/Makefile"

# Bind the candidate and its request as individual files. The child first
# verifies that it cannot read the checkout by its original absolute path.
run_blinded() {
    bwrap --unshare-all --die-with-parent --clearenv \
        --ro-bind /usr /usr --ro-bind /lib /lib --ro-bind /lib64 /lib64 \
        --dev /dev --proc /proc --dir /work --chdir /work \
        --ro-bind "$staged" /work/gmeow --ro-bind-data 3 /work/request.logic.ttl \
        --ro-bind-data 4 /work/check-and-run.sh --ro-bind-data 5 /work/request.json \
        /usr/bin/bash --noprofile --norc /work/check-and-run.sh "$repo_root" "$@" \
        3<<'REQUEST' 4<<'SANDBOX' 5<<'GOAL'
@prefix logic: <https://blackcatinformatics.ca/logic/> .
@prefix ex: <https://example.org/prove/> .
ex:A logic:disjointWith ex:B .
ex:a logic:instanceOf ex:A, ex:B .
REQUEST
set -euo pipefail
if [[ -r "$1/Makefile" ]]; then
    printf 'The checkout is readable inside the consumer sandbox.\n' >&2
    exit 1
fi
shift
exec /work/gmeow "$@"
SANDBOX
{
  "premises": [],
  "goal": {
    "subject": {"Iri": "urn:gmeow:packaged-prover:individual"},
    "predicate": "https://blackcatinformatics.ca/logic/instanceOf",
    "object": {"Iri": "urn:gmeow:packaged-prover:class"}
  }
}
GOAL
}

if ! proof=$(run_blinded prove request.logic.ttl --format json) ||
    ! jq -e '.verdict == "inconsistent" and any(.refutations[]; .engine == "native" and (.premises | length) > 0)' <<<"$proof" >/dev/null; then
    printf 'The packaged prover did not report a native refutation.\n%s\n' "$proof" >&2
    exit 1
fi

if ! canon=$(run_blinded prove request.json --max-steps 1 --format json) ||
    ! jq -e '
        .profile == "gmeow-canon-positive-ground-binary-v1" and
        .verdict == "not-decided" and has("goal_evidence") and .goal_evidence == null and
        (.prepared_bytes | type == "number" and . > 0) and
        ([.bundle_blake3, .prepared_blake3, .preparation_identity, .binding.selection.identity, .input_contract]
            | all(.[]; test("^[a-f0-9]{64}$")))
    ' <<<"$canon" >/dev/null; then
    printf 'The packaged prover did not report an undecided goal against the embedded canon.\n%s\n' "$canon" >&2
    exit 1
fi

canon_failure_status=0
canon_failure=$(run_blinded prove request.json --max-steps 1 --format json --evidence-out /dev/null) ||
    canon_failure_status=$?
if [[ "$canon_failure_status" != 5 ]] ||
    ! jq -e '
        .verdict == "execution-failure" and .decision == "execution-failure" and
        any(.diagnostics[]; .code == "EVIDENCE_WRITE_FAILED")
    ' <<<"$canon_failure" >/dev/null ||
    ! cmp -s <(jq -S .completed <<<"$canon_failure") <(jq -S . <<<"$canon"); then
    printf 'The packaged prover did not retain its completed report after evidence output failed.\n%s\n' "$canon_failure" >&2
    exit 1
fi

if ! digests=$(run_blinded gmn digest request.logic.ttl --format json) ||
    ! jq -e '[.codebook_digest, .content_digest] | all(.[]; test("^blake3:[a-f0-9]{64}$"))' <<<"$digests" >/dev/null; then
    printf 'The packaged GMN command did not report both digests.\n%s\n' "$digests" >&2
    exit 1
fi
