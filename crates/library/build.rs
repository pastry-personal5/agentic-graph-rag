fn main() {
    println!("cargo:rerun-if-changed=src/native.cpp");
    cc::Build::new()
        .cpp(true)
        .std("c++20")
        .file("src/native.cpp")
        .compile("agr_library_native");
    println!("cargo:rustc-link-lib=curl");
}
