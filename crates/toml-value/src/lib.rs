// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! An owned TOML value tree built from the PurRDF TOML parser.
//!
//! PurRDF owns TOML grammar and its typed source model. This crate only
//! materializes that model as a tree that callers can query and edit: tables
//! are keyed and sorted by key, arrays keep authored order, and every scalar
//! keeps its decoded type. Datetimes keep their normalized spelling.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use purrdf_toml::{Float, Kind, Profile, Scalar, SourceDocument, TomlError};

/// Absolute identity under which every parsed text is analyzed.
const SOURCE_ID: &str = "https://blackcatinformatics.ca/gmeow/toml-value";

/// A table: string keys in sorted order.
pub type Table = BTreeMap<String, Value>;

/// One TOML value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// Decoded Unicode text.
    String(String),
    /// Signed 64-bit integer.
    Integer(i64),
    /// Floating-point value; infinity and NaN are representable.
    Float(f64),
    /// Boolean.
    Boolean(bool),
    /// Offset or local date, time or date-time in its normalized spelling.
    Datetime(String),
    /// Ordered array, including an array of tables.
    Array(Vec<Value>),
    /// Table.
    Table(Table),
}

/// A refused TOML text, carrying the parser's own diagnostic.
#[derive(Debug)]
pub struct Error(TomlError);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

impl From<TomlError> for Error {
    fn from(error: TomlError) -> Self {
        Self(error)
    }
}

impl Value {
    /// Parse a TOML document into its root table.
    ///
    /// # Errors
    ///
    /// Returns the parser's diagnostic for invalid UTF-8, grammar or table
    /// conflicts, or an exhausted resource bound of the standard profile.
    pub fn parse(text: &str) -> Result<Self, Error> {
        let profile = Profile::standard()?;
        let document = purrdf_toml::analyze(
            SourceDocument {
                id: SOURCE_ID,
                bytes: text.as_bytes(),
            },
            &profile,
        )?;
        Ok(node_value(document.nodes(), 0))
    }

    /// The value stored under `key`, when this is a table that has it.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Self> {
        self.as_table().and_then(|table| table.get(key))
    }

    /// Mutable access to the value stored under `key`.
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Self> {
        self.as_table_mut().and_then(|table| table.get_mut(key))
    }

    /// The text, when this is a string.
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(text) => Some(text),
            _ => None,
        }
    }

    /// Whether this is a string.
    #[must_use]
    pub const fn is_str(&self) -> bool {
        matches!(self, Self::String(_))
    }

    /// Whether this is a table.
    #[must_use]
    pub const fn is_table(&self) -> bool {
        matches!(self, Self::Table(_))
    }

    /// The integer, when this is one.
    #[must_use]
    pub fn as_integer(&self) -> Option<i64> {
        match self {
            Self::Integer(value) => Some(*value),
            _ => None,
        }
    }

    /// The boolean, when this is one.
    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Boolean(value) => Some(*value),
            _ => None,
        }
    }

    /// The elements, when this is an array.
    #[must_use]
    pub fn as_array(&self) -> Option<&Vec<Self>> {
        match self {
            Self::Array(values) => Some(values),
            _ => None,
        }
    }

    /// Mutable elements, when this is an array.
    pub fn as_array_mut(&mut self) -> Option<&mut Vec<Self>> {
        match self {
            Self::Array(values) => Some(values),
            _ => None,
        }
    }

    /// The table, when this is one.
    #[must_use]
    pub fn as_table(&self) -> Option<&Table> {
        match self {
            Self::Table(table) => Some(table),
            _ => None,
        }
    }

    /// The mutable table, when this is one.
    pub fn as_table_mut(&mut self) -> Option<&mut Table> {
        match self {
            Self::Table(table) => Some(table),
            _ => None,
        }
    }
}

/// Inline TOML spelling, for diagnostics that quote a value.
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::String(text) => write!(f, "{text:?}"),
            Self::Integer(value) => write!(f, "{value}"),
            Self::Float(value) => write!(f, "{value}"),
            Self::Boolean(value) => write!(f, "{value}"),
            Self::Datetime(text) => f.write_str(text),
            Self::Array(values) => {
                f.write_str("[")?;
                for (index, value) in values.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    value.fmt(f)?;
                }
                f.write_str("]")
            }
            Self::Table(table) => {
                f.write_str("{")?;
                for (index, (key, value)) in table.iter().enumerate() {
                    f.write_str(if index > 0 { ", " } else { " " })?;
                    write!(f, "{key} = {value}")?;
                }
                f.write_str(" }")
            }
        }
    }
}

impl FromStr for Value {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text)
    }
}

/// Materialize the subtree rooted at `index`. Depth is bounded by the
/// standard profile, so this recursion is bounded too.
fn node_value(nodes: &[purrdf_toml::Node], index: usize) -> Value {
    let node = &nodes[index];
    match &node.kind {
        Kind::Scalar(scalar) => scalar_value(scalar),
        Kind::Table(_) => Value::Table(
            node.children
                .iter()
                .filter_map(|&child| {
                    let key = nodes[child].key.as_ref()?;
                    Some((key.decoded.clone(), node_value(nodes, child)))
                })
                .collect(),
        ),
        Kind::Array | Kind::ArrayOfTables => Value::Array(
            node.children
                .iter()
                .map(|&child| node_value(nodes, child))
                .collect(),
        ),
    }
}

fn scalar_value(scalar: &Scalar) -> Value {
    match scalar {
        Scalar::String(text) => Value::String(text.clone()),
        Scalar::Integer(value) => Value::Integer(*value),
        Scalar::Float(Float::Finite(value)) => Value::Float(*value),
        Scalar::Float(Float::Infinity { negative }) => Value::Float(if *negative {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        }),
        Scalar::Float(Float::Nan { negative }) => {
            Value::Float(if *negative { -f64::NAN } else { f64::NAN })
        }
        Scalar::Boolean(value) => Value::Boolean(*value),
        Scalar::OffsetDateTime(text)
        | Scalar::LocalDateTime(text)
        | Scalar::LocalDate(text)
        | Scalar::LocalTime(text) => Value::Datetime(text.clone()),
    }
}

#[cfg(test)]
mod tests;
