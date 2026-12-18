fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/native.cpp");
        cc::Build::new()
            .cpp(true)
            .std("c++20")
            .file("src/native.cpp")
            .compile("agr_places_native");
        println!("cargo:rustc-link-lib=curl");
    }
}
