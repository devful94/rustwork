fn main() {
    // Re-run only if manifest changes.
    println!("cargo:rerun-if-changed=app.manifest");

    #[cfg(target_os = "windows")]
    {
        // Embed Windows PerMonitorV2 DPI-awareness manifest directly via MSVC linker when available.
        let manifest_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("app.manifest");
        if manifest_path.exists() {
            let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
            if target_env == "msvc" {
                println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
                println!(
                    "cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}",
                    manifest_path.display()
                );
                println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:level='asInvoker' uiAccess='false'");
            }
        }
    }
}
