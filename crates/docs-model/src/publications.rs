// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Shared publications and their place in the repository document graph.

use crate::model::{DocsError, DocsModel, markdown_title};
use crate::source_map::{SourceToPageMap, page_for};
use crate::store::Store;
use purrdf::slice::SliceCatalog;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

mod citations;
pub(crate) use citations::clean_body;

/// A project work independent of any slice.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectDocument {
    /// IRI of the authored creative work.
    pub iri: String,
    /// Repository source path.
    pub path: String,
    /// Heading used in navigation.
    pub title: String,
    /// Unmodified Markdown.
    pub source: String,
    /// SHA-256 of the source bytes.
    pub digest: String,
}

/// Repository enrichments. An isolated slice has no project-wide navigation.
#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Publications {
    /// Shared pages by generated directory, without a trailing slash.
    pub pages: BTreeMap<String, ProjectDocument>,
    /// Validated owning filenames from the manifest registry, mapped to page directories.
    pub seam_documents: BTreeMap<String, String>,
    pub(crate) roots: BTreeMap<String, String>,
    pub(crate) notes: BTreeMap<String, String>,
    pub(crate) linked_files: BTreeSet<String>,
}

pub(crate) struct Source<'a> {
    pub subject: &'a str,
    pub path: &'a str,
    pub repo_path: String,
    pub title: &'a str,
    pub text: &'a str,
    pub digest: &'a str,
    pub page: String,
    pub slice: bool,
}

const GROUNDING: &str = "slices/grounding/README.md";
const POSITIONS: &str = "docs/POSITIONS";
const BOXES: &str = "docs/four-boxes.md";
const LEDGER: &str = "metadata/references.ttl";

/// Return the sources consumed alongside the slice catalog.
///
/// # Errors
/// Propagates directory enumeration and file type errors.
pub fn project_sources(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut files = vec![root.join(GROUNDING), root.join(BOXES), root.join(LEDGER)];
    for entry in std::fs::read_dir(root.join(POSITIONS))? {
        let entry = entry?;
        if entry.file_type()?.is_file() && entry.path().extension().is_some_and(|e| e == "md") {
            files.push(entry.path());
        }
    }
    files.sort();
    Ok(files)
}

/// Include shared publications and files linked from Markdown in a cache input set.
/// A partial inventory can omit sources. Publication itself requires the full set.
///
/// # Errors
/// Returns an error if an existing directory or Markdown file cannot be read.
pub fn extend_publication_inputs(root: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let shared = if root.join(POSITIONS).try_exists()? {
        project_sources(root)?
    } else {
        vec![root.join(GROUNDING), root.join(BOXES), root.join(LEDGER)]
    };
    for path in shared {
        if path.try_exists()? {
            files.push(path);
        }
    }
    let mut linked = BTreeSet::new();
    for path in files
        .iter()
        .filter(|p| p.extension().is_some_and(|s| s == "md"))
    {
        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };
        let source = std::fs::read_to_string(path)?;
        for target in crate::source_map::repository_targets(
            &relative.to_string_lossy().replace('\\', "/"),
            &source,
        ) {
            let file = root.join(target);
            if file.try_exists()? && file.metadata()?.is_file() {
                linked.insert(file);
            }
        }
    }
    files.extend(linked);
    Ok(())
}

fn read(path: &Path) -> Result<String, DocsError> {
    std::fs::read_to_string(path)
        .map_err(|e| DocsError::Publication(format!("{}: {e}", path.display())))
}

fn project_dir(path: &str) -> Result<String, DocsError> {
    match path {
        GROUNDING => Ok("grounding".into()),
        BOXES => Ok("four-boxes".into()),
        "docs/POSITIONS/README.md" => Ok("positions".into()),
        _ => {
            let slug = path
                .strip_prefix("docs/POSITIONS/")
                .and_then(|s| s.strip_suffix(".md"))
                .filter(|s| {
                    !s.is_empty()
                        && s.bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                })
                .ok_or_else(|| {
                    DocsError::Publication(format!(
                        "expected a lowercase position filename: {path}"
                    ))
                })?;
            Ok(format!("positions/{slug}"))
        }
    }
}

impl DocsModel {
    pub(crate) fn sources(&self) -> impl Iterator<Item = Source<'_>> {
        self.slices
            .iter()
            .flat_map(|s| s.documents.iter())
            .map(|doc| {
                let repo_path = self.publications.roots.get(&doc.slice_iri).map_or_else(
                    || format!("{}/{}", doc.slice_slug, doc.source_path),
                    |dir| format!("{dir}/{}", doc.source_path),
                );
                Source {
                    subject: &doc.slice_iri,
                    path: &doc.source_path,
                    repo_path,
                    title: &doc.title,
                    text: &doc.source_text,
                    digest: &doc.raw_digest,
                    page: page_for(&doc.slice_slug, &doc.source_path),
                    slice: true,
                }
            })
            .chain(self.publications.pages.iter().map(|(dir, doc)| Source {
                subject: &doc.iri,
                path: &doc.path,
                repo_path: doc.path.clone(),
                title: &doc.title,
                text: &doc.source,
                digest: &doc.digest,
                page: format!("{dir}/"),
                slice: false,
            }))
    }

    pub(crate) fn load_publications(
        &mut self,
        root: &Path,
        catalog: &SliceCatalog,
    ) -> Result<(), DocsError> {
        for record in catalog.records() {
            let path = record.slice_dir.strip_prefix(root).map_err(|e| {
                DocsError::Publication(format!("{}: {e}", record.slice_dir.display()))
            })?;
            self.publications.roots.insert(
                record.manifest.slice_iri.clone(),
                path.to_string_lossy().replace('\\', "/"),
            );
        }
        self.read_pages(root)
    }

    fn read_pages(&mut self, root: &Path) -> Result<(), DocsError> {
        for file in project_sources(root)
            .map_err(|e| DocsError::Publication(format!("{POSITIONS}: {e}")))?
        {
            if file == root.join(LEDGER) {
                continue;
            }
            let path = file
                .strip_prefix(root)
                .map_err(|e| DocsError::Publication(e.to_string()))?
                .to_string_lossy()
                .replace('\\', "/");
            let dir = project_dir(&path)?;
            let source = read(&file)?;
            let doc = ProjectDocument {
                iri: format!("https://blackcatinformatics.ca/gmeow/repo/{path}"),
                title: markdown_title(&source, &path),
                digest: purrdf_hash::hex::encode(&Sha256::digest(source.as_bytes())),
                source,
                path,
            };
            if let Some(old) = self.publications.pages.insert(dir.clone(), doc) {
                return Err(DocsError::Publication(format!(
                    "duplicate route {dir} for {}",
                    old.path
                )));
            }
        }
        if !self.publications.pages.contains_key("positions") {
            return Err(DocsError::Publication(
                "missing docs/POSITIONS/README.md".into(),
            ));
        }
        let ledger = Store::parse_turtle(read(&root.join(LEDGER))?.as_bytes())?;
        self.publications.notes = citations::navigation(self, &ledger)?;
        for seam in &self.seams {
            for name in &seam.owning_docs {
                let candidates: Vec<_> = self
                    .sources()
                    .filter(|s| {
                        s.repo_path.starts_with("slices/grounding/")
                            && s.path.starts_with("design/")
                            && s.path.rsplit('/').next() == Some(name)
                    })
                    .map(|s| s.page)
                    .collect();
                let [page] = candidates.as_slice() else {
                    return Err(DocsError::Publication(format!(
                        "{}: expected one owning design for {name}, got {candidates:?}",
                        seam.iri
                    )));
                };
                self.publications
                    .seam_documents
                    .insert(name.clone(), page.clone());
                let label = seam.label.as_deref().unwrap_or(&seam.iri);
                self.publications
                    .notes
                    .entry(page.clone())
                    .or_default()
                    .push_str(&format!(
                        "\n\n[Grounding seam](../../README.md#the-seam-registry) — {label}.\n"
                    ));
            }
        }
        let map = SourceToPageMap::build(self)?;
        self.publications.linked_files = map.validate_sources(self, root)?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "publications/tests.rs"]
mod tests;
