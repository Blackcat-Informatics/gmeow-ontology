// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! `gmeow-dev-slice-quality` — the `gmeow-dev slice-quality*` command bodies.
//!
//! The repository-wide scoring sweep, the monotonic floor and ceiling gates, the
//! seed lanes, the projection-debt report and the relocation preview. The clap
//! surface and dispatch stay in `gmeow-dev-cli`; this crate holds the bodies so the
//! command surface compiles as smaller units.

pub mod dev_slice_quality;
