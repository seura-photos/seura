//! The Seura Photos app shell: window, commands, events, the `seura://`
//! protocol, and the updater (technical design, section 1).
//!
//! The web UI reaches the core only through the commands registered in
//! [`specta_builder`]; their TypeScript bindings are generated into
//! `ui/src/bindings.ts` (decision 0008).

mod about;
mod cache;
mod cleanup;
mod commands;
mod downloads;
mod editor;
mod exporting;
mod gpu;
mod library;
mod locale;
mod locations;
mod measure;
mod menu;
mod messages;
mod online;
mod parts;
mod presets;
mod protocol;
mod quitting;
mod settings_page;
#[cfg(any(target_os = "windows", test))]
mod shader_cache;
mod synced;
#[cfg(any(target_os = "windows", test))]
mod uninstalling;
mod updates;
mod viewer;
mod welcome;
mod window_fit;

use library::{AppSettings, Library, LibraryChanged, ScanProgress, ThumbnailsReady};
use std::sync::Mutex;
use tauri::{App, Manager, RunEvent, WebviewWindowBuilder, WindowEvent};
use tauri_specta::{Builder, Event, collect_commands, collect_events};

/// Every command the UI may call and every event it may hear. The same list
/// drives the invoke handler and the generated TypeScript bindings, so the
/// two can't drift apart.
pub fn specta_builder() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .commands(collect_commands![
            commands::app_version,
            commands::open_link,
            commands::open_notices,
            commands::add_folder,
            commands::folders,
            commands::remove_folder,
            commands::photos,
            commands::view_settings,
            commands::set_sort,
            commands::set_thumbnail_size,
            commands::set_sidebar_width,
            commands::show_thumbnails,
            commands::change_photos,
            commands::enhancing,
            commands::enhance_downloading,
            commands::stop_downloads,
            commands::start_over,
            commands::deleting,
            commands::delete_photos,
            commands::photo_notices,
            commands::show_kept_files,
            commands::tag_choices,
            commands::tags,
            commands::tag_photos,
            commands::search_photos,
            commands::review_photos,
            commands::review_counts,
            commands::review_cloud,
            commands::new_photos,
            commands::dismiss_new_photos,
            commands::new_photos_review,
            commands::download_ahead,
            commands::download_photos,
            commands::set_marked,
            commands::unmark_photos,
            commands::undo,
            commands::redo,
            commands::show_in_folder,
            commands::open_in_default_app,
            commands::opening,
            commands::photos_chosen,
            commands::photo_details,
            commands::selection_summary,
            commands::open_photo,
            commands::close_photo,
            commands::editor_region,
            commands::crop_aspect,
            commands::view_photo,
            commands::view_region,
            commands::close_viewer,
            commands::edit_photo,
            commands::step_edit,
            commands::revert_photo,
            commands::resolve_outside_change,
            commands::export_start,
            commands::choose_export_folder,
            commands::copy_edits,
            commands::copied_edits,
            commands::paste_edits,
            commands::presets,
            commands::preset_source,
            commands::save_preset,
            commands::rename_preset,
            commands::delete_preset,
            commands::apply_preset,
            commands::preset_preview,
            commands::export_photos,
            commands::stop_export,
            commands::show_exported,
            commands::dev_options,
            commands::text_scale,
            commands::region,
            commands::welcome,
            commands::welcome_add_folder,
            commands::welcome_choose_cache,
            commands::finish_welcome,
            commands::settings_page,
            commands::cache_size,
            commands::set_export_defaults,
            commands::set_check_for_updates,
            commands::update_status,
            commands::check_for_updates,
            commands::install_update,
            commands::cancel_update,
            commands::put_off_update,
            commands::restart_to_update,
            commands::update_saved,
            commands::open_release_notes,
            commands::reviewing,
            commands::open_seura_folder,
            commands::move_cache,
            commands::clear_cache,
            commands::cleanup_preview,
            commands::clean_up,
            commands::library_showing,
            commands::check_render,
            commands::finish_render_check,
            commands::finish_quit,
            commands::measure_elapsed,
            commands::scan_progress,
            commands::measure_report,
        ])
        .events(collect_events![
            ThumbnailsReady,
            LibraryChanged,
            library::EnhanceDownload,
            exporting::ExportProgress,
            ScanProgress,
            menu::MenuCommand,
            editor::EditFileChanged,
            presets::PresetsChanged,
            synced::DeletionExplained,
            quitting::QuitRequested,
            cache::CacheMoveProgress,
            updates::UpdateChanged,
            updates::UpdateSaveRequested
        ])
        // Nothing changed, as the preview draws the original (EDT-1).
        .constant(
            "NEUTRAL_SETTINGS",
            commands::RenderSettings::from(seura_render::Settings::NEUTRAL),
        )
}

/// The app's configuration and built-in files. Made in one place, since each
/// use of the macro would put another copy in the program.
fn context() -> tauri::Context {
    tauri::generate_context!()
}

/// Builds and runs the app. Called from `main`.
pub fn run() {
    // For the uninstaller: no window, only Clean up (CLN-5).
    #[cfg(target_os = "windows")]
    {
        let args: Vec<_> = std::env::args_os().skip(1).collect();
        if let Some(code) = uninstalling::run(&args) {
            std::process::exit(code);
        }
    }
    measure::start();
    let builder = specta_builder();

    // Only its Rust functions: the UI is granted none of its commands
    // (decision 0009).
    let app = tauri::Builder::default().plugin(tauri_plugin_updater::Builder::new().build());
    #[cfg(target_os = "macos")]
    let app = app.menu(menu::build);
    app.on_menu_event(|app, event| menu::handle(app, event.id().as_ref()))
        .invoke_handler(builder.invoke_handler())
        .register_uri_scheme_protocol("seura", |context, request| {
            protocol::respond(context.app_handle(), &request)
        })
        .setup(move |app| {
            builder.mount_events(app);
            // Release builds on Windows have no console; the UI says it too.
            for switch in commands::active_switches() {
                eprintln!("Developer switch on: {switch}");
            }
            let (settings, origin) = locations::load_settings(app.handle())?;
            if let Some(problem) = &settings.problem {
                eprintln!(
                    "{} is left as it is, and changes aren't saved: {problem}",
                    settings.path().display()
                );
            }
            if origin == locations::Origin::CarriedOver {
                eprintln!(
                    "Library folders carried over from Documents/Seura Photos (decision 0015)"
                );
            }
            let seura = locations::seura_folder(app.handle())?;
            let mut settings = settings;
            if locations::rename_old_default_cache(&seura, &mut settings.settings) {
                let _ = settings.save();
            }
            let cache = locations::cache_folder(&seura, &settings.settings);
            // Before the web view starts: web view folders cleared or moved
            // away from while it ran (decision 0013).
            #[cfg(target_os = "windows")]
            if cache::tidy_at_launch(&seura, &cache, &mut settings.settings.leftover_caches) {
                let _ = settings.save();
            }
            app.manage(Library::open(
                app.handle(),
                &seura,
                &cache,
                &settings.settings.library_folders,
            ));
            app.manage(AppSettings(Mutex::new(settings)));
            let first_run = origin == locations::Origin::FirstRun || welcome::forced();
            app.manage(welcome::Welcome::new(first_run));
            app.manage(updates::Updates::default());
            app.manage(editor::Editor::default());
            app.manage(exporting::Exporting::default());
            app.manage(viewer::Viewer::default());
            app.manage(presets::Presets::new(&seura));
            // Files copied into the Presets folder appear without restarting (PRE-5).
            app.state::<presets::Presets>().watch(app.handle());
            // The Edit menu's Presets submenu starts from the folder (PRE-4).
            presets::changed(app.handle());
            // Show the snapshot at once (PRF-1), then catch up with the disk.
            app.state::<Library>().start_watching(app.handle());
            // Finished thumbnails reach the UI in batches.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(library::THUMBNAILS_INTERVAL);
                    handle.state::<Library>().send_thumbnails(&handle);
                }
            });
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let library = handle.state::<Library>();
                library.launch_scan(&handle);
                let _ = LibraryChanged.emit(&handle);
                library.sweep_thumbnails();
                // A drive that's disconnected shows as unavailable and comes
                // back when it's reconnected (LIB-6), checked every few seconds.
                let mut available = library.availability();
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(4));
                    let now = library.availability();
                    if now != available {
                        if now
                            .iter()
                            .zip(&available)
                            .any(|(now, before)| *now && !before)
                        {
                            library.rescan(&handle);
                        }
                        available = now;
                        library.rewatch();
                        let _ = LibraryChanged.emit(&handle);
                    }
                }
            });
            create_main_window(app, &seura, &cache)?;
            // On the first run, Welcome asks first (SET-4).
            if !first_run {
                updates::at_launch(app.handle());
            }
            Ok(())
        })
        .build(context())
        .expect("error while starting Seura Photos")
        .run(|app, event| match event {
            // A quit from the system waits for a save too (#217).
            #[cfg(target_os = "macos")]
            RunEvent::Ready => quitting::install(app),
            // Closing the main window quits; the Mac's Settings window just
            // closes (SET-2).
            RunEvent::WindowEvent {
                label,
                event: WindowEvent::CloseRequested { api, .. },
                ..
            } if label == "main" => {
                api.prevent_close();
                quitting::request(app);
            }
            RunEvent::Exit => app.state::<Library>().save(),
            _ => {}
        });
}

/// Creates the main window from its entry in `tauri.conf.json` (which has
/// `"create": false`), keeping the web view's own data out of hidden folders
/// as far as each platform allows (decision 0013):
///
/// - Incognito on both platforms: WebView2's InPrivate mode on Windows, a
///   non-persistent `WKWebsiteDataStore` on macOS. Nothing the UI stores in
///   the browser survives a restart, so the UI must never rely on it.
/// - On Windows, WebView2's data folder goes in the cache instead of
///   `%LOCALAPPDATA%`. WKWebView has no equivalent setting.
fn create_main_window(
    app: &mut App,
    seura: &std::path::Path,
    cache: &std::path::Path,
) -> tauri::Result<()> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == "main")
        .cloned()
        .expect("tauri.conf.json defines the main window");

    let wanted = window_fit::Size {
        width: config.width,
        height: config.height,
    };
    let smallest = window_fit::Size {
        width: config.min_width.unwrap_or(0.0),
        height: config.min_height.unwrap_or(0.0),
    };
    let screen = app.primary_monitor()?;
    let window = WebviewWindowBuilder::from_config(app.handle(), &config)?.incognito(true);
    let window = window_fit::fitted(window, screen.as_ref(), wanted, smallest);

    // WebView2 doesn't support a data folder on a network drive, so a cache
    // on a drive that isn't fixed keeps it in the usual place instead
    // (decision 0013).
    #[cfg(target_os = "windows")]
    let window = window.data_directory(if seura_library::has_trash(cache) {
        locations::web_view_folder(cache)
    } else {
        locations::web_view_folder(&locations::default_cache(seura))
    });
    #[cfg(not(target_os = "windows"))]
    let _ = (seura, cache);

    window.build()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use specta_typescript::Typescript;

    /// Every capability file is enabled. tauri.conf.json lists them by name,
    /// and one left out is silently never applied: the Mac's Settings window
    /// had none, so every command it called was refused (#295).
    #[test]
    fn every_capability_is_enabled() {
        let src = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let config: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(src.join("tauri.conf.json")).unwrap())
                .unwrap();
        let enabled: Vec<&str> = config["app"]["security"]["capabilities"]
            .as_array()
            .expect("tauri.conf.json lists the capabilities")
            .iter()
            .filter_map(|name| name.as_str())
            .collect();
        for entry in fs::read_dir(src.join("capabilities")).unwrap() {
            let path = entry.unwrap().path();
            let capability: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            let name = capability["identifier"].as_str().unwrap();
            assert!(
                enabled.contains(&name),
                "{} isn't listed in tauri.conf.json's capabilities",
                path.display()
            );
        }
    }

    /// The committed bindings must match the Rust command signatures.
    /// Run with `SEURA_UPDATE_BINDINGS=1` to regenerate them.
    #[test]
    fn typescript_bindings_are_current() {
        let committed = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ui/src/bindings.ts");
        let scratch =
            std::env::temp_dir().join(format!("seura-bindings-{}.ts", std::process::id()));

        super::specta_builder()
            .export(Typescript::default(), &scratch)
            .expect("failed to export TypeScript bindings");
        let generated = fs::read_to_string(&scratch).expect("failed to read exported bindings");
        let _ = fs::remove_file(&scratch);

        if std::env::var_os("SEURA_UPDATE_BINDINGS").is_some() {
            fs::write(&committed, &generated).expect("failed to write ui/src/bindings.ts");
            return;
        }

        let current = fs::read_to_string(&committed).unwrap_or_default();
        assert!(
            current == generated,
            "ui/src/bindings.ts is out of date. Run `npm run bindings` in ui/ to regenerate it."
        );
    }
}
