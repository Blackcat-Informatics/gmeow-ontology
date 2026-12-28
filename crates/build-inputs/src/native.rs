// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

mod json;

use crate::{Result, checked_path, digest, fail};
use std::collections::BTreeMap;
use std::path::Path;

const NATIVE_ROOTS: &[&str] = &[
    "crates/logic/src/lib.rs",
    "crates/logic-compile/src/lib.rs",
    "crates/term-arena/src/lib.rs",
    "crates/ns/src/lib.rs",
];

/// The exact directory observation emitted by the native build script. A missing
/// configuration directory is observed through its parent so its creation is seen.
pub(crate) fn configuration_watch_owner(workspace: &Path) -> Result<String> {
    let directory = workspace.join(".cargo");
    match std::fs::symlink_metadata(&directory) {
        Ok(_) => {
            let directory = checked_path(workspace, Path::new(".cargo"))?;
            if !directory.is_dir() {
                return Err(fail("native Cargo configuration owner is not a directory"));
            }
            Ok(".cargo".into())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(fail(format!("read {}: {error}", directory.display()))),
    }
}

/// The immutable upstream source behind native datatype and entailment semantics.
/// Reading this contract performs no compiler or host discovery.
///
/// # Errors
/// Refuses a substrate declared from a registry, or without a full revision.
pub fn native_substrate_source(workspace: &Path) -> Result<String> {
    let NativeSelection {
        repository,
        revision,
    } = native_selection(workspace)?;
    Ok(format!("{repository}#{revision}"))
}

/// The repository and full revision that own the native substrate.
struct NativeSelection {
    repository: String,
    revision: String,
}

/// Compare actual macro provenance with the selected substrate revision, which
/// owns every package of the monorepo.
pub(crate) fn matches_native_json_owner(
    workspace: &Path,
    owner: &crate::json_macros::Owner,
) -> Result<bool> {
    let NativeSelection {
        repository,
        revision,
    } = native_selection(workspace)?;
    Ok(owner.source == format!("git+{repository}?rev={revision}"))
}

/// Resolve the declared substrate to one immutable Git revision.
fn native_selection(workspace: &Path) -> Result<NativeSelection> {
    let manifest =
        std::fs::read_to_string(checked_path(workspace, Path::new("Cargo.toml"))?).map_err(fail)?;
    let manifest: gmeow_toml_value::Value =
        gmeow_toml_value::Value::parse(&manifest).map_err(fail)?;
    let dependency = manifest
        .get("workspace")
        .and_then(|workspace| workspace.get("dependencies"))
        .and_then(|dependencies| dependencies.get("purrdf"))
        .ok_or_else(|| fail("native substrate requires workspace.dependencies.purrdf"))?;
    if let Some(fields) = dependency.as_table()
        && fields.keys().any(|key| {
            !matches!(
                key.as_str(),
                "git" | "rev" | "version" | "features" | "default-features" | "optional"
            )
        })
    {
        return Err(fail(
            "native substrate has an unsupported source selector or package override",
        ));
    }
    let git = dependency
        .get("git")
        .and_then(gmeow_toml_value::Value::as_str);
    let revision = dependency
        .get("rev")
        .and_then(gmeow_toml_value::Value::as_str);
    if dependency.get("git").is_none() && dependency.get("rev").is_none() {
        return Err(crate::json_macros::registry_refusal("purrdf"));
    }
    match (git, revision) {
        (Some(git), Some(revision))
            if !git.is_empty()
                && !git.chars().any(char::is_whitespace)
                && revision.len() == 40
                && revision.bytes().all(|byte| byte.is_ascii_hexdigit()) =>
        {
            Ok(NativeSelection {
                repository: git.into(),
                revision: revision.to_ascii_lowercase(),
            })
        }
        _ => Err(fail(
            "native substrate requires a Git URL and full immutable revision",
        )),
    }
}

/// Resolve the native kernel's production module paths for an offline extraction
/// plan. This does not admit any source identity or produce a semantic digest.
pub fn native_extraction_paths(workspace: &Path) -> Result<Vec<String>> {
    crate::modules::extraction_paths(workspace, NATIVE_ROOTS)
}

/// Portable semantic source contract, deliberately independent of a Cargo profile,
/// target or selected feature set. Every non-test branch of the canonical kernel's
/// module declarations belongs to this contract, on native and WebAssembly alike.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeSources {
    /// Complete selected file bytes, represented by their SHA-256 digests.
    pub files: BTreeMap<String, String>,
    /// External modules excluded by their actual test/documentation cfg ownership.
    /// Their contents never enter the semantic digest.
    pub excluded: BTreeMap<String, String>,
}
impl NativeSources {
    /// Follow real module/include declarations; no recursive filename census or
    /// manually mirrored per-file source list participates in the contract.
    pub fn collect(workspace: &Path) -> Result<Self> {
        crate::modules::semantic_sources(workspace, NATIVE_ROOTS)
    }

    /// The same kernel bytes produce this identity under every host/build profile.
    pub fn digest(&self) -> Result<String> {
        Ok(digest(&purrdf_lex::json::record::to_vec(&(
            "gmeow-native-semantic-sources-v1",
            &self.files,
        ))))
    }

    /// Watch selected sources and the manifests/configuration proving macro ownership.
    /// Test subtrees remain outside this source contract.
    pub fn emit_cargo_rerun_directives(&self, workspace: &Path) -> Result<()> {
        let config_owner = configuration_watch_owner(workspace)?;
        for path in self.files.keys() {
            println!("cargo:rerun-if-changed={}", workspace.join(path).display());
        }
        for path in [
            "Cargo.toml",
            "Cargo.lock",
            "crates/logic/Cargo.toml",
            "crates/logic-compile/Cargo.toml",
            "crates/term-arena/Cargo.toml",
            "crates/ns/Cargo.toml",
        ] {
            println!("cargo:rerun-if-changed={}", workspace.join(path).display());
        }
        // Cargo recursively watches a directory, including new config files. An
        // absent file watch would instead make every invocation rerun this build.
        println!(
            "cargo:rerun-if-changed={}",
            workspace.join(config_owner).display()
        );
        Ok(())
    }
}
