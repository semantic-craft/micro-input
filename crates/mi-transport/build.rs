fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        cc::Build::new()
            .file("src/discovery.c")
            .file("src/hid_macos.c")
            .compile("mi_discovery");
        println!("cargo:rustc-link-lib=framework=IOKit");
        println!("cargo:rustc-link-lib=framework=CoreFoundation");
    }
    println!("cargo:rerun-if-changed=src/discovery.c");
    println!("cargo:rerun-if-changed=src/hid_macos.c");
}
