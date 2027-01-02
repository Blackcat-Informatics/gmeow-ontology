// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Package proof for the two syntax-only JSON macros in the pinned substrate.
//! The source-input capability requires a verified package owner: the declared
//! Git revision of the official repository. A registry declaration is refused.

use crate::{Result, UnitSelection, checked_path, fail};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const REPOSITORY: &str = "https://github.com/Blackcat-Informatics/purrdf";
const PACKAGE: &str = "purrdf-lex";

/// Read a checked workspace document without admitting an external path.
fn document(workspace: &Path, relative: &str) -> Result<gmeow_toml_value::Value> {
    std::fs::read_to_string(checked_path(workspace, Path::new(relative))?)
        .map_err(fail)?
        .parse()
        .map_err(fail)
}

/// Exact resolved package owner: the official repository at one revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Owner {
    pub source: String,
    pub version: String,
}

/// One full Git revision and the version requirement declared beside it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Declaration {
    revision: String,
    requirement: Option<String>,
}

/// The refusal for a substrate package taken from a registry.
pub(crate) fn registry_refusal(package: &str) -> crate::InputError {
    fail(format!(
        "{package} is declared from a registry, but no registry release of its major version is \
         reviewed; declare it with git = \"{REPOSITORY}\" and the full rev the workspace pins"
    ))
}

/// Read a declaration of the official lexical package at one Git revision.
///
/// # Errors
/// Refuses a declaration that takes the lexical package from a registry.
fn source(name: &str, value: &gmeow_toml_value::Value) -> Result<Option<Declaration>> {
    let package = match value.get("package") {
        None => Some(name),
        Some(package) => package.as_str(),
    };
    if package == Some(PACKAGE)
        && ["git", "rev", "path"]
            .iter()
            .all(|key| value.get(key).is_none())
        && (value.is_str() || value.get("version").is_some())
    {
        return Err(registry_refusal(PACKAGE));
    }
    Ok(git_source(package, value))
}

/// Admit the official repository at a full immutable revision.
fn git_source(package: Option<&str>, value: &gmeow_toml_value::Value) -> Option<Declaration> {
    let fields = value.as_table()?;
    if fields.keys().any(|key| {
        !matches!(
            key.as_str(),
            "package" | "git" | "rev" | "version" | "optional" | "features" | "default-features"
        )
    }) {
        return None;
    }
    if package != Some(PACKAGE) {
        return None;
    }
    let requirement = match value.get("version") {
        None => None,
        Some(version) => {
            let requirement = version.as_str()?;
            semver::VersionReq::parse(requirement).ok()?;
            Some(requirement.to_owned())
        }
    };
    if value.get("git").and_then(gmeow_toml_value::Value::as_str) != Some(REPOSITORY) {
        return None;
    }
    let revision = value.get("rev")?.as_str()?;
    if revision.len() != 40
        || !revision
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return None;
    }
    Some(Declaration {
        revision: revision.into(),
        requirement,
    })
}

/// Bind a declaration to one exact lock owner at the declared revision.
fn resolved_owner(declaration: &Declaration, records: &[gmeow_toml_value::Value]) -> Option<Owner> {
    let mut matches = records.iter().filter(|record| {
        record.get("name").and_then(gmeow_toml_value::Value::as_str) == Some(PACKAGE)
    });
    let record = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    let version = record.get("version")?.as_str()?;
    let parsed_version = semver::Version::parse(version).ok()?;
    let locked_source = record.get("source")?.as_str()?;
    let source = format!("git+{REPOSITORY}?rev={}", declaration.revision);
    if record.get("checksum").is_some()
        || locked_source != format!("{source}#{}", declaration.revision)
        || declaration.requirement.as_ref().is_some_and(|requirement| {
            !semver::VersionReq::parse(requirement)
                .is_ok_and(|requirement| requirement.matches(&parsed_version))
        })
    {
        return None;
    }
    Some(Owner {
        source,
        version: version.into(),
    })
}

/// Detect overrides that could replace or obscure the lexical macro provider.
fn overrides(value: &gmeow_toml_value::Value) -> bool {
    value
        .get("replace")
        .is_some_and(|rows| rows.as_table().is_none_or(|rows| !rows.is_empty()))
        || value.get("patch").is_some_and(|patch| {
            patch
                .as_table()
                .is_none_or(|sources| sources.values().any(|source| source.as_table().is_none()))
        })
        || value
            .get("patch")
            .and_then(gmeow_toml_value::Value::as_table)
            .into_iter()
            .flat_map(|sources| sources.values())
            .filter_map(gmeow_toml_value::Value::as_table)
            .flat_map(|packages| packages.iter())
            .any(|(name, dependency)| {
                if !dependency.is_str() && !dependency.is_table() {
                    return true;
                }
                match dependency.get("package") {
                    None => name == PACKAGE,
                    Some(package) => package.as_str().is_none_or(|package| package == PACKAGE),
                }
            })
}

/// Resolve workspace inheritance without accepting local source overrides.
fn inherited<'a>(
    root: &'a gmeow_toml_value::Value,
    name: &str,
    declaration: &'a gmeow_toml_value::Value,
) -> Result<Option<&'a gmeow_toml_value::Value>> {
    if declaration
        .get("workspace")
        .and_then(gmeow_toml_value::Value::as_bool)
        != Some(true)
    {
        return Ok(Some(declaration));
    }
    if declaration.as_table().is_none_or(|fields| {
        fields.keys().any(|key| {
            !matches!(
                key.as_str(),
                "workspace" | "optional" | "features" | "default-features"
            )
        })
    }) {
        return Ok(None);
    }
    root.get("workspace")
        .and_then(|value| value.get("dependencies"))
        .and_then(|dependencies| dependencies.get(name))
        .map(Some)
        .ok_or_else(|| fail(format!("missing workspace dependency {name}")))
}

/// Retain aliases whose declarations all name one unambiguous supported source.
fn declared_owners(
    root: &gmeow_toml_value::Value,
    declared: &BTreeMap<String, Vec<&gmeow_toml_value::Value>>,
) -> Result<BTreeMap<String, Declaration>> {
    let mut candidates = BTreeMap::new();
    for (name, declarations) in declared {
        let mut sources = BTreeSet::new();
        let mut complete = true;
        for declaration in declarations {
            let Some(value) = inherited(root, name, declaration)? else {
                complete = false;
                break;
            };
            match source(name, value)? {
                Some(source) => {
                    sources.insert(source);
                }
                None => {
                    complete = false;
                    break;
                }
            }
        }
        let admitted = if complete && sources.len() == 1 {
            sources.into_iter().next()
        } else {
            None
        };
        candidates
            .entry(name.replace('-', "_"))
            .and_modify(|previous| {
                if *previous != admitted {
                    *previous = None;
                }
            })
            .or_insert(admitted);
    }
    Ok(candidates
        .into_iter()
        .filter_map(|(name, source)| source.map(|source| (name, source)))
        .collect())
}

/// Prove macro ownership from declarations, configuration and an exact lock entry.
pub(crate) fn portable(
    workspace: &Path,
    owner: &gmeow_toml_value::Value,
    declared: &BTreeMap<String, Vec<&gmeow_toml_value::Value>>,
) -> Result<BTreeMap<String, Owner>> {
    let root = document(workspace, "Cargo.toml")?;
    if overrides(&root) || overrides(owner) {
        return Ok(BTreeMap::new());
    }
    let allowed = declared_owners(&root, declared)?;
    if allowed.is_empty() {
        return Ok(BTreeMap::new());
    }
    for path in [".cargo/config.toml", ".cargo/config"] {
        if !workspace.join(path).is_file() {
            continue;
        }
        let config = document(workspace, path)?;
        if overrides(&config)
            || config.get("source").is_some()
            || config
                .get("paths")
                .is_some_and(|paths| paths.as_array().is_none_or(|paths| !paths.is_empty()))
        {
            return Ok(BTreeMap::new());
        }
    }
    // A declaration grants capability only through one exact locked owner.
    let lock = document(workspace, "Cargo.lock")?;
    let records = lock
        .get("package")
        .and_then(gmeow_toml_value::Value::as_array)
        .ok_or_else(|| fail("Cargo.lock has no package records"))?;
    Ok(allowed
        .into_iter()
        .filter_map(|(alias, declaration)| {
            resolved_owner(&declaration, records).map(|owner| (alias, owner))
        })
        .collect())
}

/// Admit aliases only when the selected external source, name and version match.
pub(crate) fn selected(
    workspace: &Path,
    unit: &UnitSelection,
    units: &[UnitSelection],
) -> Result<BTreeSet<String>> {
    if !matches!(unit.edition.as_str(), "2018" | "2021" | "2024") {
        return Ok(BTreeSet::new());
    }
    let Some(manifest) = &unit.manifest else {
        return Ok(BTreeSet::new());
    };
    let owner = document(workspace, manifest)?;
    let declared = crate::cargo::declared_dependencies(&owner);
    let proven = portable(workspace, &owner, &declared)?;
    Ok(unit
        .dependency_names
        .iter()
        .zip(&unit.dependencies)
        .filter_map(|(alias, index)| {
            let dependency = &units[*index];
            let (source, name, version) = crate::cargo::package_parts(&dependency.package).ok()?;
            (dependency.manifest.is_none()
                && name == PACKAGE
                && proven.get(alias).is_some_and(|expected| {
                    source == expected.source && version == expected.version
                }))
            .then(|| alias.clone())
        })
        .collect())
}
