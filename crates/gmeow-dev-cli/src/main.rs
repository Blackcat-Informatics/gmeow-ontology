// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! The `gmeow-dev` binary entrypoint.

// The producer runs for an hour on hosted runners and frees stage products into
// per-thread arenas. jemalloc returns freed pages on its own thread, so the resident size
// follows the live data instead of the high-water mark of every arena; the pipeline's
// memory records and purge read this allocator. This is the only installer of it.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[global_allocator]
static ALLOCATOR: gmeow_pipeline::allocator_observation::ProducerAllocator =
    gmeow_pipeline::allocator_observation::ProducerAllocator;

/// Run-time jemalloc configuration: purge freed pages from a background thread, decaying
/// dirty pages within one second and unused-but-mapped pages at once.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
#[expect(
    non_upper_case_globals,
    reason = "jemalloc looks up the exported symbol `_rjem_malloc_conf` by this exact lowercase name"
)]
#[unsafe(export_name = "_rjem_malloc_conf")]
static malloc_conf: Option<&'static u8> =
    Some(&b"background_thread:true,dirty_decay_ms:1000,muzzy_decay_ms:0\0"[0]);

fn main() {
    if let Err(error) = gmeow_cli_core::init_tracing() {
        gmeow_dev_cli::report_stage_memory_log_failure(&error);
        std::process::exit(1);
    }
    let observer = match gmeow_pipeline::allocator_observation::AllocatorObserver::start_from_env()
    {
        Ok(observer) => observer,
        Err(error) => {
            gmeow_dev_cli::report_allocator_observation_failure(&error);
            std::process::exit(1);
        }
    };
    let mut status = gmeow_dev_cli::run();
    if let Some(observer) = observer
        && let Err(error) = observer.finish()
    {
        gmeow_dev_cli::report_allocator_observation_failure(&error);
        if status == 0 {
            status = 1;
        }
    }
    std::process::exit(status);
}
