// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Typed field declarations for the consumer and developer command trees.

use std::ffi::{OsStr, OsString};
use std::io::{self, Write as _};
use std::path::PathBuf;

pub use thin_rust_args::{
    Arg, ArgError, Group, Kind, Matches, Meta, Node, Outcome, Parsed, Spec, Subcommands,
    ValueChoice, Variant,
};

/// The CLI declaration and decoder for a command field.
pub trait Argument: Sized {
    /// Declare a field using its Rust identifier, spelling and help.
    fn declare(id: &'static str, long: Option<&'static str>, help: &'static str) -> Arg;

    /// Read the field from its parsed command.
    ///
    /// # Errors
    /// Returns an error if the declaration and field type disagree.
    fn read(matches: &Matches, id: &str) -> Result<Self, ArgError>;
}

/// A single value carried by an option or positional argument.
pub trait Scalar: Sized {
    /// Set encoding and value validation on the declaration.
    fn configure(arg: Arg) -> Arg;
    /// Read one optional value.
    ///
    /// # Errors
    /// Returns an error if the parsed value does not fit this type.
    fn read_one(matches: &Matches, id: &str) -> Result<Option<Self>, ArgError>;
    /// Read every value of a repeated argument.
    ///
    /// # Errors
    /// Returns an error if a parsed value does not fit this type.
    fn read_many(matches: &Matches, id: &str) -> Result<Vec<Self>, ArgError>;
}

fn value_arg<T: Scalar>(
    id: &'static str,
    long: Option<&'static str>,
    help: &'static str,
    repeats: bool,
) -> Arg {
    let kind = match (long, repeats) {
        (None, _) => Kind::Positional,
        (Some(_), true) => Kind::Multiple,
        (Some(_), false) => Kind::Value,
    };
    let mut arg = Arg::new(id, kind, long.unwrap_or(id), help);
    if let Some(long) = long {
        arg = arg.long(long);
    } else if repeats {
        arg = arg.many();
    }
    T::configure(arg)
}

impl Argument for bool {
    fn declare(id: &'static str, long: Option<&'static str>, help: &'static str) -> Arg {
        Arg::new(id, Kind::Switch, "", help).long(long.unwrap_or(id))
    }

    fn read(matches: &Matches, id: &str) -> Result<Self, ArgError> {
        Ok(matches.flag(id))
    }
}

impl<T: Scalar> Argument for T {
    fn declare(id: &'static str, long: Option<&'static str>, help: &'static str) -> Arg {
        value_arg::<T>(id, long, help, false).required()
    }

    fn read(matches: &Matches, id: &str) -> Result<Self, ArgError> {
        T::read_one(matches, id)?.ok_or_else(|| ArgError(format!("missing {id}")))
    }
}

impl<T: Scalar> Argument for Option<T> {
    fn declare(id: &'static str, long: Option<&'static str>, help: &'static str) -> Arg {
        value_arg::<T>(id, long, help, false)
    }

    fn read(matches: &Matches, id: &str) -> Result<Self, ArgError> {
        T::read_one(matches, id)
    }
}

impl<T: Scalar> Argument for Vec<T> {
    fn declare(id: &'static str, long: Option<&'static str>, help: &'static str) -> Arg {
        value_arg::<T>(id, long, help, true)
    }

    fn read(matches: &Matches, id: &str) -> Result<Self, ArgError> {
        T::read_many(matches, id)
    }
}

impl Scalar for String {
    fn configure(arg: Arg) -> Arg {
        arg
    }

    fn read_one(matches: &Matches, id: &str) -> Result<Option<Self>, ArgError> {
        matches.opt_string(id)
    }

    fn read_many(matches: &Matches, id: &str) -> Result<Vec<Self>, ArgError> {
        matches.strings(id)
    }
}

impl Scalar for PathBuf {
    fn configure(arg: Arg) -> Arg {
        arg.binary()
    }

    fn read_one(matches: &Matches, id: &str) -> Result<Option<Self>, ArgError> {
        Ok(matches.opt_path(id))
    }

    fn read_many(matches: &Matches, id: &str) -> Result<Vec<Self>, ArgError> {
        Ok(matches.paths(id))
    }
}

macro_rules! numeric {
    ($($ty:ty),+) => {$(
        impl Scalar for $ty {
            fn configure(arg: Arg) -> Arg {
                arg.checked(|raw| thin_rust_args::parse_number::<Self>(raw).map(drop))
            }

            fn read_one(matches: &Matches, id: &str) -> Result<Option<Self>, ArgError> {
                matches.parsed(id, thin_rust_args::parse_number::<Self>)
            }

            fn read_many(matches: &Matches, id: &str) -> Result<Vec<Self>, ArgError> {
                matches.parsed_vec(id, thin_rust_args::parse_number::<Self>)
            }
        }
    )+};
}

numeric!(u32, u64, usize, f64, std::num::NonZeroUsize);

/// Write help and version to stdout, and usage refusals to stderr.
///
/// # Errors
/// Returns an I/O error if the corresponding stream cannot be written.
pub fn write_outcome(outcome: &Outcome) -> io::Result<()> {
    match outcome {
        Outcome::Help(text) | Outcome::Version(text) => {
            io::stdout().lock().write_all(text.as_bytes())
        }
        Outcome::HelpRequired(text) => io::stderr().lock().write_all(text.as_bytes()),
        Outcome::Usage(error) => writeln!(io::stderr().lock(), "{error}"),
    }
}

/// Declare a choice enum and its canonical command-line spellings.
#[macro_export]
macro_rules! cli_choices {
    (
        $(#[$attr:meta])* $vis:vis enum $name:ident {
            $($(#[doc = $doc:literal])* $(#[default $($marker:tt)*])? $variant:ident = $spelling:literal,)*
        }
    ) => {
        $(#[$attr])* $vis enum $name {
            $($(#[doc = $doc])* $(#[default $($marker)*])? $variant,)*
        }

        impl $crate::arguments::ValueChoice for $name {
            const NAMES: &'static [&'static str] = &[$($spelling),*];
            const DOCS: &'static [&'static str] = &[$(concat!($($doc, "\n",)*).trim_ascii()),*];

            fn from_choice(raw: &str) -> Option<Self> {
                match raw {
                    $($spelling => Some(Self::$variant),)*
                    _ => None,
                }
            }
        }

        impl $crate::arguments::Scalar for $name {
            fn configure(arg: $crate::arguments::Arg) -> $crate::arguments::Arg {
                arg.choice::<Self>()
            }

            fn read_one(matches: &$crate::arguments::Matches, id: &str)
                -> Result<Option<Self>, $crate::arguments::ArgError>
            {
                matches.choice(id)
            }

            fn read_many(matches: &$crate::arguments::Matches, id: &str)
                -> Result<Vec<Self>, $crate::arguments::ArgError>
            {
                matches.parsed_vec(id, |raw| {
                    <Self as $crate::arguments::ValueChoice>::from_choice(raw)
                        .ok_or_else(|| format!("unknown choice {raw}"))
                })
            }
        }
    };
}

/// Declare command fields alongside the options that configure their parser.
#[macro_export]
macro_rules! cli_fields {
    (
        $(#[$attr:meta])* $vis:vis struct $name:ident {
            $($(#[doc = $doc:literal])* $fv:vis $field:ident: $ty:ty => $arg:tt,)*
        }
        $(@subcommand $cv:vis $command:ident: $sub:ty;)?
        $(groups $groups:expr;)?
    ) => {
        $(#[$attr])* $vis struct $name {
            $($(#[doc = $doc])* $fv $field: $ty,)*
            $($cv $command: $sub,)?
        }

        impl $crate::arguments::Node for $name {
            fn args() -> Vec<$crate::arguments::Arg> {
                vec![$($crate::cli_fields!(@arg $field: $ty, [$($doc),*], $arg)),*]
            }

            $(fn groups() -> Vec<$crate::arguments::Group> { $groups })?

            $(fn subcommands() -> Option<Vec<$crate::arguments::Variant>> {
                Some(<$sub as $crate::arguments::Subcommands>::variants())
            })?

            fn build(parsed: &$crate::arguments::Parsed) -> Result<Self, $crate::arguments::ArgError> {
                let _ = parsed;
                Ok(Self {
                    $($field: <$ty as $crate::arguments::Argument>::read(&parsed.matches, stringify!($field))?,)*
                    $($command: <$sub as $crate::arguments::Subcommands>::build(parsed.subcommand()?)?,)?
                })
            }
        }
    };

    (@long) => { None };
    (@long $long:literal) => { Some($long) };
    (@arg $field:ident: $ty:ty, [$($doc:literal),*], [$($long:literal)? $(@ $placeholder:literal)?; $($method:ident($($arg:expr),*)),*]) => {{
        let arg = <$ty as $crate::arguments::Argument>::declare(
            stringify!($field),
            $crate::cli_fields!(@long $($long)?),
            concat!($($doc, "\n",)*).trim_ascii(),
        )$(.$method($($arg),*))*;
        let mut arg = arg;
        arg.required &= arg.default.is_none();
        $(arg.value_name = $placeholder;)?
        arg
    }};
}

/// Declare command variants, their help and their argument fields together.
#[macro_export]
macro_rules! cli_commands {
    (
        $(#[$attr:meta])* $vis:vis enum $name:ident {
            $(
                $(#[doc = $doc:literal])* $variant:ident = $spelling:literal
                $(($payload:ty))?
                $({
                    $($(#[doc = $fd:literal])* $field:ident: $ty:ty => $arg:tt,)*
                    $(@flatten $flat:ident: $flat_ty:ty;)?
                    $(@subcommand $command:ident: $sub:ty;)?
                })?,
            )*
        }
        $(@flatten { $($branch:ident($branch_ty:ty),)* })?
    ) => {
        $(#[$attr])* $vis enum $name {
            $($(#[doc = $doc])* $variant $(($payload))? $({
                $($(#[doc = $fd])* $field: $ty,)*
                $($flat: $flat_ty,)?
                $($command: $sub,)?
            })?,)*
            $($($branch($branch_ty),)*)?
        }

        impl $crate::arguments::Subcommands for $name {
            fn variants() -> Vec<$crate::arguments::Variant> {
                let variants = vec![$({
                    let details = concat!($($doc, "\n",)*).trim_ascii();
                    $crate::arguments::Variant {
                        name: $spelling,
                        summary: details.lines().next().unwrap_or_default().trim(),
                        details,
                        spec: $crate::cli_commands!(@spec
                            $(($payload))?
                            $({
                                $($crate::cli_fields!(@arg $field: $ty, [$($fd),*], $arg),)*
                                $(@flatten $flat_ty;)?
                                $(@subcommand $sub;)?
                            })?
                        ),
                    }
                }),*];
                $(let mut variants = variants;
                  $(variants.extend(<$branch_ty as $crate::arguments::Subcommands>::variants());)*
                )?
                variants
            }

            fn build(parsed: &$crate::arguments::Parsed) -> Result<Self, $crate::arguments::ArgError> {
                match parsed.name {
                    $($spelling => Ok(Self::$variant
                        $( (<$payload as $crate::arguments::Node>::build(parsed)?) )?
                        $({
                            $($field: <$ty as $crate::arguments::Argument>::read(&parsed.matches, stringify!($field))?,)*
                            $($flat: <$flat_ty as $crate::arguments::Node>::build(parsed)?,)?
                            $($command: <$sub as $crate::arguments::Subcommands>::build(parsed.subcommand()?)?,)?
                        })?
                    ),)*
                    _ => {
                        $($(
                            if <$branch_ty as $crate::arguments::Subcommands>::variants()
                                .iter().any(|variant| variant.name == parsed.name)
                            {
                                return <$branch_ty as $crate::arguments::Subcommands>::build(parsed).map(Self::$branch);
                            }
                        )*)?
                        Err($crate::arguments::ArgError(format!("unknown command {}", parsed.name)))
                    }
                }
            }
        }
    };
    (@spec) => { $crate::arguments::Spec::default() };
    (@spec ($payload:ty)) => { <$payload as $crate::arguments::Node>::spec() };
    (@spec { $($arg:expr,)* $(@flatten $flat:ty;)? $(@subcommand $sub:ty;)? }) => {{
        let spec = $crate::arguments::Spec {
            args: vec![$($arg),*],
            ..$crate::arguments::Spec::default()
        };
        $(let mut spec = spec;
          spec.args.extend(<$flat as $crate::arguments::Node>::args());
          spec.groups.extend(<$flat as $crate::arguments::Node>::groups());
        )?
        $(let mut spec = spec;
          spec.subcommands = Some(<$sub as $crate::arguments::Subcommands>::variants());
        )?
        spec
    }};
}

/// Parse a CLI command, including attached short-option values and trailing command argv.
///
/// Names in the hidden list are omitted from command listings. A trailing command
/// receives the remaining tokens as positional input once its options end.
///
/// # Errors
/// Returns the parser outcome for help, version and invalid input.
pub fn parse<T: Node>(
    argv: Vec<OsString>,
    meta: &Meta,
    trailing: &[&str],
    hidden: &[&str],
) -> Result<T, Outcome> {
    let spec = T::spec();
    let argv = normalize_argv(argv, &spec, trailing);
    thin_rust_args::parse(&argv, meta).map_err(|mut outcome| {
        if !hidden.is_empty()
            && let Outcome::Help(text) | Outcome::HelpRequired(text) = &mut outcome
        {
            *text = text
                .split_inclusive('\n')
                .filter(|line| {
                    let name = line
                        .strip_prefix("  ")
                        .and_then(|line| line.split_whitespace().next());
                    !name.is_some_and(|name| hidden.contains(&name))
                })
                .collect();
        }
        outcome
    })
}

fn normalize_argv(argv: Vec<OsString>, root: &Spec, trailing: &[&str]) -> Vec<OsString> {
    let mut output = Vec::with_capacity(argv.len());
    let mut tokens = argv.into_iter();
    let mut spec = root;
    let mut takes_trailing = false;
    while let Some(token) = tokens.next() {
        if matches!(
            token.to_str(),
            Some("--" | "--help" | "-h" | "--version" | "-V")
        ) {
            output.push(token);
            output.extend(tokens);
            break;
        }

        let raw = token.to_str();
        let mut following_value = false;
        let mut known = false;
        let options = || {
            spec.args
                .iter()
                .chain(root.args.iter().filter(|arg| arg.global))
        };
        if let Some(long) = token.as_encoded_bytes().strip_prefix(b"--") {
            let (name, inline) = long
                .split_once(|byte| *byte == b'=')
                .map_or((long, false), |(name, _)| (name, true));
            if let Ok(name) = std::str::from_utf8(name)
                && let Some(arg) = options().find(|arg| arg.long == Some(name))
            {
                known = true;
                following_value = !inline && matches!(arg.kind, Kind::Value | Kind::Multiple);
            }
        } else if let Some((expanded, takes_value)) = expand_short(&token, |letter| {
            options().find(|arg| arg.short == Some(letter))
        }) {
            output.extend(expanded);
            if takes_value && let Some(value) = tokens.next() {
                output.push(value);
            }
            continue;
        } else if let Some(command) = spec
            .subcommands
            .as_ref()
            .and_then(|commands| commands.iter().find(|command| Some(command.name) == raw))
        {
            known = true;
            takes_trailing = trailing.contains(&command.name);
            spec = &command.spec;
        }
        if takes_trailing && !known {
            output.push("--".into());
            output.push(token);
            output.extend(tokens);
            break;
        }
        output.push(token);
        if following_value && let Some(value) = tokens.next() {
            output.push(value);
        }
    }
    output
}

fn expand_short<'a>(
    token: &OsStr,
    find: impl Fn(char) -> Option<&'a Arg>,
) -> Option<(Vec<OsString>, bool)> {
    let cluster = token.as_encoded_bytes().strip_prefix(b"-")?;
    if cluster.is_empty() {
        return None;
    }
    let mut expanded = Vec::new();
    for (index, &byte) in cluster.iter().enumerate() {
        let letter = char::from(byte);
        if matches!(letter, 'h' | 'V') {
            expanded.push(format!("-{letter}").into());
            return Some((expanded, false));
        }
        let arg = find(letter)?;
        if arg.kind == Kind::Switch {
            expanded.push(format!("-{letter}").into());
            continue;
        }
        let long = arg.long?;
        let mut option = OsString::from(format!("--{long}"));
        let remainder = &cluster[index + 1..];
        if remainder.is_empty() {
            expanded.push(option);
            return Some((expanded, matches!(arg.kind, Kind::Value | Kind::Multiple)));
        }
        // The leading dash and every option prefix are ASCII, so the offset
        // is also a native string boundary on Unix and Windows.
        let start = index + 2 + usize::from(remainder.starts_with(b"="));
        option.push("=");
        option.push(native_suffix(token, start)?);
        expanded.push(option);
        return Some((expanded, false));
    }
    Some((expanded, false))
}

fn native_suffix(token: &OsStr, start: usize) -> Option<OsString> {
    if let Some(text) = token.to_str() {
        return text.get(start..).map(OsString::from);
    }
    #[cfg(unix)]
    let suffix = {
        use std::os::unix::ffi::OsStrExt as _;
        token
            .as_bytes()
            .get(start..)
            .map(OsStr::from_bytes)
            .map(OsStr::to_owned)
    };
    #[cfg(windows)]
    let suffix = {
        use std::os::windows::ffi::{OsStrExt as _, OsStringExt as _};
        Some(OsString::from_wide(
            &token.encode_wide().skip(start).collect::<Vec<_>>(),
        ))
    };
    #[cfg(not(any(unix, windows)))]
    let suffix = None;
    suffix
}
