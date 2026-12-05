// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The BFO 2020 Common Logic input, pinned and inventoried from its upstream bytes.
//!
//! The pinned revision is vendored verbatim under `imports/bfo-2020/`. [`derive`] reads each
//! Common Logic Interchange Format file with a native reader and computes, never transcribes:
//!
//! * one occurrence per sentence of a core module, keyed by its module and upstream axiom
//!   identifier, with a digest of the sentence's canonical form. An identifier repeated in two
//!   modules is two occurrences even when the formula body is shared;
//! * the signature of every relation a core module applies: its arity, the modules that declare
//!   it and how often it is applied;
//! * the separately published temporalized-relations definitions, the contributed extension,
//!   the OWL rendering and the supplied model, each under its own input role.
//!
//! [`Inventory::findings`] is the inventory check. It fails on a file whose bytes differ from
//! the pin, a module that names another identity (including a model supplied in place of theory
//! axioms), a form in a theory module that is not a sentence, a sentence without exactly one
//! identifier, a repeated occurrence, a module whose sentence count or occurrence digest differs
//! from the pin (so removing one sentence and duplicating another cannot hide behind an
//! unchanged count), a relation with two arities or one that is applied but not declared, and
//! any figure that differs from the October baseline.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::path::Path;

use gmeow_errors::Diag;
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::error;

const REPOSITORY: &str = "https://github.com/BFO-ontology/BFO-2020";
const COMMIT: &str = "bd1fb61c5fa4e358fc9690f0d214b1ac63fae594";
/// Path of the vendored upstream directory inside the pinned repository.
const UPSTREAM_ROOT: &str = "21838-2";
const MODULE_IRI_BASE: &str = "https://basic-formal-ontology.org/2020/formulas/clif/";
const LICENSE: &str = "https://creativecommons.org/licenses/by/4.0/";
/// Directory of the vendored pinned source, relative to the repository root.
pub(crate) const SOURCE_DIR: &str = "imports/bfo-2020";
/// The committed, derived inventory, relative to the repository root.
pub(crate) const INVENTORY_PATH: &str = "imports/bfo-2020/inventory.json";
const SCHEMA: &str = "gmeow.bfo-inventory/1";

/// The October 2026 baseline the pinned revision reproduces.
const BASELINE: Figures = Figures {
    sentences: 342,
    ternary_sentences: 258,
    ternary_instance_of: 547,
    owl_object_properties: 40,
};
/// The December 2025 revision, recorded as provenance; it is not the pinned input.
const DECEMBER_COMMIT: &str = "b06e26a3422ba68b314122f8ee4f9bfb05d3347c";
const DECEMBER: Figures = Figures {
    sentences: 343,
    ternary_sentences: 259,
    ternary_instance_of: 550,
    owl_object_properties: 40,
};

/// `(key, SHA-256, sentences, SHA-256 of the occurrence list)` of each core module. The file
/// digest is `sha256sum` of the vendored file, which equals the upstream blob at the pinned
/// revision byte for byte. The occurrence-list digest is the SHA-256 over the module's
/// `identifier:sentence-digest` lines, computed independently of this code from the vendored bytes.
const CORE: [(&str, &str, usize, &str); 13] = [
    (
        "universal-declaration",
        "ff45419e61b485f4332898627aa7abb15638737e54486c305c813bc77d2bcf6d",
        105,
        "d1e1a5cb0496076b2fbd1800753c3c22586cfa016d13b6442c4c94c22142fed4",
    ),
    (
        "continuant-mereology",
        "e5bae4251105c096ad778a6bba1d507b7e939e14c2ae5db77ec7df1c968ffe96",
        38,
        "3a1116c5e436600996fcd57ca58b6f9f35850c1d38b5105889012fbfc7dfe93c",
    ),
    (
        "occurrent-mereology",
        "83666b10b3f9dabfd35087c60aa33f9b9621409f40a020adf6adba0195946881",
        23,
        "35f24759222fb9341f1a7bc9b8c20fcf8b1da4ac153ec5537749c24f4e0d0159",
    ),
    (
        "generic-dependence",
        "16b063e4a300b3ad122c00536bdb4307ff92f644df396a52d1049bb239ee80ae",
        9,
        "ef6f85ec102318cdb6b264a0a3615305897c10979c274592ac2e66a56b91426e",
    ),
    (
        "specific-dependency",
        "43e3afe5bf0414873474f884e44c2ad09e57f4bca6da7fa78775fed5d76be161",
        19,
        "25f4128e7c2c2897cf01b9bed8b89b008c3b3acd455fb78ae877691eae4993de",
    ),
    (
        "material-entity",
        "631e16b5e50c2c8bf186bd03d588a112ddbfff148fa10a290d085e4bc1ba8ee3",
        11,
        "6630baabde99735ed2abd9b2643896aa6250c919f1f6fe72626e5507c122cdb5",
    ),
    (
        "history",
        "143c919a705089435b532623a90a935aa876a8a64afc9501382249e5c3097f70",
        8,
        "663d84a611d501d41061b7f98f74abfb58a9384fd36deff954cb97c8a01a0423",
    ),
    (
        "spatial",
        "db23431702d38b500f359ff101ee8f56529d0bb23127b4505a746f63878cc0c9",
        25,
        "ca94104788235818c281679b9f2cdfdc102477c55b9a844ab8e51b1f5cea3b35",
    ),
    (
        "temporal-region",
        "2642692a34904cac34d28f2e79d98d598cf952410da3aa2f3faa919f4c6eebd5",
        46,
        "adcbe740f720a603e708e6c9b3b26d5a02cacd716b4ab16f7e1ed21539d55d0b",
    ),
    (
        "spatiotemporal",
        "d1dfef6b131e7d1fe5612461570a5e5c3a902965282de4c9a78a5a480d042e16",
        26,
        "d02a80ffecd5a375de61d5e87599119f4d7311ab4da58f6a1070c73909b8ba1e",
    ),
    (
        "participation",
        "2e21cb7de65c027fcb6cfb8ee0058ac1e9b10d9534438219f8ade181835642e4",
        7,
        "1f8f9669a3372dbe12324f89d31cefe756e2207dc6320de8670bba9a6be3bd3c",
    ),
    (
        "order",
        "a356779d97dfd7888b7ea1b9c54b706c0afb8a85484f0232895d2ae8d777cd5b",
        16,
        "9f49ea2fca545607ed96300fde55952ae13d041f60bda2299f51bd007a9c41dc",
    ),
    (
        "existence-instantiation",
        "5dd343985066989fa27aae54c45892afb393ebbb1d2740a1827cd6b7e3805497",
        9,
        "505714e011d2908997e48ef4363ceecd68863df0e0584c911fdf2daaae0a776d",
    ),
];

/// `(role, key, path under the vendored directory, SHA-256)` of every input that is not a core
/// module. The temporalized-relations definitions are published twice upstream with the same
/// bytes; both paths are pinned.
const OTHER: [(Role, &str, &str, &str); 7] = [
    (
        Role::Scope,
        "common-logic-readme",
        "common-logic/README.md",
        "288ff675125285d84409cfcdffef6b281fe7985a341b2dcd7bc1755aab0d2d88",
    ),
    (
        Role::TemporalizedRelations,
        "temporalized-relations",
        "common-logic/temporalized-relations.cl",
        "968edb58bdf1db86b29c313cdfd2b0a378cf480052e8e6c427d789752e9e64a8",
    ),
    (
        Role::TemporalizedRelations,
        "temporalized-relations-profile",
        "common-logic/profiles/temporalized-relations.cl",
        "968edb58bdf1db86b29c313cdfd2b0a378cf480052e8e6c427d789752e9e64a8",
    ),
    (
        Role::Contribution,
        "allen-relation-definitions",
        "common-logic/contributions/allen-relation-definitions.cl",
        "15f56364b05d0c3639efa3f3fb04cebe3455d9014c140db115e256e67122e737",
    ),
    (
        Role::Model,
        "satisfying-model",
        "model/model.cl",
        "7811ab8d84cf3da0f18481c1292c0a8d87ad82672b57b0ac7f627b6b23394f46",
    ),
    (
        Role::OwlRendering,
        "bfo-core-functional-syntax",
        "owl/bfo-core.ofn",
        "7e2fcb7b783b3b637875170b0db080b5a0145b06856d430637944bdb0a7f2172",
    ),
    // The upstream scope is a directory listing; its README is the prose it is read from.
    (
        Role::Scope,
        "common-logic-readme-copy",
        "common-logic/README.md",
        "288ff675125285d84409cfcdffef6b281fe7985a341b2dcd7bc1755aab0d2d88",
    ),
];

/// What an input is to the BFO theory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Role {
    /// One of the thirteen theory modules.
    CoreModule,
    /// The separately published temporalized-relations definitions.
    TemporalizedRelations,
    /// A contributed extension that is not part of the distribution.
    Contribution,
    /// The supplied interpretation, never a theory axiom.
    Model,
    /// The OWL rendering, kept as a comparison.
    OwlRendering,
    /// Prose that names the upstream scope.
    Scope,
}

/// The counts the October baseline fixes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(crate) struct Figures {
    pub sentences: usize,
    pub ternary_sentences: usize,
    pub ternary_instance_of: usize,
    pub owl_object_properties: usize,
}

/// One pinned input file.
#[derive(Debug, Clone)]
pub(crate) struct InputSpec {
    pub role: Role,
    pub key: String,
    pub file: String,
    pub sha256: String,
    /// Sentence count and occurrence-list digest, for a core module only.
    pub core: Option<(usize, String)>,
}

/// The pinned identity and baseline the derived inventory is checked against.
#[derive(Debug, Clone)]
pub(crate) struct Pin {
    pub repository: String,
    pub commit: String,
    pub inputs: Vec<InputSpec>,
    pub baseline: Figures,
}

impl Pin {
    /// The pinned October 2026 revision.
    #[must_use]
    pub(crate) fn bfo() -> Self {
        let core = CORE
            .iter()
            .map(|(key, sha256, sentences, occurrences)| InputSpec {
                role: Role::CoreModule,
                key: (*key).to_owned(),
                file: format!("common-logic/{key}.cl"),
                sha256: (*sha256).to_owned(),
                core: Some((*sentences, (*occurrences).to_owned())),
            });
        let other = OTHER.iter().map(|(role, key, file, sha256)| InputSpec {
            role: *role,
            key: (*key).to_owned(),
            file: (*file).to_owned(),
            sha256: (*sha256).to_owned(),
            core: None,
        });
        Self {
            repository: REPOSITORY.to_owned(),
            commit: COMMIT.to_owned(),
            inputs: core.chain(other).collect(),
            baseline: BASELINE,
        }
    }

    /// Raw-content URL of a pinned file at the pinned revision.
    #[must_use]
    pub(crate) fn raw_url(&self, relative: &str) -> String {
        let host = self.repository.replace("https://github.com/", "");
        format!(
            "https://raw.githubusercontent.com/{host}/{}/{UPSTREAM_ROOT}/{relative}",
            self.commit
        )
    }
}

/// The bytes of the pinned source, keyed by vendored path.
#[derive(Debug, Clone)]
pub(crate) struct Sources {
    files: BTreeMap<String, Vec<u8>>,
}

impl Sources {
    /// Read every pinned file under `dir`. Read-only.
    pub(crate) fn read(dir: &Path, pin: &Pin) -> Result<Self, Diag> {
        let mut files = BTreeMap::new();
        for input in &pin.inputs {
            let path = dir.join(&input.file);
            let bytes = std::fs::read(&path)
                .map_err(|e| error::source(format!("{}: {e}", path.display())))?;
            files.insert(input.file.clone(), bytes);
        }
        Ok(Self { files })
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// What a violation is about; tests and callers discriminate on this.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ViolationKind {
    /// A pinned file's bytes differ from the pinned digest.
    Digest,
    /// A module names another identity than its file does upstream.
    ModuleIri,
    /// A theory module holds a form that is not a sentence, such as a model's ground fact.
    NonSentence,
    /// A sentence without exactly one upstream axiom identifier.
    Identifier,
    /// One (module, identifier) occurrence appears more than once.
    DuplicateOccurrence,
    /// A module's sentence count differs from the pin.
    ModuleCount,
    /// A module's occurrence list differs from the pin although its file may parse.
    ModuleOccurrences,
    /// A relation is applied with two different arities.
    ArityConflict,
    /// A relation is applied in a module that does not declare it, or declared and never applied.
    Declaration,
    /// A measured figure differs from the October baseline.
    Figure,
    /// A file could not be read as Common Logic.
    Unreadable,
}

/// One failed inventory check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Violation {
    pub kind: ViolationKind,
    pub detail: String,
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.detail)
    }
}

/// A parsed Common Logic form.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Sexp {
    Atom(String),
    /// A single-quoted comment text, with `\'` unescaped.
    Text(String),
    /// A double-quoted name.
    Name(String),
    List(Vec<Sexp>),
}

impl Sexp {
    fn head(&self) -> Option<&str> {
        match self {
            Self::List(items) => match items.first() {
                Some(Self::Atom(head)) => Some(head),
                _ => None,
            },
            _ => None,
        }
    }

    fn items(&self) -> &[Sexp] {
        match self {
            Self::List(items) => items,
            _ => &[],
        }
    }

    /// One canonical rendering: single spaces, quotes preserved.
    fn render(&self, out: &mut String) {
        match self {
            Self::Atom(atom) => out.push_str(atom),
            Self::Text(text) => {
                out.push('\'');
                out.push_str(&text.replace('\\', "\\\\").replace('\'', "\\'"));
                out.push('\'');
            }
            Self::Name(name) => {
                out.push('"');
                out.push_str(name);
                out.push('"');
            }
            Self::List(items) => {
                out.push('(');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(' ');
                    }
                    item.render(out);
                }
                out.push(')');
            }
        }
    }
}

/// Parse the Common Logic forms of one file.
fn parse(source: &str) -> Result<Vec<Sexp>, Diag> {
    let chars: Vec<char> = source.chars().collect();
    let mut stack: Vec<Vec<Sexp>> = vec![Vec::new()];
    let mut index = 0;
    while index < chars.len() {
        match chars[index] {
            c if c.is_whitespace() => index += 1,
            '(' => {
                stack.push(Vec::new());
                index += 1;
            }
            ')' => {
                let closed = stack.pop().ok_or_else(|| error::source("unbalanced `)`"))?;
                let parent = stack
                    .last_mut()
                    .ok_or_else(|| error::source("unbalanced `)`"))?;
                parent.push(Sexp::List(closed));
                index += 1;
            }
            quote @ ('\'' | '"') => {
                let mut text = String::new();
                index += 1;
                loop {
                    match chars.get(index) {
                        None => return Err(error::source(format!("unterminated {quote} string"))),
                        Some('\\') if quote == '\'' => match chars.get(index + 1) {
                            Some(&escaped) => {
                                text.push(escaped);
                                index += 2;
                            }
                            None => return Err(error::source("dangling escape")),
                        },
                        Some(&c) if c == quote => {
                            index += 1;
                            break;
                        }
                        Some(&c) => {
                            text.push(c);
                            index += 1;
                        }
                    }
                }
                let value = if quote == '\'' {
                    Sexp::Text(text)
                } else {
                    Sexp::Name(text)
                };
                stack
                    .last_mut()
                    .ok_or_else(|| error::source("unbalanced input"))?
                    .push(value);
            }
            _ => {
                let start = index;
                while index < chars.len()
                    && !chars[index].is_whitespace()
                    && !matches!(chars[index], '(' | ')' | '\'' | '"')
                {
                    index += 1;
                }
                let atom: String = chars[start..index].iter().collect();
                stack
                    .last_mut()
                    .ok_or_else(|| error::source("unbalanced input"))?
                    .push(Sexp::Atom(atom));
            }
        }
    }
    if stack.len() != 1 {
        return Err(error::source("unbalanced `(`"));
    }
    stack.pop().ok_or_else(|| error::source("empty parse"))
}

/// A file's module: its identity and the forms of its `cl:text`.
struct Module {
    iri: String,
    outdiscourse: Vec<String>,
    sentences: Vec<Sexp>,
    other: usize,
}

/// The first form headed `head`, at any depth. The core modules nest `cl:text` in `cl:ttl`; the
/// contribution nests `cl:ttl` in `cl:text`.
fn find_form<'a>(form: &'a Sexp, head: &str) -> Option<&'a Sexp> {
    if form.head() == Some(head) {
        return Some(form);
    }
    form.items().iter().find_map(|item| find_form(item, head))
}

/// Read the `cl:comment` / `cl:ttl` / `cl:text` envelope every upstream CLIF file shares.
fn read_module(source: &str) -> Result<Module, Diag> {
    let forms = parse(source)?;
    let [outer] = forms.as_slice() else {
        return Err(error::source(format!(
            "expected one top-level form, found {}",
            forms.len()
        )));
    };
    let ttl = find_form(outer, "cl:ttl").ok_or_else(|| error::source("no cl:ttl module form"))?;
    let iri = match ttl.items().get(1) {
        Some(Sexp::Name(iri) | Sexp::Atom(iri)) => iri.clone(),
        _ => return Err(error::source("cl:ttl names no module")),
    };
    let text = find_form(outer, "cl:text").ok_or_else(|| error::source("no cl:text body"))?;
    let body = if find_form(text, "cl:ttl").is_some() {
        ttl.items()
    } else {
        text.items()
    };
    let (mut outdiscourse, mut sentences, mut other) = (Vec::new(), Vec::new(), 0);
    for item in body.iter().skip(1) {
        match item.head() {
            Some("cl:outdiscourse") => {
                outdiscourse.extend(item.items().iter().skip(1).filter_map(|name| match name {
                    Sexp::Atom(name) => Some(name.clone()),
                    _ => None,
                }))
            }
            Some("cl:comment") => sentences.push(item.clone()),
            Some("cl:text") => {}
            _ => other += 1,
        }
    }
    Ok(Module {
        iri,
        outdiscourse,
        sentences,
        other,
    })
}

const OPERATORS: [&str; 8] = ["forall", "exists", "and", "or", "not", "if", "iff", "="];

/// Every relation application in a formula, as `(name, arity)`. Quantifier binder lists are
/// variables, not applications.
fn applications(formula: &Sexp, out: &mut Vec<(String, usize)>) {
    let Sexp::List(items) = formula else {
        return;
    };
    let head = formula.head();
    if let Some(name) = head
        && !OPERATORS.contains(&name)
        && !name.starts_with("cl:")
    {
        out.push((name.to_owned(), items.len() - 1));
    }
    let binder = matches!(head, Some("forall" | "exists")).then_some(1);
    for (index, item) in items.iter().enumerate() {
        if Some(index) != binder {
            applications(item, out);
        }
    }
}

/// The upstream axiom identifiers in a sentence's comment, in order.
fn identifiers(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let Some(close) = after.find(']') else { break };
        let inside = &after[..close];
        if let Some((stem, number)) = inside.split_once('-')
            && !stem.is_empty()
            && stem
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            && !number.is_empty()
            && number.chars().all(|c| c.is_ascii_digit())
        {
            found.push(inside.to_owned());
        }
        rest = &after[close + 1..];
    }
    found
}

/// One sentence of a core module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Occurrence {
    pub module: String,
    /// The upstream axiom identifier.
    pub id: String,
    /// One-based position in the module.
    pub ordinal: usize,
    /// SHA-256 of the sentence's canonical form.
    pub sha256: String,
    /// Whether the sentence applies a ternary relation.
    pub ternary: bool,
}

/// One relation of the core signature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Relation {
    pub name: String,
    pub arity: usize,
    /// Core modules that declare the relation out of discourse.
    pub declared_in: Vec<String>,
    pub applications: usize,
}

/// Identity of a pinned input in the published inventory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct InputRecord {
    pub role: Role,
    pub key: String,
    pub file: String,
    pub sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub module_iri: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sentences: Option<usize>,
    /// SHA-256 over the module's `identifier:digest` lines, for a core module.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub occurrences_sha256: Option<String>,
    /// Ground forms of a model, which a theory module must not carry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub facts: Option<usize>,
}

/// The pinned upstream release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct SourceRecord {
    pub repository: String,
    pub commit: String,
    pub license: &'static str,
}

/// A revision the figures are recorded for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Revision {
    pub commit: &'static str,
    pub pinned: bool,
    pub figures: Figures,
}

/// The derived inventory and the result of its checks.
#[derive(Debug, Serialize)]
pub(crate) struct Inventory {
    schema: &'static str,
    source: SourceRecord,
    revisions: Vec<Revision>,
    inputs: Vec<InputRecord>,
    figures: Figures,
    occurrences: Vec<Occurrence>,
    relations: Vec<Relation>,
    #[serde(skip)]
    findings: Vec<Violation>,
}

impl Inventory {
    /// Every failed check; empty when the inventory is publishable.
    #[must_use]
    pub(crate) fn findings(&self) -> &[Violation] {
        &self.findings
    }

    /// The measured figures.
    #[must_use]
    pub(crate) fn figures(&self) -> Figures {
        self.figures
    }

    /// The core relation signature, sorted by name.
    #[must_use]
    pub(crate) fn relations(&self) -> &[Relation] {
        &self.relations
    }

    /// The deterministic published form.
    pub(crate) fn render(&self) -> Result<String, Diag> {
        let mut text = serde_json::to_string_pretty(self)
            .map_err(|e| error::source(format!("inventory serialization: {e}")))?;
        text.push('\n');
        Ok(text)
    }
}

/// Derive the inventory of `sources` against `pin`. Fails only when the source cannot be read at
/// all; every other defect is a finding, so a published inventory can never hide one.
pub(crate) fn derive(pin: &Pin, sources: &Sources) -> Result<Inventory, Diag> {
    let mut findings = Vec::new();
    let mut inputs = Vec::new();
    let (mut occurrences, mut seen) = (Vec::new(), BTreeSet::new());
    let mut applied: BTreeMap<String, (BTreeSet<usize>, usize)> = BTreeMap::new();
    let mut declared: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let (mut ternary_sentences, mut ternary_instance_of) = (0, 0);
    let mut owl_object_properties = 0;
    for spec in &pin.inputs {
        let bytes = sources
            .files
            .get(&spec.file)
            .ok_or_else(|| error::source(format!("{}: not supplied", spec.file)))?;
        let sha256 = sha256_hex(bytes);
        if sha256 != spec.sha256 {
            findings.push(Violation {
                kind: ViolationKind::Digest,
                detail: format!(
                    "{} ({:?}): digest {sha256} differs from the pinned {}",
                    spec.file, spec.role, spec.sha256
                ),
            });
        }
        let mut record = InputRecord {
            role: spec.role,
            key: spec.key.clone(),
            file: spec.file.clone(),
            sha256,
            module_iri: None,
            sentences: None,
            occurrences_sha256: None,
            facts: None,
        };
        let text = String::from_utf8_lossy(bytes);
        match spec.role {
            Role::OwlRendering => {
                owl_object_properties = text
                    .lines()
                    .filter(|line| line.starts_with("Declaration(ObjectProperty("))
                    .count();
            }
            Role::Scope => {}
            _ => match read_module(&text) {
                Err(why) => findings.push(Violation {
                    kind: ViolationKind::Unreadable,
                    detail: format!("{}: {why}", spec.file),
                }),
                Ok(module) => {
                    record.module_iri = Some(module.iri.clone());
                    record.sentences = Some(module.sentences.len());
                    if spec.role == Role::Model {
                        record.facts = Some(module.other);
                    }
                    if let Some((count, occurrence_pin)) = &spec.core {
                        let (summary, sentences) =
                            read_core(spec, &module, *count, occurrence_pin, &mut findings);
                        record.occurrences_sha256 = Some(summary);
                        for sentence in sentences {
                            if !seen.insert((sentence.module.clone(), sentence.id.clone())) {
                                findings.push(Violation {
                                    kind: ViolationKind::DuplicateOccurrence,
                                    detail: format!(
                                        "{}: identifier [{}] occurs more than once",
                                        sentence.module, sentence.id
                                    ),
                                });
                            }
                            ternary_sentences += usize::from(sentence.ternary);
                            occurrences.push(sentence);
                        }
                        for name in &module.outdiscourse {
                            declared
                                .entry(name.clone())
                                .or_default()
                                .insert(spec.key.clone());
                        }
                        for sentence in &module.sentences {
                            let mut found = Vec::new();
                            applications(sentence, &mut found);
                            let names: BTreeSet<&str> =
                                found.iter().map(|(name, _)| name.as_str()).collect();
                            for name in &names {
                                if !module.outdiscourse.iter().any(|d| d == name) {
                                    findings.push(Violation {
                                        kind: ViolationKind::Declaration,
                                        detail: format!(
                                            "{}: `{name}` is applied but not declared out of discourse",
                                            spec.key
                                        ),
                                    });
                                }
                            }
                            for (name, arity) in found {
                                if name == "instance-of" && arity == 3 {
                                    ternary_instance_of += 1;
                                }
                                let entry = applied.entry(name).or_default();
                                entry.0.insert(arity);
                                entry.1 += 1;
                            }
                        }
                        for name in &module.outdiscourse {
                            if !module.sentences.iter().any(|s| {
                                let mut found = Vec::new();
                                applications(s, &mut found);
                                found.iter().any(|(applied, _)| applied == name)
                            }) {
                                findings.push(Violation {
                                    kind: ViolationKind::Declaration,
                                    detail: format!(
                                        "{}: `{name}` is declared out of discourse and never applied",
                                        spec.key
                                    ),
                                });
                            }
                        }
                    }
                }
            },
        }
        inputs.push(record);
    }
    let relations = applied
        .iter()
        .map(|(name, (arities, count))| {
            if arities.len() > 1 {
                findings.push(Violation {
                    kind: ViolationKind::ArityConflict,
                    detail: format!("`{name}` is applied with arities {arities:?}"),
                });
            }
            Relation {
                name: name.clone(),
                arity: arities.iter().next().copied().unwrap_or(0),
                declared_in: declared
                    .get(name)
                    .map(|modules| modules.iter().cloned().collect())
                    .unwrap_or_default(),
                applications: *count,
            }
        })
        .collect();
    let figures = Figures {
        sentences: occurrences.len(),
        ternary_sentences,
        ternary_instance_of,
        owl_object_properties,
    };
    if figures != pin.baseline {
        findings.push(Violation {
            kind: ViolationKind::Figure,
            detail: format!(
                "measured {figures:?} differs from the baseline {:?}",
                pin.baseline
            ),
        });
    }
    Ok(Inventory {
        schema: SCHEMA,
        source: SourceRecord {
            repository: pin.repository.clone(),
            commit: pin.commit.clone(),
            license: LICENSE,
        },
        revisions: vec![
            Revision {
                commit: COMMIT,
                pinned: true,
                figures: BASELINE,
            },
            Revision {
                commit: DECEMBER_COMMIT,
                pinned: false,
                figures: DECEMBER,
            },
        ],
        inputs,
        figures,
        occurrences,
        relations,
        findings,
    })
}

/// Read the sentences of one core module and check it against its identity and pin.
fn read_core(
    spec: &InputSpec,
    module: &Module,
    count: usize,
    occurrence_pin: &str,
    findings: &mut Vec<Violation>,
) -> (String, Vec<Occurrence>) {
    let expected_iri = format!("{MODULE_IRI_BASE}{}.cl", spec.key);
    if module.iri != expected_iri {
        findings.push(Violation {
            kind: ViolationKind::ModuleIri,
            detail: format!(
                "{}: module identity {} where {expected_iri} is expected",
                spec.file, module.iri
            ),
        });
    }
    if module.other > 0 {
        findings.push(Violation {
            kind: ViolationKind::NonSentence,
            detail: format!(
                "{}: {} form(s) in the theory body are not sentences",
                spec.file, module.other
            ),
        });
    }
    let mut out = Vec::new();
    for (index, sentence) in module.sentences.iter().enumerate() {
        let comment = match sentence.items().get(1) {
            Some(Sexp::Text(text) | Sexp::Name(text)) => text.as_str(),
            _ => "",
        };
        let ids = identifiers(comment);
        let [id] = ids.as_slice() else {
            findings.push(Violation {
                kind: ViolationKind::Identifier,
                detail: format!(
                    "{}: sentence {} carries {} identifiers, expected exactly one",
                    spec.file,
                    index + 1,
                    ids.len()
                ),
            });
            continue;
        };
        let mut canonical = String::new();
        sentence.render(&mut canonical);
        let mut found = Vec::new();
        applications(sentence, &mut found);
        out.push(Occurrence {
            module: spec.key.clone(),
            id: id.clone(),
            ordinal: index + 1,
            sha256: sha256_hex(canonical.as_bytes()),
            ternary: found.iter().any(|(_, arity)| *arity == 3),
        });
    }
    if module.sentences.len() != count {
        findings.push(Violation {
            kind: ViolationKind::ModuleCount,
            detail: format!(
                "{}: {} sentences where the pin has {count}",
                spec.file,
                module.sentences.len()
            ),
        });
    }
    let mut list = String::new();
    for occurrence in &out {
        let _ = writeln!(list, "{}:{}", occurrence.id, occurrence.sha256);
    }
    let summary = sha256_hex(list.as_bytes());
    if summary != occurrence_pin {
        findings.push(Violation {
            kind: ViolationKind::ModuleOccurrences,
            detail: format!(
                "{}: occurrence list digest {summary} differs from the pinned {occurrence_pin}",
                spec.file
            ),
        });
    }
    (summary, out)
}

/// What `gmeow-dev bfo-inventory` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Derive and compare with the committed inventory; write nothing.
    Check,
    /// Derive and publish the committed inventory.
    Write,
    /// Fetch the pinned files at the pinned revision, verified against the pinned digests.
    Vendor,
}

/// `gmeow-dev bfo-inventory [--write | --vendor]`.
pub fn run(mode: Mode) -> i32 {
    let root = crate::dev_common::project_root();
    match execute(&root, mode) {
        Ok(summary) => {
            println!("{summary}");
            0
        }
        Err(diag) => crate::dev_common::fail(diag),
    }
}

fn execute(root: &Path, mode: Mode) -> Result<String, Diag> {
    let pin = Pin::bfo();
    let dir = root.join(SOURCE_DIR);
    if mode == Mode::Vendor {
        return vendor(&pin, &dir);
    }
    let inventory = derive(&pin, &Sources::read(&dir, &pin)?)?;
    if !inventory.findings().is_empty() {
        let lines: Vec<String> = inventory
            .findings()
            .iter()
            .map(ToString::to_string)
            .collect();
        return Err(error::source(format!(
            "BFO inventory check failed:\n{}",
            lines.join("\n")
        )));
    }
    let published = inventory.render()?;
    let path = root.join(INVENTORY_PATH);
    if mode == Mode::Write {
        std::fs::write(&path, &published)
            .map_err(|e| error::source(format!("{}: {e}", path.display())))?;
    } else {
        let committed = std::fs::read_to_string(&path)
            .map_err(|e| error::source(format!("{}: {e}", path.display())))?;
        if committed != published {
            return Err(error::source(format!(
                "{INVENTORY_PATH} is not the derivation of the pinned source; run \
                 `gmeow-dev bfo-inventory --write`"
            )));
        }
    }
    let figures = inventory.figures();
    Ok(format!(
        "{} sentences, {} with a ternary application, {} ternary instance-of, {} OWL object properties, {} relations",
        figures.sentences,
        figures.ternary_sentences,
        figures.ternary_instance_of,
        figures.owl_object_properties,
        inventory.relations().len()
    ))
}

/// Fetch every pinned file, refusing any whose digest differs from the pin before writing.
fn vendor(pin: &Pin, dir: &Path) -> Result<String, Diag> {
    let mut fetched = Vec::new();
    let mut seen = BTreeSet::new();
    for input in &pin.inputs {
        if !seen.insert(input.file.as_str()) {
            continue;
        }
        let url = pin.raw_url(&input.file);
        let mut body = ureq::get(&url)
            .config()
            .timeout_global(Some(std::time::Duration::from_secs(30)))
            .build()
            .call()
            .map_err(|e| error::refresh(format!("{url}: {e}")))?
            .into_body();
        let bytes = body
            .read_to_vec()
            .map_err(|e| error::refresh(format!("{url}: read body: {e}")))?;
        let actual = sha256_hex(&bytes);
        if actual != input.sha256 {
            return Err(error::refresh(format!(
                "{url}: digest {actual} differs from the pinned {}; nothing was written",
                input.sha256
            )));
        }
        fetched.push((input.file.as_str(), bytes));
    }
    for (relative, bytes) in &fetched {
        let path = dir.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| error::refresh(format!("{}: {e}", parent.display())))?;
        }
        std::fs::write(&path, bytes)
            .map_err(|e| error::refresh(format!("{}: {e}", path.display())))?;
    }
    Ok(format!("vendored {} pinned files", fetched.len()))
}

#[path = "dev_bfo_inventory.tests.rs"]
#[cfg(test)]
mod tests;
