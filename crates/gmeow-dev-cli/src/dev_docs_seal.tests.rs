use super::*;

/// Sealing must fail on a `pdf` distribution that has its Typst source but no
/// compiled `gmeow.pdf`, before any manifest is compared: a manifest cannot vouch
/// for a release whose PDF is missing.
#[test]
fn seal_refuses_a_missing_or_stale_compiled_pdf() {
    let tmp = tempfile::tempdir().expect("tempdir");
    for row in gmeow_pipeline::stages::distribution_catalog::DISTRIBUTIONS {
        let dir = tmp.path().join(row.rel_path);
        std::fs::create_dir_all(&dir).expect("mkdir distribution");
        let member = if row.slug == "pdf" {
            "gmeow.typ"
        } else {
            "index.html"
        };
        std::fs::write(dir.join(member), b"synthetic").expect("write member");
    }
    let bib = tmp
        .path()
        .join(gmeow_pipeline::stages::references::BIB_PATH);
    std::fs::create_dir_all(bib.parent().expect("bib has a parent")).expect("mkdir bib");
    std::fs::write(&bib, b"synthetic").expect("write bib");
    let error = seal_at_root(tmp.path(), true).expect_err("a PDF-less tree must not seal");
    assert!(
        error.to_string().contains(PDF_MEMBER),
        "the refusal must name the missing PDF: {error}"
    );

    // A PDF beside its source is still refused until the record names that source.
    let pdf_dir = tmp.path().join("dist/gmeow-docs/pdf");
    std::fs::write(pdf_dir.join(PDF_MEMBER), b"%PDF").expect("write pdf");
    let error = seal_at_root(tmp.path(), true).expect_err("an unrecorded PDF must not seal");
    assert!(
        error.to_string().contains("docs-print-pdf"),
        "the refusal must point at the PDF compiler: {error}"
    );
    let record = tmp.path().join(docs_print_source::PDF_COMPILE_RECORD_REL);
    std::fs::write(&record, "inputs=blake3:stale\ncompiler=x\n").expect("write record");
    let error = seal_at_root(tmp.path(), true).expect_err("a stale record must not seal");
    assert!(
        error
            .to_string()
            .contains("not compiled from the current inputs"),
        "the refusal must say the PDF is stale: {error}"
    );
}
