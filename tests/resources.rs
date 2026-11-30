use lean_audit::resources::{children_peak_bytes, peak_rss_bytes, track_children};

const CHILD_BYTES: usize = 300_000_000;

#[test]
fn peak_rss_is_reported() {
    let bytes = peak_rss_bytes().expect("peak memory available on this platform");
    assert!(bytes > 1_000_000, "a running test binary uses more than 1 MB, got {bytes}");
}

/// Only runs as the child of `a_child_process_peak_is_reported`: touches 300 MB so it counts as resident.
#[test]
fn allocating_child() {
    if std::env::var_os("LEAN_AUDIT_ALLOCATE").is_none() {
        return;
    }
    let mut v = vec![0u8; CHILD_BYTES];
    for i in (0..v.len()).step_by(4096) {
        v[i] = 1;
    }
    std::hint::black_box(&v);
}

#[test]
fn a_child_process_peak_is_reported() {
    track_children();
    let st = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "allocating_child", "--test-threads", "1"])
        .env("LEAN_AUDIT_ALLOCATE", "1")
        .output()
        .unwrap();
    assert!(st.status.success(), "{}", String::from_utf8_lossy(&st.stderr));
    let child = children_peak_bytes().expect("child peak available on this platform");
    assert!(child >= CHILD_BYTES as u64, "the child touched {CHILD_BYTES} bytes, got {child}");
    assert!(peak_rss_bytes().unwrap() < CHILD_BYTES as u64, "this process itself stays small");
}
