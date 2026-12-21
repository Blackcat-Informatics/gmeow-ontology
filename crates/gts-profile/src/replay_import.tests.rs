// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. <paudley@blackcatinformatics.ca>
// SPDX-License-Identifier: AGPL-3.0-only

use super::*;
use std::cell::Cell;
use std::io::{Read, Seek, SeekFrom, Write};

/// Every scratch object the importer stages through comes from the installed host
/// opener, so a host that owns the memory sees the whole staging traffic.
#[test]
fn import_draws_every_scratch_object_from_the_installed_host() {
    let opened = Rc::new(Cell::new(0_usize));
    let counter = Rc::clone(&opened);
    install_host(Rc::new(move || {
        counter.set(counter.get() + 1);
        Ok(Box::new(MemoryScratch(Cursor::default())) as Scratch)
    }));
    let empty = import_selected(&[], &[], GtsBlobLimits::new(0, 0));
    assert!(empty.is_err(), "an empty stream is not a bundle");
    assert!(
        opened.get() >= 4,
        "three accepted-row streams and the native quad stream open from the host"
    );
}

/// A finished scratch object releases its bytes and can be rewound and reused.
#[test]
fn memory_scratch_round_trips_and_releases_on_finish() {
    let mut scratch = MemoryScratch(Cursor::default());
    scratch.write_all(b"abcdef").expect("write scratch");
    scratch.seek(SeekFrom::Start(2)).expect("seek");
    let mut window = [0; 3];
    scratch.read_exact(&mut window).expect("read");
    assert_eq!(&window, b"cde");
    scratch.finish().expect("finish");
    assert_eq!(scratch.seek(SeekFrom::End(0)).expect("end"), 0);
}
