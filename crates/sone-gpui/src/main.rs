mod appearance;
mod artwork;
mod assets;
mod auth;
mod backend;
mod format;
mod header;
mod library;
mod navigation;
mod pages;
mod playback;
mod player_bar;
mod shell;
mod smooth_scroll;
mod window_chrome;

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::*;
use sone_core::crypto::Crypto;
use sone_net::proxy_http::ProxiedHttp;

use artwork::ArtworkCache;
use assets::AppAssets;
use backend::AppState;
use playback::Player;
use shell::RootView;
use window_chrome::TitleBarMode;

fn main() {
    if std::env::var_os("SOUP_FORCE_HTTP1").is_none() {
        std::env::set_var("SOUP_FORCE_HTTP1", "1");
    }
    if let Err(e) = flexi_logger::Logger::try_with_env_or_str("info").and_then(|l| l.start()) {
        eprintln!("[sone-gpui] logger unavailable: {e}");
    }

    let config_dir = dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("sone");
    if let Err(e) = std::fs::create_dir_all(&config_dir) {
        log::warn!("could not create {}: {e}", config_dir.display());
    }
    let crypto = Arc::new(Crypto::new(&config_dir).expect("crypto initialization failed"));
    let settings_path = config_dir.join("settings.json");
    let settings = tidal_client::settings::load(&settings_path, &crypto).unwrap_or_default();
    let host_caps = sone_audio::audio::probe_host_caps();
    let http = ProxiedHttp::from_settings(&settings.proxy, &host_caps);
    let runtime = tokio::runtime::Runtime::new().expect("tokio runtime failed to start");
    let audio_engine = playback::start_audio_engine(settings.proxy.clone());
    let audio_player = audio_engine.audio_player;
    if settings.exclusive_mode || settings.bit_perfect {
        audio_player
            .set_exclusive_mode(settings.exclusive_mode, settings.exclusive_device.clone())
            .ok();
    }
    if settings.bit_perfect {
        audio_player.set_bit_perfect(true).ok();
    }
    audio_player.set_gapless(settings.gapless).ok();
    audio_player.set_volume(settings.volume).ok();

    gpui_kit::application()
        .with_assets(AppAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            cx.set_text_rendering_mode(TextRenderingMode::Grayscale);
            if let Err(e) = assets::register_fonts(cx) {
                log::error!("the bundled UI font could not be loaded: {e}");
            }
            appearance::apply_theme(appearance::DEFAULT_THEME, cx);
            let state = AppState::new(
                runtime,
                http,
                settings_path.clone(),
                Arc::clone(&crypto),
                audio_engine.commands,
            );
            let is_signed_in = settings.auth_tokens.is_some();
            if is_signed_in {
                auth::configure_client(
                    &mut state.tidal_client.blocking_lock(),
                    &settings,
                    settings_path,
                    crypto,
                );
            }
            cx.set_global(state);
            cx.set_global(ArtworkCache::default());
            let title_bar_mode = TitleBarMode::resolve(
                settings.decorations && settings.titlebar_migration_v1,
                window_chrome::hide_title_bar_path(&config_dir).exists(),
            );
            let decorations = if title_bar_mode == TitleBarMode::Native {
                WindowDecorations::Server
            } else {
                WindowDecorations::Client
            };
            let options = WindowOptions {
                window_decorations: Some(decorations),
                window_bounds: Some(WindowBounds::centered(None, size(px(1200.), px(800.)), cx)),
                titlebar: Some(TitlebarOptions {
                    title: Some("SONE".into()),
                    ..Default::default()
                }),
                app_id: Some("sone-gpui".into()),
                ..Default::default()
            };
            let player = cx.new(|cx| {
                Player::new(
                    audio_engine.events,
                    settings.volume,
                    settings.max_quality.clone(),
                    settings.volume_normalization,
                    cx,
                )
            });
            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| RootView::new(is_signed_in, title_bar_mode, player, window, cx))
            })
            .expect("failed to open window");
        });
}
