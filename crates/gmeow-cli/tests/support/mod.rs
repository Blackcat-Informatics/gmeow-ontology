//! Helpers shared by the integration tests of this crate.

/// Registers the staged bundle with the library once per test binary. The library
/// does not embed it, so an integration test reads the file `build.rs` resolved.
pub fn register_test_bundle() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let bytes = std::fs::read(env!("GMEOW_BUNDLE_PATH"))
            .expect("read the staged bundle; run `make check` to materialize it");
        gmeow_cli::register_shipped_bundle(Box::leak(bytes.into_boxed_slice()));
    });
}
