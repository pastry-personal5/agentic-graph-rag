use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn main() {
    CxxQtBuilder::new_qml_module(QmlModule::new("AgenticGraphRag").qml_files([
        "qml/Main.qml",
        "qml/FindPhotos.qml",
        "qml/PhotoResult.qml",
    ]))
    .qt_module("Network")
    .qt_module("Quick")
    .file("src/search_controller.rs")
    .build();
}
