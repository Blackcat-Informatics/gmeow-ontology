// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! Shared entry point for wall-clock benchmarks with required filter matches.

#[doc(hidden)]
pub use thin_rust_testkit as testkit;

/// Defines `main` for a bench target from its registration functions.
///
/// Each function takes `&mut thin_rust_testkit::bench::Bench`. The process fails when a
/// filter is given and no benchmark matches it, so a mistyped name is not a silent pass.
#[macro_export]
macro_rules! benchmark_main {
    ($($register:path),+ $(,)?) => {
        fn main() -> std::process::ExitCode {
            use std::process::ExitCode;
            use std::sync::atomic::{AtomicBool, Ordering};
            use $crate::testkit::bench::{self, Arguments, Bench, Mode};

            static SELECTED: AtomicBool = AtomicBool::new(false);

            fn register() {
                let mut bench = Bench::default().configure_from_args();
                $($register(&mut bench);)+
                SELECTED.store(!bench.outcomes().is_empty(), Ordering::Relaxed);
            }

            let status = bench::main(option_env!("CARGO_TARGET_TMPDIR"), &[register]);
            if status == ExitCode::SUCCESS
                && !SELECTED.load(Ordering::Relaxed)
                && let Ok(arguments) = Arguments::from_env()
                && matches!(arguments.mode, Mode::Benchmark | Mode::Test)
                && !arguments.filters.is_empty()
            {
                eprintln!("No benchmark matched the filter. Use --list to see benchmark names.");
                return ExitCode::FAILURE;
            }
            status
        }
    };
}
