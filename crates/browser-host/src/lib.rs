// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! JavaScript host inputs for SPARQL in the browser engines.
//!
//! The host bindings exist only on `wasm32`; the macros that export them from a
//! `#[wasm_bindgen]` module are available on every target, so a module's native build
//! keeps the same exported surface.

#[cfg(target_arch = "wasm32")]
mod host;

#[cfg(target_arch = "wasm32")]
pub use host::{install, install_scratch};

/// Register the SPARQL host at startup in a WebAssembly module that evaluates queries.
#[macro_export]
macro_rules! install_sparql_host_on_start {
    () => {
        /// Install the evaluator's clock and entropy when the module starts.
        ///
        /// # Errors
        /// Returns an error if the instance has already installed a source.
        #[::wasm_bindgen::prelude::wasm_bindgen(start, private)]
        fn install_sparql_host() -> Result<(), ::wasm_bindgen::JsError> {
            $crate::install()
        }
    };
}

/// Export `install_scratch` from a `#[wasm_bindgen]` module: install the JavaScript host's
/// scratch opener for the WebAssembly instance. A native build exports the same function and
/// refuses it, because only the WebAssembly build has a JavaScript host.
#[macro_export]
macro_rules! export_install_scratch {
    () => {
        /// Install the JavaScript host's scratch opener before any bundle is read.
        ///
        /// `opener` is a function returning a fresh host-owned scratch object on every call; the
        /// bundle import stages its frames, rows and quads in those objects, so none of that
        /// scratch occupies linear memory. The package entry installs the host's opener from
        /// `ready`.
        ///
        /// # Errors
        ///
        /// Throws a JS exception when `opener` is not a function, or when called outside the
        /// WebAssembly build, which has no JavaScript host.
        #[::wasm_bindgen::prelude::wasm_bindgen]
        pub fn install_scratch(
            opener: ::wasm_bindgen::JsValue,
        ) -> Result<(), ::wasm_bindgen::JsError> {
            #[cfg(target_arch = "wasm32")]
            {
                $crate::install_scratch(opener)
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = opener;
                Err(::wasm_bindgen::JsError::new(
                    "the scratch host exists only in the WebAssembly build",
                ))
            }
        }
    };
}
