use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Puts a fixture's committed `.ilean` where `lake build` would. Written aside and renamed, and refreshed whenever
/// the committed file changes, so a test running in parallel never reads a half-copied or stale file.
pub fn place_built(fixture: &str, ilean: &str) {
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let src = Path::new("tests/fixtures").join(fixture).join(ilean);
    let dst = Path::new("fixtures").join(fixture).join(".lake/build/lib/lean").join(ilean);
    let want = std::fs::read(&src).unwrap();
    if std::fs::read(&dst).ok().as_deref() == Some(want.as_slice()) {
        return;
    }
    std::fs::create_dir_all(dst.parent().unwrap()).unwrap();
    let tmp = dst.with_extension(format!("ilean.{}", std::process::id()));
    std::fs::write(&tmp, &want).unwrap();
    std::fs::rename(&tmp, &dst).unwrap();
}

/// The slop fixture: one planted defect per check, with a Comparator file and a paper.
#[allow(dead_code)]
pub fn slop_dir() -> PathBuf {
    place_built("slop", "Slop.ilean");
    PathBuf::from("fixtures/slop")
}

/// The plain fixture (lakefile.lean, no Comparator file, no paper).
#[allow(dead_code)]
pub fn plain_dir() -> PathBuf {
    for f in ["Plain.ilean", "Plain/Basic.ilean", "Plain/Main.ilean", "Plain/Shapes.ilean"] {
        place_built("plain", f);
    }
    PathBuf::from("fixtures/plain")
}
