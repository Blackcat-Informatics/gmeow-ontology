// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

//! JavaScript host inputs for SPARQL in the browser engines.

#![cfg(target_arch = "wasm32")]

use purrdf::sparql::host_source::{self, HostSource};
use std::io;
use std::rc::Rc;

use gmeow_gts_profile::replay_import;
use purrdf_lex::cbor::ReplayStorage;
use wasm_bindgen::{JsCast, JsError};

#[derive(Debug)]
struct BrowserHost;

impl HostSource for BrowserHost {
    fn unix_millis(&self) -> f64 {
        js_sys::Date::now()
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "each Math.random draw scaled by 2^32 is in the u32 range"
    )]
    fn entropy_seed(&self) -> u64 {
        let word = || u64::from((js_sys::Math::random() * 4_294_967_296.0) as u32);
        (word() << 32) | word()
    }
}

/// Install the browser host source for one WebAssembly instance.
///
/// # Errors
/// Returns an error if the instance has already installed a source.
pub fn install() -> Result<(), JsError> {
    host_source::install(&BrowserHost).map_err(|error| JsError::new(&error.to_string()))
}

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

/// Scratch the JavaScript host owns. Its bytes live in the host's memory, never in
/// WebAssembly linear memory.
///
/// The host object exposes `len() -> number`, `readInto(position, view) -> number` (fills
/// `view` from `position` and returns the byte count, zero at the end), `writeAt(position,
/// bytes)` (copies `bytes`, growing the object when needed) and `finish()`. A view is valid
/// only for the duration of the call.
#[::wasm_bindgen::prelude::wasm_bindgen]
extern "C" {
    type HostScratch;

    #[::wasm_bindgen::prelude::wasm_bindgen(method, catch)]
    fn len(this: &HostScratch) -> Result<f64, wasm_bindgen::JsValue>;

    #[::wasm_bindgen::prelude::wasm_bindgen(method, catch, js_name = "readInto")]
    fn read_into(
        this: &HostScratch,
        position: f64,
        view: &mut [u8],
    ) -> Result<f64, wasm_bindgen::JsValue>;

    #[::wasm_bindgen::prelude::wasm_bindgen(method, catch, js_name = "writeAt")]
    fn write_at(
        this: &HostScratch,
        position: f64,
        bytes: &[u8],
    ) -> Result<(), wasm_bindgen::JsValue>;

    #[::wasm_bindgen::prelude::wasm_bindgen(method, catch)]
    fn finish(this: &HostScratch) -> Result<(), wasm_bindgen::JsValue>;
}

fn host_failure(error: &wasm_bindgen::JsValue) -> io::Error {
    io::Error::other(format!("host scratch: {error:?}"))
}

/// A seekable view of one host scratch object; only the position lives here.
struct JsScratch {
    host: HostScratch,
    position: u64,
}

impl JsScratch {
    // Positions stay below 2^53, the range a JavaScript number holds exactly.
    #[allow(clippy::cast_precision_loss, reason = "positions stay below 2^53")]
    fn at(position: u64) -> f64 {
        position as f64
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the host reports a non-negative integral count below 2^53"
    )]
    fn count(value: f64) -> u64 {
        value as u64
    }
}

impl io::Read for JsScratch {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let read = self
            .host
            .read_into(Self::at(self.position), buffer)
            .map_err(|error| host_failure(&error))?;
        let read = usize::try_from(Self::count(read))
            .map_err(|_| io::Error::other("host scratch read exceeds the buffer"))?;
        if read > buffer.len() {
            return Err(io::Error::other("host scratch read exceeds the buffer"));
        }
        self.position += read as u64;
        Ok(read)
    }
}

impl io::Write for JsScratch {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        self.host
            .write_at(Self::at(self.position), buffer)
            .map_err(|error| host_failure(&error))?;
        self.position += buffer.len() as u64;
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl io::Seek for JsScratch {
    fn seek(&mut self, target: io::SeekFrom) -> io::Result<u64> {
        let next = match target {
            io::SeekFrom::Start(offset) => Some(offset),
            io::SeekFrom::End(delta) => {
                let length = self.host.len().map_err(|error| host_failure(&error))?;
                Self::count(length).checked_add_signed(delta)
            }
            io::SeekFrom::Current(delta) => self.position.checked_add_signed(delta),
        };
        self.position = next
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek before byte zero"))?;
        Ok(self.position)
    }
}

impl ReplayStorage for JsScratch {
    fn finish(&mut self) -> io::Result<()> {
        self.host.finish().map_err(|error| host_failure(&error))
    }
}

/// Install the JavaScript host's scratch opener for this WebAssembly instance.
///
/// `opener` is a function returning a fresh scratch object (see the host contract above)
/// on every call.
///
/// # Errors
/// Returns an error when `opener` is not a function.
pub fn install_scratch(opener: wasm_bindgen::JsValue) -> Result<(), JsError> {
    let opener: js_sys::Function = opener
        .dyn_into()
        .map_err(|_| JsError::new("the scratch opener must be a function"))?;
    replay_import::install_host(Rc::new(move || {
        let host = opener
            .call0(&wasm_bindgen::JsValue::NULL)
            .map_err(|error| host_failure(&error))?;
        // The host object is a duck-typed contract with no JavaScript class to test against.
        let host: HostScratch = host.unchecked_into();
        Ok(Box::new(JsScratch { host, position: 0 }) as replay_import::Scratch)
    }));
    Ok(())
}
