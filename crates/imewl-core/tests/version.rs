//! 共享版本算法的测试入口：`build/version.rs` 内的 `#[cfg(test)] mod tests` 由此编译运行。
#[allow(dead_code)]
#[path = "../../../build/version.rs"]
mod version;

#[test]
fn shared_version_module_is_linked() {
    let info = version::compute_version(&version::GitProbe::default(), None);
    assert_eq!(info.version, "0.0.0");
}
