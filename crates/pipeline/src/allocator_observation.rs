// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The producer allocator: its type, the totals every per-stage memory record carries
//! ([`allocator_totals`]), its purge of free pages ([`purge_free_pages`]), and the
//! explicitly selected statistics observations used for producer diagnosis.
//!
//! The producer binary installs [`ProducerAllocator`], a jemalloc, as its global
//! allocator. glibc's per-thread arenas kept freed pages resident across a long run of
//! stages, so the resident size ran far above the live data; jemalloc decays freed pages
//! back to the system on a background thread and purges them on request. A binary that
//! does not install it reports no totals and purges nothing: the figures are read from
//! the allocator only when it is the one serving this process, never from an idle copy.
//!
//! The `jemalloc` profile records the allocator's own JSON statistics. It does not
//! measure Rust ownership or RSS, and concurrent allocations mean the report is not an
//! atomic process snapshot. Collection allocates a diagnostic thread stack and a text
//! buffer, and can contend for allocator and IO locks. Observed bytes never enter
//! products or cache identities.

use std::fmt;
use std::io::{self, Write};
use std::sync::OnceLock;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The global allocator of the producer binary. The binary declares
/// `#[global_allocator] static` of this type and enables background purging through its
/// malloc configuration.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub use tikv_jemallocator::Jemalloc as ProducerAllocator;

const PROFILE_ENV: &str = "GMEOW_ALLOCATOR_OBSERVATIONS";
const INTERVAL: Duration = Duration::from_secs(30);

/// A selected observer whose owner must call [`Self::finish`] before exiting.
#[must_use = "finish the allocator observer before process exit"]
pub struct AllocatorObserver {
    stop: Sender<()>,
    worker: JoinHandle<io::Result<()>>,
    started: Instant,
}

impl AllocatorObserver {
    /// Start only when `GMEOW_ALLOCATOR_OBSERVATIONS=jemalloc` is selected.
    ///
    /// An absent variable leaves the ordinary CLI path unchanged. Unknown
    /// profiles, unsupported targets, and failed baseline observations are errors.
    ///
    /// # Errors
    /// Returns the profile, capture, output, or thread-start failure.
    pub fn start_from_env() -> io::Result<Option<Self>> {
        match std::env::var(PROFILE_ENV) {
            Err(std::env::VarError::NotPresent) => return Ok(None),
            Ok(profile) if profile == "jemalloc" => {}
            profile => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("{PROFILE_ENV} requires the profile jemalloc; received {profile:?}"),
                ));
            }
        }
        let started = Instant::now();
        observe("baseline", started)?;
        let (stop, receiver) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("allocator-observation".into())
            .spawn(move || {
                loop {
                    match receiver.recv_timeout(INTERVAL) {
                        Ok(()) => return Ok(()),
                        Err(RecvTimeoutError::Timeout) => observe("periodic", started)?,
                        Err(RecvTimeoutError::Disconnected) => {
                            return Err(io::Error::other(
                                "allocator observer owner disconnected without finishing",
                            ));
                        }
                    }
                }
            })
            .map_err(|error| context("start observation thread", error))?;
        Ok(Some(Self {
            stop,
            worker,
            started,
        }))
    }

    /// Stop and join the diagnostic thread, then attempt the final observation.
    ///
    /// A failed periodic observation is retained even if the final one succeeds.
    /// All shutdown steps are attempted, with subsequent failures also reported.
    ///
    /// # Errors
    /// Returns observation, thread-shutdown, or output failures.
    pub fn finish(self) -> io::Result<()> {
        let stop_result = self
            .stop
            .send(())
            .map_err(|error| context("stop allocator observation thread", io::Error::other(error)));
        let worker_result = self
            .worker
            .join()
            .map_err(|_| io::Error::other("allocator observation thread panicked"))
            .and_then(|result| result);
        let final_result = observe("final", self.started);
        combine(combine(worker_result, stop_result), final_result)
    }
}

#[derive(Debug)]
struct ObservationFailure {
    operation: &'static str,
    source: io::Error,
    subsequent: Option<io::Error>,
}

impl fmt::Display for ObservationFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.operation, self.source)?;
        if let Some(error) = &self.subsequent {
            write!(formatter, "; subsequent failure: {error}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ObservationFailure {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

fn context(operation: &'static str, source: io::Error) -> io::Error {
    io::Error::new(
        source.kind(),
        ObservationFailure {
            operation,
            source,
            subsequent: None,
        },
    )
}

fn combine(first: io::Result<()>, subsequent: io::Result<()>) -> io::Result<()> {
    match (first, subsequent) {
        (Err(source), Err(subsequent)) => Err(io::Error::new(
            source.kind(),
            ObservationFailure {
                operation: "allocator observation",
                source,
                subsequent: Some(subsequent),
            },
        )),
        (Err(error), _) | (_, Err(error)) => Err(error),
        (Ok(()), Ok(())) => Ok(()),
    }
}

fn observe(phase: &str, started: Instant) -> io::Result<()> {
    let unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_millis();
    let report = capture_jemalloc()?;
    let mut stderr = io::stderr().lock();
    let result = (|| {
        writeln!(
            stderr,
            "allocator-observation start profile=jemalloc pid={} phase={phase} unix_ms={unix_ms} elapsed_ms={} bytes={}",
            std::process::id(),
            started.elapsed().as_millis(),
            report.len(),
        )?;
        stderr.write_all(&report)?;
        writeln!(
            stderr,
            "\nallocator-observation end profile=jemalloc pid={} phase={phase}",
            std::process::id(),
        )?;
        stderr.flush()
    })();
    result.map_err(|error| context("write allocator observation to stderr", error))
}

/// The allocator's versioned JSON statistics, all arenas, preserved without assuming a
/// fixed schema or deriving figures from them.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn capture_jemalloc() -> io::Result<Vec<u8>> {
    if !producer_allocator_installed() {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "the jemalloc observation profile requires the producer allocator to be installed",
        ));
    }
    let mut report = Vec::new();
    let mut options = tikv_jemalloc_ctl::stats_print::Options::default();
    options.json_format = true;
    tikv_jemalloc_ctl::stats_print::stats_print(&mut report, options)
        .map_err(|error| context("jemalloc stats print", error))?;
    Ok(report)
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn capture_jemalloc() -> io::Result<Vec<u8>> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "the selected jemalloc allocator observation profile requires GNU/Linux",
    ))
}

/// Whether jemalloc is the allocator serving this process. The check allocates once and
/// sees whether this thread's jemalloc allocation counter moved; a process on another
/// allocator leaves the counter still, and its statistics would describe nothing.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn producer_allocator_installed() -> bool {
    static INSTALLED: OnceLock<bool> = OnceLock::new();
    *INSTALLED.get_or_init(|| {
        let Ok(counter) = tikv_jemalloc_ctl::thread::allocatedp::read() else {
            return false;
        };
        let before = counter.get();
        let probe = std::hint::black_box(Box::new([0_u8; 4096]));
        let after = counter.get();
        drop(probe);
        after > before
    })
}

/// The allocator's own live and resident byte totals, for the per-stage memory record.
///
/// One statistics-epoch advance and two counter reads, with no thread, stream or text,
/// made at every memory record whether or not a profile is selected. The counters merge
/// every arena and are not an atomic snapshot. Live bytes are the bytes of allocations
/// not yet freed. Free bytes are the resident bytes beyond them: freed memory the
/// allocator still holds in dirty pages, fragmented extents and its own metadata. Absent
/// when the producer allocator is not the one serving the process.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub(crate) fn allocator_totals() -> Option<crate::memory_record::AllocatorMemory> {
    use tikv_jemalloc_ctl::{epoch, stats};

    if !producer_allocator_installed() {
        return None;
    }
    epoch::advance().expect("INVARIANT: the installed jemalloc accepts a statistics epoch advance");
    let live = stats::allocated::read()
        .expect("INVARIANT: the installed jemalloc was built with statistics");
    let resident = stats::resident::read()
        .expect("INVARIANT: the installed jemalloc was built with statistics");
    let bytes = |count: usize| u64::try_from(count).unwrap_or(u64::MAX);
    Some(crate::memory_record::AllocatorMemory {
        live_bytes: bytes(live),
        free_bytes: bytes(resident).saturating_sub(bytes(live)),
    })
}

/// A target without the producer allocator offers no such totals, so the record carries none.
#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub(crate) fn allocator_totals() -> Option<crate::memory_record::AllocatorMemory> {
    None
}

/// Return every arena's free pages to the system now, instead of at the allocator's
/// next decay. Does nothing when the producer allocator is not serving the process.
///
/// # Panics
/// Panics when the installed jemalloc rejects the purge request, which means the
/// allocator is not the version this workspace builds.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub(crate) fn purge_free_pages() {
    /// `arena.<MALLCTL_ARENAS_ALL>.purge`: purge every arena.
    const PURGE_ALL_ARENAS: &std::ffi::CStr = c"arena.4096.purge";
    if !producer_allocator_installed() {
        return;
    }
    // SAFETY: the name is NUL-terminated. The control is a void control, so jemalloc
    // requires null input and output pointers and zero lengths, which are passed. Purging
    // is MT-safe and exposes no live allocation.
    let status = unsafe {
        tikv_jemalloc_sys::mallctl(
            PURGE_ALL_ARENAS.as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
        )
    };
    assert_eq!(
        status, 0,
        "INVARIANT: the installed jemalloc accepts a purge of all arenas"
    );
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
pub(crate) fn purge_free_pages() {}
