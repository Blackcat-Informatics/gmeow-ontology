// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Full-bundle GTS import over consumer-owned replay scratch.
//!
//! The complete bundle exceeds what a 32-bit address space can hold as one resident
//! row set, so the importer streams transformed frames, accepted rows and resolved
//! quads through caller-supplied scratch. This module is that caller: every consumer
//! that imports the whole bundle (native or browser) supplies the same chunked scratch
//! through [`import_selected`], so there is one import path.

use std::io::{self, Read, Seek, SeekFrom, Write};

use purrdf::gts::reader::GtsReadLimits;
use purrdf::{
    GtsBlobLimits, GtsBlobSelector, GtsImportWithBlobs, GtsSelectedImportReplay, RdfDiagnostic,
};
use purrdf_lex::cbor::ReplayStorage;

/// Bytes per allocation. No single scratch allocation grows with the stream.
const CHUNK_BYTES: usize = 8 * 1024 * 1024;

/// Seekable scratch held as fixed-size chunks, so a stream never needs one
/// contiguous allocation.
#[derive(Default)]
struct ChunkedScratch {
    chunks: Vec<Box<[u8]>>,
    len: u64,
    position: u64,
}

impl ChunkedScratch {
    fn locate(position: u64) -> io::Result<(usize, usize)> {
        let chunk_bytes = CHUNK_BYTES as u64;
        let chunk = usize::try_from(position / chunk_bytes)
            .map_err(|_| io::Error::other("replay scratch exceeds the address space"))?;
        // INVARIANT: the remainder is below CHUNK_BYTES, which fits in usize.
        let offset = (position % chunk_bytes) as usize;
        Ok((chunk, offset))
    }
}

impl Read for ChunkedScratch {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut read = 0;
        while read < buffer.len() && self.position < self.len {
            let (chunk, offset) = Self::locate(self.position)?;
            let remaining = usize::try_from(self.len - self.position).unwrap_or(usize::MAX);
            let count = (buffer.len() - read)
                .min(CHUNK_BYTES - offset)
                .min(remaining);
            buffer[read..read + count].copy_from_slice(&self.chunks[chunk][offset..offset + count]);
            read += count;
            self.position += count as u64;
        }
        Ok(read)
    }
}

impl Write for ChunkedScratch {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let mut written = 0;
        while written < buffer.len() {
            let (chunk, offset) = Self::locate(self.position)?;
            while self.chunks.len() <= chunk {
                self.chunks.push(vec![0; CHUNK_BYTES].into_boxed_slice());
            }
            let count = (buffer.len() - written).min(CHUNK_BYTES - offset);
            self.chunks[chunk][offset..offset + count]
                .copy_from_slice(&buffer[written..written + count]);
            written += count;
            self.position += count as u64;
            self.len = self.len.max(self.position);
        }
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for ChunkedScratch {
    fn seek(&mut self, target: SeekFrom) -> io::Result<u64> {
        let invalid = || io::Error::new(io::ErrorKind::InvalidInput, "seek before byte zero");
        let next = match target {
            SeekFrom::Start(offset) => Some(offset),
            SeekFrom::End(delta) => self.len.checked_add_signed(delta),
            SeekFrom::Current(delta) => self.position.checked_add_signed(delta),
        };
        self.position = next.ok_or_else(invalid)?;
        Ok(self.position)
    }
}

impl ReplayStorage for ChunkedScratch {
    fn finish(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn slot() -> Box<dyn ReplayStorage> {
    Box::new(ChunkedScratch::default())
}

/// Import the whole bundle and exactly the selected blobs, staging transformed
/// frames, accepted rows and resolved quads in chunked scratch.
///
/// The bundle is the authenticated product, so whole-read ceilings are explicit
/// [`GtsReadLimits::UNBOUNDED`], matching the historical reader; `limits` bounds the
/// selected payloads.
///
/// # Errors
/// Returns the importer's diagnostic for an unreadable bundle, a selection that does
/// not resolve, a payload over `limits`, or a scratch failure. No partial bundle is
/// returned.
pub fn import_selected(
    bytes: &[u8],
    selectors: &[GtsBlobSelector<'_>],
    limits: GtsBlobLimits,
) -> Result<GtsImportWithBlobs, RdfDiagnostic> {
    let mut frames = || Ok(slot());
    let replay = GtsSelectedImportReplay::new(&mut frames, [slot(), slot(), slot()], slot());
    purrdf::import_gts_events_with_blobs_and_replay(
        bytes,
        selectors,
        limits,
        GtsReadLimits::UNBOUNDED,
        replay,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stream spanning chunk boundaries and a seek-back reads back byte for byte.
    #[test]
    fn scratch_round_trips_across_chunk_boundaries() {
        let payload: Vec<u8> = (0..CHUNK_BYTES * 2 + 17).map(|i| (i % 251) as u8).collect();
        let mut scratch = ChunkedScratch::default();
        scratch.write_all(&payload).expect("write scratch");
        scratch
            .seek(SeekFrom::Start(CHUNK_BYTES as u64 - 3))
            .expect("seek into the first boundary");
        let mut window = vec![0; 10];
        scratch
            .read_exact(&mut window)
            .expect("read across boundary");
        assert_eq!(window, payload[CHUNK_BYTES - 3..CHUNK_BYTES + 7]);
        scratch.seek(SeekFrom::Start(0)).expect("rewind");
        let mut all = Vec::new();
        scratch.read_to_end(&mut all).expect("read all");
        assert_eq!(all, payload);
    }
}
