<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca> -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# External openEHR blood pressure validation

Check whether the same validator accepts the original composition and its
[embedded projection](../../slices/grounding/logic/design/correspondence/usecase_openehr_bloodpressure.md)
under the supplied `Blutdruck.opt`. Both use the
[shared composition fixtures](../../slices/grounding/logic/design/correspondence/fixtures/README.md).
The Genkidata template is vendored under Apache-2.0. See `Blutdruck.opt.license`.

These standalone probes require external infrastructure. The Rust correspondence
tests exercise the selected RM paths, both bound carriers and decimal intervals.
Only an external run supplies a result for the selected validator.

## EHRbase

Install Docker and Docker Compose. From the repository root run

```sh
make -C validations/openehr-bloodpressure validate
```

This starts EHRbase and Postgres, uploads the template, creates an EHR and posts
both compositions. The `up`, `probe` and `down` targets expose the individual
steps. After a failure, run the `down` target to remove this lane's containers
and volumes.

## Archie

Install a JVM and [jbang](https://www.jbang.dev/). From the repository root run

```sh
make -C validations/openehr-bloodpressure validate-archie
```

The `archie_probe.java` script uses the Archie version selected by its dependency
declaration. It loads the OPT and parses both compositions, then requires zero
validation messages for each.

## Evidence and limits

Record the exact EHRbase image digest or Archie version, the SHA-256 digests of
the OPT and both composition files and the result from `result.txt` together.
`PASS` records acceptance of those two artifacts. `BOUNDARY` identifies a
rejected input or operation. A missing result or an unsuccessful invocation
provides no evidence of acceptance.

The embedded projection carries Turtle in `feeder_audit.original_content`.
An accepting validator cannot determine whether a deployment permits the
originating feeder's slot to carry that information. The correspondence also
supports a separate digest-bound witness when the slot is reserved or occupied.
