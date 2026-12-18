fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/acl.c");
        cc::Build::new()
            .file("src/acl.c")
            .compile("agr_platform_acl");
    }
}
