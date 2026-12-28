// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;
use purrdf::PageId;

fn stopped(cause: StopCause) -> PagedQueryError {
    PagedQueryError::Stopped {
        page: PageId(0),
        cause,
        message: String::from("test stop"),
    }
}

// The governor merge unified cancellation and deadlines into one `Stopped` variant
// distinguished only by its `StopCause`. `map_paged_error` must keep the two outcomes
// separate: a cancellation and a deadline are different incompleteness causes and a
// caller reads them off `IncompleteCause`. Both arms are exercised here so neither can
// silently collapse into the other under a future dependency bump.
#[test]
fn stopped_cancelled_maps_to_incomplete_cancelled() {
    assert!(matches!(
        map_paged_error(&stopped(StopCause::Cancelled)),
        OperationOutcome::Incomplete {
            status: BudgetStatus::Partial,
            cause: IncompleteCause::Cancelled,
        }
    ));
}

#[test]
fn stopped_deadline_maps_to_incomplete_deadline() {
    assert!(matches!(
        map_paged_error(&stopped(StopCause::Deadline)),
        OperationOutcome::Incomplete {
            status: BudgetStatus::Partial,
            cause: IncompleteCause::Deadline,
        }
    ));
}

/// A failure one source of a stack reports keeps that source's own classification: a
/// stop stays the incompleteness it is, and corrupt data stays an engine failure.
#[test]
fn stacked_source_failures_classify_by_the_original_fault() {
    let stacked = |kind| {
        let fault = purrdf::PageFault {
            page: PageId(0),
            kind,
            message: Box::default(),
        };
        PagedQueryError::SourcePage(purrdf::PageFault {
            page: PageId(4),
            kind: PageFaultKind::SourcePage {
                source: 1,
                original: PageId(0),
                cause: purrdf_lex::allocation::Shared::try_new(fault),
            },
            message: Box::default(),
        })
    };
    assert!(matches!(
        map_paged_error(&stacked(PageFaultKind::Stopped(StopCause::Deadline))),
        OperationOutcome::Incomplete {
            status: BudgetStatus::Partial,
            cause: IncompleteCause::Deadline,
        }
    ));
    assert!(matches!(
        map_paged_error(&stacked(PageFaultKind::InvalidData)),
        OperationOutcome::EngineFailure { .. }
    ));
}
