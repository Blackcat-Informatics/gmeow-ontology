// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! An owned TOML 1.1 value tree for manifests and authored policy files.
//!
//! The `toml` crate owns TOML grammar. This crate only materializes the parsed
//! document as a tree that callers can query and edit: tables are keyed and
//! sorted by key, arrays keep authored order, and every scalar keeps its
//! decoded type. Datetimes keep a normalized spelling with explicit seconds.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use toml::de::{DeTable, DeValue};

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

/// A refused TOML text.
#[derive(Debug)]
pub enum Error {
    /// Invalid grammar or a table conflict, with the parser's own diagnostic.
    Syntax(toml::de::Error),
    /// A well-formed integer outside the signed 64-bit range.
    IntegerRange {
        /// The digits as authored, without radix prefix or separators.
        digits: String,
        /// The numeric base of `digits`.
        radix: u32,
        /// The conversion failure.
        source: std::num::ParseIntError,
    },
    /// A float spelling the platform conversion refuses.
    Float {
        /// The refused spelling.
        text: String,
        /// The conversion failure.
        source: std::num::ParseFloatError,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(error) => error.fmt(f),
            Self::IntegerRange { digits, radix, .. } => write!(
                f,
                "integer {digits} (base {radix}) is outside the signed 64-bit range"
            ),
            Self::Float { text, .. } => write!(f, "float {text} is not representable"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Syntax(error) => Some(error),
            Self::IntegerRange { source, .. } => Some(source),
            Self::Float { source, .. } => Some(source),
        }
    }
}

impl From<toml::de::Error> for Error {
    fn from(error: toml::de::Error) -> Self {
        Self::Syntax(error)
    }
}

impl Value {
    /// Parse a TOML document into its root table.
    ///
    /// # Errors
    ///
    /// Returns the parser's diagnostic for a grammar error, a table conflict or
    /// nesting past the parser's depth limit, and a typed refusal for a number
    /// outside its decoded type.
    pub fn parse(text: &str) -> Result<Self, Error> {
        table_value(DeTable::parse(text)?.into_inner()).map(Self::Table)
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
        if let Self::Table(table) = self {
            Some(table)
        } else {
            None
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

/// Materialize one table. The parser bounds nesting depth, so this recursion is
/// bounded too.
fn table_value(table: DeTable<'_>) -> Result<Table, Error> {
    table
        .into_iter()
        .map(|(key, value)| {
            Ok((
                key.into_inner().into_owned(),
                node_value(value.into_inner())?,
            ))
        })
        .collect()
}

fn node_value(value: DeValue<'_>) -> Result<Value, Error> {
    Ok(match value {
        DeValue::String(text) => Value::String(text.into_owned()),
        DeValue::Integer(integer) => Value::Integer(
            i64::from_str_radix(integer.as_str(), integer.radix()).map_err(|source| {
                Error::IntegerRange {
                    digits: integer.as_str().to_owned(),
                    radix: integer.radix(),
                    source,
                }
            })?,
        ),
        DeValue::Float(float) => {
            Value::Float(float.as_str().parse().map_err(|source| Error::Float {
                text: float.as_str().to_owned(),
                source,
            })?)
        }
        DeValue::Boolean(value) => Value::Boolean(value),
        DeValue::Datetime(mut value) => {
            if let Some(time) = &mut value.time {
                time.second.get_or_insert(0);
            }
            Value::Datetime(value.to_string())
        }
        DeValue::Array(values) => Value::Array(
            values
                .into_iter()
                .map(|value| node_value(value.into_inner()))
                .collect::<Result<_, _>>()?,
        ),
        DeValue::Table(table) => Value::Table(table_value(table)?),
    })
}

#[cfg(test)]
mod tests;
