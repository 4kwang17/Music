// No console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod aliases;
mod audio16k;
mod backend;
mod commands;
mod cutout;
mod cutter;
mod genres;
mod host;
mod lobby;
mod pictures;
mod lyrics;
mod media;
mod model;
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod mpv;
mod photos;
mod playlists;
mod recognize;
mod settings;
mod textmatch;
mod timing;
mod youtube;
mod video;
mod videolinks;

use tauri::{Manager, RunEvent};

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
            let app = ctx.app_handle().clone();
            let path = request.uri().path().to_string();
            // Reading tags can take a moment; keep it off the webview's thread.
            std::thread::spawn(move || responder.respond(backend::cover_response_for(&app, &path)));
        })
        .register_asynchronous_uri_scheme_protocol("artwork", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let path = request.uri().path().to_string();
            let range = request.headers().get("range").and_then(|v| v.to_str().ok()).map(str::to_string);
            std::thread::spawn(move || {
                responder.respond(photos::artwork_response_for(&app, &path, range.as_deref()));
            });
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
            commands::set_video_features,
            commands::set_show_videos,
            commands::mpv_video,
            commands::get_host,
            commands::set_hosting,
            commands::new_host_code,
            commands::set_gemini_key,
            commands::set_language,
            commands::set_shown_names,
            commands::get_aliases,
            commands::save_aliases,
            commands::youtube_status,
            commands::youtube_search,
            commands::youtube_add,
            commands::youtube_cancel,
            commands::youtube_retry,
            commands::youtube_clear_finished,
            commands::youtube_retry_tools,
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
            app.manage(mpv::MpvVideo::default());
            backend::setup(app.handle())?;
            media::init(app.handle());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to start Music Player");

    app.run(|app, event| {
        if let RunEvent::Exit = event {
            let state = app.state::<backend::AppState>();
            backend::save_settings_if_dirty(&state);
            host::control::stop(&state);
            // Don't leave yt-dlp downloading with no window.
            state.youtube.queue.stop();
        }
    });
}
