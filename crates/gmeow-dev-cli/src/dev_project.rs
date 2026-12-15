// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Repo-anchored projection / description commands: `describe`, the docs fanout
//! used by `sync`, `temporal`, `import-foundation`, `crossref`, and
//! `compliance-report`.

use std::collections::BTreeMap;
use std::path::Path;

use gmeow_cli_core::{DocsProjectionReport, reconcile_docs_projection_tree};

use gmeow_dev_support::dev_common::{
    emit_error, fail, fail_code, note, project_root, snapshot_bytes,
};
use gmeow_dev_support::error;

/// Aggregate render and filesystem-reconciliation outcome for the complete
/// external documentation fanout selected by `gmeow-dev sync`.
#[derive(Debug, Default)]
pub struct DocsSyncReport {
    pub output_paths: Vec<String>,
    pub reconciliation: DocsProjectionReport,
}

/// `gmeow-dev describe TERM [--gts --lang]` — render one term card.
pub fn describe(term: &str, gts: Option<&Path>, lang: Option<&str>) -> i32 {
    let root = project_root();
    let bytes = match gts {
        Some(path) => match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => return fail(format!("cannot read {}: {e}", path.display())),
        },
        None => match snapshot_bytes(&root) {
            Ok(b) => b,
            Err(code) => return code,
        },
    };
    let resolved: Option<String> = lang
        .map(str::to_owned)
        .or_else(|| std::env::var("GMEOW_LANG").ok());
    // The JSON Schema `$defs` key set folded into THIS bundle — the
    // model-existence signal `build_card` gates a class's `python_model` link on
    // (a class with no `$defs` entry has no generated Pydantic model, so the link
    // must never be fabricated).
    let modeled_defs = match gmeow_pipeline::bundle_blobs::Bundle::from_snapshot(&bytes)
        .and_then(|bundle| bundle.modeled_def_keys())
    {
        Ok(defs) => defs,
        Err(e) => {
            return fail(format!(
                "cannot read the bundled JSON Schema for the model-existence gate: {e}"
            ));
        }
    };
    let (text, status) = gmeow_docs::describe(
        term,
        &bytes,
        resolved.as_deref(),
        gmeow_docs::card::CardFormat::Prose,
        &modeled_defs,
    );
    // Map each backend failure kind to its OWN typed diagnostic code — a
    // resolution miss, a cross-namespace ambiguity, an unknown language, and a
    // bundle-load failure are distinct, greppable codes (mirrors the shipped
    // `gmeow describe` mapping in `gmeow-cli::commands::describe`).
    use gmeow_docs::DescribeStatus;
    match status {
        DescribeStatus::Ok => println!("{text}"),
        DescribeStatus::Unresolved => emit_error("gmeow-dev.describe.unresolved", text),
        DescribeStatus::Ambiguous => emit_error("gmeow-dev.describe.ambiguous", text),
        DescribeStatus::UnknownLanguage => emit_error("gmeow-dev.lang.unknown", text),
        DescribeStatus::LoadFailed => emit_error("gmeow-dev.describe.load-failed", text),
    }
    status.exit_code()
}

/// Build the site render's [`gmeow_docs::ExecutableDocsData`] from the committed
/// `gmeow.gts` bundle — which IS the queryable site asset, shipped verbatim.
///
/// This function used to derive two further query assets from these same bytes: a TriG
/// projection for the playground and an object-level N-Quads projection for the explorer,
/// 311 MB between them. Both are retired. The browser engine boots over the bundle, so
/// every question those assets existed to answer is answered from the bundle directly, and
/// the projections could only ever disagree with it.
///
/// A missing or unreadable committed bundle is a hard fail (no-optionality): the `Err`
/// carries the console exit code the caller returns.
fn playground_exec_from_bundle(root: &Path) -> Result<gmeow_docs::ExecutableDocsData, i32> {
    let gts_path = root.join(gmeow_dev_support::dev_common::GTS_SNAPSHOT_REL);
    let bytes = std::fs::read(&gts_path).map_err(|e| {
        fail(format!(
            "cannot read committed bundle {}: {e}",
            gts_path.display()
        ))
    })?;
    let graph = purrdf::gts::read_all_segments(&bytes)
        .map_err(|e| fail(format!("cannot read GTS segments from bundle: {e}")))?;
    let dataset = purrdf::gts::dataset_from_gts_graph(&graph)
        .map_err(|e| fail(format!("cannot fold GTS dataset from bundle: {e}")))?;
    let playground_trig = gmeow_pipeline::stages::carrier::playground_trig_from_bundle(&dataset)
        .map_err(|e| fail(format!("cannot build playground TriG from bundle: {e}")))?;
    // The W4 conjecture-playground demo library: the committed curated
    // `logic:Conjecture` corpus, shipped verbatim as a shared interactive sub-asset.
    // No-optionality — a missing example is a HARD FAIL (never a silently empty
    // playground); the release path also hard-fails on an empty declared
    // `ConjectureDemo` sub-asset.
    let conjectures_path = root.join("slices/grounding/logic/examples/conjectures.ttl");
    let conjectures_ttl = std::fs::read(&conjectures_path).map_err(|e| {
        fail(format!(
            "cannot read committed conjecture demo library {}: {e}",
            conjectures_path.display()
        ))
    })?;
    Ok(gmeow_docs::ExecutableDocsData {
        playground_trig,
        full_bundle_gts: bytes,
        conjectures_ttl,
        ..Default::default()
    })
}

/// The output bases `console-assemble` REFUSES to write into.
///
/// Both are materialized by exactly one writer — `make check-sync SYNC_MODE=update SYNC_OUTPUTS=docs` — which
/// reconciles them as whole trees. A second command dropping a partial console tree into
/// either would look like drift to the reconciler and would be silently reverted, or worse
/// would be reconciled AWAY along with real output. Refusing is the honest behaviour, and
/// the refusal names the one writer so the reader knows what to run instead.
pub(crate) const CONSOLE_REFUSED_BASES: &[&str] = &["ontology-docs", "dist/gmeow-docs"];

/// The single writer of the refused bases, named in every refusal.
pub(crate) const CONSOLE_REFUSAL_WRITER: &str =
    "make check-sync SYNC_MODE=update SYNC_OUTPUTS=docs";

/// Whether `out` is equal to, or inside, one of [`CONSOLE_REFUSED_BASES`].
///
/// Compared on NORMALIZED path components (no string prefix matching), so
/// `ontology-docs`, `./ontology-docs/console`, and an absolute path under the repo's
/// `ontology-docs/` all refuse, while a sibling like `ontology-docs-scratch` does not.
#[must_use]
pub(crate) fn console_out_is_refused(root: &Path, out: &Path) -> Option<&'static str> {
    let absolute = if out.is_absolute() {
        out.to_path_buf()
    } else {
        root.join(out)
    };
    // Normalize away `.` and `..` without touching the filesystem (the directory need not
    // exist yet, so `canonicalize` is not available).
    let mut parts: Vec<std::ffi::OsString> = Vec::new();
    for component in absolute.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                parts.pop();
            }
            other => parts.push(other.as_os_str().to_os_string()),
        }
    }
    let normalized: std::path::PathBuf = parts.iter().collect();
    CONSOLE_REFUSED_BASES
        .iter()
        .find(|base| normalized.starts_with(root.join(base)))
        .copied()
}

/// `gmeow-dev console-assemble --out <dir>` — write the standalone console tree.
///
/// The tree is [`gmeow_docs::console_files`] over the SAME `exec`
/// ([`playground_exec_from_bundle`]) the site render uses, so the assembled console and
/// the site's `console/` subtree are the identical bytes by construction rather than by
/// a copy step.
///
/// `--out` is RECONCILED, not merely written into: [`gmeow_docs::render::write_site`]
/// removes everything under it the producer did not emit, so assembling over a previous
/// tree serves this build and not the union of every build that ever ran there. The
/// pruning never leaves `--out`, and the refused bases above are rejected before any of it
/// runs.
pub fn console_assemble(out: &Path) -> i32 {
    let root = project_root();
    if let Some(base) = console_out_is_refused(&root, out) {
        return fail_code(
            format!(
                "refusing to write the console into {} (it is {base}/ or inside it): that base has \
                 exactly one writer, `{CONSOLE_REFUSAL_WRITER}`, which reconciles it as a whole \
                 tree. Choose a scratch --out (the pinned default is dist/console-smoke).",
                out.display()
            ),
            2,
        );
    }
    if let Err(error) = crate::dev_producer::admit() {
        return fail(format!("producer admission: {error}"));
    }
    let exec = match playground_exec_from_bundle(&root) {
        Ok(exec) => exec,
        Err(code) => return code,
    };
    let files = gmeow_docs::console_files(&exec);
    if files.is_empty() {
        return fail(
            "the console assembled to zero files — the bundle-backed exec is not interactive, so \
             there is no engine to ship (a console without its engine is broken, not smaller)"
                .to_string(),
        );
    }
    let site = gmeow_docs::Site { files };
    match gmeow_docs::render::write_site(&site, out) {
        Ok(written) => {
            note(
                "gmeow-dev.console.assembled",
                format!("{} files under {}", written.len(), out.display()),
            );
            println!("{}", out.join("console/index.html").display());
            0
        }
        Err(e) => fail(format!(
            "cannot write the console tree to {}: {e}",
            out.display()
        )),
    }
}

/// Render every external documentation projection once for `gmeow-dev sync`.
/// Update mode reconciles the trees to their canonical destinations. Check mode
/// renders the same trees in memory, writes nothing, and fails unless every
/// rendered file exists on disk with exactly the rendered bytes.
///
/// The `pdf` tree holds `gmeow.typ` only: `docs-print-pdf` compiles `gmeow.pdf`
/// beside it and `docs-seal` writes the release manifest over the finished trees.
pub fn sync_docs(update: bool, lang: Option<&str>) -> Result<DocsSyncReport, i32> {
    let root = project_root();

    let mut model = match gmeow_docs::DocsModel::discover(&root) {
        Ok(model) => model,
        Err(e) => return Err(fail(format!("cannot build documentation model: {e}"))),
    };
    // Attach the per-term JSON-Schema / OpenAPI fragment digest so the per-term
    // Python (Pydantic) + Rust example tabs actually render on this — the sole —
    // production docs surface (`make check-sync SYNC_MODE=update SYNC_OUTPUTS=docs` fanout). The standalone render has no
    // live pipeline product, so the digest is sourced off the committed
    // `generated/schemas/*.json`, the projection of the same
    // `stage-export-json-schema` emitter output the in-pipeline reader consumes.
    // Hard-fails if the required committed schema source is missing (no silent
    // None — no-optionality).
    match gmeow_pipeline::stages::docs_render::schema_fragments_from_generated(&root, &model.terms)
    {
        Ok(digest) => model.attach_schema_fragments(digest),
        Err(e) => return Err(fail(format!("cannot build schema-fragment digest: {e}"))),
    }
    let source_lang = pick_source_lang(lang, &model.translations)?;

    // The reasoned SPARQL playground is a SITE surface: build its `ExecutableDocsData`
    // from the committed bundle — which already carries the documentation graph, the
    // reasoned closure, and the chase-invented-null (Skolem witness) subgraph — ONLY for
    // the formats that render the site. No-optionality: for a site render a missing or
    // unreadable committed bundle is a HARD FAIL (mirrors the schema-fragment gate above),
    // never a silently empty playground; non-site formats never touch the bundle.
    let exec = playground_exec_from_bundle(&root)?;

    // One model discovery and ONE site render feed both site destinations and
    // the snippets projection. The previous workflow rendered this same site
    // three times (`all` site, snippets, then ontology-docs).
    let site = gmeow_docs::render_site_lang_exec(&model, &source_lang, &exec)
        .map_err(|error| fail(format!("cannot render site: {error:#}")))?
        .files;
    let snippets =
        source_snippets(&site).map_err(|e| fail(format!("cannot render snippets: {e}")))?;
    let mdbook = render_source_book(&model, &exec)
        .map_err(|error| fail(format!("cannot render book: {error:#}")))?;
    let pdf = render_source_print(&root, &model)
        .map_err(|e| fail(format!("cannot render print docs: {e}")))?;
    let pydantic = gmeow_pipeline::stages::pydantic::render_models_python_package(&root)
        .map_err(|e| fail(format!("cannot render Pydantic docs: {e}")))?;
    // The standalone interactive console — the ninth distribution. Assembled off the SAME
    // `exec` the site render uses, through the SAME single producer `console-assemble`
    // calls, so the console distribution and the site's `console/` subtree are the
    // identical bytes by construction rather than by a copy step. Its keys keep their
    // `console/…` + `assets/…` prefixes: the generated service-worker SHELL resolves
    // `../assets/…` relative to `console/sw.mjs`, so flattening the prefix here would
    // silently break the offline cache of the tree we ship.
    let console = gmeow_docs::console_files(&exec);

    // The OKF serialization distribution (AC2 payload segmentation): rendered off the
    // SAME committed-bundle carrier dataset the site's reasoned playground reads,
    // through the single production serializer authority
    // (`gmeow_pipeline::docs_distribution`) — never re-implemented here.
    let gts_path = root.join(gmeow_dev_support::dev_common::GTS_SNAPSHOT_REL);
    let gts_bytes = std::fs::read(&gts_path).map_err(|e| {
        fail(format!(
            "cannot read committed bundle {}: {e}",
            gts_path.display()
        ))
    })?;
    let carrier_graph = purrdf::gts::read_all_segments(&gts_bytes)
        .map_err(|e| fail(format!("cannot read GTS segments from bundle: {e}")))?;
    let carrier_dataset = purrdf::gts::dataset_from_gts_graph(&carrier_graph)
        .map_err(|e| fail(format!("cannot fold GTS dataset from bundle: {e}")))?;
    let okf =
        gmeow_pipeline::docs_distribution::render_serialization_distributions(&carrier_dataset)
            .map_err(|e| {
                fail(format!(
                    "cannot render the OKF serialization distribution: {e}"
                ))
            })?;

    // JSON-LD-star / YAML-LD-star are NOT re-rendered here — `make build` already wrote
    // `dist/gmeow.jsonld` / `dist/gmeow.yamlld` off the identical committed-bundle
    // authority (`gmeow_pipeline::stages::yaml_ld`). The docs distribution REFERENCES
    // that single build output rather than re-serializing it a second time.
    // No-optionality: an absent build output is a hard fail naming the missing file and
    // pointing at `make build`, never a silent skip or a fallback re-render.
    let jsonld = gmeow_pipeline::docs_distribution::read_build_serialization_tree(
        &root.join(gmeow_pipeline::stages::yaml_ld::JSON_LD_PATH),
        "gmeow.jsonld",
    )
    .map_err(|e| {
        fail(format!(
            "cannot reference the JSON-LD-star build output: {e}"
        ))
    })?;
    let yamlld = gmeow_pipeline::docs_distribution::read_build_serialization_tree(
        &root.join(gmeow_pipeline::stages::yaml_ld::YAML_LD_PATH),
        "gmeow.yamlld",
    )
    .map_err(|e| {
        fail(format!(
            "cannot reference the YAML-LD-star build output: {e}"
        ))
    })?;

    // The PRODUCER registry: slug → the bytes that realize it. This is the one binding
    // that genuinely belongs here and nowhere else — it restates no facet of the catalog
    // (no family, media type, path, or consumer), and `content_address_distributions`
    // iterates the CATALOG rather than this map, so a declared distribution missing a
    // producer is a hard fail instead of a silently absent release row.
    let rendered: RenderedTrees<'_> = BTreeMap::from([
        ("site", &site),
        ("mdbook", &mdbook),
        ("pdf", &pdf),
        ("snippets", &snippets),
        ("console", &console),
        ("pydantic", &pydantic),
        ("okf", &okf),
        ("jsonld", &jsonld),
        ("yamlld", &yamlld),
    ]);

    let declared = gmeow_pipeline::stages::distribution_catalog::declared_distribution_slugs();
    if let Some(slug) = rendered.keys().find(|slug| !declared.contains(**slug)) {
        return Err(fail(format!(
            "sync_docs rendered a tree for {slug:?}, which the distribution catalog does not \
             declare — add it to `gmeow_pipeline::stages::distribution_catalog::DISTRIBUTIONS`"
        )));
    }

    // The reconciliation destinations, DERIVED from the same catalog table: `ontology-docs`
    // (the Pages upload root, which is the site tree under a second base), then one base
    // per declared distribution at its declared `rel_path`. The release manifest is sealed
    // by `gmeow-dev docs-seal` once the PDF exists, so it is not written here.
    let mut destinations: Vec<(&str, &BTreeMap<String, Vec<u8>>)> = vec![("ontology-docs", &site)];
    for row in gmeow_pipeline::stages::distribution_catalog::DISTRIBUTIONS {
        let tree = rendered.get(row.slug).copied().ok_or_else(|| {
            fail(format!(
                "distribution {:?} is declared in the catalog but sync_docs renders no tree \
                 for it",
                row.slug
            ))
        })?;
        destinations.push((row.rel_path, tree));
    }

    // The compiled `gmeow.pdf` belongs to `docs-print-pdf`, not to this render. An
    // update run keeps it while the `gmeow.typ` it was compiled from is unchanged and
    // removes it once that source changes, so a PDF is never left beside a newer
    // source. `docs-seal` refuses a PDF whose recorded source is not the current one.
    let pdf_rel = gmeow_pipeline::stages::distribution_catalog::distribution_row("pdf")
        .map(|row| row.rel_path);

    let mut outputs = Vec::new();
    let mut reconciliation = DocsProjectionReport::default();
    for (base, tree) in destinations {
        outputs.extend(tree.keys().map(|rel| format!("{base}/{rel}")));
        let dir = root.join(base);
        if update {
            let mut kept;
            let desired = match print_pdf_to_keep(pdf_rel == Some(base), &dir, tree) {
                Some(pdf) => {
                    kept = tree.clone();
                    kept.insert(PRINT_PDF_MEMBER.to_string(), pdf);
                    &kept
                }
                None => tree,
            };
            let report = reconcile_docs_projection_tree(&dir, desired).map_err(fail)?;
            println!("docs -> {}", dir.display());
            reconciliation.produced += report.produced;
            reconciliation.written += report.written;
            reconciliation.unchanged += report.unchanged;
            reconciliation.removed += report.removed;
        } else {
            let extra: &[&str] = if pdf_rel == Some(base) {
                &[PRINT_PDF_MEMBER]
            } else {
                &[]
            };
            verify_tree_on_disk(&dir, tree, extra).map_err(fail)?;
            reconciliation.produced += tree.len();
        }
    }
    outputs.sort();
    outputs.dedup();
    Ok(DocsSyncReport {
        output_paths: outputs,
        reconciliation,
    })
}

/// The compiled print document inside the `pdf` distribution.
const PRINT_PDF_MEMBER: &str = "gmeow.pdf";

/// The on-disk `gmeow.pdf` an update run keeps: present only for the `pdf` tree, and
/// only while the `gmeow.typ` on disk is byte-identical to the one just rendered.
fn print_pdf_to_keep(
    is_pdf_tree: bool,
    dir: &Path,
    tree: &BTreeMap<String, Vec<u8>>,
) -> Option<Vec<u8>> {
    if !is_pdf_tree {
        return None;
    }
    let rendered = tree.get("gmeow.typ")?;
    let on_disk = std::fs::read(dir.join("gmeow.typ")).ok()?;
    (on_disk == *rendered).then_some(())?;
    std::fs::read(dir.join(PRINT_PDF_MEMBER)).ok()
}

/// Fail unless the files under `dir` are exactly the files of `tree`, byte for byte,
/// plus any member named in `extra`. A missing, different or unexpected file means
/// the tree on disk no longer matches what the current sources render.
fn verify_tree_on_disk(
    dir: &Path,
    tree: &BTreeMap<String, Vec<u8>>,
    extra: &[&str],
) -> Result<(), gmeow_errors::Diag> {
    let remedy = "run `make check-sync SYNC_MODE=update SYNC_OUTPUTS=docs`";
    let on_disk = crate::dev_docs_seal::read_tree(dir)
        .map_err(|e| error::sync(format!("cannot read {} ({e}); {remedy}", dir.display())))?;
    for (rel, bytes) in tree {
        match on_disk.get(rel) {
            Some(found) if found == bytes => {}
            Some(_) => {
                return Err(error::sync(format!(
                    "{}/{rel} is stale against the rendered source; {remedy}",
                    dir.display()
                )));
            }
            None => {
                return Err(error::sync(format!(
                    "{}/{rel} is missing; {remedy}",
                    dir.display()
                )));
            }
        }
    }
    if let Some(unexpected) = on_disk
        .keys()
        .find(|rel| !tree.contains_key(*rel) && !extra.contains(&rel.as_str()))
    {
        return Err(error::sync(format!(
            "{}/{unexpected} is no longer produced by the current sources; {remedy}",
            dir.display()
        )));
    }
    Ok(())
}

/// The rendered documentation trees `sync_docs` produced, keyed by distribution slug.
pub(crate) type RenderedTrees<'a> = BTreeMap<&'a str, &'a BTreeMap<String, Vec<u8>>>;

/// Content-address every distribution the catalog DECLARES against the trees `sync_docs`
/// rendered, producing the release-manifest rows.
///
/// The loop runs over
/// [`DISTRIBUTIONS`](gmeow_pipeline::stages::distribution_catalog::DISTRIBUTIONS) — the one
/// table — and never over the producer registry, so the bijection is enforced in BOTH
/// directions at run time: a declared distribution with no rendered tree is a hard fail,
/// and a rendered tree no row declares is a hard fail too.
///
/// **An empty tree is refused BEFORE it is content-addressed.** An empty `BTreeMap` tars
/// and hashes perfectly happily, so the digest is exactly the wrong thing to notice with:
/// a distribution that rendered nothing would sail into the release manifest carrying a
/// well-formed `blake3:` of an empty archive, and `gmeow docs verify` would then confirm
/// the emptiness as correct. This mirrors the sub-asset guard in [`price_sub_assets`].
pub(crate) fn content_address_distributions(
    rendered: &RenderedTrees<'_>,
) -> Result<Vec<gmeow_pipeline::docs_distribution::DistributionEntry>, gmeow_errors::Diag> {
    use gmeow_pipeline::stages::distribution_catalog::{
        DISTRIBUTIONS, declared_distribution_slugs,
    };

    let declared = declared_distribution_slugs();
    for slug in rendered.keys() {
        if !declared.contains(slug) {
            return Err(error::sync(format!(
                "sync_docs rendered a tree for {slug:?}, which the distribution catalog does \
                 not declare — a shipped surface outside the catalog has no media type, no \
                 audience, and no release row. Add it to \
                 `gmeow_pipeline::stages::distribution_catalog::DISTRIBUTIONS`."
            )));
        }
    }

    let mut entries = Vec::with_capacity(DISTRIBUTIONS.len());
    for row in DISTRIBUTIONS {
        let tree = rendered.get(row.slug).copied().ok_or_else(|| {
            error::sync(format!(
                "distribution {:?} is declared in the distribution catalog but sync_docs \
                 renders no tree for it — a declared distribution with no producer would ship \
                 as a missing release row, not as a smaller release",
                row.slug
            ))
        })?;
        if tree.is_empty() {
            return Err(error::sync(format!(
                "declared distribution {:?} rendered an EMPTY tree: refusing to \
                 content-address it. Its render is a mandatory output of this selected \
                 profile, and an empty tree still hashes to a perfectly well-formed digest — \
                 publishing it would make a dropped distribution and a shipped one \
                 indistinguishable in the release manifest",
                row.slug
            )));
        }
        let blake3 = gmeow_pipeline::docs_distribution::distribution_blake3(tree).map_err(|e| {
            error::sync(format!(
                "cannot content-address the {} distribution: {e}",
                row.slug
            ))
        })?;
        entries.push(gmeow_pipeline::docs_distribution::DistributionEntry {
            slug: row.slug.to_string(),
            rel_path: row.rel_path.to_string(),
            blake3,
            media_type: row.media_type.to_string(),
        });
    }
    Ok(entries)
}

/// Price the shared sub-assets (the vendored interactive engines, the object-level browser
/// bundle, the conjecture demo library) into the release-instance manifest.
///
/// Pricing is DISTRIBUTION-PARAMETERIZED: `sub_asset_pricing()` yields one
/// owner-specific row per owning distribution, and each is content-addressed out of THAT
/// OWNER'S rendered tree. A site-only pricing would leave both the packed mdBook and
/// console copies of the same 7 MB wasm image with no release digest at all.
///
/// The digest hangs off the SHARED `sub_asset_iri` subject the carrier catalog prices
/// digest-free. Because that subject is shared, any owners pricing one sub-asset to
/// different digests create a contradiction — the site, packed mdBook, and console
/// assemble the identical engine set from the identical `interactive_asset_files`
/// producer. Their owner-tree layout roots differ (`assets/` versus mdBook's
/// `src/assets/`), so pricing rewrites only that catalog-declared root to the canonical
/// sub-asset path before hashing; a payload disagreement is still refused here rather
/// than published as an ambiguous release row.
///
/// This release render is unconditionally interactive (`exec` is hard-required by
/// `sync_docs`), so every declared sub-asset is a mandatory output: one that produced zero
/// files is a HARD FAIL, never a silent skip, because a silent skip makes a shipped engine
/// and a dropped engine indistinguishable on the release path.
pub(crate) fn price_sub_assets(
    rendered: &RenderedTrees<'_>,
) -> Result<Vec<gmeow_pipeline::docs_distribution::DistributionEntry>, gmeow_errors::Diag> {
    use gmeow_pipeline::stages::distribution_catalog::{distribution_row, sub_asset_pricing};

    let mut entries = Vec::new();
    let mut digest_by_slug: BTreeMap<&str, String> = BTreeMap::new();
    for pricing in sub_asset_pricing() {
        let owner = pricing.owner;
        let slug = pricing.slug;
        let prefix = pricing.tree_path_prefix.as_str();
        let owner_row = distribution_row(owner).ok_or_else(|| {
            error::sync(format!(
                "sub-asset owner {owner:?} is not a declared distribution"
            ))
        })?;
        let tree = rendered.get(owner).copied().ok_or_else(|| {
            error::sync(format!(
                "sub-asset owner {owner:?} has no rendered tree — its sub-assets cannot be \
                 content-addressed"
            ))
        })?;
        let subtree: BTreeMap<String, Vec<u8>> = tree
            .iter()
            .filter_map(|(path, bytes)| {
                canonical_sub_asset_path(path, prefix, pricing.canonical_path_prefix)
                    .map(|canonical| (canonical, bytes.clone()))
            })
            .collect();
        if subtree.is_empty() {
            return Err(error::sync(format!(
                "declared sub-asset {slug:?} produced no files under {prefix:?} in the \
                 {owner:?} distribution: this render is interactive, so the engine/bundle is a \
                 mandatory output — its absence is a degraded surface with a missing release \
                 digest, not a silent skip"
            )));
        }
        let blake3 =
            gmeow_pipeline::docs_distribution::distribution_blake3(&subtree).map_err(|e| {
                error::sync(format!(
                    "cannot content-address the {slug} sub-asset of {owner}: {e}"
                ))
            })?;
        if let Some(previous) = digest_by_slug.get(slug)
            && previous != &blake3
        {
            return Err(error::sync(format!(
                "sub-asset {slug:?} prices to {blake3} in the {owner:?} distribution but to \
                 {previous} in an earlier owner: the owners share ONE catalog subject, so two \
                 digests for it is a contradiction. Every owner assembles this asset from the \
                 same `interactive_asset_files` producer — a disagreement means one of them \
                 re-cut or post-processed the bytes."
            )));
        }
        digest_by_slug.insert(slug, blake3.clone());
        entries.push(gmeow_pipeline::docs_distribution::DistributionEntry {
            slug: slug.to_string(),
            rel_path: format!("{}/{prefix}", owner_row.rel_path),
            blake3,
            media_type: pricing.media_type.to_string(),
        });
    }
    Ok(entries)
}

/// Map one owner-tree path onto the shared sub-asset's canonical path namespace.
///
/// Directory prefixes retain the suffix below that directory. File prefixes match only
/// the exact file, so `assets/conjectures.ttl.backup` can never be priced as the declared
/// `assets/conjectures.ttl` payload.
fn canonical_sub_asset_path(
    path: &str,
    tree_path_prefix: &str,
    canonical_path_prefix: &str,
) -> Option<String> {
    if path == tree_path_prefix {
        return Some(canonical_path_prefix.to_string());
    }
    if !tree_path_prefix.ends_with('/') {
        return None;
    }
    path.strip_prefix(tree_path_prefix)
        .map(|suffix| format!("{canonical_path_prefix}{suffix}"))
}

fn pick_source_lang(
    lang: Option<&str>,
    translations: &gmeow_docs::Translations,
) -> Result<String, i32> {
    let available = gmeow_docs::available_languages(translations);
    let requested = lang
        .map(str::to_owned)
        .or_else(|| std::env::var("GMEOW_LANG").ok());
    if let Some(requested) = requested {
        for tag in requested.split(',').map(str::trim) {
            if let Some(found) = available.iter().find(|candidate| {
                candidate.as_str() == tag || translations.internal_tag(candidate) == tag
            }) {
                return Ok(found.clone());
            }
        }
        return Err(fail(format!(
            "requested documentation language profile {requested:?} is unavailable; available: {}",
            available.join(", ")
        )));
    }
    Ok(gmeow_docs::i18n::ENGLISH.to_string())
}

fn render_source_book(
    model: &gmeow_docs::DocsModel,
    exec: &gmeow_docs::ExecutableDocsData,
) -> Result<BTreeMap<String, Vec<u8>>, gmeow_errors::Diag> {
    Ok(gmeow_docs::mdbook::render_book(model, exec)?.files)
}

fn render_source_print(
    root: &Path,
    model: &gmeow_docs::DocsModel,
) -> Result<BTreeMap<String, Vec<u8>>, gmeow_errors::Diag> {
    const AXIOMS: [&str; 4] = [
        "generated/owl/gmeow-dl.ttl",
        "generated/owl/gmeow-el.ttl",
        "generated/logic/gmeow.logic.rdf12.ttl",
        "generated/datalog/gmeow.dl",
    ];
    let mut axioms = BTreeMap::new();
    for rel in AXIOMS {
        axioms.insert(rel.to_string(), std::fs::read(root.join(rel))?);
    }
    let bib = std::fs::read(root.join("generated/references/references.bib"))?;
    // `DocFormat::ALL`, never a re-typed variant list: the PDF's loss appendix must cover
    // EVERY rendered format, and a hand-written array silently omits any format added
    // later — the appendix would then claim a complete cross-format loss table while
    // missing a row, with nothing to catch it.
    let losses = gmeow_docs::formats::DocFormat::ALL
        .into_iter()
        .map(gmeow_docs::formats::format_capabilities)
        .collect::<Vec<_>>();
    let typ = docs_print_source::render_typ(model, &axioms, &bib, &losses);
    Ok(BTreeMap::from([(
        "gmeow.typ".to_string(),
        typ.into_bytes(),
    )]))
}

fn source_snippets(
    site: &BTreeMap<String, Vec<u8>>,
) -> Result<BTreeMap<String, Vec<u8>>, gmeow_errors::Diag> {
    let mut snippets = site
        .iter()
        .filter_map(|(path, bytes)| {
            let rest = path.strip_prefix("terms/")?;
            let slug = rest.strip_suffix("/card.md")?;
            Some((format!("terms/{slug}.md"), bytes.clone()))
        })
        .collect::<BTreeMap<_, _>>();
    if snippets.is_empty() {
        return Err(error::source(
            "source documentation render produced no term-card snippets",
        ));
    }
    // Emit the corpus README describing what an agent/tool is looking at and how
    // to consume it. One well-known root file, always present alongside the cards.
    snippets.insert("README.md".to_string(), SNIPPETS_README.as_bytes().to_vec());
    Ok(snippets)
}

/// The README written at the root of the `--format snippets` export tree. It
/// describes the corpus — one prompt-ready Markdown card per term — as the
/// offline, agent-ingestible projection of the bundle documentation, and how a
/// tool consumes it. Fixed text, deterministic from source.
const SNIPPETS_README: &str = "\
# GMEOW documentation snippets

This directory is the **offline, agent-ingestible projection** of the GMEOW bundle
documentation. It contains one prompt-ready Markdown card per vocabulary term at
`terms/<slug>.md`. Each card is self-contained plain Markdown (metadata,
definition, and usage advice) with no site chrome and no cross-page links, so it
can be dropped straight into a prompt or a retrieval index without further
rendering.

## How to consume it

- Read a single term card directly: `terms/<slug>.md`, where `<slug>` is the
  lower-cased local name of the term.
- Ingest the whole corpus: concatenate or index every `terms/*.md` file; the set
  is complete (one card per documented term) and deterministically named.
- Regenerate the corpus from canonical sources with
  `gmeow-dev sync --mode update --outputs docs`.

The cards here are the same per-term surface the published documentation renders;
this projection simply flattens them for offline agent use.
";

/// `gmeow-dev temporal QUERY [--data --focus --window-* --valid-at --as-of]`.
#[allow(clippy::too_many_arguments)]
pub fn temporal(
    query: &str,
    data: Option<&Path>,
    focus: Option<&str>,
    window_start: Option<&str>,
    window_end: Option<&str>,
    valid_at: Option<&str>,
    as_of: Option<&str>,
) -> i32 {
    let root = project_root();
    let query_dir = root.join("slices/core/temporal/queries/tql");
    let queries = gmeow_pipeline::cli_ops::temporal::temporal_queries();
    if !queries.contains_key(query) {
        note(
            "gmeow-dev.temporal.available",
            format!("unknown TQL query {query:?}. Available:"),
        );
        for (name, q) in &queries {
            note(
                "gmeow-dev.temporal.available",
                format!("  {name:<20} {}", q.summary),
            );
        }
        return fail(format!("unknown TQL query {query:?}"));
    }

    // The events graph = the authored temporal sources merged with any --data file.
    let mut source_ttl = String::new();
    if let Some(path) = data {
        match std::fs::read_to_string(path) {
            Ok(s) => source_ttl.push_str(&s),
            Err(e) => return fail(format!("cannot read {}: {e}", path.display())),
        }
    }
    // Merge the committed temporal module so the query has an events model even
    // without a --data file.
    let module = root.join("slices/core/temporal/module.ttl");
    if let Ok(s) = std::fs::read_to_string(&module) {
        source_ttl.push('\n');
        source_ttl.push_str(&s);
    }

    const XSD_DT: &str = "http://www.w3.org/2001/XMLSchema#dateTime";
    let mut bindings: Vec<(String, purrdf::TermValue)> = Vec::new();
    if let Some(f) = focus {
        bindings.push(("focus".to_owned(), purrdf::TermValue::iri(f)));
    }
    if let Some(v) = window_start {
        bindings.push((
            "windowStart".to_owned(),
            purrdf::TermValue::typed_literal(v, XSD_DT),
        ));
    }
    if let Some(v) = window_end {
        bindings.push((
            "windowEnd".to_owned(),
            purrdf::TermValue::typed_literal(v, XSD_DT),
        ));
    }
    if let Some(v) = valid_at {
        bindings.push((
            "validAt".to_owned(),
            purrdf::TermValue::typed_literal(v, XSD_DT),
        ));
    }
    if let Some(v) = as_of {
        bindings.push((
            "asOf".to_owned(),
            purrdf::TermValue::typed_literal(v, XSD_DT),
        ));
    }

    match gmeow_pipeline::cli_ops::temporal::run_temporal_query(
        &query_dir,
        query,
        &source_ttl,
        &bindings,
        |_, row| {
            let rendered: Vec<String> = row
                .iter()
                .map(|v| v.as_ref().map(|t| format!("{t:?}")).unwrap_or_default())
                .collect();
            println!("{}", rendered.join(" "));
        },
    ) {
        Ok(rows) => {
            println!("{query}: {rows} row(s)");
            0
        }
        Err(e) => fail(format!("temporal query failed: {e}")),
    }
}

/// `gmeow-dev import-foundation JSONL --out --nq`.
pub fn import_foundation(jsonl: &Path, out_dir: &Path, nq: Option<&Path>) -> i32 {
    match gmeow_foundation_corpus::run_import(jsonl, out_dir, nq) {
        Ok((_dataset, budget)) => {
            println!("{}", budget.as_text());
            println!("artifacts -> {}", out_dir.display());
            0
        }
        Err(e) => fail(format!("import-foundation failed: {e}")),
    }
}

/// `gmeow-dev crossref` — generate CrossRef DOI deposit XML from self-description.
pub fn crossref() -> i32 {
    let root = project_root();
    let bytes = match snapshot_bytes(&root) {
        Ok(b) => b,
        Err(code) => return code,
    };
    let dataset = match purrdf::gts::flattened_dataset_from_bytes(&bytes) {
        Ok(ds) => ds,
        Err(e) => return fail(format!("cannot fold snapshot: {e}")),
    };
    let meta = match gmeow_validate::self_desc::load_self_description_from_dataset(&dataset) {
        Ok(m) => m,
        Err(e) => return fail(format!("self-description unavailable: {e}")),
    };
    let lint_json = match gmeow_validate::self_desc::lint_input_json(&meta, None, None) {
        Ok(j) => j,
        Err(e) => return fail(format!("cannot assemble lint input: {e}")),
    };
    match gmeow_validate::crossref::lint_deposit(&lint_json) {
        Ok(problems) if problems.is_empty() => {}
        Ok(problems) => {
            for p in &problems {
                note("gmeow-dev.crossref.doi-lint", format!("doi-lint {p}"));
            }
            return fail(format!("{} doi-lint problem(s)", problems.len()));
        }
        Err(e) => return fail(format!("doi-lint failed: {e}")),
    }
    let (ts, batch) = gmeow_validate::self_desc::live_stamp(&meta);
    let deposit_json = match gmeow_validate::self_desc::deposit_input_json(&meta) {
        Ok(j) => j,
        Err(e) => return fail(format!("cannot assemble deposit input: {e}")),
    };
    let xml = match gmeow_validate::crossref::build_deposit_xml(&deposit_json, &ts, &batch) {
        Ok(x) => x,
        Err(e) => return fail(format!("cannot build deposit XML: {e}")),
    };
    let out = root.join("dist").join("crossref-deposit.xml");
    if let Some(parent) = out.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(e) = std::fs::write(&out, format!("{xml}\n")) {
        return fail(format!("cannot write {}: {e}", out.display()));
    }
    println!("wrote {}", out.display());
    0
}

/// `gmeow-dev compliance-report [--from-passing-check]`.
pub fn compliance_report(from_passing_check: bool) -> i32 {
    let root = project_root();
    let manifest = root.join("governance").join("constitution.ttl");
    let constitution = root.join("CONSTITUTION.md");
    let gate_runs: BTreeMap<String, gmeow_validate::compliance::GateRun> = BTreeMap::new();
    let evidence_mode = if from_passing_check {
        "from-passing-check"
    } else {
        "in-process"
    };
    let report = match gmeow_validate::compliance::compliance_report(
        &manifest,
        &constitution,
        &root,
        &gate_runs,
        env!("CARGO_PKG_VERSION"),
        evidence_mode,
    ) {
        Ok(r) => r,
        Err(e) => return fail(format!("compliance-report failed: {e}")),
    };
    let out = root.join("dist").join("compliance-report.ttl");
    if let Some(parent) = out.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(e) = std::fs::write(&out, report) {
        return fail(format!("cannot write {}: {e}", out.display()));
    }
    println!("compliance report written to {}", out.display());
    0
}

// ── up-projection-audit ─────────────────────────────────────────────────────

/// `gmeow-dev up-projection-audit [--report --gaps]` — the correspondence-gate
/// verdict ledger over the vendored real-world corpus.
pub fn up_projection_audit(report_path: Option<&Path>, show_gaps: bool) -> i32 {
    let root = project_root();
    let snapshot = match snapshot_bytes(&root) {
        Ok(b) => b,
        Err(code) => return code,
    };
    // The SSSOM lift maps + projection/EDOAL TTLs folded into the bundle.
    let sssom_texts: Vec<String> = match gmeow_pipeline::bundle_blobs::bundled_sssom(&snapshot) {
        Ok(m) => m
            .into_values()
            .map(|v| String::from_utf8_lossy(&v).into_owned())
            .collect(),
        Err(e) => return fail(format!("cannot read bundled SSSOM: {e}")),
    };
    let projection_ttls: Vec<String> =
        match gmeow_pipeline::bundle_blobs::Bundle::from_snapshot(&snapshot) {
            Ok(b) => match b.archive(gmeow_pipeline::bundle_blobs::REP_MAPPINGS) {
                Ok(a) => a
                    .into_iter()
                    .filter(|(k, _)| k.ends_with(".ttl"))
                    .map(|(_, v)| String::from_utf8_lossy(&v).into_owned())
                    .collect(),
                Err(e) => return fail(format!("cannot read bundled mappings: {e}")),
            },
            Err(e) => return fail(format!("cannot fold bundle: {e}")),
        };
    // The fixed real-world corpus snapshots (never authored fixtures).
    let mut corpus: Vec<(String, String)> = Vec::new();
    for name in ["bii", "paudley"] {
        let path = root
            .join("tests/fixtures/coverage/external")
            .join(format!("{name}.ttl"));
        match std::fs::read_to_string(&path) {
            Ok(text) => corpus.push((name.to_owned(), text)),
            Err(e) => return fail(format!("cannot read corpus {}: {e}", path.display())),
        }
    }

    let (ledger, markdown) = match gmeow_pipeline::cli_ops::confirmations::up_projection_gate_audit(
        &sssom_texts,
        &projection_ttls,
        &corpus,
    ) {
        Ok(pair) => pair,
        Err(e) => return fail(format!("up-projection-audit failed: {e}")),
    };
    if let Some(path) = report_path {
        if let Err(e) = std::fs::write(path, &markdown) {
            return fail(format!("cannot write {}: {e}", path.display()));
        }
        println!("wrote {}", path.display());
    }
    let liftable = ledger.totals.liftable();
    let total = ledger.totals.total();
    let pct = liftable
        .checked_mul(100)
        .and_then(|n| n.checked_div(total))
        .unwrap_or(0);
    println!(
        "liftable {liftable}/{total} ({pct}%) · proved {} · claimed {} · excluded {} · unsupported {}",
        ledger.totals.proved,
        ledger.totals.claimed,
        ledger.totals.red_excluded,
        ledger.totals.unsupported
    );
    println!("gaps {} distinct terms", ledger.gaps.len());
    if show_gaps {
        for term in &ledger.gaps {
            note("gmeow-dev.up-projection-audit.gap", format!("gap {term}"));
        }
    }
    0
}

// ── refresh-target-axioms ────────────────────────────────────────────────────

/// One IMPORT_OK target's canonical source document (mirrors the pipeline's
/// `TARGET_SOURCES` — reference-only targets are fetched live at lint time, never
/// vendored, so they are absent here).
struct TargetSource {
    prefix: &'static str,
    url: &'static str,
    media_type: &'static str,
}

/// The vendorable target-axiom sources (IMPORT_OK license family only).
const TARGET_SOURCES: &[TargetSource] = &[
    TargetSource {
        prefix: "org",
        url: "https://www.w3.org/ns/org.ttl",
        media_type: "text/turtle",
    },
    TargetSource {
        prefix: "foaf",
        url: "http://xmlns.com/foaf/spec/index.rdf",
        media_type: "application/rdf+xml",
    },
    TargetSource {
        prefix: "vcard",
        url: "https://www.w3.org/2006/vcard/ns.ttl",
        media_type: "text/turtle",
    },
    TargetSource {
        prefix: "prov",
        url: "https://www.w3.org/ns/prov-o.ttl",
        media_type: "text/turtle",
    },
    TargetSource {
        prefix: "time",
        url: "https://www.w3.org/2006/time.ttl",
        media_type: "text/turtle",
    },
    TargetSource {
        prefix: "geo",
        url: "https://opengeospatial.github.io/ogc-geosparql/geosparql11/geo.ttl",
        media_type: "text/turtle",
    },
    TargetSource {
        prefix: "bfo",
        url: "http://purl.obolibrary.org/obo/bfo.owl",
        media_type: "application/rdf+xml",
    },
];

/// The structural predicates a vendored target snapshot keeps: domain/range,
/// inverse, and the property-type declarations.
const STRUCTURAL_PREDICATES: &[&str] = &[
    "http://www.w3.org/2000/01/rdf-schema#domain",
    "http://www.w3.org/2000/01/rdf-schema#range",
    "http://www.w3.org/2000/01/rdf-schema#subPropertyOf",
    "http://www.w3.org/2002/07/owl#inverseOf",
];

/// `gmeow-dev refresh-target-axioms [--target]` — re-vendor minimal target-axiom
/// snapshots into `imports/targets/`. Network; IMPORT_OK targets only.
pub fn refresh_target_axioms(target: &str) -> i32 {
    let root = project_root();
    let out_dir = root.join("imports").join("targets");
    if let Err(e) = std::fs::create_dir_all(&out_dir) {
        return fail(format!("cannot create {}: {e}", out_dir.display()));
    }
    let selected: Vec<&TargetSource> = if target == "all" {
        TARGET_SOURCES.iter().collect()
    } else {
        TARGET_SOURCES
            .iter()
            .filter(|s| s.prefix == target)
            .collect()
    };
    if selected.is_empty() {
        // A named target that is not IMPORT_OK is skipped with a clear note, never
        // vendored (reference-only targets are fetched live at lint time).
        note(
            "gmeow-dev.refresh-target-axioms.skip",
            format!(
                "skip {target}: not an IMPORT_OK vendorable target (reference-only or unknown)"
            ),
        );
        return 0;
    }
    let mut written = 0usize;
    for source in selected {
        match refresh_one(source, &out_dir) {
            Ok(path) => {
                println!("{}", path.display());
                written += 1;
            }
            Err(e) => return fail_code(format!("fetch failed for {}: {e}", source.prefix), 2),
        }
    }
    println!("refreshed {written} target snapshot(s)");
    0
}

/// Fetch, structurally filter, and write one target's axiom snapshot.
fn refresh_one(source: &TargetSource, out_dir: &Path) -> gmeow_errors::Result<std::path::PathBuf> {
    // A network vendor step must fail fast rather than hang: cap the whole
    // request/response with a global timeout so an unreachable or stalled remote
    // surfaces as an error instead of blocking the CLI indefinitely.
    let body = ureq::get(source.url)
        .config()
        .timeout_global(Some(std::time::Duration::from_secs(30)))
        .build()
        .call()
        .map_err(|e| error::refresh(format!("HTTP {e}")))?
        .into_body()
        .read_to_string()
        .map_err(|e| error::refresh(format!("read body: {e}")))?;
    let media = if source.media_type.contains("rdf+xml") {
        "application/rdf+xml"
    } else {
        "text/turtle"
    };
    let dataset = purrdf::parse_dataset(body.as_bytes(), media, None)
        .map_err(|e| error::refresh(format!("parse: {e}")))?;

    // Keep only the structural-axiom quads (domain / range / subPropertyOf /
    // inverseOf, plus property-type declarations) — a minimal, deterministic
    // vendored snapshot. Filtering the parsed quads in memory (rather than a
    // serialize → line-match → re-parse round trip) is exact: it matches on the
    // predicate term itself, so a literal that happens to embed a predicate URI
    // can never masquerade as a structural axiom.
    let rdf_type = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
    let mut filtered_quads = Vec::new();
    for quad in dataset.owned_quads() {
        let pred = quad.predicate.as_str();
        let keep = STRUCTURAL_PREDICATES.contains(&pred)
            || (pred == rdf_type
                && matches!(&quad.object, purrdf::RdfTerm::Iri(iri) if iri.ends_with("Property")));
        if keep {
            filtered_quads.push(quad);
        }
    }
    let filtered = purrdf::flat_dataset_from_quads(&filtered_quads)
        .map_err(|e| error::refresh(format!("flatten filtered: {e}")))?;
    let prefixes = vec![(source.prefix.to_owned(), namespace_for(source.prefix))];
    let ttl = purrdf::turtle_normalize::render(&filtered, &prefixes);
    let path = out_dir.join(format!("{}.ttl", source.prefix));
    std::fs::write(&path, ttl)
        .map_err(|e| error::refresh(format!("write {}: {e}", path.display())))?;
    Ok(path)
}

/// A best-effort namespace binding for a target prefix (cosmetic in the snapshot).
fn namespace_for(prefix: &str) -> String {
    match prefix {
        "org" => "http://www.w3.org/ns/org#",
        "foaf" => "http://xmlns.com/foaf/0.1/",
        "vcard" => "http://www.w3.org/2006/vcard/ns#",
        "prov" => "http://www.w3.org/ns/prov#",
        "time" => "http://www.w3.org/2006/time#",
        "geo" => "http://www.opengis.net/ont/geosparql#",
        "bfo" => "http://purl.obolibrary.org/obo/",
        _ => "http://example.org/",
    }
    .to_owned()
}

#[path = "dev_project.tests.rs"]
#[cfg(test)]
mod tests;

#[cfg(test)]
mod verify_tests {
    use super::*;

    /// Check mode must fail when the files on disk are not exactly the rendered ones:
    /// a missing file, different bytes, or a file the sources no longer produce. Only
    /// a member named as extra (the compiled PDF) may sit beside the rendered files.
    #[test]
    fn verify_tree_on_disk_requires_the_exact_rendered_file_set() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let tree = BTreeMap::from([("a.txt".to_string(), b"one".to_vec())]);
        let on_disk = |name: &str, bytes: &[u8]| {
            std::fs::write(tmp.path().join(name), bytes).expect("write file");
        };

        assert!(
            verify_tree_on_disk(tmp.path(), &tree, &[]).is_err(),
            "missing file"
        );
        on_disk("a.txt", b"two");
        assert!(
            verify_tree_on_disk(tmp.path(), &tree, &[]).is_err(),
            "stale bytes"
        );
        on_disk("a.txt", b"one");
        assert!(
            verify_tree_on_disk(tmp.path(), &tree, &[]).is_ok(),
            "exact set"
        );
        on_disk("gone.txt", b"x");
        assert!(
            verify_tree_on_disk(tmp.path(), &tree, &[]).is_err(),
            "a file the sources no longer produce"
        );
        assert!(
            verify_tree_on_disk(tmp.path(), &tree, &["gone.txt"]).is_ok(),
            "a named extra member is allowed"
        );
    }
}
