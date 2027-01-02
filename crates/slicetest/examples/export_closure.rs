//! Disposable study: export the merged graph and its RDFS closure from the unmodified loop.
//! One line per quad: subject, predicate, object, tab separated. A term is a tag and escaped fields.

use std::io::Write;

use gmeow_slicetest::stores::{merged_store, rdfs_closed_store};
use purrdf::{RdfDataset, TermRef};

fn esc(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\u{1f}', "\\u")
}

fn term(data: &RdfDataset, term: TermRef<'_>) -> String {
    match term {
        TermRef::Iri(iri) => format!("I\u{1f}{}", esc(iri)),
        TermRef::Blank { label, scope } => format!("B\u{1f}s{}.{}", scope.0, esc(label)),
        TermRef::Literal {
            lexical,
            datatype,
            language,
            direction,
        } => {
            let TermRef::Iri(datatype) = data.resolve(datatype) else {
                panic!("datatype is no IRI")
            };
            let direction = direction.map_or(String::new(), |d| format!("{d:?}"));
            format!(
                "L\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{direction}",
                esc(lexical),
                esc(datatype),
                language.unwrap_or("")
            )
        }
        TermRef::Triple { .. } => panic!("triple term in a quad"),
    }
}

fn main() {
    let dir = std::env::args()
        .nth(1)
        .expect("usage: export_closure OUT_DIR");
    let asserted = merged_store().expect("merged store");
    let closed = rdfs_closed_store().expect("rdfs closure");
    for (name, dataset) in [("asserted", &asserted), ("closed", &closed)] {
        let mut lines: Vec<String> = dataset
            .quad_refs()
            .map(|quad| {
                assert!(quad.g.is_none(), "named graph");
                format!(
                    "{}\t{}\t{}",
                    term(dataset, quad.s),
                    term(dataset, quad.p),
                    term(dataset, quad.o)
                )
            })
            .collect();
        lines.sort();
        let mut out = std::io::BufWriter::new(
            std::fs::File::create(format!("{dir}/{name}.tsv")).expect("create"),
        );
        for line in &lines {
            writeln!(out, "{line}").expect("write");
        }
        println!(
            "{name}: quads={} reifiers={} annotations={}",
            lines.len(),
            dataset.reifiers().count(),
            dataset.annotations().count()
        );
    }
}
