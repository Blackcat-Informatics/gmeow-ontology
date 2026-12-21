// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Full-bundle GTS import over host-owned replay scratch.
//!
//! The complete bundle is too large to hold as one resident row set under a 32-bit
//! address space, so the importer streams transformed frames, accepted rows and
//! resolved quads through scratch the host owns. [`import_selected`] is the one
//! import path for every consumer; it draws each scratch object from the host's
//! opener, which is the opener the replay API defines.
//!
//! A host is a scratch opener installed for the current thread with [`install_host`].
//! The browser host installs an opener backed by the JavaScript host's own memory, so
//! no scratch byte lives in WebAssembly linear memory. A native process that installs
//! nothing gets in-memory scratch from its own address space; a `wasm32` build that
//! installs nothing fails, because the module has no host to draw scratch from.

use std::cell::RefCell;
use std::io::{self, Cursor};
use std::rc::Rc;

use purrdf::gts::reader::GtsReadLimits;
use purrdf::{
    GtsBlobLimits, GtsBlobSelector, GtsImportWithBlobs, GtsSelectedImportReplay, RdfDiagnostic,
};
use purrdf_lex::cbor::ReplayStorage;

/// One scratch object the importer owns until it calls [`ReplayStorage::finish`].
pub type Scratch = Box<dyn ReplayStorage>;

/// The host's scratch opener: each call returns a fresh, empty, seekable object.
pub type ScratchOpener = Rc<dyn Fn() -> io::Result<Scratch>>;

thread_local! {
    static HOST: RefCell<Option<ScratchOpener>> = const { RefCell::new(None) };
}

/// Install the scratch opener every later [`import_selected`] on this thread draws from,
/// replacing any earlier one.
pub fn install_host(opener: ScratchOpener) {
    HOST.with(|host| *host.borrow_mut() = Some(opener));
}

/// In-process scratch for native hosts.
struct MemoryScratch(Cursor<Vec<u8>>);

impl io::Read for MemoryScratch {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0.read(buffer)
    }
}

impl io::Write for MemoryScratch {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.0.write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

impl io::Seek for MemoryScratch {
    fn seek(&mut self, target: io::SeekFrom) -> io::Result<u64> {
        self.0.seek(target)
    }
}

impl ReplayStorage for MemoryScratch {
    fn finish(&mut self) -> io::Result<()> {
        self.0 = Cursor::default();
        Ok(())
    }
}

fn host_opener() -> Result<ScratchOpener, RdfDiagnostic> {
    if let Some(opener) = HOST.with(|host| host.borrow().clone()) {
        return Ok(opener);
    }
    if cfg!(target_arch = "wasm32") {
        return Err(RdfDiagnostic::error(
            "gmeow-gts-profile-scratch-host-missing",
            "the browser host installed no replay scratch opener; the bundle cannot be imported",
        ));
    }
    Ok(Rc::new(|| {
        Ok(Box::new(MemoryScratch(Cursor::default())) as Scratch)
    }))
}

/// Import the whole bundle and exactly the selected blobs, staging transformed
/// frames, accepted rows and resolved quads in scratch from the installed host.
///
/// The bundle is the authenticated product, so whole-read ceilings are explicit
/// [`GtsReadLimits::UNBOUNDED`] and the enclosing-frame decode is unbounded, matching the
/// historical reader; `limits` bounds the
/// selected payloads.
///
/// # Errors
/// Returns the importer's diagnostic for an unreadable bundle, a selection that does
/// not resolve, a payload over `limits`, a missing browser scratch host, or a scratch
/// failure. No partial bundle is returned.
pub fn import_selected(
    bytes: &[u8],
    selectors: &[GtsBlobSelector<'_>],
    limits: GtsBlobLimits,
) -> Result<GtsImportWithBlobs, RdfDiagnostic> {
    // The whole-read ceilings are unbounded, so the enclosing-frame decode ceiling is too:
    // the default would refuse a frame the authenticated bundle legitimately carries.
    let mut limits = limits;
    limits.max_frame_decoded_bytes = usize::MAX;
    let opener = host_opener()?;
    let open = || opener();
    let mut frames = || open();
    let replay = GtsSelectedImportReplay::new(
        &mut frames,
        [
            open().map_err(|error| scratch_failure(&error))?,
            open().map_err(|error| scratch_failure(&error))?,
            open().map_err(|error| scratch_failure(&error))?,
        ],
        open().map_err(|error| scratch_failure(&error))?,
    );
    purrdf::import_gts_events_with_blobs_and_replay(
        bytes,
        selectors,
        limits,
        GtsReadLimits::UNBOUNDED,
        replay,
    )
    .map_err(|error| {
        let cause = error
            .native_cause()
            .map(ToString::to_string)
            .unwrap_or_default();
        error.with_detail(cause)
    })
}

fn scratch_failure(error: &io::Error) -> RdfDiagnostic {
    RdfDiagnostic::error(
        "gmeow-gts-profile-scratch-open",
        format!("the host could not open replay scratch: {error}"),
    )
}

#[path = "replay_import.tests.rs"]
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
