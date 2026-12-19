// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The arrangement's native lending cursor: a zero-allocation [`LendingIterator`] over
//! a relation's shared arrangement (a log of sorted immutable batches plus a mutable
//! tail).
//!
//! # What this yields, and in what order
//!
//! The per-atom scan of the semi-naive join never materializes a
//! `Vec<(TermId, TermId, RowId)>`.  A [`RowCursor`] yields the `(subject_id, object_id,
//! row_id)` id rows selected by a [`super::store::Bound`] one at a time, borrowing the
//! relation's columns.  It CONCATENATES each batch's bound-run — located by GALLOPING
//! the sorted `(subject_id, object_id)` columns (subject-bound: gallop the `subj`
//! column to the term's contiguous run; object-bound: the lazily-built
//! `(object, subject)` permutation) — followed by a linear scan of the small tail.
//!
//! # Order-freedom (why batch-then-tail is byte-identical)
//!
//! Enumeration is batch-then-tail, NOT a global merge sort across runs.  This is sound
//! because per-round winner selection is a TOTAL order over provenance
//! ([`crate::rule_ir::RuleRoundCandidate::tiebreak_key`]): two candidates that would
//! produce different output bytes differ in the tiebreak key, so the winner is chosen
//! independently of the order in which the cursor enumerates its rows.  The cursor
//! therefore never introduces an observable ordering — the storage sort is an internal
//! concern only.
//!
//! # Galloping is the primitive
//!
//! Run location is a galloping lower-bound over the sorted columns (exponential probe
//! then binary search — never a linear scan, never a hash probe), the exact primitive a
//! future multiway-leapfrog / WCOJ lever composes.  The `(subject_id, object_id)` key is
//! unique per relation, so a `Both` bound yields at most one row across the whole
//! arrangement.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use super::id::{RowId, TermId};
use super::store::{Batch, Bound, Relation};

/// The sealing supertrait, mirroring `purrdf`'s `DatasetView` discipline
/// (`mod sealed { pub trait Sealed {} }` + a private-supertrait bound): only types
/// in THIS module can implement [`LendingIterator`], so the cursor contract cannot
/// be re-implemented (or its `next` invariant weakened) from outside.
mod sealed {
    /// The private supertrait; unreachable outside `physical::cursor`.
    pub(crate) trait Sealed {}

    impl Sealed for super::RowCursor<'_> {}
}

/// A GAT lending iterator over a relation's id rows: it yields borrowed views tied
/// to the `&mut self` borrow (`Item<'a>`), so a driver never collects a `Vec`.
///
/// Sealed via [`sealed::Sealed`] (only [`RowCursor`] implements it).  The single method
/// is the whole contract a future WCOJ lever composes: [`next`](Self::next)
/// (advance-and-yield over the galloped runs).
pub(crate) trait LendingIterator: sealed::Sealed {
    /// The lent item — an `(subject_id, object_id, row_id)` id row.  All three are
    /// `Copy` niche integers, so the item borrows nothing beyond the cursor's own
    /// `&mut` reborrow (the GAT lifetime), and yielding it copies rather than clones
    /// a `TermValue`.
    type Item<'a>
    where
        Self: 'a;

    /// Yield the id row at the cursor and advance past it, or `None` at the end.
    fn next(&mut self) -> Option<Self::Item<'_>>;
}

/// The within-source iteration state for the current arrangement leg.
enum Inner<'a> {
    /// A contiguous column-position range `[pos, end)` of the current batch — an `Any`
    /// full scan (`0..len`) or a subject-bound run.
    Range { pos: usize, end: usize },
    /// The current batch's object permutation subslice; `pos` indexes into it and each
    /// entry is a column position.
    Perm { perm: &'a [u32], pos: usize },
    /// At most one column position (a `Both` bound over the unique `(s, o)` key).
    One(Option<usize>),
    /// A linear scan of the relation's tail from index `pos`, filtered by the bound.
    Tail { pos: usize },
    /// No more rows.
    Done,
}

/// A lending cursor over one relation's shared arrangement, in batch-then-tail order.
///
/// Borrows the relation for the cursor's lifetime; every yielded row is resolved through
/// [`Batch::row_at`] or the tail, so nothing is cloned or allocated per row.  Built by
/// [`RowCursor::new`] from a [`Bound`]; the bound shape drives the per-source run.
pub(crate) struct RowCursor<'a> {
    rel: &'a Relation,
    bound: Bound,
    /// The current arrangement leg: `0..batches.len()` selects that batch, an index
    /// equal to `batches.len()` selects the tail, and anything greater is exhausted.
    src: usize,
    inner: Inner<'a>,
}

impl<'a> RowCursor<'a> {
    /// A cursor over the rows of `rel` selected by `bound`, positioned at the first
    /// source (batch 0, or the tail, or exhausted).
    pub(crate) fn new(rel: &'a Relation, bound: Bound) -> Self {
        let mut cursor = Self {
            rel,
            bound,
            src: 0,
            inner: Inner::Done,
        };
        cursor.enter(0);
        cursor
    }

    /// Position the cursor at source `src`, computing its bound-run.  A batch source
    /// gallops the sorted columns for the run; the tail source is a linear scan; past
    /// the tail is [`Inner::Done`].
    fn enter(&mut self, src: usize) {
        self.src = src;
        let batches = self.rel.batches();
        self.inner = if src < batches.len() {
            let b: &Batch = &batches[src];
            match self.bound {
                Bound::Any => Inner::Range {
                    pos: 0,
                    end: b.len(),
                },
                Bound::Subject(s) => {
                    let (lo, hi) = b.subject_run(s);
                    Inner::Range { pos: lo, end: hi }
                }
                Bound::Object(o) => Inner::Perm {
                    perm: b.object_positions(o),
                    pos: 0,
                },
                Bound::Both(s, o) => Inner::One(b.both_pos(s, o)),
            }
        } else if src == batches.len() {
            Inner::Tail { pos: 0 }
        } else {
            Inner::Done
        };
    }

    /// Whether the tail row `(s, o)` satisfies `bound`.
    #[inline]
    fn tail_matches(bound: Bound, s: TermId, o: TermId) -> bool {
        match bound {
            Bound::Any => true,
            Bound::Subject(bs) => s == bs,
            Bound::Object(bo) => o == bo,
            Bound::Both(bs, bo) => s == bs && o == bo,
        }
    }

    /// Whether the cursor has at least one remaining row — the allocation-free
    /// membership probe used by existential NAF (no `Vec` materialized just to ask
    /// `!is_empty()`).
    pub(crate) fn any_remaining(mut self) -> bool {
        self.next().is_some()
    }
}

impl LendingIterator for RowCursor<'_> {
    type Item<'a>
        = (TermId, TermId, RowId)
    where
        Self: 'a;

    fn next(&mut self) -> Option<Self::Item<'_>> {
        let rel = self.rel;
        let bound = self.bound;
        loop {
            match &mut self.inner {
                Inner::Range { pos, end } => {
                    if *pos < *end {
                        let p = *pos;
                        *pos += 1;
                        return Some(rel.batches()[self.src].row_at(p));
                    }
                }
                Inner::Perm { perm, pos } => {
                    if *pos < perm.len() {
                        let p = perm[*pos] as usize;
                        *pos += 1;
                        return Some(rel.batches()[self.src].row_at(p));
                    }
                }
                Inner::One(slot) => {
                    if let Some(p) = slot.take() {
                        return Some(rel.batches()[self.src].row_at(p));
                    }
                }
                Inner::Tail { pos } => {
                    let tail = rel.tail();
                    while *pos < tail.len() {
                        let (s, o, r) = tail[*pos];
                        *pos += 1;
                        if RowCursor::tail_matches(bound, s, o) {
                            return Some((s, o, r));
                        }
                    }
                }
                Inner::Done => return None,
            }
            // The current source is exhausted; advance to the next.
            let next_src = self.src + 1;
            self.enter(next_src);
        }
    }
}

// ── Value-ordered trie cursor (WCOJ substrate) ─────────────────────────────────

/// Const-generic trie adornments. The column choice is resolved at monomorphization,
/// never re-branched per tuple.
pub(crate) const VALUE_SUBJECT: u8 = 0;
pub(crate) const VALUE_OBJECT: u8 = 1;

/// One sorted arrangement run viewed in the requested trie orientation.
enum OrderedSource<'a, const COLUMN: u8> {
    /// A contiguous primary-column range: whole subject-major batch, or one
    /// subject-bound object run.
    Range {
        batch: &'a Batch,
        pos: usize,
        end: usize,
    },
    /// A secondary-order permutation: whole object-major batch, or one object-bound
    /// subject run.
    Perm {
        batch: &'a Batch,
        positions: &'a [u32],
        pos: usize,
    },
    /// The mutable tail is bounded below the seal threshold. Its matching positions
    /// are sorted once per cursor, never copied as rows.
    Tail {
        tail: &'a [(TermId, TermId, RowId)],
        positions: Box<[u32]>,
        pos: usize,
    },
}

impl<const COLUMN: u8> OrderedSource<'_, COLUMN> {
    #[inline(always)]
    fn project(subject: TermId, object: TermId) -> TermId {
        match COLUMN {
            VALUE_SUBJECT => subject,
            VALUE_OBJECT => object,
            _ => unreachable!("COLUMN is VALUE_SUBJECT or VALUE_OBJECT"),
        }
    }

    #[inline(always)]
    fn other_matches(other: TermId, subject: TermId, object: TermId) -> bool {
        match COLUMN {
            VALUE_SUBJECT => object == other,
            VALUE_OBJECT => subject == other,
            _ => unreachable!("COLUMN is VALUE_SUBJECT or VALUE_OBJECT"),
        }
    }

    #[inline]
    fn batch_row(batch: &Batch, position: usize) -> (TermId, RowId) {
        let (subject, object, row) = batch.row_at(position);
        (Self::project(subject, object), row)
    }

    #[inline]
    fn tail_row(tail: &[(TermId, TermId, RowId)], position: usize) -> (TermId, RowId) {
        let (subject, object, row) = tail[position];
        (Self::project(subject, object), row)
    }

    fn peek(&self) -> Option<(TermId, RowId)> {
        match self {
            Self::Range { batch, pos, end } => (*pos < *end).then(|| Self::batch_row(batch, *pos)),
            Self::Perm {
                batch,
                positions,
                pos,
            } => positions
                .get(*pos)
                .map(|&position| Self::batch_row(batch, position as usize)),
            Self::Tail {
                tail,
                positions,
                pos,
            } => positions
                .get(*pos)
                .map(|&position| Self::tail_row(tail, position as usize)),
        }
    }

    fn pop(&mut self) -> Option<(TermId, RowId)> {
        let row = self.peek()?;
        match self {
            Self::Range { pos, .. } | Self::Perm { pos, .. } | Self::Tail { pos, .. } => {
                *pos += 1;
            }
        }
        Some(row)
    }

    /// Seek this sorted run to its first projected value `>= target`.
    fn seek(&mut self, target: TermId) {
        match self {
            Self::Range { batch, pos, end } => {
                let (mut lo, mut hi) = (*pos, *end);
                while lo < hi {
                    let mid = lo + (hi - lo) / 2;
                    if Self::batch_row(batch, mid).0 < target {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                *pos = lo;
            }
            Self::Perm {
                batch,
                positions,
                pos,
            } => {
                let offset = positions[*pos..].partition_point(|&position| {
                    Self::batch_row(batch, position as usize).0 < target
                });
                *pos += offset;
            }
            Self::Tail {
                tail,
                positions,
                pos,
            } => {
                let offset = positions[*pos..].partition_point(|&position| {
                    Self::tail_row(tail, position as usize).0 < target
                });
                *pos += offset;
            }
        }
    }
}

/// A globally value-ordered cursor over one relation trie level.
///
/// Immutable batches already carry the two required orders: `(subject, object)` in
/// their primary columns and `(object, subject)` in the lazy permutation. This cursor
/// k-way merges those sorted runs plus the at-most-63-row tail. It yields projected
/// `(TermId, RowId)` pairs without materializing or sorting relation rows, and supports
/// the seek operation used by leapfrog intersection.
pub(crate) struct ValueCursor<'a, const COLUMN: u8> {
    sources: Vec<OrderedSource<'a, COLUMN>>,
    /// One current row from every non-exhausted source. `Reverse` turns the
    /// standard max-heap into a deterministic min-frontier.
    frontier: BinaryHeap<Reverse<(TermId, RowId, usize)>>,
}

impl<'a, const COLUMN: u8> ValueCursor<'a, COLUMN> {
    pub(crate) fn new(rel: &'a Relation, other: Option<TermId>) -> Self {
        let mut sources = Vec::with_capacity(rel.batches().len() + 1);
        for batch in rel.batches() {
            let source = match (COLUMN, other) {
                (VALUE_SUBJECT, None) => OrderedSource::Range {
                    batch,
                    pos: 0,
                    end: batch.len(),
                },
                (VALUE_SUBJECT, Some(object)) => OrderedSource::Perm {
                    batch,
                    positions: batch.object_positions(object),
                    pos: 0,
                },
                (VALUE_OBJECT, None) => OrderedSource::Perm {
                    batch,
                    positions: batch.object_order(),
                    pos: 0,
                },
                (VALUE_OBJECT, Some(subject)) => {
                    let (lo, hi) = batch.subject_run(subject);
                    OrderedSource::Range {
                        batch,
                        pos: lo,
                        end: hi,
                    }
                }
                _ => unreachable!("COLUMN is VALUE_SUBJECT or VALUE_OBJECT"),
            };
            if source.peek().is_some() {
                sources.push(source);
            }
        }

        if !rel.tail().is_empty() {
            let mut positions: Vec<u32> = rel
                .tail()
                .iter()
                .enumerate()
                .filter_map(|(position, &(subject, object, _))| {
                    other
                        .is_none_or(|bound| Self::other_matches(bound, subject, object))
                        .then_some(position as u32)
                })
                .collect();
            positions.sort_unstable_by_key(|&position| {
                let (subject, object, row) = rel.tail()[position as usize];
                (Self::project(subject, object), row)
            });
            if !positions.is_empty() {
                sources.push(OrderedSource::Tail {
                    tail: rel.tail(),
                    positions: positions.into_boxed_slice(),
                    pos: 0,
                });
            }
        }

        let mut cursor = Self {
            sources,
            frontier: BinaryHeap::new(),
        };
        cursor.rebuild_frontier();
        cursor
    }

    #[inline(always)]
    fn project(subject: TermId, object: TermId) -> TermId {
        OrderedSource::<COLUMN>::project(subject, object)
    }

    #[inline(always)]
    fn other_matches(other: TermId, subject: TermId, object: TermId) -> bool {
        OrderedSource::<COLUMN>::other_matches(other, subject, object)
    }

    fn rebuild_frontier(&mut self) {
        self.frontier.clear();
        for (source, run) in self.sources.iter().enumerate() {
            if let Some((value, row)) = run.peek() {
                self.frontier.push(Reverse((value, row, source)));
            }
        }
    }

    /// Seek every sorted run, positioning the merged cursor at its first value
    /// `>= target`.
    pub(crate) fn seek(&mut self, target: TermId) {
        for source in &mut self.sources {
            source.seek(target);
        }
        self.rebuild_frontier();
    }

    /// Yield the globally-smallest remaining `(value, row)` pair and advance its run.
    pub(crate) fn next(&mut self) -> Option<(TermId, RowId)> {
        let Reverse((expected_value, expected_row, source)) = self.frontier.pop()?;
        let row = self.sources[source]
            .pop()
            .expect("a frontier entry always names a live source row");
        debug_assert_eq!(row, (expected_value, expected_row));
        if let Some((value, row)) = self.sources[source].peek() {
            self.frontier.push(Reverse((value, row, source)));
        }
        Some(row)
    }
}

#[path = "cursor.tests.rs"]
#[cfg(test)]
mod tests;
