use std::{env, path::PathBuf};

fn main() {
    // Listing the app's commands makes Tauri generate an `allow-<command>`
    // permission for each, and deny any command a capability doesn't grant
    // (technical design, section 10).
    let manifest = tauri_build::AppManifest::new().commands(&[
        "app_version",
        "open_link",
        "open_notices",
        "add_folder",
        "folders",
        "remove_folder",
        "photos",
        "view_settings",
        "set_sort",
        "set_thumbnail_size",
        "set_sidebar_width",
        "show_thumbnails",
        "change_photos",
        "enhancing",
        "enhance_downloading",
        "stop_downloads",
        "start_over",
        "deleting",
        "delete_photos",
        "photo_notices",
        "show_kept_files",
        "tag_choices",
        "tags",
        "tag_photos",
        "search_photos",
        "review_photos",
        "review_counts",
        "review_cloud",
        "new_photos",
        "dismiss_new_photos",
        "new_photos_review",
        "download_ahead",
        "download_photos",
        "set_marked",
        "unmark_photos",
        "undo",
        "redo",
        "show_in_folder",
        "open_in_default_app",
        "opening",
        "photos_chosen",
        "photo_details",
        "selection_summary",
        "open_photo",
        "close_photo",
        "editor_region",
        "crop_aspect",
        "view_photo",
        "view_region",
        "close_viewer",
        "edit_photo",
        "step_edit",
        "revert_photo",
        "resolve_outside_change",
        "export_start",
        "choose_export_folder",
        "copy_edits",
        "copied_edits",
        "paste_edits",
        "presets",
        "preset_source",
        "save_preset",
        "rename_preset",
        "delete_preset",
        "apply_preset",
        "preset_preview",
        "export_photos",
        "stop_export",
        "show_exported",
        "dev_options",
        "text_scale",
        "region",
        "welcome",
        "welcome_add_folder",
        "welcome_choose_cache",
        "finish_welcome",
        "settings_page",
        "cache_size",
        "set_export_defaults",
        "set_check_for_updates",
        "update_status",
        "check_for_updates",
        "install_update",
        "cancel_update",
        "put_off_update",
        "restart_to_update",
        "update_saved",
        "open_release_notes",
        "reviewing",
        "open_seura_folder",
        "move_cache",
        "clear_cache",
        "cleanup_preview",
        "clean_up",
        "library_showing",
        "check_render",
        "finish_render_check",
        "finish_quit",
        "measure_elapsed",
        "scan_progress",
        "measure_report",
    ]);

    // tauri-build would embed the Windows application manifest into the app
    // binary only, and test binaries then fail to start because they lack the
    // Common Controls v6 dependency. Embedding it through the linker instead
    // covers every binary, tests included.
    let mut windows = tauri_build::WindowsAttributes::new();
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        windows = tauri_build::WindowsAttributes::new_without_app_manifest();
        let path =
            PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("windows-app-manifest.xml");
        println!("cargo:rerun-if-changed={}", path.display());
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", path.display());
    }

    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(manifest)
            .windows_attributes(windows),
    )
    .expect("failed to run the Tauri build script");
}
