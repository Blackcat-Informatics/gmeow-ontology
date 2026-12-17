use super::*;
use purrdf::{NativeRdfFormat, RdfDataset, dataset_from_bytes};

fn dataset(nquads: &str) -> std::sync::Arc<RdfDataset> {
    dataset_from_bytes(nquads.as_bytes(), NativeRdfFormat::NQuads)
        .expect("the fixture is well-formed N-Quads")
}

/// Empty, duplicate and populated selections count and fold exactly the rows the retained
/// native result holds, with unbound cells delivered as `None`.
#[test]
fn cursor_rows_equal_the_retained_result() {
    let engine = NativeSparqlEngine::new();
    let query = engine
        .prepare_query(
            "SELECT ?s ?o WHERE { ?s <urn:p> ?x OPTIONAL { ?s <urn:q> ?o } }",
            None,
        )
        .expect("the query is well-formed");
    for nquads in [
        "",
        "<urn:a> <urn:p> <urn:x> .\n<urn:a> <urn:p> <urn:y> .\n",
        "<urn:a> <urn:p> <urn:x> .\n<urn:a> <urn:q> <urn:z> .\n<urn:b> <urn:p> <urn:x> .\n",
    ] {
        let data = dataset(nquads);
        let purrdf::SparqlResult::Solutions { rows, .. } = engine
            .query_prepared(&data, &query, &[], &QueryOptions::EMPTY)
            .expect("the retained query runs")
        else {
            panic!("a SELECT yields solutions");
        };
        let counted = count_select_rows(&engine, data.as_ref(), &query).expect("count");
        assert_eq!(counted, rows.len());
        let folded = fold_select_rows(
            &engine,
            data.as_ref(),
            &query,
            &[],
            &["s"],
            Vec::new(),
            |out, _, cells| -> Result<(), Infallible> {
                out.push(cells.to_vec());
                Ok(())
            },
        )
        .expect("fold");
        assert_eq!(folded, rows);
    }
}

/// A refused selection (a non-SELECT form) and a missing required column are errors, never a
/// zero count or an empty fold.
#[test]
fn refused_selection_is_not_a_zero_count() {
    let engine = NativeSparqlEngine::new();
    let data = dataset("<urn:a> <urn:p> <urn:x> .\n");
    let ask = engine
        .prepare_query("ASK { ?s ?p ?o }", None)
        .expect("the query is well-formed");
    assert!(matches!(
        count_select_rows(&engine, data.as_ref(), &ask),
        Err(SelectFoldError::Open(_))
    ));
    let select = engine
        .prepare_query("SELECT ?s WHERE { ?s ?p ?o }", None)
        .expect("the query is well-formed");
    assert!(matches!(
        fold_select_rows(
            &engine,
            data.as_ref(),
            &select,
            &[],
            &["absent"],
            0usize,
            |_, _, _| -> Result<(), Infallible> { Ok(()) },
        ),
        Err(SelectFoldError::MissingColumn(_))
    ));
}
