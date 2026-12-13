// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The selected example compares whole-word membership and first-match extraction.
//! Literal alternatives give an exhaustive language without sampling an alphabet.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use gmeow_errors::{Diag, Result};
use gmeow_logic_compile::frontend::reconstruct_formula;
use gmeow_logic_compile::graphutil::default_graph_pattern;
use gmeow_logic_compile::ir::{Formula, Term};
use gmeow_ns::{GMEOW_NS, LANG_NS, LOGIC_NS, MATH_NS};
use purrdf::iri::vocab::{rdf, skos};
use purrdf::xsd::datatype::{XSD_INTEGER, XSD_STRING};
use purrdf::{RdfDataset, TermId, TermRef, TermValue};
use regex::Regex;
use regex_syntax::ast::{Ast, parse::Parser};
use serde::{Deserialize, Serialize};

pub(super) const SOURCE: &str = "slices/grounding/lang/examples/regex-observations.ttl";
const EX: &str = "https://blackcatinformatics.ca/gmeow/examples/lang/regex/";

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Observation {
    pub source_digest: String,
    pub input: String,
    pub language: BTreeSet<String>,
    pub forms: BTreeMap<String, Extraction>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Extraction {
    pub pattern: String,
    pub anchor: String,
    pub span: Range<usize>,
}

fn invalid(message: impl std::fmt::Display) -> Diag {
    super::stage_err(&format!("{SOURCE}: {message}"))
}

fn caused_by(message: &str, cause: impl std::error::Error + Send + Sync + 'static) -> Diag {
    Diag::of_kind(crate::error::StageFailed::caused_by(
        "stage-conformance".into(),
        format!("{SOURCE}: {message}"),
        cause,
    ))
}

/// Every admitted branch spells one nonempty word. Reading the AST preserves
/// escaped literals and prevents flags, assertions or repetition from extending
/// the language beyond the enumeration.
fn literal_language(pattern: &str) -> Result<BTreeSet<String>> {
    let ast = Parser::new()
        .parse(pattern)
        .map_err(|error| caused_by("invalid regular expression", error))?;
    let Ast::Alternation(alternatives) = &ast else {
        return Err(invalid("expected an alternation of literal words"));
    };
    alternatives
        .asts
        .iter()
        .map(|branch| {
            let letters = match branch {
                Ast::Concat(concat) => concat.asts.as_slice(),
                literal => std::slice::from_ref(literal),
            };
            letters
                .iter()
                .map(|letter| match letter {
                    Ast::Literal(literal) => Ok(literal.c),
                    _ => Err(invalid("each alternative must be a nonempty literal word")),
                })
                .collect::<Result<String>>()
        })
        .collect()
}

fn execute(pattern: &str, input: &str, words: &BTreeSet<String>) -> Result<Range<usize>> {
    let recognized = literal_language(pattern)?;
    if &recognized != words {
        return Err(invalid(format!(
            "pattern {pattern:?} recognizes {recognized:?}, declared {words:?}"
        )));
    }
    let compile = |expression: &str| {
        Regex::new(expression)
            .map_err(|error| caused_by(&format!("cannot compile {expression:?}"), error))
    };
    let whole = compile(&format!(r"\A(?:{pattern})\z"))?;
    if !words.iter().all(|word| whole.is_match(word)) {
        return Err(invalid(format!(
            "whole-string recognizer rejected a word for {pattern:?}"
        )));
    }
    let first = compile(pattern)?
        .find(input)
        .ok_or_else(|| invalid(format!("no first match for {pattern:?}")))?;
    let start = input[..first.start()].chars().count();
    Ok(start..start + first.as_str().chars().count())
}

struct Scene<'a>(&'a RdfDataset);

impl<'a> Scene<'a> {
    fn id(&self, iri: &str) -> Result<TermId> {
        self.0
            .term_id_by_value(&TermValue::iri(iri))
            .ok_or_else(|| invalid(format!("missing <{iri}>")))
    }

    fn iri(&self, id: TermId) -> Result<&'a str> {
        match self.0.resolve(id) {
            TermRef::Iri(name) => Ok(name),
            other => Err(invalid(format!("expected a named resource, got {other:?}"))),
        }
    }

    fn objects(&self, subject: TermId, property: &str) -> Result<BTreeSet<TermId>> {
        Ok(
            default_graph_pattern(self.0, Some(subject), Some(self.id(property)?), None)
                .map(|row| row.o)
                .collect(),
        )
    }

    fn one(&self, subject: TermId, property: &str) -> Result<TermId> {
        let values = self.objects(subject, property)?;
        if values.len() != 1 {
            return Err(invalid(format!(
                "{} requires one <{property}>, got {}",
                self.iri(subject)?,
                values.len()
            )));
        }
        Ok(*values.first().expect("the field has one value"))
    }

    fn require(&self, subject: TermId, property: &str, expected: &str) -> Result<()> {
        if self.one(subject, property)? != self.id(expected)? {
            return Err(invalid(format!(
                "{} requires <{property}> <{expected}>",
                self.iri(subject)?
            )));
        }
        Ok(())
    }

    fn literal(&self, subject: TermId, property: &str, expected: &str) -> Result<&'a str> {
        match self.0.resolve(self.one(subject, property)?) {
            TermRef::Literal {
                lexical,
                datatype,
                language: None,
                direction: None,
            } if self.iri(datatype)? == expected => Ok(lexical),
            _ => Err(invalid(format!(
                "{} requires <{property}> typed <{expected}>",
                self.iri(subject)?
            ))),
        }
    }

    fn number(&self, subject: TermId, property: &str) -> Result<usize> {
        self.literal(subject, property, XSD_INTEGER)?
            .parse::<usize>()
            .map_err(|error| {
                caused_by(
                    &format!("invalid nonnegative integer for <{property}>"),
                    error,
                )
            })
    }

    fn targets(&self, context: TermId) -> Result<BTreeMap<TermId, TermId>> {
        let property = format!("{LANG_NS}denotationContext");
        let mut targets = BTreeMap::new();
        for row in default_graph_pattern(self.0, None, Some(self.id(&property)?), Some(context)) {
            self.require(row.s, rdf::TYPE, &format!("{LANG_NS}Denotation"))?;
            self.one(row.s, &property)?;
            let form = self.one(row.s, &format!("{LANG_NS}denotedForm"))?;
            let target = self.one(row.s, &format!("{LANG_NS}denotationTarget"))?;
            if targets.insert(form, target).is_some() {
                return Err(invalid(format!(
                    "ambiguous denotation of {} in {}",
                    self.iri(form)?,
                    self.iri(context)?
                )));
            }
        }
        Ok(targets)
    }

    fn elements(&self, set: TermId) -> Result<BTreeSet<TermId>> {
        self.require(set, rdf::TYPE, &format!("{MATH_NS}FiniteSet"))?;
        self.require(
            set,
            &format!("{MATH_NS}hasCardinality"),
            &format!("{MATH_NS}cardinalityFinite"),
        )?;
        let members = self.objects(set, &format!("{MATH_NS}hasElement"))?;
        if members.len() != self.number(set, &format!("{MATH_NS}quantityValue"))? {
            return Err(invalid(format!("wrong cardinality for {}", self.iri(set)?)));
        }
        Ok(members)
    }

    fn language(&self, context: TermId, left: TermId, right: TermId) -> Result<BTreeSet<String>> {
        let members = self.elements(left)?;
        if left == right || members != self.elements(right)? {
            return Err(invalid(
                "expected two distinct finite sets with identical members",
            ));
        }
        let root = self.iri(self.one(context, &format!("{LOGIC_NS}hasFormula"))?)?;
        let formula = reconstruct_formula(self.0, root)?;
        let member = |set| -> Result<Box<Formula>> {
            Ok(Box::new(Formula::Atom {
                relation: Term::Iri(format!("{MATH_NS}hasElement")),
                args: vec![Term::Iri(self.iri(set)?.to_owned()), Term::Var("w".into())],
            }))
        };
        let expected = Formula::Forall {
            vars: vec!["w".into()],
            body: Box::new(Formula::Iff(member(left)?, member(right)?)),
        };
        if formula.content_key() != expected.content_key() {
            return Err(invalid(format!(
                "formula <{root}> must equate membership in the selected sets"
            )));
        }
        let notation = format!("{}notation", skos::NS);
        let words = members
            .iter()
            .map(|id| self.literal(*id, &notation, XSD_STRING).map(str::to_owned))
            .collect::<Result<BTreeSet<_>>>()?;
        if words.len() != members.len() {
            return Err(invalid("distinct members must denote distinct words"));
        }
        Ok(words)
    }

    fn extraction(
        &self,
        form: TermId,
        anchor: TermId,
        source: TermId,
        input: &str,
        language: &BTreeSet<String>,
    ) -> Result<Extraction> {
        self.require(form, rdf::TYPE, &format!("{LANG_NS}Form"))?;
        let pattern = self.literal(
            form,
            &format!("{}notation", skos::NS),
            &format!("{GMEOW_NS}linearRegex"),
        )?;
        self.require(anchor, rdf::TYPE, &format!("{LANG_NS}SurfaceAnchor"))?;
        self.require(
            anchor,
            &format!("{LANG_NS}offsetSpace"),
            &format!("{LANG_NS}codepointOffset"),
        )?;
        self.require(anchor, &format!("{LANG_NS}anchorSource"), self.iri(source)?)?;
        if !self
            .objects(source, &format!("{LANG_NS}surfaceAnchor"))?
            .contains(&anchor)
        {
            return Err(invalid(format!(
                "unlinked surface anchor {}",
                self.iri(anchor)?
            )));
        }
        let recorded = self.number(anchor, &format!("{LANG_NS}anchorStart"))?
            ..self.number(anchor, &format!("{LANG_NS}anchorEnd"))?;
        let span = execute(pattern, input, language)?;
        if span != recorded {
            return Err(invalid(format!(
                "first match for {pattern:?} spans {span:?} code points, recorded {recorded:?}"
            )));
        }
        Ok(Extraction {
            pattern: pattern.into(),
            anchor: self.iri(anchor)?.into(),
            span,
        })
    }
}

pub(super) fn observe(dataset: &RdfDataset, digest: &str) -> Result<Observation> {
    let scene = Scene(dataset);
    let whole = scene.id(&format!("{EX}wholeString"))?;
    let sets = scene.targets(whole)?;
    let anchors = scene.targets(scene.id(&format!("{EX}firstMatch"))?)?;
    if sets.keys().ne(anchors.keys()) {
        return Err(invalid(
            "both contexts require denotations of the same two forms",
        ));
    }
    let [left, right]: [TermId; 2] = sets
        .into_values()
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| invalid("the observation requires exactly two forms"))?;
    let language = scene.language(whole, left, right)?;
    let source = scene.id(&format!("{EX}input"))?;
    let input = scene.literal(source, &format!("{LANG_NS}surfaceText"), XSD_STRING)?;
    let mut forms = BTreeMap::<String, Extraction>::new();
    for (form, anchor) in anchors {
        let extraction = scene.extraction(form, anchor, source, input, &language)?;
        if forms.values().any(|hit| hit.span == extraction.span) {
            return Err(invalid(
                "the first-match observation must distinguish the two forms",
            ));
        }
        forms.insert(scene.iri(form)?.to_owned(), extraction);
    }
    Ok(Observation {
        source_digest: digest.to_owned(),
        input: input.into(),
        language,
        forms,
    })
}

#[cfg(test)]
mod tests;
