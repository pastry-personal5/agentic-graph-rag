fn main() {
    println!("cargo:rerun-if-changed=src/compose.mm");
    cc::Build::new()
        .cpp(true)
        .std("c++20")
        .file("src/compose.mm")
        .compile("agr_takeout_native");
    println!("cargo:rustc-link-lib=framework=Foundation");
}
