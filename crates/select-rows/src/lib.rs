//! Row-at-a-time consumption of a prepared SELECT.
//!
//! A consumer folds each row into the value it actually retains instead of holding the complete
//! native solutions table first. The fold is accepted only after the native execution settles as
//! complete, so a refused or interrupted selection can never present a prefix as the answer.

use std::convert::Infallible;
use std::fmt;

use purrdf::sparql::eval::SelectCompletion;
use purrdf::sparql::{EvalError, NativeSparqlEngine, PreparedQuery, QueryOptions};
use purrdf::{RdfDiagnostic, TermValue};
pub use purrdf_core::CursorDatasetView;

/// The projected columns of a selection and the positions of the columns a consumer requires.
#[derive(Debug)]
pub struct SelectColumns {
    names: Vec<String>,
    required: Vec<usize>,
}

impl SelectColumns {
    /// Projected variable names in the query's column order.
    #[must_use]
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// Position of the column named `name`, if the query projects it.
    #[must_use]
    pub fn position(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|candidate| candidate == name)
    }

    /// Positions of the required columns, in the order they were requested.
    #[must_use]
    pub fn required(&self) -> &[usize] {
        &self.required
    }
}

/// Why a selection could not be folded.
#[derive(Debug)]
pub enum SelectFoldError<E> {
    /// The native engine refused to open the selection; the original diagnostic is kept.
    Open(RdfDiagnostic),
    /// Row traversal or terminal settlement failed natively.
    Traverse(EvalError),
    /// A cell could not be resolved to an owned term.
    Term(String),
    /// A required column is not projected by the query.
    MissingColumn(String),
    /// Execution stopped before delivering every row.
    Incomplete(String),
    /// The consumer rejected a row.
    Step(E),
}

impl<E: fmt::Display> fmt::Display for SelectFoldError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open(error) => write!(f, "{error}"),
            Self::Traverse(error) => write!(f, "{error}"),
            Self::Term(message) | Self::Incomplete(message) => f.write_str(message),
            Self::MissingColumn(name) => write!(f, "missing column {name}"),
            Self::Step(error) => write!(f, "{error}"),
        }
    }
}

fn settle<D, R, E>(
    cursor: &mut purrdf::sparql::engine::PreparedSelectCursor<'_, '_, D, R>,
) -> Result<(), SelectFoldError<E>>
where
    D: CursorDatasetView<ReadError = Infallible>,
{
    let settlement = cursor.settle().map_err(SelectFoldError::Traverse)?;
    match settlement.completion {
        SelectCompletion::Complete => Ok(()),
        other => Err(SelectFoldError::Incomplete(format!(
            "selection did not complete: {other:?}"
        ))),
    }
}

/// Count the rows of a prepared SELECT without retaining any of them.
///
/// # Errors
/// Returns the native open, traversal or settlement failure, or an incomplete selection. A count
/// is never returned for a prefix.
pub fn count_select_rows<D>(
    engine: &NativeSparqlEngine,
    dataset: &D,
    prepared: &PreparedQuery,
) -> Result<usize, SelectFoldError<Infallible>>
where
    D: CursorDatasetView<ReadError = Infallible>,
{
    let mut cursor = engine
        .open_select_cursor(dataset, prepared, &[], &QueryOptions::EMPTY)
        .map_err(SelectFoldError::Open)?;
    let mut count = 0usize;
    while cursor
        .next_row()
        .map_err(SelectFoldError::Traverse)?
        .is_some()
    {
        count += 1;
    }
    settle(&mut cursor)?;
    Ok(count)
}

/// Fold every row of a prepared SELECT into `acc`, resolving its cells to owned terms one row at a
/// time. `substitutions` pre-bind variables of the prepared query. `required` names columns that
/// must be projected; their positions are handed to `step`.
///
/// # Errors
/// Returns the native open, traversal or settlement failure, a missing required column, an
/// unresolvable cell, an incomplete selection or the consumer's own rejection. `acc` is returned
/// only after the execution settles as complete.
pub fn fold_select_rows<D, A, E>(
    engine: &NativeSparqlEngine,
    dataset: &D,
    prepared: &PreparedQuery,
    substitutions: &[(String, TermValue)],
    required: &[&str],
    mut acc: A,
    mut step: impl FnMut(&mut A, &SelectColumns, &[Option<TermValue>]) -> Result<(), E>,
) -> Result<A, SelectFoldError<E>>
where
    D: CursorDatasetView<ReadError = Infallible>,
{
    let mut cursor = engine
        .open_select_cursor(dataset, prepared, substitutions, &QueryOptions::EMPTY)
        .map_err(SelectFoldError::Open)?;
    let names: Vec<String> = cursor
        .schema()
        .vars()
        .iter()
        .map(|variable| variable.as_str().to_owned())
        .collect();
    let required = required
        .iter()
        .map(|wanted| {
            names
                .iter()
                .position(|name| name == wanted)
                .ok_or_else(|| SelectFoldError::MissingColumn((*wanted).to_owned()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let columns = SelectColumns { names, required };
    let mut cells: Vec<Option<TermValue>> = Vec::with_capacity(columns.names.len());
    while let Some(row) = cursor.next_row().map_err(SelectFoldError::Traverse)? {
        cells.clear();
        for cell in row.cells() {
            let value = match cell {
                Some(term) => Some(
                    row.context()
                        .scratch
                        .try_value_of(row.context().dataset, *term)
                        .map_err(|error| SelectFoldError::Term(format!("{error:?}")))?,
                ),
                None => None,
            };
            cells.push(value);
        }
        step(&mut acc, &columns, &cells).map_err(SelectFoldError::Step)?;
    }
    settle(&mut cursor)?;
    Ok(acc)
}

#[path = "lib.tests.rs"]
#[cfg(test)]
mod tests;
