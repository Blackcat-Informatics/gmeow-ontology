// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The `SourceToPageMap` — the single link-rewrite authority for the first-class
//! Markdown document model.
//!
//! Every `text/markdown` source in the slice catalog is a
//! [`DocMarkdownDocument`](crate::model::DocMarkdownDocument). This module is the
//! ONE place that decides where each document's generated page lives and what its
//! in-page anchors are, and the ONE place that resolves a relative markdown
//! link/anchor to a target location or reports it dangling. It is a PURE function
//! of the [`DocsModel`] ([`SourceToPageMap::build`]); the renderers and the RDF
//! projection rebuild it from the model rather than caching a second copy, so the
//! page graph can never silently diverge.
//!
//! # Page-path scheme
//!
//! - The top-level `docs.md` maps to its slice page: `slices/{slice-slug}/`.
//! - Every other markdown maps to `slices/{slice-slug}/documents/{path-without-.md}/`.
//!
//! # Anchors
//!
//! Heading anchors are keyed by `(page, heading)` with PAGE-SCOPED slugs: two
//! documents that both contain `## Overview` land on different pages, so both keep
//! the slug `overview` without colliding. Within one page, a repeated heading text
//! is disambiguated by an incrementing `-N` suffix (the GitHub convention), so the
//! eventual heading-demotion graft has stable, unique anchors.

use pulldown_cmark::{Event, Parser, Tag};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::model::{DocsError, DocsModel, normalize_logical_path};

/// A resolved location within the generated documentation site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetLocation {
    /// The generated page path (trailing slash), e.g.
    /// `slices/core-foo/documents/design/architecture/`, or the slice page
    /// `slices/core-foo/` for a top-level `docs.md`.
    pub page: String,
    /// The page-scoped anchor slug, when the resolution targeted a heading/fragment.
    pub anchor: Option<String>,
}

/// The outcome of resolving a link/anchor: a concrete [`TargetLocation`], or a
/// dangling reference the renderer must surface (never silently drop).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkResolution {
    /// The link resolved to a known page (and, when requested, a known anchor).
    Resolved(TargetLocation),
    /// The target document or anchor is not in the model — a dangling internal link.
    Dangling {
        /// The best available description of what was being resolved (a
        /// `slice-iri :: source-path`, or the raw link text for a relative link).
        target: String,
        /// The requested anchor slug, when the link carried a fragment.
        anchor: Option<String>,
    },
}

/// The classification of an authored markdown link, resolved through the single
/// [`SourceToPageMap`] authority. This is the ONE decision surface every document
/// renderer (the site graft/child pages, and the print/PDF inliner) consults to
/// decide how to re-emit a `[text](target)` destination — so no renderer invents a
/// second notion of "internal vs. off-corpus vs. external".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocLinkResolution {
    /// The target is not an internal source-document reference (an explicit scheme
    /// `http:`/`mailto:`, a protocol-relative `//…`, a site-absolute `/…`, or an
    /// empty destination): the caller keeps the URL exactly as authored.
    External,
    /// The target resolves to a page IN the corpus (a slice or shared document and,
    /// when a fragment was given, a known heading anchor). The caller links to that
    /// generated page/anchor.
    Corpus(TargetLocation),
    /// The target is an existing repository file or directory outside the published set.
    Repository(String),
    /// A relative repository markdown/anchor reference that resolves to NO document
    /// or heading — a genuine dangling internal link. The caller HARD-FAILS (a broken
    /// link in authored slice markdown is fixed at the source, never rendered).
    Dangling {
        /// The best available description of what failed to resolve.
        target: String,
        /// The requested anchor slug, when the link carried a fragment.
        anchor: Option<String>,
    },
}

/// One document's listing entry for a slice's child-document index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentEntry {
    /// The owning slice IRI.
    pub slice_iri: String,
    /// The document title (first H1 or humanized filename).
    pub title: String,
    /// The normalized logical source path (the sort key).
    pub source_path: String,
    /// The raw content digest of the source bytes.
    pub raw_digest: String,
    /// The generated page path (trailing slash).
    pub page: String,
}

/// One heading anchor within a page, in source order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadingAnchor {
    /// The ATX heading level (1–6).
    pub level: u8,
    /// The heading text (trimmed, closing `#` run removed).
    pub text: String,
    /// The page-scoped, disambiguated anchor slug.
    pub slug: String,
}

/// Per-document resolution state.
#[derive(Debug, Clone)]
struct DocEntry {
    /// The generated page path (trailing slash).
    page: String,
    /// The injective documentation-node slug (the `{slug}` in the RDF
    /// `documentation/document/{slug}` subject), unique across the whole model.
    node_slug: String,
    /// Whether this document IS the slice page (the top-level `docs.md`).
    is_slice_page: bool,
}

/// Per-page anchor index.
#[derive(Debug, Clone, Default)]
struct PageAnchors {
    /// The headings in source order.
    headings: Vec<HeadingAnchor>,
    /// The heading slug set for O(1) fragment membership.
    slugs: HashSet<String>,
}

/// The single link-rewrite authority: a pure function of the [`DocsModel`]'s
/// document set. Keyed by `(slice-iri, normalized-source-path)`.
#[derive(Debug, Clone, Default)]
pub struct SourceToPageMap {
    /// Every document, keyed by `(slice-iri, source-path)`.
    by_source: BTreeMap<(String, String), DocEntry>,
    /// Per-page anchor index, keyed by page path.
    pages: BTreeMap<String, PageAnchors>,
    /// Per-slice child-document listing (excludes the top-level `docs.md`), sorted
    /// by source path.
    children: BTreeMap<String, Vec<DocumentEntry>>,
    /// page path → the owning document's injective node slug. The inverse of the
    /// per-document `node_slug`, so a resolver that only has a target page (the
    /// print inliner minting a collision-free Typst label) can recover the injective
    /// identity without a scan.
    page_node_slug: BTreeMap<String, String>,
    sources: BTreeMap<String, (String, String)>,
    roots: BTreeMap<String, String>,
    notes: BTreeMap<String, String>,
    linked_files: BTreeSet<String>,
}

impl SourceToPageMap {
    /// Build the map from the model's document set — the pure function the whole
    /// surface derives from.
    ///
    /// Hard-fails ([`DocsError::MarkdownPageCollision`]) when two distinct documents
    /// map to the same generated page path (e.g. two slices whose slugs collide,
    /// both carrying a `docs.md`). Never silently drops the second.
    pub fn build(model: &DocsModel) -> Result<Self, DocsError> {
        let mut by_source: BTreeMap<(String, String), DocEntry> = BTreeMap::new();
        let mut pages: BTreeMap<String, PageAnchors> = BTreeMap::new();
        let mut children: BTreeMap<String, Vec<DocumentEntry>> = BTreeMap::new();
        let mut page_node_slug: BTreeMap<String, String> = BTreeMap::new();
        // page path → the (slice-iri, source-path) that first claimed it, for the
        // page-collision hard-fail.
        let mut page_owner: BTreeMap<String, (String, String)> = BTreeMap::new();
        // Minted documentation-node slugs, kept injective across the whole model.
        let mut used_node_slugs: HashSet<String> = HashSet::new();

        let mut sources = BTreeMap::new();
        for doc in model.sources() {
            let page = doc.page;
            // Page-path collision (3c): two DISTINCT documents onto one page.
            if let Some((owner_iri, owner_path)) = page_owner.get(&page) {
                return Err(DocsError::MarkdownPageCollision {
                    page,
                    first: format!("{owner_iri} :: {owner_path}"),
                    second: format!("{} :: {}", doc.subject, doc.path),
                });
            }
            page_owner.insert(page.clone(), (doc.subject.to_owned(), doc.path.to_owned()));
            if sources
                .insert(
                    doc.repo_path.clone(),
                    (doc.subject.to_owned(), doc.path.to_owned()),
                )
                .is_some()
            {
                return Err(DocsError::MarkdownPathCollision {
                    slice_iri: doc.subject.to_owned(),
                    source_path: doc.repo_path,
                });
            }

            // Page-scoped heading anchors.
            let headings = if let Some(notes) = model.publications.notes.get(&page) {
                heading_anchors(&format!("{}{notes}", doc.text))
            } else {
                heading_anchors(doc.text)
            };
            let slugs: HashSet<String> = headings.iter().map(|h| h.slug.clone()).collect();
            pages.insert(page.clone(), PageAnchors { headings, slugs });

            // Injective documentation-node slug. `page` is already unique (the
            // collision check above), so its slug is unique save for the lossy
            // fold in `slugify`; a residual clash appends an incrementing suffix,
            // exactly the term-slug disambiguation discipline — never a silent
            // conflation.
            let base = slugify(&page);
            let mut node_slug = base.clone();
            let mut n = 2;
            while used_node_slugs.contains(&node_slug) {
                node_slug = format!("{base}-{n}");
                n += 1;
            }
            used_node_slugs.insert(node_slug.clone());
            page_node_slug.insert(page.clone(), node_slug.clone());

            let is_slice_page = doc.path == SLICE_PAGE_SOURCE;
            by_source.insert(
                (doc.subject.to_owned(), doc.path.to_owned()),
                DocEntry {
                    page: page.clone(),
                    node_slug,
                    is_slice_page,
                },
            );

            // A child document is every non-slice-page markdown (gets its own
            // child page). The top-level `docs.md` IS the slice page, so it is
            // not itself a child.
            if doc.slice && !is_slice_page {
                children
                    .entry(doc.subject.to_owned())
                    .or_default()
                    .push(DocumentEntry {
                        slice_iri: doc.subject.to_owned(),
                        title: doc.title.to_owned(),
                        source_path: doc.path.to_owned(),
                        raw_digest: doc.digest.to_owned(),
                        page: page.clone(),
                    });
            }
        }

        // Children are pushed in the already path-sorted document order, but sort
        // explicitly so the contract ("sorted by logical path") holds regardless.
        for entries in children.values_mut() {
            entries.sort_by(|a, b| a.source_path.cmp(&b.source_path));
        }

        Ok(Self {
            by_source,
            pages,
            children,
            page_node_slug,
            sources,
            roots: model.publications.roots.clone(),
            notes: model.publications.notes.clone(),
            linked_files: model.publications.linked_files.clone(),
        })
    }

    /// The total resolver: map a target document (by owning slice IRI + normalized
    /// source path) and optional heading anchor to its generated location, or report
    /// it dangling when no such document/anchor exists.
    ///
    /// The requested anchor is normalized through the SAME slug function the map
    /// mints headings with, so `#Overview` and `#overview` both resolve to the
    /// `overview` anchor.
    pub fn resolve(
        &self,
        slice_iri: &str,
        source_path: &str,
        anchor: Option<&str>,
    ) -> LinkResolution {
        let key = (slice_iri.to_string(), normalize_logical_path(source_path));
        let Some(entry) = self.by_source.get(&key) else {
            return LinkResolution::Dangling {
                target: format!("{slice_iri} :: {source_path}"),
                anchor: anchor.map(fragment_slug),
            };
        };
        match anchor {
            None => LinkResolution::Resolved(TargetLocation {
                page: entry.page.clone(),
                anchor: None,
            }),
            Some(raw) => {
                let slug = fragment_slug(raw);
                let page_anchors = self.pages.get(&entry.page);
                if page_anchors.is_some_and(|p| p.slugs.contains(&slug)) {
                    LinkResolution::Resolved(TargetLocation {
                        page: entry.page.clone(),
                        anchor: Some(slug),
                    })
                } else {
                    LinkResolution::Dangling {
                        target: format!("{slice_iri} :: {source_path}"),
                        anchor: Some(slug),
                    }
                }
            }
        }
    }

    /// Resolve a raw relative markdown link (`../design/FOO.md#overview`, `./BAR.md`,
    /// `#anchor`) as written INSIDE the document `(from_slice, from_path)`. Splits
    /// off any `#fragment`, joins the relative path against the linking document's
    /// directory, then defers to [`resolve`](Self::resolve).
    ///
    /// A link with an explicit scheme (`http:`, `https:`, `mailto:`, …) or a
    /// site-absolute `/…` path is not an internal source-document link; it is
    /// reported dangling here (the caller filters external links out before asking).
    pub fn resolve_link(&self, from_slice: &str, from_path: &str, link: &str) -> LinkResolution {
        let (path_part, fragment) = split_fragment(link);

        // A pure fragment (`#anchor`) targets a heading in the SAME document.
        if path_part.is_empty() {
            return self.resolve(from_slice, from_path, fragment);
        }

        if is_external_link(path_part) {
            return LinkResolution::Dangling {
                target: link.to_string(),
                anchor: fragment.map(fragment_slug),
            };
        }

        if let Some(path) = self.repository_path(from_slice, from_path, path_part) {
            if let Some((owner, local)) = self.sources.get(&path) {
                return self.resolve(owner, local, fragment);
            }
        } else if !self.roots.contains_key(from_slice) && !escapes_slice_root(from_path, path_part)
        {
            return self.resolve(from_slice, &join_relative(from_path, path_part), fragment);
        }
        LinkResolution::Dangling {
            target: link.to_owned(),
            anchor: fragment.map(str::to_owned),
        }
    }

    fn repository_path(&self, owner: &str, path: &str, target: &str) -> Option<String> {
        let source = match self.roots.get(owner) {
            Some(dir) => format!("{dir}/{path}"),
            None if self.sources.contains_key(path) => path.to_owned(),
            None => return None,
        };
        (!escapes_slice_root(&source, target)).then(|| join_relative(&source, target))
    }

    /// Resolve relative links using repository coordinates, including cross-slice fragments.
    pub fn classify_doc_link(
        &self,
        from_slice: &str,
        from_path: &str,
        target: &str,
    ) -> DocLinkResolution {
        let (path, fragment) = split_fragment(target);
        if target.is_empty() || is_external_link(path) {
            return DocLinkResolution::External;
        }
        if !path.is_empty() {
            if let Some(full) = self.repository_path(from_slice, from_path, path) {
                if !self.sources.contains_key(&full)
                    && (!path.ends_with(".md") || self.linked_files.contains(&full))
                {
                    let kind = if path.ends_with('/') { "tree" } else { "blob" };
                    let suffix = fragment.map_or_else(String::new, |a| format!("#{a}"));
                    return DocLinkResolution::Repository(format!(
                        "https://github.com/Blackcat-Informatics/gmeow-ontology/{kind}/main/{full}{suffix}"
                    ));
                }
            } else if self.roots.is_empty() && !path.ends_with(".md") {
                return DocLinkResolution::Repository(target.to_owned());
            }
        }
        match self.resolve_link(from_slice, from_path, target) {
            LinkResolution::Resolved(loc) => DocLinkResolution::Corpus(loc),
            LinkResolution::Dangling { target, anchor } => {
                DocLinkResolution::Dangling { target, anchor }
            }
        }
    }

    pub(crate) fn validate_sources(
        &self,
        model: &DocsModel,
        root: &std::path::Path,
    ) -> Result<BTreeSet<String>, DocsError> {
        let mut files = BTreeSet::new();
        for doc in model.sources() {
            let body = self.body(&doc.page, doc.text);
            for event in Parser::new_ext(&body, pulldown_cmark::Options::ENABLE_TABLES) {
                let Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) = event
                else {
                    continue;
                };
                let (path, anchor) = split_fragment(&dest_url);
                if is_external_link(path) || dest_url.is_empty() {
                    continue;
                }
                let invalid = || {
                    DocsError::Publication(format!("{}: unresolved link {dest_url}", doc.repo_path))
                };
                if !path.is_empty() {
                    let full = self
                        .repository_path(doc.subject, doc.path, path)
                        .ok_or_else(invalid)?;
                    if !self.sources.contains_key(&full) {
                        let file = root.join(&full);
                        if !file.exists()
                            || (full.ends_with(".md")
                                && (full.starts_with("slices/")
                                    || full.starts_with("docs/POSITIONS/")))
                        {
                            return Err(invalid());
                        }
                        if full.ends_with(".md")
                            && let Some(slug) = anchor
                        {
                            let text = std::fs::read_to_string(&file)
                                .map_err(|e| DocsError::Publication(format!("{full}: {e}")))?;
                            if !heading_anchors(&text).iter().any(|h| h.slug == slug) {
                                return Err(invalid());
                            }
                        }
                        files.insert(full);
                        continue;
                    }
                }
                if let LinkResolution::Dangling { .. } =
                    self.resolve_link(doc.subject, doc.path, &dest_url)
                {
                    return Err(invalid());
                }
            }
        }
        Ok(files)
    }

    /// Render annotations separately from the exact source bytes used for provenance.
    #[must_use]
    pub fn body<'a>(&self, page: &str, source: &'a str) -> Cow<'a, str> {
        match self.notes.get(page) {
            Some(notes) => Cow::Owned(crate::publications::clean_body(source, notes)),
            None => Cow::Borrowed(source),
        }
    }

    /// Look up a published repository source, including shared project pages.
    #[must_use]
    pub fn repository_page(&self, path: &str) -> Option<&str> {
        let (owner, local) = self.sources.get(path)?;
        self.page_of(owner, local)
    }

    /// A slice's child documents (every non-slice-page markdown), sorted by logical
    /// path, each carrying its title, source path, raw digest, and generated page —
    /// the provenance the slice-page renderer's document index shows. Empty for a
    /// slice with no child markdown.
    pub fn slice_children(&self, slice_iri: &str) -> Vec<DocumentEntry> {
        self.children.get(slice_iri).cloned().unwrap_or_default()
    }

    /// The generated page path for a document, or `None` when it is not in the model.
    pub fn page_of(&self, slice_iri: &str, source_path: &str) -> Option<&str> {
        let key = (slice_iri.to_string(), normalize_logical_path(source_path));
        self.by_source.get(&key).map(|e| e.page.as_str())
    }

    /// The injective `documentation/document/{slug}` node slug for a document — the
    /// stable, collision-free identity the RDF projection mints its subject from.
    pub fn node_slug(&self, slice_iri: &str, source_path: &str) -> Option<&str> {
        let key = (slice_iri.to_string(), normalize_logical_path(source_path));
        self.by_source.get(&key).map(|e| e.node_slug.as_str())
    }

    /// The ordered heading anchors of a page (empty when the page carries none) —
    /// the stable, page-scoped anchor set the heading-demotion graft rewrites onto.
    pub fn heading_anchors(&self, page: &str) -> &[HeadingAnchor] {
        self.pages
            .get(page)
            .map(|p| p.headings.as_slice())
            .unwrap_or(&[])
    }

    /// Whether a document is the slice page (the top-level `docs.md`).
    pub fn is_slice_page(&self, slice_iri: &str, source_path: &str) -> bool {
        let key = (slice_iri.to_string(), normalize_logical_path(source_path));
        self.by_source.get(&key).is_some_and(|e| e.is_slice_page)
    }

    /// Whether `page` (a trailing-slash generated page path, e.g. `slices/zoo/` or
    /// `slices/zoo/documents/design/A/`) is a page the map minted for some document.
    /// This is the single authority the mdbook / site link rewriters consult to
    /// decide whether a resolved cross-document target names a real corpus page (so a
    /// within-book link that resolves here MUST be an emitted chapter — a resolved
    /// document page that is somehow not emitted is a hard-fail dangling link, never a
    /// silent externalization).
    pub fn is_known_page(&self, page: &str) -> bool {
        self.pages.contains_key(page)
    }

    /// The injective node slug of the document whose generated page is `page`, or
    /// `None` when no document maps there. The inverse of
    /// [`node_slug`](Self::node_slug); the print inliner uses it to mint a
    /// collision-free Typst label for a link that resolves only to a target page.
    pub fn node_slug_of_page(&self, page: &str) -> Option<&str> {
        self.page_node_slug.get(page).map(String::as_str)
    }
}

/// The source path that maps to the slice page rather than a child page.
pub const SLICE_PAGE_SOURCE: &str = "docs.md";

/// The generated page path (trailing slash) for a document given its slice slug
/// and normalized source path — the ONE scheme both the map and the renderers
/// derive from. The top-level `docs.md` maps to its slice page `slices/{slug}/`;
/// every other markdown maps to `slices/{slug}/documents/{stem}/`. Public so the
/// static-site renderer's `gmeow_docs::render::Page::SliceDocument` arm computes a
/// child page's path through this single authority rather than re-deriving the
/// scheme.
pub fn page_for(slice_slug: &str, source_path: &str) -> String {
    page_path(slice_slug, source_path)
}

/// The generated page path for a document. The top-level `docs.md` is the slice
/// page; every other markdown gets `slices/{slice-slug}/documents/{stem}/`.
fn page_path(slice_slug: &str, source_path: &str) -> String {
    if source_path == SLICE_PAGE_SOURCE {
        return format!("slices/{slice_slug}/");
    }
    let stem = source_path.strip_suffix(".md").unwrap_or(source_path);
    format!("slices/{slice_slug}/documents/{stem}/")
}

/// Split a link into `(path, Some(fragment))` on the first `#`; `(path, None)` when
/// there is no fragment. The fragment is the raw text after `#` (empty stays
/// `Some("")` collapsed to the same document).
fn split_fragment(link: &str) -> (&str, Option<&str>) {
    match link.split_once('#') {
        Some((path, frag)) => (path, Some(frag)),
        None => (link, None),
    }
}

/// Resolve file dependencies using the same boundary as link validation.
pub(crate) fn repository_targets<'a>(
    source: &'a str,
    body: &'a str,
) -> impl Iterator<Item = String> + 'a {
    Parser::new_ext(body, pulldown_cmark::Options::ENABLE_TABLES).filter_map(move |event| {
        let Event::Start(Tag::Link { dest_url, .. } | Tag::Image { dest_url, .. }) = event else {
            return None;
        };
        let (path, _) = split_fragment(&dest_url);
        (!path.is_empty() && !is_external_link(path) && !escapes_slice_root(source, path))
            .then(|| join_relative(source, path))
    })
}

/// True when a link carries an explicit URI scheme or is site-absolute — i.e. it is
/// NOT a relative source-document reference.
fn is_external_link(path: &str) -> bool {
    if path.starts_with('/') {
        return true;
    }
    // A scheme is `[A-Za-z][A-Za-z0-9+.-]*:` before any `/`. Detect a `:` that
    // precedes the first `/` (so `foo:bar` is a scheme, `a/b:c` is not).
    match (path.find(':'), path.find('/')) {
        (Some(colon), Some(slash)) => colon < slash,
        (Some(_), None) => true,
        _ => false,
    }
}

/// Whether a relative link `..`-climbs above the slice root when joined against the
/// linking document's directory — i.e. it targets something OUTSIDE this slice's
/// document corpus (another slice, a repo-level doc). The resolver silently clamps
/// such an escape; this reports it so [`SourceToPageMap::classify_doc_link`] can
/// classify the reference as off-corpus rather than mis-resolving it.
fn escapes_slice_root(from_path: &str, link_path: &str) -> bool {
    let mut depth = match from_path.rsplit_once('/') {
        Some((dir, _)) => dir.split('/').filter(|s| !s.is_empty()).count(),
        None => 0,
    };
    for seg in link_path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if depth == 0 {
                    return true;
                }
                depth -= 1;
            }
            _ => depth += 1,
        }
    }
    false
}

/// Join a relative link path against the directory of `from_path`, resolving `.`
/// and `..` segments over the slash-separated path. The result is a normalized
/// slice-relative path (leading `..` that escape the slice root are dropped, since
/// there is no document above the slice root to reach).
fn join_relative(from_path: &str, link: &str) -> String {
    // Start from the linking document's DIRECTORY segments.
    let mut segments: Vec<&str> = {
        let dir = match from_path.rsplit_once('/') {
            Some((dir, _file)) => dir,
            None => "",
        };
        dir.split('/').filter(|s| !s.is_empty()).collect()
    };
    for seg in link.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other),
        }
    }
    segments.join("/")
}

/// GitHub retains underscores and each individual space separator. Formatting
/// and link destinations have no effect on the visible heading text.
fn heading_slug(text: &str) -> String {
    let mut visible = String::new();
    for event in Parser::new(text) {
        if let Event::Text(s) | Event::Code(s) = event {
            visible.push_str(&s);
        }
    }
    static STRIP: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"[^\p{Letter}\p{Number}\p{Mark}_ -]")
            .expect("constant GitHub heading character classes")
    });
    STRIP
        .replace_all(&visible.to_lowercase(), "")
        .replace(' ', "-")
}

fn fragment_slug(fragment: &str) -> String {
    fragment.to_lowercase()
}

/// A filesystem-safe slug over an arbitrary string, lowercased and reduced to
/// `[a-z0-9-]`. Used to mint the injective documentation-node slug from a page path.
fn slugify(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut prev_dash = false;
    for ch in name.chars() {
        let lc = ch.to_ascii_lowercase();
        if lc.is_ascii_alphanumeric() {
            out.push(lc);
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "unnamed".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Extract the page's heading anchors in source order, assigning each a page-scoped
/// slug with duplicate-heading disambiguation (`overview`, `overview-1`, …), the
/// GitHub convention. Fenced code blocks (```` ``` ````/`~~~`) are skipped so a `#`
/// comment inside a code sample is never mistaken for a heading.
pub(crate) fn heading_anchors(source: &str) -> Vec<HeadingAnchor> {
    let mut out: Vec<HeadingAnchor> = Vec::new();
    let mut seen = BTreeSet::new();
    let mut in_fence = false;
    let mut fence_marker = "";
    for line in source.lines() {
        let trimmed = line.trim_start();
        // Toggle fenced code blocks on ``` or ~~~ (at least three).
        if let Some(marker) = fence_open(trimmed) {
            if in_fence {
                if trimmed.starts_with(fence_marker) {
                    in_fence = false;
                    fence_marker = "";
                }
            } else {
                in_fence = true;
                fence_marker = marker;
            }
            continue;
        }
        if in_fence {
            continue;
        }
        let Some((level, text)) = atx_heading(trimmed) else {
            continue;
        };
        let base = heading_slug(&text);
        let mut slug = base.clone();
        let mut n = 0;
        while !seen.insert(slug.clone()) {
            n += 1;
            slug = format!("{base}-{n}");
        }
        out.push(HeadingAnchor { level, text, slug });
    }
    out
}

/// The fence marker (` ``` ` or `~~~`) a line opens/closes with, when it is a code
/// fence (three or more of one marker char).
pub fn fence_open(trimmed: &str) -> Option<&'static str> {
    if trimmed.starts_with("```") {
        Some("```")
    } else if trimmed.starts_with("~~~") {
        Some("~~~")
    } else {
        None
    }
}

/// Parse an ATX heading line into `(level, text)`: 1–6 leading `#`, then required
/// whitespace, then the heading text (trailing closing `#` run and whitespace
/// trimmed). `None` for a non-heading line.
fn atx_heading(trimmed: &str) -> Option<(u8, String)> {
    let hashes = trimmed.chars().take_while(|&c| c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = &trimmed[hashes..];
    // A heading requires whitespace (or end of line) after the hash run.
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let text = rest.trim().trim_end_matches('#').trim().to_string();
    if text.is_empty() {
        return None;
    }
    Some((hashes as u8, text))
}

#[path = "source_map.tests.rs"]
#[cfg(test)]
mod tests;
