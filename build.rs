//! Bake versi rustc saat build ke ASUMA_RUSTC_VERSION (dipakai .ping).
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let version = std::process::Command::new(rustc)
        .arg("--version")
        .output()
        .ok()
        .and_then(|out| {
            let text = String::from_utf8_lossy(&out.stdout).to_string();
            text.split_whitespace().nth(1).map(|v| v.to_string())
        })
        .unwrap_or_default();
    println!("cargo:rustc-env=ASUMA_RUSTC_VERSION={version}");
}
