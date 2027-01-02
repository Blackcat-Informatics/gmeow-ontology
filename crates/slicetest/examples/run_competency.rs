//! Disposable study: run the competency questions of one slice.
fn main() {
    let root = gmeow_slicetest::paths::repo_root();
    for spec in std::env::args().skip(1) {
        match gmeow_slicetest::exec::check_competency_file(&root, &root.join(&spec)) {
            Ok(count) => println!("{spec}: {count} questions passed"),
            Err(error) => println!("{spec}: FAILED {error}"),
        }
    }
}
