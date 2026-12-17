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
        "qml/MainWindow.qml",
        "qml/CallLimitField.qml",
        "qml/JobCalls.qml",
        "qml/MainMenu.qml",
        "qml/Sidebar.qml",
        "qml/SettingsWindow.qml",
        "qml/SettingsGeneral.qml",
        "qml/SettingsBackends.qml",
        "qml/OllamaSettingsSheet.qml",
        "qml/OmlxSettingsSheet.qml",
        "qml/LayoutSettings.qml",
        "qml/SettingsTasks.qml",
        "qml/SettingsPermissions.qml",
        "qml/SettingsThrottling.qml",
        "qml/Workspace.qml",
        "qml/BrowseTimeline.qml",
        "qml/BrowseCapture.qml",
        "qml/BrowseRow.qml",
        "qml/BrowseDetails.qml",
        "qml/RemoveItemSheet.qml",
        "qml/RemovedItems.qml",
        "qml/ResizeDivider.qml",
        "qml/BottomPane.qml",
        "qml/LibraryActivity.qml",
        "qml/LibraryUpgrade.qml",
        "qml/ImportDuplicates.qml",
        "qml/ImportHistory.qml",
        "qml/ImportHistoryDeleteDialog.qml",
        "qml/AnalyzeProgress.qml",
        "qml/AnalyzeSetup.qml",
        "qml/ImportProgress.qml",
        "qml/ImportSetup.qml",
        "qml/UpdateSetup.qml",
        "qml/UpdateProgress.qml",
        "qml/ViewerIssues.qml",
        "qml/JobCancelSheet.qml",
        "qml/JobControls.qml",
        "qml/JobList.qml",
        "qml/JobRows.qml",
        "qml/JobText.qml",
        "qml/ProblemList.qml",
        "qml/GooglePhotosBrowser.qml",
        "qml/SlideshowBar.qml",
        "qml/ShellButton.qml",
        "qml/ShellField.qml",
        "qml/ShellCheckBox.qml",
    ]))
    // The default watches the whole repository, including `target`, so every build is stale.
    .crate_include_root(None)
    .qt_module("Network")
    .qt_module("Quick")
    .file("src/search_controller.rs")
    .qrc_resources(
        [
            "search", "browse", "graph", "import", "update", "analyze", "review", "settings",
            "photos", "general", "backends", "web", "keyboard", "add", "folder", "remove", "trash",
        ]
        .into_iter()
        .flat_map(|icon| {
            [
                format!("qml/icons/{icon}.png"),
                format!("qml/icons/{icon}@2x.png"),
            ]
        })
        .collect::<Vec<_>>(),
    );
    builder = builder.qrc_resources([
        "qml/preview/seongsan.jpg",
        "qml/preview/lighthouse.jpg",
        "qml/preview/trail.jpg",
        "qml/preview/camellias.jpg",
        "qml/preview/harbor.jpg",
    ]);
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        builder = builder
            .file("src/browse_controller.rs")
            .file("src/browse_images.rs")
            .cpp_file("src/browse_images.cpp")
            .include_dir("src")
            .file("src/job_controller.rs")
            .file("src/library_controller.rs")
            .file("src/settings_controller.rs")
            .file("src/viewer_controller.rs")
            .file("src/webengine.rs")
            .qt_module("WebEngineQuick")
            .cpp_file("src/open_panel.mm")
            .cpp_file("src/local_library/macos.cpp")
            .cpp_file("src/takeout_import/media.mm");
        println!("cargo:rerun-if-changed=src/browse_images.h");
        println!("cargo:rustc-link-lib=curl");
        for framework in [
            "AppKit",
            "CoreFoundation",
            "AVFoundation",
            "CoreGraphics",
            "CoreMedia",
            "Foundation",
            "ImageIO",
        ] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
    }
    builder.build();
}
