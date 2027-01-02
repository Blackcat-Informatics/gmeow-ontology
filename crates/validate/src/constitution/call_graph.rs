// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Static call graph of the workspace, for binding a cited symbol to the make
//! target that runs it.
//!
//! The graph is read from comment- and string-stripped source text. A call
//! reaches only the definitions its written form can name:
//!
//! - `.name(…)` reaches methods (functions taking `self`);
//! - `Type::name(…)` reaches the associated functions of that type or trait;
//! - `module::name(…)` reaches the free functions of a module of that name;
//! - `name(…)` reaches a free function of the same file, or the one a `use`
//!   (named or glob) of that file brings into scope;
//! - `crate::`, `self::` and `super::` paths written directly before the name
//!   stay inside the caller's package.
//!
//! `use … as …` aliases, `pub use` re-exports and `#[path]` module names are
//! followed. A definition is visible from the caller's package and its
//! dependencies, and through a trait declared in one of those. Test-only code
//! (`#[test]`, `#[cfg(test)]`, test and bench files) is reachable only from a
//! test root, and only inside its own package.
//!
//! Receiver types are not inferred, so a method call reaches every visible method
//! of its name. Function values passed without a call, and calls through a generic
//! parameter, are not edges.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

use gmeow_toml_value::Value;
use regex::Regex;

use gmeow_errors::Finding;

use super::{cli_command_declarations, collect_rs_files, error, strip_rust_comments_and_strings};
use crate::crate_layering::{crate_name, dependency_tables};

static FN_RE: OnceLock<Regex> = OnceLock::new();
static SCOPE_RE: OnceLock<Regex> = OnceLock::new();
static CALL_RE: OnceLock<Regex> = OnceLock::new();
static TEST_ATTR_RE: OnceLock<Regex> = OnceLock::new();
static TEST_ITEM_RE: OnceLock<Regex> = OnceLock::new();
static MOD_DECL_RE: OnceLock<Regex> = OnceLock::new();
static PATH_ATTR_RE: OnceLock<Regex> = OnceLock::new();
static CFG_TEST_ATTR_RE: OnceLock<Regex> = OnceLock::new();
static SELF_PARAM_RE: OnceLock<Regex> = OnceLock::new();
static GENERICS_RE: OnceLock<Regex> = OnceLock::new();
static USE_RE: OnceLock<Regex> = OnceLock::new();
static DISPATCH_ARM_RE: OnceLock<Regex> = OnceLock::new();

/// Re-export chains longer than this are not followed.
const REEXPORT_DEPTH: usize = 4;

/// The CLI crates whose `Commands` dispatch names subcommand handlers.
const CLI_PACKAGES: &[&str] = &["gmeow-cli", "gmeow-dev-cli"];

fn regex(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("INVARIANT: the pattern is a literal"))
}

/// One call site, reduced to what its written form says about the callee.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Call {
    Method(String),
    Associated {
        owner: String,
        name: String,
    },
    Module {
        module: String,
        name: String,
    },
    Local(String),
    /// A bare name that a free function of the calling file may define.
    SameFile {
        file: usize,
        name: String,
    },
}

impl Call {
    fn name(&self) -> &str {
        match self {
            Self::Method(name)
            | Self::Local(name)
            | Self::SameFile { name, .. }
            | Self::Associated { name, .. }
            | Self::Module { name, .. } => name,
        }
    }
}

/// Where a `fn` is declared.
#[derive(Debug)]
enum Home {
    /// A free function; `modules` holds every module name on its path.
    Free { modules: BTreeSet<String> },
    /// An item of an `impl` or `trait` block.
    Member {
        owner: String,
        trait_name: Option<String>,
        takes_self: bool,
    },
}

#[derive(Debug)]
struct FnDef {
    name: String,
    package: String,
    file: usize,
    home: Home,
    /// A `#[test]`/`#[bench]` function.
    is_test: bool,
    /// Compiled only for tests.
    test_only: bool,
    calls: BTreeSet<Call>,
}

/// One `fn` of a file: keyword offset, name and body block.
type FnItem<'a> = (usize, regex::Match<'a>, Option<(usize, usize)>);

/// An `impl`, `trait` or inline `mod` block of one file.
struct Scope {
    keyword: &'static str,
    name: String,
    trait_name: Option<String>,
    open: usize,
    close: usize,
}

/// One source file of a package and what its module declarations say about it.
struct SourceFile {
    path: PathBuf,
    /// Path below the package directory.
    relative: PathBuf,
    raw: String,
    stripped: String,
    /// Module names a `#[path]` declaration gives the file.
    declared_modules: BTreeSet<String>,
    parent: Option<usize>,
    test_only: bool,
}

/// One leaf of a `use` tree.
struct UseLeaf {
    path: Vec<String>,
    /// The name the leaf binds; `*` for a glob.
    local: String,
    public: bool,
}

/// What a file's `use` declarations bring into scope.
#[derive(Default, Clone)]
struct Imports {
    /// Renamed name → original last segment.
    aliases: BTreeMap<String, String>,
    /// Bound name → full paths.
    named: BTreeMap<String, Vec<Vec<String>>>,
    /// Glob prefixes.
    globs: Vec<Vec<String>>,
}

/// Every `fn` of the workspace with its resolved call sites.
#[derive(Default)]
pub(super) struct CallGraph {
    fns: Vec<FnDef>,
    by_name: BTreeMap<String, Vec<usize>>,
    /// Package → itself and every package it depends on, transitively.
    closure: BTreeMap<String, BTreeSet<String>>,
    /// Trait name → packages declaring a trait of that name.
    traits: BTreeMap<String, BTreeSet<String>>,
    /// (CLI package, kebab subcommand) → the calls its dispatch arm makes.
    handlers: BTreeMap<(String, String), BTreeSet<Call>>,
    /// (module, name) → (declaring package, target) of each `pub use`.
    reexports: BTreeMap<(String, String), Vec<(String, Call)>>,
    /// Module → (declaring package, target module) of each `pub use …::*`;
    /// `None` targets the declaring package.
    glob_reexports: BTreeMap<String, Vec<(String, Option<String>)>>,
}

impl CallGraph {
    /// Index every package under `root/crates`, with a finding for each manifest,
    /// directory or source file that could not be read or parsed and whose
    /// functions the graph therefore lacks.
    pub(super) fn build(root: &Path) -> (Self, Vec<Finding>) {
        let mut graph = Self::default();
        let mut findings = Vec::new();
        let packages = workspace_packages(root, &mut findings);
        graph.closure = dependency_closures(&packages);
        let mut next_file = 0;
        for (package, (dir, _)) in &packages {
            let files = source_files(root, dir, &mut findings);
            let imports: Vec<Imports> = files
                .iter()
                .map(|file| imports(&use_leaves(&file.stripped)))
                .collect();
            for (at, file) in files.iter().enumerate() {
                let mut scope = imports[at].clone();
                // `use super::*` also brings in what the parent module imports.
                if let Some(parent) = file.parent
                    && scope.globs.iter().any(|glob| glob == &["super"])
                {
                    for (name, paths) in &imports[parent].named {
                        scope
                            .named
                            .entry(name.clone())
                            .or_insert_with(|| paths.clone());
                    }
                }
                graph.index_reexports(file, package);
                graph.index_file(file, next_file + at, package, &scope);
                if CLI_PACKAGES.contains(&package.as_str())
                    && file.relative == Path::new("src/lib.rs")
                {
                    graph.index_dispatch(file, next_file + at, package, &scope);
                }
            }
            next_file += files.len();
        }
        (graph, findings)
    }

    /// Whether any `fn` of this name is defined in the workspace.
    pub(super) fn defines(&self, name: &str) -> bool {
        self.by_name.contains_key(name)
    }

    /// Every `#[test]`/`#[bench]` function, with its package.
    pub(super) fn tests(&self) -> impl Iterator<Item = (usize, &str)> {
        self.fns
            .iter()
            .enumerate()
            .filter(|(_, def)| def.is_test)
            .map(|(id, def)| (id, def.package.as_str()))
    }

    /// The handler definitions `cli` dispatches `subcommand` to.
    pub(super) fn handler(&self, cli: &str, subcommand: &str) -> Vec<usize> {
        self.handlers
            .get(&(cli.to_string(), subcommand.to_string()))
            .into_iter()
            .flatten()
            .flat_map(|call| self.resolve(cli, call))
            .filter(|&id| !self.fns[id].test_only)
            .collect()
    }

    /// Names of every function reachable from `roots`, the roots included.
    /// `from_tests` says the roots are tests, which alone may call test-only code.
    pub(super) fn reachable_names(
        &self,
        roots: &BTreeSet<usize>,
        from_tests: bool,
    ) -> BTreeSet<String> {
        let mut names = BTreeSet::new();
        let mut seen = vec![false; self.fns.len()];
        let mut resolved: BTreeSet<(&str, &Call)> = BTreeSet::new();
        let mut stack: Vec<usize> = roots.iter().copied().collect();
        while let Some(id) = stack.pop() {
            if std::mem::replace(&mut seen[id], true) {
                continue;
            }
            let def = &self.fns[id];
            names.insert(def.name.clone());
            for call in &def.calls {
                if resolved.insert((def.package.as_str(), call)) {
                    stack.extend(self.resolve(&def.package, call).into_iter().filter(|&to| {
                        let to = &self.fns[to];
                        !to.test_only || (from_tests && to.package == def.package)
                    }));
                }
            }
        }
        names
    }

    fn depends(&self, from: &str, on: &str) -> bool {
        from == on || self.closure.get(from).is_some_and(|deps| deps.contains(on))
    }

    /// The definitions `call`, written in package `caller`, can name.
    fn resolve(&self, caller: &str, call: &Call) -> BTreeSet<usize> {
        let mut found = BTreeSet::new();
        self.resolve_into(caller, call, 0, &mut found);
        found
    }

    fn resolve_into(&self, caller: &str, call: &Call, depth: usize, found: &mut BTreeSet<usize>) {
        let visible = |def: &FnDef| {
            self.depends(caller, &def.package)
                || matches!(&def.home, Home::Member { trait_name: Some(name), .. }
                    if self.traits.get(name).is_some_and(
                        |declared| declared.iter().any(|package| self.depends(caller, package))))
        };
        let candidates = self.by_name.get(call.name()).into_iter().flatten().copied();
        found.extend(candidates.filter(|&id| {
            let def = &self.fns[id];
            match (call, &def.home) {
                (Call::Method(_), Home::Member { takes_self, .. }) => *takes_self && visible(def),
                (
                    Call::Associated { owner, .. },
                    Home::Member {
                        owner: of,
                        trait_name,
                        ..
                    },
                ) => (of == owner || trait_name.as_ref() == Some(owner)) && visible(def),
                (Call::Module { module, .. }, Home::Free { modules }) => {
                    // A crate-qualified path also names what that crate re-exports.
                    let package = module.replace('_', "-");
                    (self.closure.contains_key(&package) && self.depends(&package, &def.package))
                        || (modules.contains(module) && visible(def))
                }
                (Call::Local(_), Home::Free { .. }) => def.package == caller,
                (Call::SameFile { file, .. }, Home::Free { .. }) => def.file == *file,
                _ => false,
            }
        }));

        if depth >= REEXPORT_DEPTH {
            return;
        }
        let (module, name) = match call {
            Call::Module { module, name } => (module.clone(), name),
            Call::Local(name) => (caller.replace('-', "_"), name),
            _ => return,
        };
        for (package, target) in self
            .reexports
            .get(&(module.clone(), name.clone()))
            .into_iter()
            .flatten()
        {
            if self.depends(caller, package) {
                self.resolve_into(package, target, depth + 1, found);
            }
        }
        for (package, target) in self.glob_reexports.get(&module).into_iter().flatten() {
            if self.depends(caller, package) {
                let name = name.clone();
                let target = match target {
                    Some(module) => Call::Module {
                        module: module.clone(),
                        name,
                    },
                    None => Call::Local(name),
                };
                self.resolve_into(package, &target, depth + 1, found);
            }
        }
    }

    /// Record every `pub use` of `file` under the module names the file answers to.
    fn index_reexports(&mut self, file: &SourceFile, package: &str) {
        let mut modules = file_modules(file);
        if file.relative == Path::new("src/lib.rs") {
            modules.insert(package.replace('-', "_"));
        } else if let Some(stem) = file.relative.file_stem().and_then(|stem| stem.to_str()) {
            // A `mod.rs` file answers to its directory's name.
            if stem == "mod"
                && let Some(dir) = file.relative.parent().and_then(Path::file_name)
                && let Some(dir) = dir.to_str()
            {
                modules = BTreeSet::from([dir.to_string()]);
            } else if stem != "main" {
                modules = BTreeSet::from([stem.to_string()]);
                modules.extend(file.declared_modules.iter().cloned());
            }
        }
        for leaf in use_leaves(&file.stripped)
            .into_iter()
            .filter(|leaf| leaf.public)
        {
            for module in &modules {
                if leaf.local == "*" {
                    let Some(last) = leaf.path.last() else {
                        continue;
                    };
                    let target = (!matches!(last.as_str(), "crate" | "self" | "super"))
                        .then(|| last.clone());
                    self.glob_reexports
                        .entry(module.clone())
                        .or_default()
                        .push((package.to_string(), target));
                    continue;
                }
                if let Some(target) = path_call(&leaf.path) {
                    self.reexports
                        .entry((module.clone(), leaf.local.clone()))
                        .or_default()
                        .push((package.to_string(), target));
                }
            }
            // A renamed module or crate re-exports everything it holds under
            // the new name.
            if let Some(last) = leaf.path.last()
                && leaf.local != "*"
                && *last != leaf.local
                && last.starts_with(char::is_lowercase)
            {
                self.glob_reexports
                    .entry(leaf.local.clone())
                    .or_default()
                    .push((package.to_string(), Some(last.clone())));
            }
        }
    }

    fn index_file(&mut self, file: &SourceFile, id: usize, package: &str, imports: &Imports) {
        let fn_re = regex(&FN_RE, r"\bfn\s+([A-Za-z_][A-Za-z0-9_]*)");
        let test_re = regex(
            &TEST_ATTR_RE,
            r"#\s*\[\s*(?:[A-Za-z_][A-Za-z0-9_]*\s*::\s*)*(?:test|bench)\b",
        );
        let test_item_re = regex(
            &TEST_ITEM_RE,
            r"#\s*\[\s*cfg\s*\(\s*(?:all\s*\(\s*)?test\b[^\]]*\]\s*(?:#\s*\[[^\]]*\]\s*)*(?:pub(?:\s*\([^)]*\))?\s+)?(?:(?:const|async|unsafe|extern)\s+)*(?:mod|fn|impl|trait)\b",
        );
        let stripped = file.stripped.as_str();
        let bytes = stripped.as_bytes();
        let scopes = scopes(stripped);
        for scope in scopes.iter().filter(|scope| scope.keyword == "trait") {
            self.traits
                .entry(scope.name.clone())
                .or_default()
                .insert(package.to_string());
        }
        let test_blocks: Vec<(usize, usize)> = test_item_re
            .find_iter(stripped)
            .filter_map(|item| {
                let open = body_open(bytes, item.end())?;
                Some((item.start(), block_end(bytes, open)))
            })
            .collect();

        let file_modules = file_modules(file);

        let items: Vec<FnItem<'_>> = fn_re
            .captures_iter(stripped)
            .filter_map(|cap| {
                let start = cap.get(0)?.start();
                let name = cap.get(1)?;
                let body = body_open(bytes, name.end()).map(|open| (open, block_end(bytes, open)));
                Some((start, name, body))
            })
            .collect();

        for &(keyword, name, body) in &items {
            // The innermost enclosing `impl`/`trait` owns the item unless another
            // function body sits between them.
            let owner = scopes
                .iter()
                .filter(|s| s.keyword != "mod" && s.open < keyword && keyword < s.close)
                .max_by_key(|s| s.open);
            let nested_in = items
                .iter()
                .filter_map(|(_, _, body)| *body)
                .filter(|&(open, close)| open < keyword && keyword < close)
                .map(|(open, _)| open)
                .max();
            let owner = owner.filter(|s| nested_in.is_none_or(|open| open < s.open));
            let home = match owner {
                Some(scope) => {
                    let end = body.map_or(stripped.len(), |(open, _)| open);
                    let signature = erase_generics(stripped.get(name.end()..end).unwrap_or(""));
                    Home::Member {
                        owner: scope.name.clone(),
                        trait_name: scope.trait_name.clone(),
                        takes_self: regex(
                            &SELF_PARAM_RE,
                            r"^[^(]*\(\s*(?:&\s*(?:'\w+\s+)?)?(?:mut\s+)?self\b",
                        )
                        .is_match(&signature),
                    }
                }
                None => {
                    let mut modules = file_modules.clone();
                    modules.extend(
                        scopes
                            .iter()
                            .filter(|s| s.keyword == "mod" && s.open < keyword && keyword < s.close)
                            .map(|s| s.name.clone()),
                    );
                    Home::Free { modules }
                }
            };
            // Attributes bind to this fn iff they sit between the previous item
            // terminator (`;`/`{`/`}`) and the `fn` keyword.
            let head = stripped.get(..keyword).unwrap_or("");
            let attributes = head.rfind([';', '{', '}']).map_or(0, |at| at + 1);
            let is_test = test_re.is_match(head.get(attributes..).unwrap_or(""));
            let owner_name = match &home {
                Home::Member { owner, .. } => Some(owner.as_str()),
                Home::Free { .. } => None,
            };
            let calls = body
                .and_then(|(open, close)| stripped.get(open..close))
                .map(|body| calls(body, id, imports, owner_name))
                .unwrap_or_default();

            self.by_name
                .entry(name.as_str().to_string())
                .or_default()
                .push(self.fns.len());
            self.fns.push(FnDef {
                name: name.as_str().to_string(),
                package: package.to_string(),
                file: id,
                home,
                is_test,
                test_only: file.test_only
                    || is_test
                    || test_blocks
                        .iter()
                        .any(|&(open, close)| open < keyword && keyword < close),
                calls,
            });
        }
    }

    /// Record the handler of every declared CLI command with a dispatch arm.
    fn index_dispatch(&mut self, file: &SourceFile, id: usize, package: &str, imports: &Imports) {
        let arm_re = regex(
            &DISPATCH_ARM_RE,
            r"\b([A-Za-z_0-9]*Commands|DocsCmd)::([A-Za-z_][A-Za-z0-9_]*)(?:\s*\{[^}]*\}|\s*\([^)]*\))?\s*=>\s*(?:\{[\s\S]*?)?((?:[A-Za-z_][A-Za-z0-9_]*::)*[A-Za-z_][A-Za-z0-9_]*\s*\()",
        );
        let names: BTreeMap<_, _> = cli_command_declarations(&file.raw)
            .into_iter()
            .map(|(kind, variant, command)| ((kind, variant), command))
            .collect();
        for cap in arm_re.captures_iter(&file.stripped) {
            let Some(name) = names.get(&(&cap[1], &cap[2])) else {
                continue;
            };
            self.handlers
                .entry((package.to_string(), (*name).to_owned()))
                .or_insert_with(|| calls(&cap[3], id, imports, None));
        }
    }
}

/// The call a path of two or more segments makes.
fn path_call(path: &[String]) -> Option<Call> {
    let [.., parent, name] = path else {
        return None;
    };
    let name = name.clone();
    Some(match parent.as_str() {
        "crate" | "self" | "super" => Call::Local(name),
        owner if owner.starts_with(char::is_uppercase) => Call::Associated {
            owner: owner.to_string(),
            name,
        },
        module => Call::Module {
            module: module.to_string(),
            name,
        },
    })
}

/// The call sites written in `body` of file `file`, with `imports` and `Self`
/// resolved.
fn calls(body: &str, file: usize, imports: &Imports, owner: Option<&str>) -> BTreeSet<Call> {
    let call_re = regex(
        &CALL_RE,
        r"(?:(\.+)\s*|((?:\b[A-Za-z_][A-Za-z0-9_]*\s*::\s*(?:<[^<>()]*>\s*::\s*)?)+))?\b([A-Za-z_][A-Za-z0-9_]*)\s*(?:::\s*<[^()]*?>\s*)?\(",
    );
    let resolve = |word: &str| {
        imports
            .aliases
            .get(word)
            .map_or(word, String::as_str)
            .to_string()
    };
    let mut found = BTreeSet::new();
    for cap in call_re.captures_iter(body) {
        let name = cap[3].to_string();
        // Two or more dots are a range bound, not a method call.
        if cap.get(1).is_some_and(|dots| dots.as_str() == ".") {
            found.insert(Call::Method(name));
            continue;
        }
        let Some(path) = cap.get(2) else {
            // A bare name is in scope only through this file or a `use`.
            match imports.named.get(&name) {
                Some(paths) => found.extend(paths.iter().filter_map(|path| path_call(path))),
                None => found.extend(imports.globs.iter().filter_map(|glob| {
                    let mut path = glob.clone();
                    path.push(name.clone());
                    path_call(&path)
                })),
            }
            found.insert(Call::SameFile { file, name });
            continue;
        };
        let qualifier = erase_generics(path.as_str());
        let qualifier = qualifier
            .rsplit("::")
            .map(str::trim)
            .find(|segment| !segment.is_empty())
            .unwrap_or_default();
        found.insert(match resolve(qualifier).as_str() {
            "crate" | "self" | "super" => Call::Local(name),
            "Self" => Call::Associated {
                owner: owner.unwrap_or("Self").to_string(),
                name,
            },
            other if other.starts_with(char::is_uppercase) => Call::Associated {
                owner: other.to_string(),
                name,
            },
            other => Call::Module {
                module: other.to_string(),
                name,
            },
        });
    }
    found
}

/// Every leaf of every `use` declaration of a stripped source file.
fn use_leaves(stripped: &str) -> Vec<UseLeaf> {
    let use_re = regex(&USE_RE, r"(\bpub(?:\s*\([^)]*\))?\s+)?\buse\s+([^;<]+);");
    let mut leaves = Vec::new();
    for declaration in use_re.captures_iter(stripped) {
        let public = declaration.get(1).is_some();
        expand_use(&declaration[2], &[], public, &mut leaves);
    }
    leaves
}

fn expand_use(tree: &str, prefix: &[String], public: bool, leaves: &mut Vec<UseLeaf>) {
    let segments = |text: &str| {
        let mut path = prefix.to_vec();
        path.extend(
            text.split("::")
                .map(str::trim)
                .filter(|segment| !segment.is_empty())
                .map(str::to_string),
        );
        path
    };
    if let Some((head, group)) = tree.split_once('{') {
        let head = segments(head);
        let group = group.rsplit_once('}').map_or(group, |(inner, _)| inner);
        let (mut depth, mut from) = (0_i32, 0);
        for (at, byte) in group.bytes().enumerate() {
            match byte {
                b'{' => depth += 1,
                b'}' => depth -= 1,
                b',' if depth == 0 => {
                    expand_use(&group[from..at], &head, public, leaves);
                    from = at + 1;
                }
                _ => {}
            }
        }
        expand_use(&group[from..], &head, public, leaves);
        return;
    }
    let mut words = tree.split_whitespace();
    let written = words.next().unwrap_or_default();
    let alias = words.nth(1);
    let mut path = segments(written);
    if path.last().is_some_and(|last| last == "self") {
        path.pop();
    }
    let Some(last) = path.last() else {
        return;
    };
    let local = alias.unwrap_or(last).to_string();
    if local == "*" {
        path.pop();
    }
    leaves.push(UseLeaf {
        path,
        local,
        public,
    });
}

fn imports(leaves: &[UseLeaf]) -> Imports {
    let mut imports = Imports::default();
    for leaf in leaves {
        if leaf.local == "*" {
            imports.globs.push(leaf.path.clone());
            continue;
        }
        if let Some(last) = leaf.path.last()
            && *last != leaf.local
        {
            imports.aliases.insert(leaf.local.clone(), last.clone());
        }
        imports
            .named
            .entry(leaf.local.clone())
            .or_default()
            .push(leaf.path.clone());
    }
    imports
}

/// Every module name on a file's path, and those `#[path]` declarations give it.
fn file_modules(file: &SourceFile) -> BTreeSet<String> {
    let mut modules: BTreeSet<String> = file
        .relative
        .with_extension("")
        .components()
        .filter_map(|part| match part {
            Component::Normal(part) => part.to_str(),
            _ => None,
        })
        .filter(|part| !matches!(*part, "src" | "lib" | "main" | "mod"))
        .map(str::to_string)
        .collect();
    modules.extend(file.declared_modules.iter().cloned());
    modules
}

/// `path` with its `.` and `..` components applied.
fn normalize(path: &Path) -> PathBuf {
    let mut normal = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                normal.pop();
            }
            other => normal.push(other),
        }
    }
    normal
}

/// The finding for a `path` under `root` the graph could not index.
fn unindexed(root: &Path, path: &Path, reason: impl std::fmt::Display) -> Finding {
    let path = path.strip_prefix(root).unwrap_or(path);
    error(
        "unindexed-source",
        format!(
            "cannot index {}, so its functions are missing from the call graph: {reason}",
            path.display()
        ),
    )
}

/// The sources of the package at `dir`, with each file's parent module, declared
/// names and whether it is compiled only for tests.
fn source_files(root: &Path, dir: &Path, findings: &mut Vec<Finding>) -> Vec<SourceFile> {
    let mod_re = regex(
        &MOD_DECL_RE,
        r"(?m)^[ \t]*((?:(?:#\[[^\n]*\]|//[^\n]*)\s+)*)(?:pub(?:\s*\([^)]*\))?\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;",
    );
    let path_re = regex(&PATH_ATTR_RE, r#"#\[path\s*=\s*"([^"]+)"\]"#);
    let cfg_re = regex(
        &CFG_TEST_ATTR_RE,
        r"(?m)^[ \t]*#!?\[cfg\(\s*(?:all\(\s*)?test\b",
    );

    let mut paths = Vec::new();
    let mut failed = Vec::new();
    collect_rs_files(dir, &mut paths, &mut failed);
    findings.extend(failed.iter().map(|(path, e)| unindexed(root, path, e)));
    paths.sort();
    let mut files: Vec<SourceFile> = paths
        .into_iter()
        .filter_map(|path| {
            let raw = match fs::read_to_string(&path) {
                Ok(raw) => raw,
                Err(e) => {
                    findings.push(unindexed(root, &path, e));
                    return None;
                }
            };
            let relative = path.strip_prefix(dir).unwrap_or(&path).to_path_buf();
            let test_path = relative.components().any(|part| {
                matches!(part, Component::Normal(part) if part == "tests" || part == "benches")
            }) || relative
                .file_stem()
                .and_then(|stem| stem.to_str())
                .is_some_and(|stem| stem == "tests" || stem.ends_with(".tests"));
            Some(SourceFile {
                stripped: strip_rust_comments_and_strings(&raw),
                declared_modules: BTreeSet::new(),
                parent: None,
                test_only: test_path || raw.lines().any(|line| line.starts_with("#![cfg(test)")),
                path,
                relative,
                raw,
            })
        })
        .collect();

    let index: BTreeMap<PathBuf, usize> = files
        .iter()
        .enumerate()
        .map(|(at, file)| (file.path.clone(), at))
        .collect();
    // (parent, child, declared name under `#[path]`, declared under `cfg(test)`)
    let mut declarations = Vec::new();
    for (at, file) in files.iter().enumerate() {
        let Some(parent_dir) = file.path.parent() else {
            continue;
        };
        let module_dir = match file.path.file_stem().and_then(|stem| stem.to_str()) {
            Some("lib" | "main" | "mod") | None => parent_dir.to_path_buf(),
            Some(stem) => parent_dir.join(stem),
        };
        for cap in mod_re.captures_iter(&file.raw) {
            let (attributes, name) = (&cap[1], &cap[2]);
            let written = path_re.captures(attributes);
            let child = match &written {
                Some(path) => index.get(&normalize(&parent_dir.join(&path[1]))),
                None => index
                    .get(&module_dir.join(format!("{name}.rs")))
                    .or_else(|| index.get(&module_dir.join(name).join("mod.rs"))),
            };
            if let Some(&child) = child {
                let declared = written.map(|_| name.to_string());
                declarations.push((at, child, declared, cfg_re.is_match(attributes)));
            }
        }
    }
    for (parent, child, declared, cfg_test) in &declarations {
        files[*child].parent = Some(*parent);
        files[*child].declared_modules.extend(declared.clone());
        files[*child].test_only |= *cfg_test;
    }
    // A module declared inside test-only code is test-only too.
    loop {
        let inherited: Vec<usize> = declarations
            .iter()
            .filter(|(parent, child, ..)| files[*parent].test_only && !files[*child].test_only)
            .map(|(_, child, ..)| *child)
            .collect();
        if inherited.is_empty() {
            return files;
        }
        for child in inherited {
            files[child].test_only = true;
        }
    }
}

/// Every `impl`, `trait` and inline `mod` block of a stripped source file.
fn scopes(stripped: &str) -> Vec<Scope> {
    let scope_re = regex(&SCOPE_RE, r"\b(impl|trait|mod)\b");
    let bytes = stripped.as_bytes();
    let mut found = Vec::new();
    for keyword in scope_re.find_iter(stripped) {
        // `impl` also writes argument and return types; a block starts an item.
        if keyword.as_str() == "impl" {
            let before = stripped.get(..keyword.start()).unwrap_or("").trim_end();
            if !(before.is_empty()
                || before.ends_with(['{', '}', ';', ']'])
                || before.ends_with("unsafe"))
            {
                continue;
            }
        }
        let Some(open) = body_open(bytes, keyword.end()) else {
            continue;
        };
        let header = erase_generics(stripped.get(keyword.end()..open).unwrap_or(""));
        let header = header.split(" where").next().unwrap_or("");
        let header = header.split("\nwhere").next().unwrap_or("");
        let (name, trait_name, kind) = match keyword.as_str() {
            "impl" => match header.split_once(" for ") {
                Some((implemented, of)) => (last_word(of), Some(last_word(implemented)), "impl"),
                None => (last_word(header), None, "impl"),
            },
            "trait" => {
                let name = first_word(header);
                (name.clone(), Some(name), "trait")
            }
            _ => (first_word(header), None, "mod"),
        };
        found.push(Scope {
            keyword: kind,
            name,
            trait_name,
            open,
            close: block_end(bytes, open),
        });
    }
    found
}

/// `text` without its `<…>` generic lists.
fn erase_generics(text: &str) -> String {
    let generics_re = regex(&GENERICS_RE, r"<[^<>]*>");
    // A return arrow's `>` does not close a list.
    let mut current = text.replace("->", "  ");
    loop {
        let next = generics_re.replace_all(&current, "").into_owned();
        if next == current {
            return current;
        }
        current = next;
    }
}

fn words(text: &str) -> impl DoubleEndedIterator<Item = &str> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|word| !word.is_empty())
}

fn first_word(text: &str) -> String {
    words(text).next().unwrap_or_default().to_string()
}

fn last_word(text: &str) -> String {
    words(text).next_back().unwrap_or_default().to_string()
}

/// The `{` opening the body of the item whose header starts at `from`, or `None`
/// for a bodiless declaration.
fn body_open(bytes: &[u8], from: usize) -> Option<usize> {
    let mut depth: i32 = 0;
    for (at, byte) in bytes.iter().enumerate().skip(from) {
        match byte {
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth -= 1,
            b'{' if depth <= 0 => return Some(at),
            b';' if depth <= 0 => return None,
            _ => {}
        }
    }
    None
}

/// The `}` closing the block opened at `open`, or the end of the text.
fn block_end(bytes: &[u8], open: usize) -> usize {
    let mut depth: i32 = 0;
    for (at, byte) in bytes.iter().enumerate().skip(open) {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return at;
                }
            }
            _ => {}
        }
    }
    bytes.len()
}

/// Every workspace package under `crates/*`: name → (directory, manifest). A
/// directory without a manifest is no package.
fn workspace_packages(
    root: &Path,
    findings: &mut Vec<Finding>,
) -> BTreeMap<String, (PathBuf, Value)> {
    let mut packages = BTreeMap::new();
    let crates = root.join("crates");
    let entries = match fs::read_dir(&crates) {
        Ok(entries) => entries,
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                findings.push(unindexed(root, &crates, e));
            }
            return packages;
        }
    };
    for entry in entries {
        let dir = match entry {
            Ok(entry) => entry.path(),
            Err(e) => {
                findings.push(unindexed(root, &crates, e));
                continue;
            }
        };
        if !dir.is_dir() {
            continue;
        }
        let path = dir.join("Cargo.toml");
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    findings.push(unindexed(root, &path, e));
                }
                continue;
            }
        };
        let manifest = match text.parse::<Value>() {
            Ok(manifest) => manifest,
            Err(e) => {
                findings.push(unindexed(root, &path, e));
                continue;
            }
        };
        let Some(name) = crate_name(&manifest).map(str::to_string) else {
            findings.push(unindexed(root, &path, "it declares no package name"));
            continue;
        };
        packages.insert(name, (dir, manifest));
    }
    packages
}

/// Transitive workspace dependencies of every package, dev and build included.
fn dependency_closures(
    packages: &BTreeMap<String, (PathBuf, Value)>,
) -> BTreeMap<String, BTreeSet<String>> {
    let direct: BTreeMap<&str, Vec<&str>> = packages
        .iter()
        .map(|(name, (_, manifest))| {
            let deps = dependency_tables(manifest)
                .into_iter()
                .flat_map(|table| table.iter())
                .map(|(key, spec)| {
                    spec.as_table()
                        .and_then(|spec| spec.get("package"))
                        .and_then(Value::as_str)
                        .unwrap_or(key.as_str())
                })
                .filter(|dep| packages.contains_key(*dep))
                .collect();
            (name.as_str(), deps)
        })
        .collect();
    packages
        .keys()
        .map(|name| {
            let mut reached = BTreeSet::new();
            let mut stack = vec![name.as_str()];
            while let Some(package) = stack.pop() {
                if reached.insert(package.to_string()) {
                    stack.extend(direct.get(package).into_iter().flatten().copied());
                }
            }
            (name.clone(), reached)
        })
        .collect()
}
