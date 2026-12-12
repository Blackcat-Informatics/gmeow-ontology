// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The per-slice terminology-glossary corpus producer — the term-grain slice of the
//! translation corpus (Principle 15 consumer wiring).
//!
//! The multilingual documentation `.po` catalogs (`slices/**/i18n/<lang>.po`) pair an
//! English source literal (`msgid`) with a per-language rendering (`msgstr`) keyed by
//! `msgctxt = "<term-iri>|<predicate-curie>"`. This module folds every REVIEWED
//! (non-fuzzy, present) pair into a first-class `gmeow:Glossary` — one per `(slice,
//! language)` — of `gmeow:GlossaryEntry` records, each carrying its term, predicate,
//! English source, target rendering, the Frege-triangle sense structure (a `lang:Sense`
//! on `gmeow:glossarySense` that `lang:evokes` the entry's `lang:LexicalConcept` grouping
//! key on `gmeow:glossaryConcept`), and the `lang:TranslationUnit` that holds the
//! crossing's `logic:Correspondence` law-spine (`gmeow:glossaryUnit`, the SAME
//! content-addressed identity [`crate::stages::lang_translation`] mints, so the two graphs
//! join in `gmeow.gts`).
//!
//! The glossary is a pure DERIVATION of the catalogs — never a second hand-authored
//! source (One Canonical Source). It is a term-grain VIEW distinct from the
//! translation corpus: it emits the term IRI and English source as queryable triples
//! and groups entries by a lexical concept (`gmeow:glossaryConcept`) so the cross-batch
//! consistency invariant (`lang:GlossaryTermConsistencyConstraint`) can be stated over
//! it.
//!
//! ## The Frege-triangle sense structure and the homograph escape
//!
//! Each entry carries the real OntoLex Frege triangle, not a flat concept skeleton: a
//! `lang:Sense` (`gmeow:glossarySense`) that `lang:evokes` the entry's
//! `lang:LexicalConcept` (`gmeow:glossaryConcept`). The concept remains the grouping key
//! the consistency invariant reads: it is minted from the English source skeleton, so two
//! entries whose source normalizes identically share one concept (and the fast `make
//! i18n-lint` gate requires their renderings to agree). The sense is minted per `(term,
//! source-skeleton)` and is INDEPENDENT of target language, so two DISTINCT terms sharing
//! one source skeleton (a class and its property twin) become two distinct senses that
//! both evoke the one shared concept — the exact OntoLex synonymy model (synonymy derived
//! from two senses evoking one concept, never asserted flat) — while the SAME term's fr
//! and zh renderings collapse onto one sense (one way of meaning, many language
//! renderings). A source explicitly declared a `lang:DeclaredTerminologyHomograph` (via
//! [`gmeow_docs::i18n_compile::declared_homograph_sources`], the SAME loader the lint
//! consults — no second source of truth) is instead minted a DISTINCT concept per term,
//! so its genuinely-distinct senses evoke distinct concepts and never trip the
//! single-valued invariant.
//!
//! All identities are content-addressed and the N-Triples are sorted + deduped, so the
//! corpus is byte-reproducible (no clock, no randomness).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use gmeow_docs::i18n_compile::{
    authored_turtle_files, collect_po_paths, declared_homograph_sources, is_candidate_translation,
    language_from_po, parse_po,
};
use gmeow_docs::ontology_catalogs::OntologyCatalogSource;
use gmeow_logic_compile::ir::PreservationKind;
use gmeow_logic_compile::loss_ledger::LossLedger;
use gmeow_logic_compile::projections::ProjectionResult;
use gmeow_validate::distinctiveness::skeleton;

use crate::node::{CachePolicy, Stage, StageInput, StageOutput, StageProduct};

/// Committed logical path of the human-readable per-slice terminology glossary — the
/// Markdown projection of the `graph/lang-glossary-corpus` graph, grouped by slice then
/// language. A byte-decorated opaque fanout member (it carries a GENERATED banner and
/// section headers), reconstructed by the superset gate from the
/// [`REP_LANG_PROJECTIONS`](crate::stages::archive_blobs::REP_LANG_PROJECTIONS) archive:
/// it is natural-language term inventory, so it rides the `lang:` family's rep and is
/// primed by `gmeow:dictGmeowLangAstV1` rather than by the core-tier dictionary.
pub const GLOSSARY_TABLE_PATH: &str = "generated/catalog/glossary.md";

/// Committed logical path of the OntoLex `vartrans:translation` interop lowering — the
/// RDF-native terminology projection of `graph/lang-glossary-corpus`: one
/// `vartrans:Translation` per reviewed source→target crossing, relating the source and
/// target `ontolex:LexicalSense`, grouped in a per-language `vartrans:TranslationSet`.
/// An `.ttl` RDF output, so it rides as an RDF-fanout NAMED GRAPH (its fanout IRI is
/// [`crate::stages::superset::rdf_fanout_graph_iri`] of this path), NOT a byte-decorated
/// blob: `stage-export-glossary` emits the canonical Turtle fold and the snapshot carries
/// it into `graph/fanout/projections/glossary.vartrans.ttl`, which the superset gate
/// re-serializes byte-for-byte (unlike the non-RDF `.md`/`.tbx` blobs beside it).
pub const GLOSSARY_VARTRANS_PATH: &str = "generated/projections/glossary.vartrans.ttl";

/// Committed logical path of the TBX (ISO-30042 TermBase eXchange) interop lowering — the
/// standard terminology-interchange XML projection of `graph/lang-glossary-corpus`: one
/// `<termEntry>` per lexical concept, one `<langSet>` per language, one `<tig><term>` per
/// term. A byte-decorated opaque fanout member (an XML prolog + `<!-- GENERATED -->` banner)
/// riding `stage-export-glossary`, reconstructed by the superset gate from
/// [`REP_LANG_PROJECTIONS`](crate::stages::archive_blobs::REP_LANG_PROJECTIONS) — the
/// `lang:` family's own rep — for the same reason [`GLOSSARY_TABLE_PATH`] does.
pub const GLOSSARY_TBX_PATH: &str = "generated/projections/glossary.tbx";

use gmeow_ns::GMEOW_NS;
use gmeow_ns::LANG_NS;
use gmeow_ns::LOGIC_NS;
/// The OntoLex-Lemon core namespace — the RDF-native terminology structure the vartrans
/// lowering reuses (`ontolex:LexicalEntry`/`LexicalSense`/`Form`/`writtenRep`/`isLexicalizedSenseOf`).
const ONTOLEX_NS: &str = "http://www.w3.org/ns/lemon/ontolex#";
/// The OntoLex-Lemon variation-and-translation module namespace — the crossing itself
/// (`vartrans:Translation`/`translation`/`source`/`target`/`TranslationSet`/`trans`).
const VARTRANS_NS: &str = "http://www.w3.org/ns/lemon/vartrans#";
/// Dublin Core Terms — the `dct:language` tag on a target lexical entry.
const DCT_NS: &str = "http://purl.org/dc/terms/";
/// The example-instance base every minted vartrans projection individual lives under (the
/// forward `glossary → OntoLex vartrans` peer of the sibling `lang:` projection bases).
const VARTRANS_BASE: &str = "http://example.org/lang/glossary-vartrans/";
const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
/// The example-instance base every minted glossary IRI lives under — shared with the
/// sibling `lang:` corpora so the competency queries scope with the same `STRSTARTS`.
const EXAMPLE_BASE: &str = "http://example.org/lang/";

/// The assembled glossary corpus: the sorted, byte-stable N-Triples graph
/// (`graph/lang-glossary-corpus`).
pub struct LangGlossaryCorpus {
    /// The deterministic, sorted, byte-stable N-Triples graph.
    pub ntriples: Vec<u8>,
}

/// One term-grain glossary entry derived from a single reviewed `.po` pair.
struct Entry {
    glossary_iri: String,
    slice_iri: String,
    lang: String,
    entry_iri: String,
    term: String,
    predicate: String,
    source: String,
    translation: String,
    concept_iri: String,
    sense_iri: String,
    unit_iri: String,
}

/// Build the per-slice terminology glossary corpus by folding every reviewed `.po`
/// catalog pair under `root` into its `(slice, language)` `gmeow:Glossary`.
pub fn build_corpus(root: &Path) -> Result<LangGlossaryCorpus, gmeow_errors::Diag> {
    let entries = build_entries(root, "stage-mappings")?;
    Ok(LangGlossaryCorpus {
        ntriples: emit_ntriples(&entries),
    })
}

/// Derive both required glossary products from one admitted owner/artifact
/// inventory and one entry derivation in the production mappings operation.
pub fn build_products_from_sources(
    root: &Path,
    sources: &[OntologyCatalogSource],
) -> Result<(LangGlossaryCorpus, GlossaryLoweringCorpus), gmeow_errors::Diag> {
    let entries = build_entries_from_sources(root, "stage-mappings", sources)?;
    Ok((
        LangGlossaryCorpus {
            ntriples: emit_ntriples(&entries),
        },
        build_lowering_from_entries(&entries),
    ))
}

/// Fold every reviewed `.po` catalog pair under `root` into the sorted list of term-grain
/// [`Entry`] records — the SINGLE derivation both the N-Triples corpus ([`emit_ntriples`])
/// and the human-readable table ([`render_glossary_table`]) project. Each invocation
/// currently discovers its own catalog; sharing the derivation is not shared execution.
fn build_entries(root: &Path, stage: &str) -> Result<Vec<Entry>, gmeow_errors::Diag> {
    let sources = gmeow_docs::ontology_catalogs::discover(root)?;
    build_entries_from_sources(root, stage, &sources)
}

fn build_entries_from_sources(
    root: &Path,
    stage: &str,
    sources: &[OntologyCatalogSource],
) -> Result<Vec<Entry>, gmeow_errors::Diag> {
    // The ontology-resident homograph escape — the SAME loader the make i18n-lint gate
    // consults (One Canonical Source), read from authored TTL only.
    let homographs = crate::node::measure_stage_phase(stage, "read-homographs", || {
        declared_homograph_sources(root)
    })?;

    let mut entries: Vec<Entry> = Vec::new();
    for source in sources {
        let slice_iri = source.owner_iri.clone();
        // A translation catalog is required input: invalid UTF-8 is a HARD FAIL,
        // never a silent lossy repair.
        let text = std::str::from_utf8(&source.content).map_err(|e| {
            gmeow_errors::Diag::of_kind(crate::error::StageFailed {
                cause: None,
                stage: "stage-mappings".to_string(),
                message: format!(
                    "lang-glossary: translation catalog '{}' is not valid UTF-8: {e}",
                    source.path.display()
                ),
            })
        })?;
        let lang = language_from_po(text)?.unwrap_or_default();
        let lang = lang.trim().to_string();
        // The English carrier catalog (or a header-less file) is not a glossary.
        if lang.is_empty() || lang.eq_ignore_ascii_case("en") {
            continue;
        }
        for entry in &parse_po(text, false)? {
            // Only reviewed (non-fuzzy, present) pairs are AGREED terminology; the
            // header entry and malformed msgctxts are not crossings.
            if entry.msgctxt.is_empty() || !entry.msgctxt.contains('|') {
                continue;
            }
            if !is_candidate_translation(entry) {
                continue;
            }
            let (term, predicate) = entry.msgctxt.split_once('|').unwrap();
            let src_skel = skeleton(&entry.msgid);
            // Homograph split: a declared homograph rides a per-term concept (its
            // distinct senses stay distinct); every other source shares one concept
            // per source skeleton.
            let concept_key = if homographs.contains(&src_skel) {
                format!("{src_skel}\u{1f}{term}")
            } else {
                src_skel.clone()
            };
            entries.push(Entry {
                glossary_iri: example(
                    "glossary",
                    &digest16("glossary", &format!("{slice_iri}\u{1f}{lang}")),
                ),
                slice_iri: slice_iri.clone(),
                lang: lang.clone(),
                entry_iri: example(
                    "glossary-entry",
                    &digest16("entry", &format!("{}\u{1f}{lang}", entry.msgctxt)),
                ),
                term: term.to_string(),
                predicate: predicate.to_string(),
                source: entry.msgid.clone(),
                translation: entry.msgstr.clone(),
                concept_iri: example("glossary-concept", &digest16("concept", &concept_key)),
                // The Frege-triangle sense: keyed by (term, source-skeleton) and
                // language-independent, so distinct terms sharing one source mint
                // distinct senses that both evoke the one concept (synonymy derived),
                // while one term's renderings across languages share one sense.
                sense_iri: example(
                    "glossary-sense",
                    &digest16("sense", &format!("{term}\u{1f}{src_skel}")),
                ),
                unit_iri: crate::stages::lang_translation::unit_iri(&entry.msgctxt, &lang),
            });
        }
    }

    entries.sort_by(|a, b| a.entry_iri.cmp(&b.entry_iri));
    Ok(entries)
}

/// Emit the sorted, deduped, byte-stable N-Triples for the whole glossary corpus.
fn emit_ntriples(entries: &[Entry]) -> Vec<u8> {
    let mut lines: Vec<String> = Vec::new();
    for e in entries {
        // The glossary container (one per (slice, language)) — deduped by the sort below.
        lines.push(triple(
            &e.glossary_iri,
            RDF_TYPE,
            &iri(GMEOW_NS, "Glossary"),
        ));
        lines.push(triple(
            &e.glossary_iri,
            &iri(GMEOW_NS, "glossarySlice"),
            &e.slice_iri,
        ));
        lines.push(triple_lit(
            &e.glossary_iri,
            &iri(GMEOW_NS, "glossaryLanguage"),
            &e.lang,
        ));
        lines.push(triple(
            &e.glossary_iri,
            &iri(GMEOW_NS, "glossaryEntry"),
            &e.entry_iri,
        ));

        // The term-grain entry.
        lines.push(triple(
            &e.entry_iri,
            RDF_TYPE,
            &iri(GMEOW_NS, "GlossaryEntry"),
        ));
        lines.push(triple(
            &e.entry_iri,
            &iri(GMEOW_NS, "glossaryTerm"),
            &e.term,
        ));
        lines.push(triple_lit(
            &e.entry_iri,
            &iri(GMEOW_NS, "glossaryPredicate"),
            &e.predicate,
        ));
        lines.push(triple_langlit(
            &e.entry_iri,
            &iri(GMEOW_NS, "glossarySource"),
            &e.source,
            "x-gmeow-english",
        ));
        lines.push(triple_langlit(
            &e.entry_iri,
            &iri(GMEOW_NS, "glossaryTranslation"),
            &e.translation,
            &e.lang,
        ));
        lines.push(triple(
            &e.entry_iri,
            &iri(GMEOW_NS, "glossaryConcept"),
            &e.concept_iri,
        ));
        lines.push(triple(
            &e.entry_iri,
            &iri(GMEOW_NS, "glossarySense"),
            &e.sense_iri,
        ));
        lines.push(triple(
            &e.entry_iri,
            &iri(GMEOW_NS, "glossaryUnit"),
            &e.unit_iri,
        ));

        // The Frege triangle: the entry's sense (the ontolex:LexicalSense peer) evokes the
        // lexical concept (the ontolex:LexicalConcept peer). Both are typed so the graph is
        // self-describing; two distinct senses evoking one concept ARE the synonymy the
        // consistency invariant groups on gmeow:glossaryConcept.
        lines.push(triple(&e.sense_iri, RDF_TYPE, &iri(LANG_NS, "Sense")));
        lines.push(triple(
            &e.sense_iri,
            &iri(LANG_NS, "evokes"),
            &e.concept_iri,
        ));
        lines.push(triple(
            &e.concept_iri,
            RDF_TYPE,
            &iri(LANG_NS, "LexicalConcept"),
        ));
    }

    lines.sort();
    lines.dedup();
    let mut out = lines.join("\n");
    out.push('\n');
    out.into_bytes()
}

// ── N-Triples helpers (mirroring the sibling lang: corpora) ──────────────────────

fn iri(ns: &str, local: &str) -> String {
    format!("{ns}{local}")
}

fn example(segment: &str, id: &str) -> String {
    format!("{EXAMPLE_BASE}{segment}/{id}")
}

/// A stable 16-hex-char content address over a domain-separated key.
fn digest16(domain: &str, key: &str) -> String {
    let digest = Sha256::digest(format!("{domain}\u{1f}{key}").as_bytes());
    purrdf_hash::hex::encode(&digest[..8])
}

fn triple(subject: &str, predicate: &str, object: &str) -> String {
    format!("<{subject}> <{predicate}> <{object}> .")
}

fn triple_lit(subject: &str, predicate: &str, literal: &str) -> String {
    format!("<{subject}> <{predicate}> {} .", nt_literal(literal))
}

/// Escape a string as an N-Triples quoted literal (UTF-8 passes through verbatim).
fn nt_literal(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

// ── The human-readable glossary table (a byte-decorated `lang:`-family projection) ───────

/// The GENERATED banner + prose head of the glossary table. Its presence (a comment
/// banner + Markdown section headers, not graph data) is why the artifact rides an opaque
/// archive member rather than a canonical named-graph fold.
const TABLE_HEADER: &str = "<!-- GENERATED by gmeow lang-glossary — DO NOT EDIT. -->\n\n# Terminology glossary\n\nPer-slice bilingual terminology derived from the reviewed `slices/**/i18n/<lang>.po`\ncatalogs — the human-readable projection of the `graph/lang-glossary-corpus` graph in\n`gmeow.gts`. One row per reviewed source→target crossing: the term, the annotation\npredicate, the English source, the target rendering, and the lexical concept it groups\nunder (two rows sharing one concept are the synonymy the cross-batch consistency\ninvariant reads).\n";

/// The trailing local segment of an IRI (after the final `/` or `#`) — the readable name
/// for the term and concept columns. A lossy, sanctioned projection detail.
fn localname(iri: &str) -> String {
    iri.rsplit(['/', '#']).next().unwrap_or(iri).to_string()
}

/// Escape a value for a single Markdown table cell: collapse every newline/tab to a space
/// (a cell is one line) and escape the column separator. Deterministic and total.
fn cell(value: &str) -> String {
    let collapsed: String = value
        .chars()
        .map(|c| {
            if matches!(c, '\n' | '\r' | '\t') {
                ' '
            } else {
                c
            }
        })
        .collect();
    collapsed.replace('|', "\\|")
}

/// Render the human-readable glossary table from the SAME [`Entry`] list the N-Triples
/// corpus folds ([`build_entries`]) — grouped by slice then language, sorted and
/// deterministic (no clock, no randomness). A pure projection of the corpus (Principle
/// 4/17): lossy (localnames, whitespace-collapsed cells) but byte-reconstructible from the
/// bundle, and provably non-drifting from the graph because both read one in-memory list.
fn render_glossary_table(entries: &[Entry]) -> String {
    // Stable presentation order: slice, then language, then term, predicate, source.
    let mut rows: Vec<&Entry> = entries.iter().collect();
    rows.sort_by(|a, b| {
        (&a.slice_iri, &a.lang, &a.term, &a.predicate, &a.source).cmp(&(
            &b.slice_iri,
            &b.lang,
            &b.term,
            &b.predicate,
            &b.source,
        ))
    });

    let mut out = String::from(TABLE_HEADER);
    let mut cur_slice: Option<&str> = None;
    let mut cur_lang: Option<&str> = None;
    let mut slice_count = 0usize;
    let mut group_count = 0usize;
    for e in &rows {
        if cur_slice != Some(e.slice_iri.as_str()) {
            cur_slice = Some(&e.slice_iri);
            cur_lang = None;
            slice_count += 1;
            out.push_str(&format!(
                "\n## slice: {} (`{}`)\n",
                localname(&e.slice_iri),
                e.slice_iri
            ));
        }
        if cur_lang != Some(e.lang.as_str()) {
            cur_lang = Some(&e.lang);
            group_count += 1;
            out.push_str(&format!(
                "\n### language: {lang}\n\n| term | predicate | English source | {lang} rendering | concept |\n|---|---|---|---|---|\n",
                lang = e.lang
            ));
        }
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            cell(&localname(&e.term)),
            cell(&e.predicate),
            cell(&e.source),
            cell(&e.translation),
            cell(&localname(&e.concept_iri))
        ));
    }

    out.push_str(&format!(
        "\n**{} entries** across {group_count} per-slice glossary group(s) in {slice_count} slice(s).\n",
        rows.len()
    ));
    out
}

// ── The two external interop lowerings (Principle-17 generated lowering artifacts) ──────
//
// Both project the SAME reviewed-crossing [`Entry`] list ([`build_entries`]) the graph folds
// — never a second `.po` parse — so the interchange files and the graph cannot drift. Both
// are LOSSY sound-under-approximations: they carry the term↔term crossing faithfully but drop
// the sense law-spine (the `logic:Correspondence` on the `lang:TranslationUnit`), the
// crossing's `logic:preservationKind`, the annotation-predicate provenance, and the homograph
// declaration; TBX additionally flattens the whole Frege-triangle sense structure and the term
// IRI grounding. Every drop is enumerated in the paired `lang:ProjectionEmission` record
// ([`build_lowering_corpus`]) so honest-lossy is a passing conformance state and silent-lossy
// is a red build (`lang:UndeclaredUnsupportedConstruct`).

/// Render the OntoLex `vartrans:translation` lowering as deterministic N-Triples/Turtle-subset
/// statements: each reviewed crossing becomes a `vartrans:Translation` relating a source
/// `ontolex:LexicalSense` (REUSING the carried `lang:Sense` identity, the OntoLex peer) to a
/// per-crossing target `ontolex:LexicalSense`, both linked by `ontolex:isLexicalizedSenseOf` to the shared
/// `lang:LexicalConcept`, and grouped in a per-language `vartrans:TranslationSet`. Sorted +
/// deduped over full-IRI statements (a valid Turtle subset — no banner, no prefixes), so it
/// canonicalizes to the exact fanout fold in [`vartrans_fanout_ttl`] and is byte-reproducible
/// (no clock, no randomness).
fn render_vartrans_statements(entries: &[Entry]) -> String {
    let mut lines: Vec<String> = Vec::new();
    for e in entries {
        let sense_local = localname(&e.sense_iri);
        let entry_local = localname(&e.entry_iri);
        // The source lexical entry/form/sense: keyed by the carried sense (language-independent),
        // so two languages of one term share one source sense — the OntoLex synonymy peer.
        let src_entry = format!("{VARTRANS_BASE}entry-src/{sense_local}");
        let src_form = format!("{VARTRANS_BASE}form-src/{sense_local}");
        let src_sense = e.sense_iri.clone();
        // The target lexical entry/form/sense + the crossing: keyed per crossing (a distinct
        // rendering per (term, language, predicate) crossing).
        let tgt_entry = format!("{VARTRANS_BASE}entry-tgt/{entry_local}");
        let tgt_form = format!("{VARTRANS_BASE}form-tgt/{entry_local}");
        let tgt_sense = format!("{VARTRANS_BASE}sense-tgt/{entry_local}");
        let translation = format!("{VARTRANS_BASE}translation/{entry_local}");
        let trans_set = format!("{VARTRANS_BASE}set/{}", e.lang);

        lines.push(triple(
            &src_entry,
            RDF_TYPE,
            &iri(ONTOLEX_NS, "LexicalEntry"),
        ));
        lines.push(triple(
            &src_entry,
            &iri(ONTOLEX_NS, "canonicalForm"),
            &src_form,
        ));
        lines.push(triple(&src_entry, &iri(ONTOLEX_NS, "sense"), &src_sense));
        lines.push(triple(&src_form, RDF_TYPE, &iri(ONTOLEX_NS, "Form")));
        lines.push(triple_langlit(
            &src_form,
            &iri(ONTOLEX_NS, "writtenRep"),
            &e.source,
            "en",
        ));
        lines.push(triple(
            &src_sense,
            RDF_TYPE,
            &iri(ONTOLEX_NS, "LexicalSense"),
        ));
        lines.push(triple(
            &src_sense,
            &iri(ONTOLEX_NS, "isLexicalizedSenseOf"),
            &e.concept_iri,
        ));

        lines.push(triple(
            &tgt_entry,
            RDF_TYPE,
            &iri(ONTOLEX_NS, "LexicalEntry"),
        ));
        lines.push(triple(
            &tgt_entry,
            &iri(ONTOLEX_NS, "canonicalForm"),
            &tgt_form,
        ));
        lines.push(triple(&tgt_entry, &iri(ONTOLEX_NS, "sense"), &tgt_sense));
        lines.push(triple_lit(&tgt_entry, &iri(DCT_NS, "language"), &e.lang));
        lines.push(triple(&tgt_form, RDF_TYPE, &iri(ONTOLEX_NS, "Form")));
        lines.push(triple_langlit(
            &tgt_form,
            &iri(ONTOLEX_NS, "writtenRep"),
            &e.translation,
            &e.lang,
        ));
        lines.push(triple(
            &tgt_sense,
            RDF_TYPE,
            &iri(ONTOLEX_NS, "LexicalSense"),
        ));
        lines.push(triple(
            &tgt_sense,
            &iri(ONTOLEX_NS, "isLexicalizedSenseOf"),
            &e.concept_iri,
        ));

        lines.push(triple(
            &translation,
            RDF_TYPE,
            &iri(VARTRANS_NS, "Translation"),
        ));
        lines.push(triple(
            &translation,
            &iri(VARTRANS_NS, "source"),
            &src_sense,
        ));
        lines.push(triple(
            &translation,
            &iri(VARTRANS_NS, "target"),
            &tgt_sense,
        ));
        lines.push(triple(
            &trans_set,
            RDF_TYPE,
            &iri(VARTRANS_NS, "TranslationSet"),
        ));
        lines.push(triple(&trans_set, &iri(VARTRANS_NS, "trans"), &translation));
    }
    lines.sort();
    lines.dedup();
    let mut out = String::new();
    for line in &lines {
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// The canonical Turtle fold of the OntoLex vartrans lowering — the EXACT bytes the superset
/// gate reconstructs from the `graph/fanout/projections/glossary.vartrans.ttl` named graph.
/// Emitted through the single wasm-clean canonical-Turtle renderer under the shared prefix
/// authority ([`crate::stages::superset::rdf_prefixes`]), so `committed file == named-graph
/// fold` holds by construction (identical prefix selection + renderer on both legs, exactly
/// like `generated/evals/scores.ttl`). No banner: an RDF file travels as RDF, never a blob.
fn vartrans_fanout_ttl(entries: &[Entry]) -> Result<Vec<u8>, gmeow_errors::Diag> {
    let statements = crate::node::measure_stage_phase(
        "stage-export-glossary",
        "render-vartrans-statements",
        || render_vartrans_statements(entries),
    );
    crate::node::measure_stage_phase("stage-export-glossary", "canonicalize-vartrans", || {
        purrdf::turtle_normalize::canonical_turtle(
            statements.as_bytes(),
            &crate::stages::superset::rdf_prefixes(),
        )
    })
    .map(String::into_bytes)
    .map_err(|e| {
        gmeow_errors::Diag::of_kind(crate::error::StageFailed {
            cause: None,
            stage: "stage-export-glossary".to_string(),
            message: format!("canonicalize {GLOSSARY_VARTRANS_PATH}: {e}"),
        })
    })
}

/// Render the TBX (ISO-30042 TermBase eXchange) lowering as deterministic XML: one
/// `<termEntry>` per lexical concept (the grouping key the glossary already folds on), one
/// `<langSet xml:lang=…>` per language (English source + each target rendering), one
/// `<tig><term>` per distinct term. Grouped and sorted by concept then language then term, XML
/// escaped, no clock — so the termbase is byte-reproducible.
fn render_tbx(entries: &[Entry]) -> String {
    // concept → language → sorted distinct terms. The English source rides the "en" langSet;
    // each target rendering rides its own language langSet.
    let mut concepts: BTreeMap<&str, BTreeMap<&str, BTreeSet<&str>>> = BTreeMap::new();
    for e in entries {
        let by_lang = concepts.entry(e.concept_iri.as_str()).or_default();
        by_lang.entry("en").or_default().insert(e.source.as_str());
        by_lang
            .entry(e.lang.as_str())
            .or_default()
            .insert(e.translation.as_str());
    }

    let mut out = String::from(TBX_HEADER);
    for (concept, by_lang) in &concepts {
        let id = format!("c-{}", localname(concept));
        out.push_str(&format!("      <termEntry id=\"{}\">\n", xml_attr(&id)));
        for (lang, terms) in by_lang {
            out.push_str(&format!(
                "        <langSet xml:lang=\"{}\">\n",
                xml_attr(lang)
            ));
            for term in terms {
                out.push_str("          <tig>\n");
                out.push_str(&format!("            <term>{}</term>\n", xml_text(term)));
                out.push_str("          </tig>\n");
            }
            out.push_str("        </langSet>\n");
        }
        out.push_str("      </termEntry>\n");
    }
    out.push_str(TBX_FOOTER);
    out
}

/// The XML prolog + `<!-- GENERATED -->` banner + `<martif>` head of the TBX termbase.
const TBX_HEADER: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- GENERATED by gmeow lang-glossary — DO NOT EDIT. -->\n<martif type=\"TBX\" xml:lang=\"en\">\n  <martifHeader>\n    <fileDesc>\n      <sourceDesc>\n        <p>Projected from the GMEOW per-slice terminology glossary (graph/lang-glossary-corpus): one termEntry per lexical concept, one langSet per language, one tig per term. A LOSSY sound under-approximation — the Frege-triangle sense structure, the crossing's logic:Correspondence law-spine and preservation kind, the predicate provenance, the homograph declaration, and the term IRI grounding are dropped. The honest drop list rides the lang:ProjectionEmission \"TBX (ISO 30042)\" record in graph/lang-projection-corpus.</p>\n      </sourceDesc>\n    </fileDesc>\n  </martifHeader>\n  <text>\n    <body>\n";

/// The `<martif>` tail of the TBX termbase.
const TBX_FOOTER: &str = "    </body>\n  </text>\n</martif>\n";

/// Escape a value for XML element content (`&`, `<`, `>`).
fn xml_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Escape a value for a double-quoted XML attribute (`&`, `<`, `>`, `"`).
fn xml_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

/// A language-tagged N-Triples/Turtle literal object (`"text"@lang`).
fn triple_langlit(subject: &str, predicate: &str, text: &str, lang: &str) -> String {
    format!("<{subject}> <{predicate}> {}@{lang} .", nt_literal(text))
}

// ── The honest per-target loss ledger (the `lang:ProjectionEmission` records) ─────────────

/// The assembled glossary interop-lowering corpus: the two `lang:ProjectionEmission` records
/// (folded into `graph/lang-projection-corpus` by the mappings stage), the two honest lossy
/// loss-ledger rows, and the loss store their enumerated drops are interned into.
pub struct GlossaryLoweringCorpus {
    /// The deterministic, sorted N-Triples of the two `lang:ProjectionEmission` records —
    /// appended to `graph/lang-projection-corpus` alongside the sibling `lang:` emissions.
    pub emission_ntriples: Vec<u8>,
    /// One honest lossy `ProjectionResult` per target (`SoundUnderApproximation`). The rows
    /// carry only identity/judgment; their enumerated drops live in [`loss`](Self::loss).
    pub ledger: Vec<ProjectionResult>,
    /// The loss store each target's enumerated drops are interned into, keyed by target focus.
    /// The mappings stage unions it into the single report loss store.
    pub loss: LossLedger,
}

/// One glossary interop target: its human-readable emission name, its loss-ledger focus key,
/// whether its artifact is RDF, and the ordered list of constructs it drops (the honest
/// `logic:unsupportedConstruct` set — enumerated because both targets are lossy).
struct LoweringTarget {
    name: &'static str,
    ledger_key: &'static str,
    is_rdf: bool,
    drops: &'static [(&'static str, &'static str)],
}

/// The two shipped glossary interop lowerings. Every drop is a construct the glossary corpus
/// carries that the target cannot: an undeclared drop trips `lang:UndeclaredUnsupportedConstruct`
/// (the overclaim floor, over bundle data), so honest-lossy is the only passing state.
const LOWERING_TARGETS: &[LoweringTarget] = &[
    LoweringTarget {
        name: "OntoLex vartrans",
        ledger_key: "glossary-lowering:ontolex-vartrans",
        is_rdf: true,
        // vartrans is RDF-native and keeps the sense/concept structure; it still drops the
        // crossing's law-spine and provenance.
        drops: &[
            (
                "https://blackcatinformatics.ca/gmeow/glossaryUnit",
                "the lang:TranslationUnit crossing's logic:Correspondence law-spine (gmeow:glossaryUnit)",
            ),
            (
                "https://blackcatinformatics.ca/logic/preservationKind",
                "the crossing's logic:preservationKind judgment",
            ),
            (
                "https://blackcatinformatics.ca/gmeow/glossaryPredicate",
                "the gmeow:glossaryPredicate annotation-predicate provenance",
            ),
            (
                "https://blackcatinformatics.ca/lang/DeclaredTerminologyHomograph",
                "the lang:DeclaredTerminologyHomograph declaration that split the concept",
            ),
        ],
    },
    LoweringTarget {
        name: "TBX (ISO 30042)",
        ledger_key: "glossary-lowering:tbx",
        is_rdf: false,
        // TBX is a flat concept/langSet/term termbase; it flattens the whole Frege triangle and
        // the term IRI grounding on top of the crossing law-spine and provenance.
        drops: &[
            (
                "https://blackcatinformatics.ca/lang/Sense",
                "the OntoLex Frege-triangle sense structure (lang:Sense / lang:evokes / lang:LexicalConcept)",
            ),
            (
                "https://blackcatinformatics.ca/gmeow/glossaryUnit",
                "the lang:TranslationUnit crossing's logic:Correspondence law-spine (gmeow:glossaryUnit)",
            ),
            (
                "https://blackcatinformatics.ca/logic/preservationKind",
                "the crossing's logic:preservationKind judgment",
            ),
            (
                "https://blackcatinformatics.ca/gmeow/glossaryPredicate",
                "the gmeow:glossaryPredicate annotation-predicate provenance",
            ),
            (
                "https://blackcatinformatics.ca/lang/DeclaredTerminologyHomograph",
                "the lang:DeclaredTerminologyHomograph declaration that split the concept",
            ),
            (
                "https://blackcatinformatics.ca/gmeow/glossaryTerm",
                "the gmeow:glossaryTerm IRI grounding (TBX terms are plain strings)",
            ),
        ],
    },
];

/// Build the two glossary interop lowerings' honest loss ledger: for each target, one
/// `lang:ProjectionEmission` record (folded into `graph/lang-projection-corpus`) declaring its
/// target name, the projected source senses, its `SoundUnderApproximation` preservation kind,
/// and every dropped construct — plus its `ProjectionResult` row + interned drops. Derived from
/// the same deterministic reviewed-crossing [`build_entries`] derivation as the rendered
/// artifacts and the graph. This invocation currently reads its own inputs.
pub fn build_lowering_corpus(root: &Path) -> Result<GlossaryLoweringCorpus, gmeow_errors::Diag> {
    let entries = build_entries(root, "stage-mappings")?;
    Ok(build_lowering_from_entries(&entries))
}

/// Fold the interop-lowering loss ledger from the in-memory [`Entry`] list (the shared
/// derivation, so the emission records, the rendered artifacts, and the glossary graph never
/// drift). Exposed to the test module and [`build_lowering_corpus`].
fn build_lowering_from_entries(entries: &[Entry]) -> GlossaryLoweringCorpus {
    // The distinct source senses the lowerings project FROM (a `lang:Sense`, the range
    // lang:projectsSource names). Sense-grain, sorted + deduped: two languages of one term
    // share one source sense, so the record names each source sense once.
    let mut senses: Vec<&str> = entries.iter().map(|e| e.sense_iri.as_str()).collect();
    senses.sort_unstable();
    senses.dedup();

    let mut lines: Vec<String> = Vec::new();
    let mut ledger: Vec<ProjectionResult> = Vec::new();
    let mut loss = LossLedger::new();

    for target in LOWERING_TARGETS {
        let emission_iri = example(
            "glossary-projection-emission",
            &digest16("glossary-projection-emission", target.name),
        );
        lines.push(triple(
            &emission_iri,
            RDF_TYPE,
            &iri(LANG_NS, "ProjectionEmission"),
        ));
        lines.push(triple_lit(
            &emission_iri,
            &iri(LANG_NS, "projectionTargetName"),
            target.name,
        ));
        for sense in &senses {
            lines.push(triple(
                &emission_iri,
                &iri(LANG_NS, "projectsSource"),
                sense,
            ));
        }
        // NOT Exact — both lowerings drop structure; a sound under-approximation (the emitted
        // term↔term crossings are entailed, but the projection is incomplete).
        lines.push(triple(
            &emission_iri,
            &iri(LOGIC_NS, "preservationKind"),
            &PreservationKind::SoundUnder.iri(),
        ));
        for (term, note) in target.drops {
            lines.push(triple(
                &emission_iri,
                &iri(LOGIC_NS, "unsupportedConstruct"),
                term,
            ));
            lines.push(triple_lit(
                &emission_iri,
                "http://www.w3.org/2000/01/rdf-schema#comment",
                note,
            ));
        }

        // The honest lossy ledger row + its interned drops (the same overclaim-floored
        // plumbing the sibling `lang:` lowerings use). SoundUnder with a non-empty residue
        // clears assert_no_overclaim.
        let drops_owned: Vec<String> = target
            .drops
            .iter()
            .map(|(term, _)| (*term).to_owned())
            .collect();
        loss.record_projection_drops(
            target.ledger_key,
            PreservationKind::SoundUnder,
            &drops_owned,
            &drops_owned,
        );
        ledger.push(ProjectionResult {
            target: target.ledger_key.to_owned(),
            content: format!(
                "glossary crossings lowered to {}: sound under-approximation (term↔term carried; \
                 {} construct(s) dropped)",
                target.name,
                target.drops.len()
            ),
            is_rdf: target.is_rdf,
            preservation: PreservationKind::SoundUnder,
            complexity: "n/a".to_owned(),
        });
    }

    lines.sort();
    lines.dedup();
    let mut emission_ntriples = lines.join("\n");
    emission_ntriples.push('\n');
    GlossaryLoweringCorpus {
        emission_ntriples: emission_ntriples.into_bytes(),
        ledger,
        loss,
    }
}

// ── Stage impl ───────────────────────────────────────────────────────────────────────────

/// The `stage-export-glossary` export leaf: the committed human-readable terminology
/// glossary table, projected from the SAME reviewed `.po` fold `graph/lang-glossary-corpus`
/// carries (via [`build_entries`]). The source-reading leaf currently repeats that
/// derivation independently, like [`crate::stages::matrix::MatrixStage`]
/// (`consumes() == []`): it reads the authored catalogs + homograph declarations directly.
/// Its two NON-RDF surfaces are tarred into the `lang:` family's archive by
/// `stage-archive-blobs`; the `.vartrans.ttl` rides its RDF-fanout named graph.
pub struct GlossaryTableStage;

impl Stage for GlossaryTableStage {
    fn id(&self) -> &str {
        "stage-export-glossary"
    }
    fn output_family(&self) -> crate::node::OutputFamily {
        crate::node::OutputFamily::Generated
    }
    fn consumes(&self) -> &[String] {
        &[]
    }
    fn cache_policy(&self) -> CachePolicy {
        // This leaf currently recomputes. Attribute source discovery and rendering
        // with phase observations before changing its cache policy.
        CachePolicy::Recompute
    }
    fn impl_version(&self) -> &str {
        "lang_glossary_table.v1"
    }
    fn input_files(&self, root: &Path) -> Result<Vec<PathBuf>, gmeow_errors::Diag> {
        // `consumes() == []`: the table is a pure fold of the reviewed `.po` catalogs
        // (`slices/**/i18n/*.po`) and the homograph escape's authored TTL. Declare BOTH
        // read surfaces so any edit — a new/changed translation, a flipped homograph
        // declaration — busts the cache. This is the SAME input set `build_entries`
        // reads (the `.po` via the slice catalog, the homographs via `authored_turtle_files`).
        let mut files = collect_po_paths(root)?;
        files.extend(authored_turtle_files(root)?);
        files.sort();
        files.dedup();
        Ok(files)
    }
    fn run(&self, input: StageInput<'_>) -> Result<StageOutput, gmeow_errors::Diag> {
        let entries = crate::node::measure_stage_phase(self.id(), "build-entries", || {
            build_entries(input.root, self.id())
        })?;
        tracing::info!(target: "pipeline_phase", stage = self.id(), entries = entries.len(), "glossary input size");
        let md = crate::node::measure_stage_phase(self.id(), "render-table", || {
            render_glossary_table(&entries)
        });
        let mut artifacts: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        artifacts.insert(GLOSSARY_TABLE_PATH.to_string(), md.into_bytes());
        // The two external terminology-interchange lowerings (Principle-17 generated
        // lowerings), projected from the SAME reviewed-crossing entry list. The OntoLex
        // vartrans lowering is an `.ttl` RDF output: it rides as the canonical fold of the
        // RDF-fanout named graph `graph/fanout/projections/glossary.vartrans.ttl` (the
        // snapshot's `rdf_fanout_members` reads these bytes off this product and the superset
        // gate re-serializes them byte-for-byte), NOT an opaque blob. The TBX termbase is
        // non-RDF XML, so it is a byte-decorated archive member beside the readable
        // `.md` table — both on the `lang:` family's own rep, not the general opaque one.
        artifacts.insert(
            GLOSSARY_VARTRANS_PATH.to_string(),
            vartrans_fanout_ttl(&entries)?,
        );
        artifacts.insert(
            GLOSSARY_TBX_PATH.to_string(),
            crate::node::measure_stage_phase(self.id(), "render-tbx", || {
                render_tbx(&entries).into_bytes()
            }),
        );
        tracing::info!(
            target: "pipeline_phase", stage = self.id(),
            artifact_bytes = artifacts.values().map(Vec::len).sum::<usize>(),
            "glossary output size"
        );
        crate::node::measure_stage_phase(self.id(), "publish-glossary-product", || {
            Ok(StageOutput::new(StageProduct::from_artifacts(
                self.id(),
                artifacts,
            )?))
        })
    }
}

#[path = "lang_glossary.tests.rs"]
#[cfg(test)]
mod tests;
