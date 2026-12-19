fn main() {
    println!("cargo:rerun-if-changed=src/native.mm");
    println!("cargo:rerun-if-changed=src/photo_encoder.mm");
    let qt = qt_build_utils::QtBuild::new(vec!["Core".into(), "Gui".into()])
        .expect("Qt Gui installation");
    let mut build = cc::Build::new();
    build
        .cpp(true)
        .std("c++20")
        .file("src/native.mm")
        .file("src/photo_encoder.mm");
    for path in qt.include_paths() {
        build.include(path);
    }
    for path in qt.framework_paths() {
        build.flag(format!("-F{}", path.display()));
    }
    qt.cargo_link_libraries(&mut build);
    build.compile("agr_media_native");
    for framework in [
        "AVFoundation",
        "CoreFoundation",
        "CoreGraphics",
        "CoreMedia",
        "CoreML",
        "CoreVideo",
        "Foundation",
        "ImageIO",
    ] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}
