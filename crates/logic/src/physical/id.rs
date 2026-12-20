// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Branded niche IDs for the engine's entity classes.
//!
//! # Doctrine
//!
//! Every dense entity handle in the engine — an interned term, a predicate, a
//! materialized row — is an [`Id<C>`]: a `NonZeroU32` in a `PhantomData`
//! brand.  The brand `C` makes IDs of different classes DISTINCT TYPES, so a
//! [`TermId`] can never be passed where a [`PredId`] is expected — cross-class ID
//! confusion is a compile error, not a runtime bug.  The `NonZeroU32` niche keeps
//! `Option<Id<C>>` pointer-width for free (a `None` term/row slot costs nothing
//! extra).
//!
//! # One definition, two homes
//!
//! [`Id`] itself, and the three brands the shared term arena mints
//! ([`TermId`]/[`NodeId`]/[`MetaId`]), live in [`gmeow_term_arena::engine`] — the arena
//! moved out of this runtime so a front-end can intern terms without linking the
//! reasoner, and its handles have to travel with it.  They are RE-EXPORTED here, not
//! redefined: there is exactly one `Id<C>` in the workspace.  The brands below
//! ([`Pred`]/[`Row`]) are engine-only classes with no arena meaning, so they stay.
//!
//! # Ordering (read this before sorting on an `Id`)
//!
//! [`Id`]'s [`Ord`] is by RAW INDEX — i.e. MINT ORDER (insertion order within the
//! space that minted it).  Mint order is **meaningless for emission**: two runs
//! that intern the same terms in the same sequence mint the same ids, but the id
//! integers carry no lexical meaning.  It is therefore used ONLY where the code
//! already sorts on mint order — e.g. the galloping leapfrog intersection
//! ([`crate::physical::cursor`]) of `Vec`-indexed row buckets that hold row indices
//! in insertion order.  Every emission / commit /
//! budget-charge ordering ALWAYS derives from the resolved lexical surface at the
//! sorted round commit — NEVER from `Id` order.  An `Id` integer is never
//! serialized and never hashed for provenance (content hashing stays over the
//! `TermValue` / N3 surfaces in [`crate::provenance`]).

/// The one branded niche-ID definition, minted by the shared term arena.
pub(crate) use gmeow_term_arena::engine::Id;

/// The engine's dense per-interner atomic-term handle — the arena's own brand.
pub(crate) use gmeow_term_arena::engine::TermId;

/// The dense per-DAG structured-term node handle minted by the shared arena.
///
/// Because bound occurrences are locally-nameless de-Bruijn refs and every node is
/// content-keyed, alpha-equivalent terms hash-cons to the SAME `NodeId` — structural
/// `NodeId` equality *is* alpha-equivalence.  Like every [`Id`], it is a runtime handle
/// only: never serialized, never hashed for provenance (the arena's `ContentKey` is the
/// persistent identity).
pub(crate) use gmeow_term_arena::engine::NodeId;

/// The dense per-DAG unification-metavariable handle minted by the shared arena.
///
/// Identity-bearing: two occurrences of the same metavariable share one `MetaId` (and so
/// one [`NodeId`]), while a fresh metavariable mints a new one.
pub(crate) use gmeow_term_arena::engine::MetaId;

// ── Engine-only brand markers (uninhabited: pure type-level tags, never constructed) ──

/// Brand: an interned predicate IRI handle. See [`PredId`].
pub(crate) enum Pred {}
/// Brand: a materialized-row handle. See [`RowId`].
pub(crate) enum Row {}

/// A dense per-store predicate-IRI handle.
pub(crate) type PredId = Id<Pred>;
/// A dense per-stratum materialized-row handle.
pub(crate) type RowId = Id<Row>;

#[path = "id.tests.rs"]
#[cfg(test)]
mod tests;
