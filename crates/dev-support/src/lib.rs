// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! `gmeow-dev-support` — the leaf helpers every `gmeow-dev` command module shares.
//!
//! The console convention and repo-root resolution ([`dev_common`]), the developer
//! CLI's diagnostic kinds ([`error`]) and the diagnostics-artifact writer
//! ([`diagnostics_rail`]). The crate sits below the command crates so each of them
//! compiles as its own unit.

pub mod dev_common;
pub mod diagnostics_rail;
pub mod error;
