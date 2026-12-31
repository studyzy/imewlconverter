// SPDX-License-Identifier: LicenseRef-PerryLink-GPLNC-1.0
// Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)
// Licensed under GPLNC-1.0 (PerryLink edition, revised 2026-12-21).
// See LICENSE and NOTICE for the full terms; there is NO WARRANTY.
//! 版本注入与 Windows PE 资源：版本算法集中在共享 `build/version.rs`，Windows 下额外嵌入应用图标与版本信息。
#[path = "../../build/version.rs"]
mod version;

fn main() {
    let info = version::run();
    // 编译 Slint 视图；`slint::include_modules!()` 由主线程在 crate 内接线。
    slint_build::compile_with_config(
        "ui/main-window.slint",
        slint_build::CompilerConfiguration::new().with_edition((1, 19)),
    )
    .expect("编译 ui/main-window.slint 失败");

    // 按目标平台而非构建机平台判断（支持交叉构建 Windows 时同样嵌入图标与版本资源）
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_windows_resources(&info);
    }
}

/// 将四段数值版本 `X.Y.Z.0` 打包为 winresource 的 `MAJOR<<48 | MINOR<<32 | PATCH<<16 | RELEASE`。
fn pack_file_version(assembly_version: &str) -> u64 {
    let mut packed = 0u64;
    for (i, part) in assembly_version.split('.').take(4).enumerate() {
        let word: u64 = part.parse().unwrap_or(0);
        packed |= (word & 0xffff) << (48 - i * 16);
    }
    packed
}

fn embed_windows_resources(info: &version::VersionInfo) {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR")
        .unwrap_or_else(|_| ".".to_string())
        .replace('\\', "/");
    let icon_path = format!("{manifest_dir}/ui/app-icon.ico");
    println!("cargo:rerun-if-changed={icon_path}");

    let packed_version = pack_file_version(&info.assembly_version());
    let mut res = winresource::WindowsResource::new();
    res.set_icon(&icon_path)
        .set("FileDescription", "深蓝词库转换")
        .set("ProductName", "深蓝词库转换")
        .set("CompanyName", "studyzy")
        .set("OriginalFilename", "深蓝词库转换.exe")
        .set("InternalName", "imewlconverter-gui")
        .set(
            "LegalCopyright",
            "Copyright (C) 2010-2027 studyzy (深蓝, 曾毅)",
        )
        .set("FileVersion", &info.version)
        .set("ProductVersion", &info.version)
        .set_version_info(winresource::VersionInfo::FILEVERSION, packed_version)
        .set_version_info(winresource::VersionInfo::PRODUCTVERSION, packed_version)
        .set_version_info(winresource::VersionInfo::FILETYPE, 1);
    res.compile().expect("嵌入 Windows 图标与版本资源失败");
}
