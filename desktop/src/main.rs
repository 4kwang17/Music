// No console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod aliases;
mod api;
mod audio16k;
mod backend;
mod commands;
mod events;
mod cutout;
mod cutter;
mod genres;
mod host;
mod lobby;
mod pictures;
mod lyrics;
mod media;
mod model;
mod photos;
mod playlists;
mod recognize;
mod settings;
mod textmatch;
mod timing;
mod webview;

use std::path::PathBuf;
use std::sync::Arc;

use tauri::{Manager, RunEvent};

use crate::backend::Backend;

fn main() {
    let app = tauri::Builder::default()
        // Must be first: a second launch focuses this window instead of starting another player.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .register_asynchronous_uri_scheme_protocol("cover", |ctx, request, responder| {
            let backend = ctx.app_handle().state::<Arc<Backend>>().inner().clone();
            let path = request.uri().path().to_string();
            // Reading tags can take a moment; keep it off the webview's thread.
            std::thread::spawn(move || responder.respond(backend::cover_response_for(&backend, &path)));
        })
        .register_asynchronous_uri_scheme_protocol("artwork", |ctx, request, responder| {
            let backend = ctx.app_handle().state::<Arc<Backend>>().inner().clone();
            let path = request.uri().path().to_string();
            std::thread::spawn(move || responder.respond(photos::artwork_response_for(&backend, &path)));
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_library,
            commands::choose_folder,
            commands::rescan,
            commands::edit_tracks,
            commands::pick_image,
            commands::get_photos,
            commands::set_photo,
            commands::remove_photo,
            commands::pick_images,
            commands::add_pictures,
            commands::remove_picture,
            commands::choose_picture,
            commands::set_cutout,
            commands::retry_cutout,
            commands::get_host,
            commands::set_hosting,
            commands::new_host_code,
            commands::set_language,
            commands::set_shown_names,
            commands::get_aliases,
            commands::save_aliases,
            commands::get_settings,
            commands::set_view,
            commands::set_appearance,
            commands::set_lossless,
            commands::get_lyrics,
            commands::search_lyrics,
            commands::choose_lyrics,
            commands::set_lyrics_online,
            commands::look_again_lyrics,
            commands::set_lyrics_netease,
            commands::set_lyrics_files,
            commands::set_lyrics_recognize,
            commands::set_lyrics_timing,
            commands::time_lyrics,
            commands::lyrics_preview,
            commands::lyrics_queries,
            commands::own_lyrics,
            commands::pick_lyrics_file,
            commands::new_genre_run,
            commands::find_genre,
            commands::get_playlists,
            commands::create_playlist,
            commands::add_to_playlist,
            commands::remove_from_playlist,
            commands::move_in_playlist,
            commands::rename_playlist,
            commands::delete_playlist,
            commands::check_playlist_name,
            commands::get_state,
            commands::play_context,
            commands::toggle_play,
            commands::next_track,
            commands::previous_track,
            commands::stop,
            commands::seek,
            commands::set_volume,
            commands::set_shuffle,
            commands::set_repeat,
            commands::play_next,
            commands::add_to_queue,
            commands::remove_from_queue,
            commands::clear_queue,
            commands::jump_to_queue,
            commands::jump_to_context,
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let paths = backend::Paths::for_identifier(&app.config().identifier).ok_or(tauri::Error::UnknownPath)?;
            let events = Arc::new(webview::TauriEvents(handle.clone()));
            let backend = backend::start(paths, events, std::env::args().nth(1).map(PathBuf::from));
            webview::apply_color_mode(&handle, backend::lock(&backend.settings).appearance.color_mode);
            app.manage(Arc::clone(&backend));
            media::init(&backend, webview::window_handle(&handle), webview::media_ui(&handle));
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to start Music Player");

    app.run(|app, event| {
        if let RunEvent::Exit = event {
            let state = app.state::<Arc<Backend>>();
            backend::save_settings_if_dirty(&state);
            host::control::stop(&state);
        }
    });
}
