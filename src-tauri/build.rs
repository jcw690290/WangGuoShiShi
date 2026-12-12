fn main() {
    // The mobile entry point needs a cdylib. On Windows an empty export
    // list otherwise makes MinGW export all Rust symbols, overflowing PE ordinals.
    if std::env::var("TARGET").unwrap().ends_with("-windows-gnu") {
        println!("cargo:rustc-cdylib-link-arg=-Wl,--exclude-all-symbols");
    }
    tauri_build::build()
}
