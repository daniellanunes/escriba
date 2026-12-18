fn main() {
    println!("cargo:rustc-env=TARGET_TRIPLE={}", std::env::var("TARGET").expect("TARGET"));
    // No macOS o som do sistema e a detecção usam um ajudante em Swift
    // (macos/escriba-mac.swift). Ele é compilado aqui, antes do tauri-build,
    // porque o Tauri confere que o `externalBin` existe e o põe dentro do .app.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        build_mac_helper();
    }
    tauri_build::build()
}

fn build_mac_helper() {
    let src = "macos/escriba-mac.swift";
    println!("cargo:rerun-if-changed={src}");
    let target = std::env::var("TARGET").expect("TARGET");
    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        _ => "x86_64",
    };
    std::fs::create_dir_all("binaries").expect("pasta binaries");
    let out = format!("binaries/escriba-mac-{target}");
    let status = std::process::Command::new("xcrun")
        .args(["swiftc", "-O", "-target", &format!("{arch}-apple-macos14.2"), "-o", &out, src])
        .status()
        .expect("não achei o swiftc: instale as Command Line Tools do Xcode (xcode-select --install)");
    assert!(status.success(), "falha ao compilar {src}");
}
