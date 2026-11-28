use std::path::{Path, PathBuf};

/// The plain fixture (lakefile.lean, no Comparator file, no paper), with its committed `.ilean` files put where
/// `lake build` would.
pub fn plain_dir() -> PathBuf {
    let dir = Path::new("fixtures/plain");
    for f in ["Plain.ilean", "Plain/Basic.ilean", "Plain/Main.ilean", "Plain/Shapes.ilean"] {
        let built = dir.join(".lake/build/lib/lean").join(f);
        if !built.exists() {
            std::fs::create_dir_all(built.parent().unwrap()).unwrap();
            std::fs::copy(Path::new("tests/fixtures/plain").join(f), &built).unwrap();
        }
    }
    dir.to_path_buf()
}
