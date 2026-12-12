// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Join authored citation markers to the canonical ledger, using the source
//! heading for backlinks and the external selector for bibliographic pinpoints.

use super::Source;
use crate::model::{DocsError, DocsModel};
use crate::source_map::heading_anchors;
use crate::store::Store;
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use std::collections::{BTreeMap, BTreeSet};

const GM: &str = "https://blackcatinformatics.ca/gmeow/";
const MARKER: &str = "<!-- cite:";

struct Citation {
    act: String,
    work: String,
    display: String,
    url: String,
    locator: String,
    heading: String,
}

fn marker(comment: &str) -> Option<&str> {
    comment
        .strip_prefix(MARKER)?
        .strip_suffix("-->")
        .map(|key| key.trim().trim_matches('`'))
}

fn citations(doc: &Source<'_>, store: &Store) -> Result<Vec<Citation>, DocsError> {
    let mut result = Vec::new();
    if !doc.text.contains(MARKER) {
        return Ok(result);
    }
    let mut keys = BTreeSet::new();
    let headings = heading_anchors(doc.text);
    let mut heading = headings.iter();
    let mut current = None;
    let mut link = None;
    let mut end = 0;
    for (event, range) in Parser::new_ext(doc.text, Options::ENABLE_TABLES).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { .. }) => current = heading.next(),
            Event::Start(Tag::Link { dest_url, .. }) => link = Some(dest_url),
            Event::End(TagEnd::Link) => end = range.end,
            Event::InlineHtml(comment) | Event::Html(comment) if comment.starts_with(MARKER) => {
                let invalid = |why: &str| {
                    DocsError::Publication(format!("{}: {comment} {why}", doc.repo_path))
                };
                let key = marker(&comment).ok_or_else(|| invalid("malformed marker"))?;
                if !keys.insert(key.to_owned()) {
                    return Err(invalid("duplicate citation act"));
                }
                let Some(url) = link.take().filter(|_| end == range.start) else {
                    return Err(invalid("place immediately after a source link"));
                };
                let act = format!("{GM}references/citation/{key}");
                let one = |field: &str| -> Result<String, DocsError> {
                    let names = store.named_objects(&act, &format!("{GM}{field}"));
                    if let [one] = names.as_slice() {
                        Ok(one.clone())
                    } else {
                        Err(invalid(&format!("expected one {field}")))
                    }
                };
                let source = one("citingEntity")?;
                if source != format!("{GM}repo/{}", doc.repo_path) {
                    return Err(invalid("citing work disagrees with source path"));
                }
                one("citationIntent")?;
                let work = one("citedEntity")?;
                let selector = one("viaSelector")?;
                for (node, kind) in [
                    (&act, "CitationAct"),
                    (&source, "CreativeWork"),
                    (&work, "CreativeWork"),
                    (&selector, "Selector"),
                ] {
                    if !store
                        .named_objects(node, "http://www.w3.org/1999/02/22-rdf-syntax-ns#type")
                        .contains(&format!("{GM}{kind}"))
                    {
                        return Err(invalid(&format!("expected {kind} at {node}")));
                    }
                }
                let locator = store
                    .first_literal(&selector, &format!("{GM}selectorLocator"))
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| invalid("missing pinpoint"))?;
                let display = store
                    .first_literal(&work, &format!("{GM}bibliographicCitation"))
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| invalid("missing bibliographic citation"))?;
                let hrefs = store.literals(&selector, &format!("{GM}locusHref"));
                if !matches!(hrefs.as_slice(),[href] if href==url.as_ref())
                    || !url.starts_with("https://")
                {
                    return Err(invalid("source URL disagrees with selector"));
                }
                let heading = current
                    .ok_or_else(|| invalid("citation must follow a heading"))?
                    .slug
                    .clone();
                result.push(Citation {
                    act,
                    work,
                    display,
                    url: url.to_string(),
                    locator,
                    heading,
                });
            }
            _ => {}
        }
    }
    Ok(result)
}

pub(crate) fn clean_body(source: &str, notes: &str) -> String {
    let mut body = String::with_capacity(source.len() + notes.len());
    let mut cursor = 0;
    for (event, range) in Parser::new_ext(source, Options::ENABLE_TABLES).into_offset_iter() {
        if let Event::InlineHtml(comment) | Event::Html(comment) = event
            && marker(&comment).is_some()
        {
            body.push_str(&source[cursor..range.start]);
            cursor = range.end;
        }
    }
    body.push_str(&source[cursor..]);
    body.push_str(notes);
    body
}

fn relative(from: &str, to: &str) -> String {
    let mut dir = from.split('/').collect::<Vec<_>>();
    dir.pop();
    let target = to.split('/').collect::<Vec<_>>();
    let shared = dir.iter().zip(&target).take_while(|(a, b)| a == b).count();
    format!(
        "{}{}",
        "../".repeat(dir.len() - shared),
        target[shared..].join("/")
    )
}

fn label(s: &str) -> String {
    s.replace(['[', ']'], "").replace(['\n', '\r'], " ")
}

pub(super) fn navigation(
    model: &DocsModel,
    store: &Store,
) -> Result<BTreeMap<String, String>, DocsError> {
    let mut pages = Vec::new();
    let mut expected = BTreeSet::new();
    for act in store.subjects_of_type(&format!("{GM}CitationAct")) {
        let citing = store.named_objects(&act, &format!("{GM}citingEntity"));
        if citing.iter().any(|iri| {
            iri.strip_prefix(&format!("{GM}repo/")).is_some_and(|path| {
                path.ends_with(".md")
                    && (path.starts_with("slices/grounding/")
                        || path.starts_with("docs/POSITIONS/"))
            })
        }) {
            expected.insert(act);
        }
    }
    let mut uses: BTreeMap<String, BTreeSet<(String, String, String)>> = BTreeMap::new();
    for doc in model.sources() {
        let refs = citations(&doc, store)?;
        if refs.is_empty() {
            continue;
        }
        let mut works: BTreeMap<String, Vec<Citation>> = BTreeMap::new();
        for citation in refs {
            expected.remove(&citation.act);
            uses.entry(citation.work.clone()).or_default().insert((
                doc.repo_path.clone(),
                label(doc.title),
                citation.heading.clone(),
            ));
            works
                .entry(citation.work.clone())
                .or_default()
                .push(citation);
        }
        pages.push((doc, works));
    }
    if let Some(missing) = expected.first() {
        return Err(DocsError::Publication(format!(
            "missing inline marker for citation act {missing}"
        )));
    }
    let mut notes = BTreeMap::new();
    for (doc, works) in pages {
        let mut text = String::from("\n\n## References\n\n");
        for (work, entries) in works {
            let first = &entries[0];
            text.push_str(&format!("- {} ", label(&first.display)));
            for entry in entries {
                text.push_str(&format!(
                    "[{}]({}) ([passage](#{})). ",
                    label(&entry.locator),
                    entry.url,
                    entry.heading
                ));
            }
            let links = uses[&work]
                .iter()
                .filter(|(path, _, _)| *path != doc.repo_path)
                .map(|(path, title, slug)| {
                    format!("[{title}]({}#{slug})", relative(&doc.repo_path, path))
                })
                .collect::<Vec<_>>();
            if !links.is_empty() {
                text.push_str(&format!("Also cited in {}.", links.join(", ")));
            }
            text.push('\n');
        }
        notes.insert(doc.page, text);
    }
    Ok(notes)
}
