use lean_audit::resources::peak_rss_bytes;

#[test]
fn peak_rss_is_reported() {
    let bytes = peak_rss_bytes().expect("peak memory available on this platform");
    assert!(bytes > 1_000_000, "a running test binary uses more than 1 MB, got {bytes}");
}
