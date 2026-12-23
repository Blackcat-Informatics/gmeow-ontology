// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Resolve the declared PurRDF requirement against authenticated build inputs.
//! Manifests state compatibility and source; committed lockfiles state the exact selection.

use std::collections::BTreeMap;
use std::path::Path;

use gmeow_errors::{Diag, Result};
use purrdf_lex::json::{
    Value,
    record::{DecodeError, FromJson, Record},
};

/// Diagnostic kinds for the substrate lock check. Each failure is a typed kind so a
/// caller can report the lockfile, the defect and any native parser cause.
mod error {
    use gmeow_errors::{FindingCategory, Grade, Severity, Standpoint, define_diag_kind};

    define_diag_kind! {
        native_cause;
        /// A lockfile or manifest could not be read from disk.
        pub struct Io { detail: String }
        code = "substrate.io";
        grade = Grade::new(Severity::Error, FindingCategory::ModelingDisciplineViolation, Standpoint::Binding);
        message = "{}", detail;
        failure_class = "https://blackcatinformatics.ca/gmeow/SubstrateLockUnreadable";
    }

    define_diag_kind! {
        native_cause;
        /// A manifest or lockfile did not parse, or a PurRDF resolution was refused.
        pub struct Parse { detail: String }
        code = "substrate.parse";
        grade = Grade::new(Severity::Error, FindingCategory::ModelingDisciplineViolation, Standpoint::Binding);
        message = "{}", detail;
        failure_class = "https://blackcatinformatics.ca/gmeow/SubstrateLockRefusal";
    }
}

/// The lowest PurRDF major release any declared requirement or locked package may name.
///
/// Every `purrdf` and `purrdf-*` crate moved to the 3.x substrate together; a 2.x
/// component anywhere in either committed lockfile, or a requirement that could admit
/// one, would reintroduce the retired serde/ciborium/ed25519-dalek boundary types.
pub const PURRDF_MAJOR_FLOOR: u64 = 3;

const REGISTRY_SOURCE: &str = "registry+https://github.com/rust-lang/crates.io-index";
const GIT_REPOSITORY: &str = "https://github.com/Blackcat-Informatics/purrdf";

fn git_source(revision: &str) -> Result<String> {
    if revision.len() != 40
        || !revision
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        return Err(invalid(
            "PurRDF Git source requires a full lowercase commit revision",
        ));
    }
    Ok(format!("git+{GIT_REPOSITORY}?rev={revision}#{revision}"))
}

fn is_purrdf_package(name: &str) -> bool {
    name == "purrdf" || name.starts_with("purrdf-")
}

/// Whether some comparator of `requirement` excludes every release below the floor.
///
/// Cargo intersects comparators, so one lower bound at or above `FLOOR.0.0` suffices;
/// `<`/`<=` comparators carry no lower bound and never satisfy it.
fn excludes_below_floor(requirement: &semver::VersionReq) -> bool {
    requirement.comparators.iter().any(|comparator| {
        use semver::Op;
        match comparator.op {
            Op::Exact | Op::GreaterEq | Op::Tilde | Op::Caret | Op::Wildcard => {
                comparator.major >= PURRDF_MAJOR_FLOOR
            }
            // `>N` with no minor excludes all of N.x.y; `>N.m[.p]` only part of it.
            Op::Greater => {
                comparator.major >= PURRDF_MAJOR_FLOOR
                    || (comparator.major + 1 == PURRDF_MAJOR_FLOOR && comparator.minor.is_none())
            }
            _ => false,
        }
    })
}

/// A compatibility requirement and the concrete version selected by its lockfile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurrdfResolution {
    /// The manifest's normalized semantic-version requirement.
    pub requirement: String,
    /// The exact resolved release, never a compatibility range.
    pub version: String,
    /// Exact admitted Git revision; registry selections have no Git revision.
    pub git_revision: Option<String>,
    /// Complete source identities, uniquely named and sorted by package name.
    pub packages: Vec<PurrdfPackageIdentity>,
}

/// The complete Cargo source identity of one locked PurRDF package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurrdfPackageIdentity {
    /// Cargo package name, including every selected PurRDF component.
    pub name: String,
    /// Exact resolved release.
    pub version: String,
    /// Complete Cargo source, including the exact revision for Git sources.
    pub source: String,
    /// Registry release checksum, or the empty string for an exact Git source.
    pub checksum: String,
}

::purrdf_lex::json_record!(impl ToJson for PurrdfPackageIdentity {
    "name" => name,
    "version" => version,
    "source" => source,
    "checksum" => checksum,
});

impl FromJson for PurrdfPackageIdentity {
    fn from_json(value: &Value) -> std::result::Result<Self, DecodeError> {
        let mut fields = Record::new(value, "PurRDF package identity object")?;
        Ok(Self {
            name: fields.required("name")?,
            version: fields.required("version")?,
            source: fields.required("source")?,
            checksum: fields.required("checksum")?,
        })
    }
}

fn invalid(detail: impl Into<String>) -> Diag {
    Diag::of_kind(error::Parse::new(detail.into()))
}

fn read_toml(path: &Path) -> Result<gmeow_toml_value::Value> {
    let text = std::fs::read_to_string(path).map_err(|error| {
        Diag::of_kind(error::Io::caused_by(
            format!("{}: {error}", path.display()),
            error,
        ))
    })?;
    text.parse().map_err(|error| {
        Diag::of_kind(error::Parse::caused_by(
            format!("{}: {error}", path.display()),
            error,
        ))
    })
}

/// Read every PurRDF package, rejecting missing or ambiguous source identities.
fn locked_purrdf_packages(path: &Path) -> Result<BTreeMap<String, PurrdfPackageIdentity>> {
    let lock = read_toml(path)?;
    let packages = lock
        .get("package")
        .and_then(gmeow_toml_value::Value::as_array)
        .ok_or_else(|| invalid(format!("{}: missing package table", path.display())))?;
    let mut identities = BTreeMap::new();
    for package in packages {
        let name = package
            .get("name")
            .and_then(gmeow_toml_value::Value::as_str)
            .ok_or_else(|| invalid(format!("{}: package has no name", path.display())))?;
        if !is_purrdf_package(name) {
            continue;
        }
        let field = |key| {
            package
                .get(key)
                .and_then(gmeow_toml_value::Value::as_str)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
                .ok_or_else(|| invalid(format!("{}: {name} has no {key}", path.display())))
        };
        let identity = PurrdfPackageIdentity {
            name: name.to_owned(),
            version: field("version")?,
            source: field("source")?,
            checksum: package
                .get("checksum")
                .and_then(gmeow_toml_value::Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        };
        let parsed = semver::Version::parse(&identity.version).map_err(|error| {
            invalid(format!(
                "{}: invalid {name} version: {error}",
                path.display()
            ))
        })?;
        if parsed.major < PURRDF_MAJOR_FLOOR {
            return Err(invalid(format!(
                "{}: {name} {} is below the PurRDF {PURRDF_MAJOR_FLOOR}.x floor",
                path.display(),
                identity.version
            )));
        }
        if identity.source == REGISTRY_SOURCE {
            if identity.checksum.len() != 64
                || !identity
                    .checksum
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit())
            {
                return Err(invalid(format!(
                    "{}: {name} requires its complete release checksum",
                    path.display()
                )));
            }
        } else {
            let revision = identity
                .source
                .split_once("?rev=")
                .and_then(|(_, suffix)| suffix.split_once('#'))
                .map(|(revision, _)| revision)
                .ok_or_else(|| {
                    invalid(format!(
                        "{}: {name} has no exact Git revision",
                        path.display()
                    ))
                })?;
            if git_source(revision)? != identity.source || package.get("checksum").is_some() {
                return Err(invalid(format!(
                    "{}: {name} requires the official Git repository and matching complete revision",
                    path.display()
                )));
            }
        }
        if identities.insert(name.to_owned(), identity).is_some() {
            return Err(invalid(format!(
                "{}: multiple resolutions of {name}",
                path.display()
            )));
        }
    }
    let selected = identities
        .get("purrdf")
        .ok_or_else(|| invalid(format!("{}: resolves no purrdf package", path.display())))?;
    if !identities.contains_key("purrdf-core") {
        return Err(invalid(format!(
            "{}: resolves no purrdf-core package",
            path.display()
        )));
    }
    for (name, identity) in &identities {
        if identity.version != selected.version || identity.source != selected.source {
            return Err(invalid(format!(
                "{}: {name} differs from the selected purrdf release or source",
                path.display()
            )));
        }
    }
    Ok(identities)
}

/// Read a registry requirement or an exact revision of the official Git source.
fn dependency_requirement(
    dependencies: &gmeow_toml_value::Value,
    name: &str,
    manifest_path: &Path,
) -> Result<(semver::VersionReq, String)> {
    let dependency = dependencies.get(name).ok_or_else(|| {
        invalid(format!(
            "{}: declares no {name} dependency",
            manifest_path.display()
        ))
    })?;
    let mut source = REGISTRY_SOURCE.to_owned();
    let requirement = match dependency {
        gmeow_toml_value::Value::String(value) => Some(value.as_str()),
        gmeow_toml_value::Value::Table(table)
            if ![
                "path",
                "registry",
                "registry-index",
                "branch",
                "tag",
                "workspace",
            ]
            .iter()
            .any(|key| table.contains_key(*key))
                && table
                    .get("package")
                    .is_none_or(|package| package.as_str() == Some(name)) =>
        {
            match (table.get("git"), table.get("rev")) {
                (None, None) => {}
                (Some(repository), Some(revision))
                    if repository.as_str() == Some(GIT_REPOSITORY) =>
                {
                    source = git_source(
                        revision
                            .as_str()
                            .ok_or_else(|| invalid("PurRDF Git revision must be text"))?,
                    )?;
                }
                _ => {
                    return Err(invalid(format!(
                        "{}: {name} requires an exact official Git source",
                        manifest_path.display()
                    )));
                }
            }
            table
                .get("version")
                .and_then(gmeow_toml_value::Value::as_str)
        }
        _ => None,
    }
    .ok_or_else(|| {
        invalid(format!(
            "{}: {name} must declare a version requirement and an admitted source",
            manifest_path.display()
        ))
    })?;
    let requirement = semver::VersionReq::parse(requirement).map_err(|error| {
        invalid(format!(
            "{}: invalid {name} requirement: {error}",
            manifest_path.display()
        ))
    })?;
    Ok((requirement, source))
}

/// Resolve a root or standalone manifest's PurRDF requirement against its lockfile.
///
/// # Errors
/// Rejects missing inputs, unpinned or foreign Git declarations, ambiguous resolutions, and a
/// locked release outside the declared requirement. The workspace must declare the
/// direct core dependency, and every declared `purrdf-*` component must state the same
/// compatibility requirement as `purrdf`, which must admit nothing below
/// [`PURRDF_MAJOR_FLOOR`]. Every locked PurRDF component must select that release, sit
/// at or above the floor, and retain its registry checksum or exact official Git
/// revision. Manifest and lock sources must match. This never updates a lockfile.
pub fn resolve_purrdf(manifest_path: &Path, lock_path: &Path) -> Result<PurrdfResolution> {
    let manifest = read_toml(manifest_path)?;
    let workspace_dependencies = manifest
        .get("workspace")
        .and_then(|table| table.get("dependencies"));
    let dependencies = workspace_dependencies
        .or_else(|| manifest.get("dependencies"))
        .ok_or_else(|| {
            invalid(format!(
                "{}: declares no dependencies",
                manifest_path.display()
            ))
        })?;
    let (requirement, source) = dependency_requirement(dependencies, "purrdf", manifest_path)?;
    if !excludes_below_floor(&requirement) {
        return Err(invalid(format!(
            "{}: purrdf requirement {requirement} admits releases below the PurRDF \
             {PURRDF_MAJOR_FLOOR}.x floor",
            manifest_path.display()
        )));
    }
    if workspace_dependencies.is_some() {
        dependency_requirement(dependencies, "purrdf-core", manifest_path)?;
    }
    let components = dependencies
        .as_table()
        .into_iter()
        .flat_map(|table| table.keys())
        .filter(|name| name.as_str() != "purrdf" && is_purrdf_package(name));
    for name in components {
        if dependency_requirement(dependencies, name, manifest_path)?
            != (requirement.clone(), source.clone())
        {
            return Err(invalid(format!(
                "{}: purrdf and {name} requirements or sources disagree",
                manifest_path.display()
            )));
        }
    }
    let packages = locked_purrdf_packages(lock_path)?;
    if packages["purrdf"].source != source {
        return Err(invalid(format!(
            "{}: declared PurRDF source differs from {}",
            manifest_path.display(),
            lock_path.display()
        )));
    }
    let version = &packages["purrdf"].version;
    let parsed = semver::Version::parse(version).map_err(|error| {
        invalid(format!(
            "{}: invalid purrdf version: {error}",
            lock_path.display()
        ))
    })?;
    if !requirement.matches(&parsed) {
        return Err(invalid(format!(
            "{}: purrdf requirement {requirement} does not admit {version} from {}",
            manifest_path.display(),
            lock_path.display()
        )));
    }
    Ok(PurrdfResolution {
        requirement: requirement.to_string(),
        version: version.clone(),
        // Source admission above permits only the official registry or the
        // exact official Git form. Only the latter has a revision fragment.
        git_revision: source
            .rsplit_once('#')
            .map(|(_, revision)| revision.to_owned()),
        packages: packages.into_values().collect(),
    })
}

/// Require every fuzz-selected PurRDF package to match the production substrate.
///
/// # Errors
/// Rejects missing lockfiles, fuzz-only PurRDF packages, and differing releases,
/// sources or checksums. Production-only packages need not be linked by fuzzers.
pub fn verify_fuzz_substrate(root: &Path) -> Result<()> {
    let root_resolution = resolve_purrdf(&root.join("Cargo.toml"), &root.join("Cargo.lock"))?;
    let fuzz_resolution =
        resolve_purrdf(&root.join("fuzz/Cargo.toml"), &root.join("fuzz/Cargo.lock"))?;
    if root_resolution.requirement != fuzz_resolution.requirement {
        return Err(invalid("root and fuzz purrdf requirements disagree"));
    }
    let production = locked_purrdf_packages(&root.join("Cargo.lock"))?;
    let fuzz = locked_purrdf_packages(&root.join("fuzz/Cargo.lock"))?;
    let changed: Vec<_> = fuzz
        .iter()
        .filter(|(name, identity)| production.get(*name) != Some(*identity))
        .map(|(name, _)| name.as_str())
        .collect();
    if !changed.is_empty() {
        return Err(invalid(format!(
            "fuzz/Cargo.lock differs from Cargo.lock for PurRDF packages: {}",
            changed.join(", ")
        )));
    }
    Ok(())
}

#[path = "tests.rs"]
#[cfg(test)]
mod tests;
