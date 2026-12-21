fn main() {
    // Google Play requires 16 KB ELF LOAD-segment alignment on 64-bit Android
    // ABIs (Android 15+ / API 35+). Emit linker flags here because Tauri's
    // Android CLI overrides `CARGO_TARGET_*_RUSTFLAGS` in the Gradle environment.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("android") {
        let arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
        if arch == "aarch64" || arch == "x86_64" {
            println!("cargo:rustc-link-arg=-Wl,-z,max-page-size=16384");
            println!("cargo:rustc-link-arg=-Wl,-z,common-page-size=16384");
        }
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        let pipewire = pkg_config::Config::new()
            .atleast_version("0.3.50")
            .probe("libpipewire-0.3")
            .expect("Linux studio requires libpipewire-0.3 development headers");
        println!("cargo:rerun-if-changed=src/studio/output.c");
        println!("cargo:rerun-if-changed=studio/tauri.conf.json");
        println!("cargo:rerun-if-changed=../public/vtuber/studio");
        cc::Build::new()
            .opt_level(2)
            .includes(pipewire.include_paths)
            .file("src/studio/output.c")
            .compile("studio_output");
    }
    tauri_build::build();
}
