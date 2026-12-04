// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Compile **external** Common Logic (CLIF) text into the canonical [`Formula`] IR.
//!
//! An external document is CLIF written by someone else, such as the published BFO 2020
//! axiomatization. It carries no GMEOW metadata block: its semantic authority is its own text,
//! read under the ISO/IEC 24707 conventions this module implements. The native export of a
//! [`LogicProgram`] is the other kind of document, whose authority is the payload after the
//! `;; @@gmeow-rdf-meta@@` line. [`clif_authority`] names the authority of a document and
//! [`read_clif`] dispatches on it, so one text is never read under both.
//!
//! ## Reading rules
//!
//! * The module envelope is `(cl:comment text (cl:text (cl:ttl name item…)))` with any of the
//!   wrappers optional. A `cl:ttl` form opens a module and may nest; a sentence belongs to the
//!   innermost module. `(cl:comment text sentence)` carries the source occurrence identifier,
//!   the bracketed token that ends the comment text (`… [eld-1]`).
//! * A bare symbol bound by an enclosing `forall` or `exists` is a variable; the innermost binder
//!   of that name wins. Any other bare symbol, and any quoted name, is a constant. A `?name`
//!   token is an explicit variable and must be bound.
//! * Every symbol maps to the IRI `symbol_namespace` + symbol, whether it is applied or not, so a
//!   symbol has one identity across modules.
//! * `(= a b)` is the binary relation `owl:sameAs`. `(if a b)` is ordered implication and
//!   `(iff a b)` equivalence.
//! * A relation has one arity for the whole document. A function symbol likewise.
//!
//! Structure outside these rules, an arity conflict, an unbound `?variable` or malformed text is
//! an error that names the document, the module and the line and column. No partial theory is
//! returned.

use std::collections::BTreeMap;
use std::fmt;

use gmeow_errors::Diag;

use crate::frontend::Diagnostic;
use crate::ir::{Formula, LogicAxiom, LogicProgram, Term};

use super::{Atom, Token, lex_spanned, split_on_sentinel};

/// The relation an external `(= a b)` denotes.
const SAME_AS: &str = "http://www.w3.org/2002/07/owl#sameAs";

/// A one-based line and column in the source text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SourceLocation {
    /// One-based line.
    pub line: usize,
    /// One-based column, counted in characters.
    pub column: usize,
}

impl fmt::Display for SourceLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.column)
    }
}

/// One sentence of an external document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClifSentence {
    /// The source occurrence identifier, the bracketed token ending the comment text.
    pub id: Option<String>,
    /// The full text of the comment that wraps the sentence.
    pub comment: Option<String>,
    /// Where the sentence starts.
    pub location: SourceLocation,
    /// The compiled formula.
    pub formula: Formula,
}

/// One `cl:ttl` module of an external document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClifModule {
    /// The module name, `None` for sentences outside any `cl:ttl`.
    pub iri: Option<String>,
    /// The name of the module this one is nested in.
    pub enclosing: Option<String>,
    /// The comment wrapped around the module.
    pub comment: Option<String>,
    /// The symbols the module declares with `cl:outdiscourse`, in source order.
    pub outdiscourse: Vec<String>,
    /// The module's own sentences, in source order.
    pub sentences: Vec<ClifSentence>,
}

/// A relation or function symbol and its single arity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClifSymbol {
    /// The IRI the symbol denotes.
    pub iri: String,
    /// The number of arguments every application supplies.
    pub arity: usize,
}

/// A compiled external document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalClifTheory {
    /// The modules in source order.
    pub modules: Vec<ClifModule>,
    /// Every applied relation symbol, keyed by its source name.
    pub relations: BTreeMap<String, ClifSymbol>,
    /// Every applied function symbol, keyed by its source name.
    pub functions: BTreeMap<String, ClifSymbol>,
}

impl ExternalClifTheory {
    /// The theory as a [`LogicProgram`]: a sentence that is a plain binary predication becomes an
    /// axiom and every other sentence a full formula, as the native front end routes them.
    ///
    /// # Errors
    /// Returns an error when the program cannot be formed.
    pub fn to_program(&self, source_iri: Option<String>) -> gmeow_errors::Result<LogicProgram> {
        let mut axioms: Vec<LogicAxiom> = Vec::new();
        let mut formulas: Vec<Formula> = Vec::new();
        for sentence in self.modules.iter().flat_map(|module| &module.sentences) {
            match sentence.formula.as_horn_axiom() {
                Some(axiom) => axioms.push(axiom),
                None => formulas.push(sentence.formula.clone()),
            }
        }
        Ok(LogicProgram::new(axioms, Vec::new(), Vec::new(), source_iri).with_formulas(formulas))
    }
}

impl ExternalClifTheory {
    /// The theory as native `logic:Module` sources, one per named module, for a reasoning
    /// consumer. Each module's sentences are its `logic:hasFormula` set, with no GMEOW metadata
    /// added.
    ///
    /// # Errors
    /// Returns an error when a sentence sits outside any named module, since it has no module to
    /// belong to, or when the dataset cannot be built.
    pub fn to_module_dataset(&self) -> gmeow_errors::Result<std::sync::Arc<purrdf::RdfDataset>> {
        let mut modules = Vec::new();
        for module in &self.modules {
            let Some(iri) = module.iri.as_deref() else {
                if module.sentences.is_empty() {
                    continue;
                }
                return Err(Diag::of_kind(crate::error::Clif {
                    detail: "sentences outside any cl:ttl module have no module to belong to"
                        .to_owned(),
                }));
            };
            modules.push((
                iri,
                module
                    .sentences
                    .iter()
                    .map(|s| &s.formula)
                    .collect::<Vec<_>>(),
            ));
        }
        crate::projections::rdf::project_formula_modules(&modules)
    }
}

/// Where the semantic authority of a CLIF document lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClifAuthority {
    /// The document is a GMEOW export: the RDF payload after the sentinel line is authoritative.
    NativePayload,
    /// The document is external CLIF: its own sentences are authoritative.
    ExternalSource,
}

/// A CLIF document read under the authority it declares.
#[derive(Debug, Clone)]
pub enum ClifDocument {
    /// A GMEOW export, reconstructed from its payload.
    Native(Box<LogicProgram>, Vec<Diagnostic>),
    /// An external document, compiled from its sentences.
    External(Box<ExternalClifTheory>),
}

/// The authority of `text`: a native payload when it contains the sentinel line, otherwise
/// external source.
#[must_use]
pub fn clif_authority(text: &str) -> ClifAuthority {
    if split_on_sentinel(text).1.is_empty() {
        ClifAuthority::ExternalSource
    } else {
        ClifAuthority::NativePayload
    }
}

/// Read `text` under its own authority. `label` names the document in errors and
/// `symbol_namespace` is used for an external document.
///
/// # Errors
/// Returns the error of the reader the document's authority selects.
pub fn read_clif(
    label: &str,
    text: &str,
    symbol_namespace: &str,
    source_iri: Option<String>,
) -> gmeow_errors::Result<ClifDocument> {
    match clif_authority(text) {
        ClifAuthority::NativePayload => {
            let (program, diagnostics) = super::parse_clif_str(text, source_iri)?;
            Ok(ClifDocument::Native(Box::new(program), diagnostics))
        }
        ClifAuthority::ExternalSource => Ok(ClifDocument::External(Box::new(read_external_clif(
            label,
            text,
            symbol_namespace,
        )?))),
    }
}

/// Compile external CLIF text.
///
/// `label` names the document in error messages. `symbol_namespace` is the absolute IRI prefix
/// every symbol is minted under.
///
/// # Errors
/// Returns an error naming the document, module, line and column for malformed text,
/// unrecognized structure, an arity conflict, an unbound `?variable`, a relation applied outside
/// its module's `cl:outdiscourse`, or a document with no sentence.
pub fn read_external_clif(
    label: &str,
    text: &str,
    symbol_namespace: &str,
) -> gmeow_errors::Result<ExternalClifTheory> {
    if !symbol_namespace.contains(':') || symbol_namespace.chars().any(char::is_whitespace) {
        return Err(Diag::of_kind(crate::error::Clif {
            detail: format!(
                "{label}: symbol namespace {symbol_namespace:?} is not an absolute IRI prefix"
            ),
        }));
    }
    let locator = Locator::new(text);
    let tokens = lex_spanned(text)
        .map_err(|(at, diag)| located(label, &locator, at, None, None, diag.message()))?;
    let nodes = parse_nodes(label, &locator, &tokens)?;
    let mut reader = Reader {
        label,
        locator: &locator,
        namespace: symbol_namespace,
        modules: Vec::new(),
        relations: BTreeMap::new(),
        functions: BTreeMap::new(),
        pending_comment: None,
        pending_at: 0,
    };
    for node in &nodes {
        reader.form(node, None)?;
    }
    if let Some(comment) = reader.pending_comment.take() {
        return Err(located(
            label,
            &locator,
            reader.pending_at,
            None,
            None,
            &format!("module comment {comment:?} wraps no cl:ttl module"),
        ));
    }
    if reader
        .modules
        .iter()
        .all(|module| module.sentences.is_empty())
    {
        return Err(Diag::of_kind(crate::error::Clif {
            detail: format!("{label}: the document contains no sentence"),
        }));
    }
    Ok(ExternalClifTheory {
        modules: reader.modules,
        relations: reader.relations,
        functions: reader.functions,
    })
}

// --------------------------------------------------------------------------- //
// Positions and the spanned tree
// --------------------------------------------------------------------------- //

struct Locator {
    line_starts: Vec<usize>,
}

impl Locator {
    fn new(text: &str) -> Self {
        let mut line_starts = vec![0];
        for (index, c) in text.chars().enumerate() {
            if c == '\n' {
                line_starts.push(index + 1);
            }
        }
        Self { line_starts }
    }

    fn at(&self, offset: usize) -> SourceLocation {
        let line = self.line_starts.partition_point(|&start| start <= offset);
        let start = self.line_starts[line - 1];
        SourceLocation {
            line,
            column: offset - start + 1,
        }
    }
}

fn located(
    label: &str,
    locator: &Locator,
    offset: usize,
    module: Option<&str>,
    id: Option<&str>,
    detail: &str,
) -> Diag {
    let location = locator.at(offset);
    let module = module.map_or_else(String::new, |iri| format!(" module <{iri}>,"));
    let id = id.map_or_else(String::new, |id| format!(" sentence [{id}],"));
    Diag::of_kind(crate::error::Clif {
        detail: format!("{label}:{location}:{module}{id} {detail}"),
    })
}

/// A parsed form with the character offset it starts at.
enum Node {
    Atom(Atom, usize),
    List(Vec<Node>, usize),
}

impl Node {
    fn at(&self) -> usize {
        match self {
            Self::Atom(_, at) | Self::List(_, at) => *at,
        }
    }

    fn symbol(&self) -> Option<&str> {
        match self {
            Self::Atom(Atom::Symbol(s), _) => Some(s),
            _ => None,
        }
    }
}

fn parse_nodes(
    label: &str,
    locator: &Locator,
    tokens: &[(Token, usize)],
) -> gmeow_errors::Result<Vec<Node>> {
    let mut stack: Vec<(Vec<Node>, usize)> = vec![(Vec::new(), 0)];
    for (token, at) in tokens {
        match token {
            Token::Open => stack.push((Vec::new(), *at)),
            Token::Close => {
                let (items, open) = stack.pop().expect("the root frame is never popped here");
                let Some(parent) = stack.last_mut() else {
                    return Err(located(label, locator, *at, None, None, "unbalanced ')'"));
                };
                parent.0.push(Node::List(items, open));
            }
            Token::Atom(atom) => stack
                .last_mut()
                .expect("the root frame is always present")
                .0
                .push(Node::Atom(atom.clone(), *at)),
        }
    }
    if stack.len() > 1 {
        let (_, open) = stack.pop().expect("an open frame exists");
        return Err(located(
            label,
            locator,
            open,
            None,
            None,
            "unbalanced '(': it is never closed",
        ));
    }
    Ok(stack.pop().expect("the root frame is present").0)
}

// --------------------------------------------------------------------------- //
// The reader
// --------------------------------------------------------------------------- //

struct Reader<'a> {
    label: &'a str,
    locator: &'a Locator,
    namespace: &'a str,
    modules: Vec<ClifModule>,
    relations: BTreeMap<String, ClifSymbol>,
    functions: BTreeMap<String, ClifSymbol>,
    pending_comment: Option<String>,
    pending_at: usize,
}

/// The sentence being read, for error context.
struct Site<'a> {
    module: Option<&'a str>,
    id: Option<&'a str>,
}

impl Reader<'_> {
    fn err(&self, at: usize, site: &Site<'_>, detail: &str) -> Diag {
        located(self.label, self.locator, at, site.module, site.id, detail)
    }

    fn module_iri(&self, module: Option<usize>) -> Option<String> {
        module.and_then(|index| self.modules[index].iri.clone())
    }

    /// Read one item of the envelope: a wrapper, a declaration or a sentence.
    fn form(&mut self, node: &Node, module: Option<usize>) -> gmeow_errors::Result<()> {
        let iri = self.module_iri(module);
        let site = Site {
            module: iri.as_deref(),
            id: None,
        };
        let Node::List(items, at) = node else {
            return Err(self.err(
                node.at(),
                &site,
                "a bare atom is not a sentence or a cl: form",
            ));
        };
        match items.first().and_then(Node::symbol) {
            Some("cl:comment") => self.comment(items, *at, module),
            Some("cl:ttl") => self.ttl(items, *at, module),
            Some("cl:text") => {
                for item in &items[1..] {
                    self.form(item, module)?;
                }
                Ok(())
            }
            Some("cl:outdiscourse") => self.outdiscourse(items, *at, module),
            Some(head) if head.starts_with("cl:") => Err(self.err(
                *at,
                &site,
                &format!("unrecognized Common Logic form `{head}`"),
            )),
            _ => {
                let sentence = self.sentence(node, module, None, None)?;
                self.push_sentence(module, sentence);
                Ok(())
            }
        }
    }

    fn comment(
        &mut self,
        items: &[Node],
        at: usize,
        module: Option<usize>,
    ) -> gmeow_errors::Result<()> {
        let iri = self.module_iri(module);
        let site = Site {
            module: iri.as_deref(),
            id: None,
        };
        let [_, text, body] = items else {
            return Err(self.err(at, &site, "cl:comment takes a comment text and one form"));
        };
        let Node::Atom(Atom::Name(text) | Atom::Str(text), _) = text else {
            return Err(self.err(text.at(), &site, "the cl:comment text must be quoted"));
        };
        let is_wrapper = matches!(
            body,
            Node::List(inner, _)
                if matches!(inner.first().and_then(Node::symbol), Some("cl:ttl" | "cl:text"))
        );
        if is_wrapper {
            if self.pending_comment.is_some() {
                return Err(self.err(at, &site, "a module comment already wraps this module"));
            }
            self.pending_comment = Some(text.clone());
            self.pending_at = at;
            return self.form(body, module);
        }
        let id = trailing_id(text);
        let sentence = self.sentence(body, module, Some(text.clone()), id)?;
        self.push_sentence(module, sentence);
        Ok(())
    }

    fn ttl(
        &mut self,
        items: &[Node],
        at: usize,
        enclosing: Option<usize>,
    ) -> gmeow_errors::Result<()> {
        let outer = self.module_iri(enclosing);
        let site = Site {
            module: outer.as_deref(),
            id: None,
        };
        let Some(Node::Atom(Atom::Str(name) | Atom::Name(name) | Atom::Symbol(name), _)) =
            items.get(1)
        else {
            return Err(self.err(at, &site, "cl:ttl requires a module name"));
        };
        let index = self.modules.len();
        self.modules.push(ClifModule {
            iri: Some(name.clone()),
            enclosing: outer,
            comment: self.pending_comment.take(),
            outdiscourse: Vec::new(),
            sentences: Vec::new(),
        });
        for item in &items[2..] {
            self.form(item, Some(index))?;
        }
        Ok(())
    }

    fn outdiscourse(
        &mut self,
        items: &[Node],
        at: usize,
        module: Option<usize>,
    ) -> gmeow_errors::Result<()> {
        let iri = self.module_iri(module);
        let site = Site {
            module: iri.as_deref(),
            id: None,
        };
        let Some(index) = module else {
            return Err(self.err(at, &site, "cl:outdiscourse appears outside a cl:ttl module"));
        };
        if !self.modules[index].outdiscourse.is_empty() {
            return Err(self.err(at, &site, "the module declares cl:outdiscourse twice"));
        }
        let mut names = Vec::new();
        for item in &items[1..] {
            let Some(name) = item.symbol() else {
                return Err(self.err(item.at(), &site, "cl:outdiscourse lists bare symbols"));
            };
            names.push(name.to_owned());
        }
        self.modules[index].outdiscourse = names;
        Ok(())
    }

    fn push_sentence(&mut self, module: Option<usize>, sentence: ClifSentence) {
        let index = module.unwrap_or_else(|| {
            if let Some(index) = self.modules.iter().position(|m| m.iri.is_none()) {
                return index;
            }
            self.modules.push(ClifModule {
                iri: None,
                enclosing: None,
                comment: None,
                outdiscourse: Vec::new(),
                sentences: Vec::new(),
            });
            self.modules.len() - 1
        });
        self.modules[index].sentences.push(sentence);
    }

    fn sentence(
        &mut self,
        node: &Node,
        module: Option<usize>,
        comment: Option<String>,
        id: Option<String>,
    ) -> gmeow_errors::Result<ClifSentence> {
        let iri = self.module_iri(module);
        let declared: Option<Vec<String>> = module
            .filter(|&index| !self.modules[index].outdiscourse.is_empty())
            .map(|index| self.modules[index].outdiscourse.clone());
        let site = Site {
            module: iri.as_deref(),
            id: id.as_deref(),
        };
        let mut scope: Vec<String> = Vec::new();
        let formula = self.formula(node, &mut scope, declared.as_deref(), &site)?;
        Ok(ClifSentence {
            id,
            comment,
            location: self.locator.at(node.at()),
            formula,
        })
    }

    fn formula(
        &mut self,
        node: &Node,
        scope: &mut Vec<String>,
        declared: Option<&[String]>,
        site: &Site<'_>,
    ) -> gmeow_errors::Result<Formula> {
        let Node::List(items, at) = node else {
            return Err(self.err(
                node.at(),
                site,
                "a bare atom is not a sentence; write an application such as (relation argument)",
            ));
        };
        let Some(head) = items.first() else {
            return Err(self.err(*at, site, "an empty list is not a sentence"));
        };
        let args = &items[1..];
        match head.symbol() {
            Some("not") => {
                let [inner] = args else {
                    return Err(self.err(*at, site, "not takes exactly one sentence"));
                };
                Ok(Formula::Not(Box::new(
                    self.formula(inner, scope, declared, site)?,
                )))
            }
            Some(op @ ("and" | "or")) => {
                if args.is_empty() {
                    return Err(self.err(*at, site, &format!("{op} takes at least one sentence")));
                }
                let mut parts = args
                    .iter()
                    .map(|arg| self.formula(arg, scope, declared, site))
                    .collect::<gmeow_errors::Result<Vec<_>>>()?;
                // A one-operand connective is its operand.
                if parts.len() == 1 {
                    return Ok(parts.remove(0));
                }
                Ok(if op == "and" {
                    Formula::And(parts)
                } else {
                    Formula::Or(parts)
                })
            }
            Some(op @ ("if" | "iff")) => {
                let [left, right] = args else {
                    return Err(self.err(
                        *at,
                        site,
                        &format!("{op} takes exactly two sentences, found {}", args.len()),
                    ));
                };
                let left = Box::new(self.formula(left, scope, declared, site)?);
                let right = Box::new(self.formula(right, scope, declared, site)?);
                Ok(if op == "if" {
                    Formula::Implies(left, right)
                } else {
                    Formula::Iff(left, right)
                })
            }
            Some(op @ ("forall" | "exists")) => {
                let [binder, body] = args else {
                    return Err(self.err(
                        *at,
                        site,
                        &format!("{op} takes a variable list and one sentence"),
                    ));
                };
                let vars = self.binder(binder, site)?;
                let depth = scope.len();
                scope.extend(vars.iter().cloned());
                let body = self.formula(body, scope, declared, site);
                scope.truncate(depth);
                let body = Box::new(body?);
                Ok(if op == "forall" {
                    Formula::Forall { vars, body }
                } else {
                    Formula::Exists { vars, body }
                })
            }
            Some("=") => {
                let [left, right] = args else {
                    return Err(self.err(
                        *at,
                        site,
                        &format!("= takes exactly two terms, found {}", args.len()),
                    ));
                };
                let relation = Term::iri(SAME_AS)?;
                let terms = vec![
                    self.term(left, scope, site)?,
                    self.term(right, scope, site)?,
                ];
                Formula::atom(relation, terms)
            }
            Some(name) => self.application(name, head.at(), args, scope, declared, site),
            None => Err(self.err(
                head.at(),
                site,
                "the head of a sentence must be a relation symbol",
            )),
        }
    }

    fn binder(&self, node: &Node, site: &Site<'_>) -> gmeow_errors::Result<Vec<String>> {
        let Node::List(items, at) = node else {
            return Err(self.err(
                node.at(),
                site,
                "a quantifier needs a parenthesized variable list",
            ));
        };
        if items.is_empty() {
            return Err(self.err(*at, site, "a quantifier binds at least one variable"));
        }
        let mut vars: Vec<String> = Vec::new();
        for item in items {
            let Some(name) = item.symbol() else {
                return Err(self.err(
                    item.at(),
                    site,
                    "a quantified variable is a bare symbol; typed bindings are not supported",
                ));
            };
            if name.starts_with("...") {
                return Err(self.err(item.at(), site, "sequence variables are not supported"));
            }
            if vars.iter().any(|seen| seen == name) {
                return Err(self.err(
                    item.at(),
                    site,
                    &format!("the variable `{name}` is bound twice in one quantifier"),
                ));
            }
            vars.push(name.to_owned());
        }
        Ok(vars)
    }

    fn application(
        &mut self,
        name: &str,
        at: usize,
        args: &[Node],
        scope: &[String],
        declared: Option<&[String]>,
        site: &Site<'_>,
    ) -> gmeow_errors::Result<Formula> {
        if scope.iter().any(|bound| bound == name) {
            return Err(self.err(
                at,
                site,
                &format!("the bound variable `{name}` is applied as a relation"),
            ));
        }
        if let Some(declared) = declared
            && !declared.iter().any(|symbol| symbol == name)
        {
            return Err(self.err(
                at,
                site,
                &format!("the relation `{name}` is applied but not listed in cl:outdiscourse"),
            ));
        }
        let iri = self.symbol_iri(name, at, site)?;
        let terms = args
            .iter()
            .map(|arg| self.term(arg, scope, site))
            .collect::<gmeow_errors::Result<Vec<_>>>()?;
        self.arity(true, name, &iri, terms.len(), at, site)?;
        Formula::atom(Term::iri(iri)?, terms)
    }

    fn term(
        &mut self,
        node: &Node,
        scope: &[String],
        site: &Site<'_>,
    ) -> gmeow_errors::Result<Term> {
        match node {
            Node::Atom(Atom::Var(name), at) => {
                if scope.iter().any(|bound| bound == name) {
                    Term::var(name.clone())
                } else {
                    Err(self.err(*at, site, &format!("the variable `?{name}` is not bound")))
                }
            }
            Node::Atom(Atom::Symbol(name), at) => {
                if name.starts_with("...") {
                    return Err(self.err(*at, site, "sequence markers are not supported"));
                }
                if scope.iter().any(|bound| bound == name) {
                    Term::var(name.clone())
                } else {
                    Term::iri(self.symbol_iri(name, *at, site)?)
                }
            }
            Node::Atom(Atom::Name(name) | Atom::Str(name), at) => {
                Term::iri(self.symbol_iri(name, *at, site)?)
            }
            Node::Atom(Atom::Lang(_), at) => {
                Err(self.err(*at, site, "a language tag is not a term"))
            }
            Node::List(items, at) => {
                let Some(name) = items.first().and_then(Node::symbol) else {
                    return Err(self.err(
                        *at,
                        site,
                        "a function term starts with a function symbol",
                    ));
                };
                if items.len() < 2 {
                    return Err(self.err(*at, site, "a function term takes at least one argument"));
                }
                let iri = self.symbol_iri(name, *at, site)?;
                let terms = items[1..]
                    .iter()
                    .map(|item| self.term(item, scope, site))
                    .collect::<gmeow_errors::Result<Vec<_>>>()?;
                self.arity(false, name, &iri, terms.len(), *at, site)?;
                Term::app(iri, terms)
            }
        }
    }

    fn symbol_iri(&self, name: &str, at: usize, site: &Site<'_>) -> gmeow_errors::Result<String> {
        if name.is_empty()
            || name
                .chars()
                .any(|c| c.is_whitespace() || c.is_control() || "<>\"{}|\\^`".contains(c))
        {
            return Err(self.err(
                at,
                site,
                &format!("the symbol {name:?} cannot be part of an IRI"),
            ));
        }
        Ok(format!("{}{name}", self.namespace))
    }

    fn arity(
        &mut self,
        relation: bool,
        name: &str,
        iri: &str,
        arity: usize,
        at: usize,
        site: &Site<'_>,
    ) -> gmeow_errors::Result<()> {
        let table = if relation {
            &mut self.relations
        } else {
            &mut self.functions
        };
        let entry = table.entry(name.to_owned()).or_insert_with(|| ClifSymbol {
            iri: iri.to_owned(),
            arity,
        });
        if entry.arity != arity {
            let first = entry.arity;
            return Err(self.err(
                at,
                site,
                &format!(
                    "`{name}` is applied to {arity} arguments here but to {first} elsewhere in the document"
                ),
            ));
        }
        Ok(())
    }
}

/// The identifier in the trailing `[…]` of a comment text.
fn trailing_id(text: &str) -> Option<String> {
    let trimmed = text.trim_end();
    let inner = trimmed.strip_suffix(']')?;
    let (_, id) = inner.rsplit_once('[')?;
    (!id.is_empty() && !id.chars().any(char::is_whitespace)).then(|| id.to_owned())
}
