mod appearance;
mod artwork;
mod assets;
mod auth;
mod backend;
mod collection;
mod format;
mod header;
mod idle_inhibition;
mod library;
mod media_session;
mod menu;
mod navigation;
mod offline;
mod pages;
mod playback;
mod player_bar;
mod reports;
mod share;
mod shell;
mod smooth_scroll;
mod toast;
mod tray;
mod window_chrome;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::*;
use sone_core::crypto::Crypto;
use sone_net::proxy_http::ProxiedHttp;
use sone_store::LibraryStore;
use sone_sync::SyncTrigger;

use artwork::ArtworkCache;
use assets::AppAssets;
use backend::AppState;
use collection::Library;
use idle_inhibition::{IdleInhibition, NullIdleWindow};
use media_session::MediaSession;
use menu::MenuHost;
use offline::{Downloads, OfflineOpener};
use playback::Player;
use reports::PlayReports;
use shell::RootView;
use toast::Toaster;
use tray::Tray;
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
    let store = open_library_store(&config_dir);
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
                store,
            );
            let is_signed_in = settings.auth_tokens.is_some();
            if is_signed_in {
                auth::configure_client(&state.tidal_client, &settings, settings_path, crypto);
            }
            restore_country(&state);
            state.offline.set_quality_ceiling(&settings.max_quality);
            cx.set_global(state);
            Toaster::init(cx);
            Library::init(cx);
            Downloads::init(cx);
            audio_player.set_media_opener(Arc::new(OfflineOpener::new(
                AppState::global(cx).offline.clone(),
            )));
            cx.set_global(ArtworkCache::default());
            let title_bar_mode = TitleBarMode::resolve(
                settings.decorations && settings.titlebar_migration_v1,
                window_chrome::is_title_bar_hidden(
                    AppState::global(cx).collection.store(),
                    &config_dir,
                ),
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
            player.update(cx, |player, cx| {
                let gapless = playback::GaplessSettings {
                    is_gapless: settings.gapless,
                    is_exclusive: settings.exclusive_mode,
                    is_bit_perfect: settings.bit_perfect,
                };
                player.apply_gapless_settings(gapless, cx);
                player.restore(cx);
            });
            MenuHost::init(player.clone(), cx);
            MediaSession::init(player.clone(), cx);
            PlayReports::init(player.clone(), &settings, cx);
            Tray::init(player.clone(), &settings, cx);
            IdleInhibition::init(Arc::new(NullIdleWindow), cx);
            let (window_handle, _) = gpui_kit::open_window(options, cx, |window, cx| {
                window.on_window_should_close(cx, |window, cx| {
                    let may_close = Tray::may_close(cx);
                    if !may_close {
                        window.minimize_window();
                    }
                    may_close
                });
                cx.new(|cx| {
                    cx.observe_window_activation(window, |_, window, cx| {
                        Library::request_sync(
                            if window.is_window_active() {
                                SyncTrigger::WindowActivated
                            } else {
                                SyncTrigger::WindowDeactivated
                            },
                            cx,
                        );
                    })
                    .detach();
                    RootView::new(is_signed_in, title_bar_mode, player, window, cx)
                })
            })
            .expect("failed to open window");
            Tray::attach_window(window_handle, cx);
        });
}

fn open_library_store(config_dir: &Path) -> LibraryStore {
    LibraryStore::open(&config_dir.join("library.sqlite")).unwrap_or_else(|e| {
        log::error!("{e}; the library is kept in memory for this session");
        LibraryStore::open_in_memory().expect("in-memory library database failed")
    })
}

fn restore_country(state: &AppState) {
    match state.collection.store().account() {
        Ok(Some(account)) => state.tidal_client.set_country_code(&account.country_code),
        Ok(None) => {}
        Err(e) => log::warn!("the stored account could not be read: {e}"),
    }
}
