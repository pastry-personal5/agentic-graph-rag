use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn main() {
    let mut builder = CxxQtBuilder::new_qml_module(QmlModule::new("AgenticGraphRag").qml_files([
        "qml/Main.qml",
        "qml/ScaffoldWindow.qml",
        "qml/SearchPreview.qml",
        "qml/LibrarySetup.qml",
        "qml/LibraryConfirmation.qml",
        "qml/FindPhotos.qml",
        "qml/PhotoResult.qml",
    ]))
    .qt_module("Network")
    .qt_module("Quick")
    .file("src/search_controller.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        builder = builder
            .file("src/library_controller.rs")
            .cpp_file("src/local_library/macos.cpp");
        println!("cargo:rustc-link-lib=curl");
        println!("cargo:rustc-link-lib=framework=Security");
        println!("cargo:rustc-link-lib=framework=CoreFoundation");
    }
    builder.build();
}
