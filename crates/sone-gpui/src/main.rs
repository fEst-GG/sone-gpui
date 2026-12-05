mod about_modal;
mod allocator;
mod animation;
mod appearance;
mod artwork;
mod assets;
mod auth;
mod backend;
mod button;
mod chip;
mod collection;
mod deep_link;
mod empty_state;
mod format;
mod header;
mod icon_button;
mod idle_inhibition;
mod library;
mod logs;
mod lyrics;
mod main_window;
mod maximized_player;
mod mcp;
mod media_row;
mod media_session;
mod menu;
mod mini_player;
mod modal;
mod motion;
mod navigation;
mod now_playing;
mod offline;
mod offline_device;
mod opengl;
mod overlay;
mod pages;
mod pill;
mod playback;
mod player_bar;
mod playlist_drop;
mod popup_menu;
mod privileges;
mod proxy_notice;
mod redraw;
mod reports;
mod runtime;
mod save_for_later;
mod section_header;
mod settings;
mod settings_sheet;
mod share;
mod shell;
mod shortcuts;
mod shortcuts_modal;
mod signal_path;
mod single_instance;
mod smooth_scroll;
mod tab;
#[cfg(test)]
mod test_scope;
mod toast;
mod tray;
mod tv;
mod video;
mod window_chrome;
mod window_layout;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;
use sone_core::crypto::Crypto;
use sone_net::proxy_http::ProxiedHttp;
use sone_store::LibraryStore;

use artwork::ArtworkCache;
use assets::AppAssets;
use backend::AppState;
use collection::Library;
use deep_link::DeepLinks;
use idle_inhibition::IdleInhibition;
use main_window::MainWindow;
use maximized_player::MaximizedPlayer;
use mcp::McpHost;
use media_session::MediaSession;
use menu::MenuHost;
use mini_player::MiniPlayer;
use now_playing::Drawer;
use offline::{Downloads, OfflineOpener};
use offline_device::OfflineDevice;
use overlay::Overlay;
use playback::Player;
use privileges::{OtherDevice, Privileges};
use reports::PlayReports;
use settings::{can_route_dash_audio, AppSettings, GaplessSupport};
use settings_sheet::SettingsHost;
use shortcuts_modal::ShortcutsModal;
use signal_path::{SignalPathPanel, SignalPathSource};
use toast::Toaster;
use tray::Tray;
use window_chrome::TitleBarMode;

fn main() {
    allocator::configure();
    disable_opengl();
    if std::env::var_os("SOUP_FORCE_HTTP1").is_none() {
        std::env::set_var("SOUP_FORCE_HTTP1", "1");
    }
    let deep_link = deep_link::find_in_args(std::env::args().skip(1));
    let is_tv_requested = tv::requests_tv_mode(
        std::env::args().skip(1),
        std::env::var("SONE_TV_MODE").ok().as_deref(),
    );
    if single_instance::forward_launch(&single_instance::SessionBus, deep_link.as_deref()) {
        return;
    }
    let config_dir = dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("sone");
    let _ = std::fs::create_dir_all(&config_dir);
    let log_settings = logs::LogSettings::new(&config_dir);
    let _logger = log_settings.start();
    if !config_dir.is_dir() {
        log::warn!("could not create {}", config_dir.display());
    }
    let crypto = Arc::new(Crypto::new(&config_dir).expect("crypto initialization failed"));
    let settings_path = config_dir.join("settings.json");
    let theme_path = config_dir.join("theme.json");
    let settings = tidal_client::settings::load(&settings_path, &crypto).unwrap_or_default();
    let host_caps = sone_audio::audio::probe_host_caps();
    let http = ProxiedHttp::from_settings(&settings.proxy, &host_caps);
    let store = open_library_store(&config_dir);
    let data_dir = dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("sone");
    let offline_directory =
        sone_offline::prepare_directory(&config_dir.join("offline"), &data_dir.join("offline"));
    let runtime = runtime::build_runtime().expect("tokio runtime failed to start");
    let audio_engine = playback::start_audio_engine(settings.proxy.clone());
    let audio_player = audio_engine.audio_player;
    let refresh_signal_path = audio_engine.refresh_signal_path;
    if settings.exclusive_mode || settings.bit_perfect {
        audio_player
            .set_exclusive_mode(settings.exclusive_mode, settings.exclusive_device.clone())
            .ok();
    }
    if settings.bit_perfect {
        audio_player.set_bit_perfect(true).ok();
    }
    audio_player.set_gapless(settings.gapless).ok();
    audio_player.set_dac_pre_roll(Duration::from_millis(settings.dac_pre_roll_millis.into()));
    if !settings.bit_perfect {
        audio_player.set_volume(settings.volume).ok();
    }

    gpui_kit::application()
        .with_assets(AppAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            cx.set_text_rendering_mode(TextRenderingMode::Grayscale);
            if let Err(e) = assets::register_fonts(cx) {
                log::error!("the bundled UI font could not be loaded: {e}");
            }
            let theme_store = appearance::ThemeStore::new(theme_path);
            let (accent, bg_base) = theme_store.load();
            appearance::apply_colors(&accent, &bg_base, cx);
            log_settings.init(cx);
            theme_store.clone().init(cx);
            appearance::ThemeWatcher::start(theme_store, cx);
            let state = AppState::new(
                runtime,
                http,
                settings_path.clone(),
                offline_directory,
                Arc::clone(&crypto),
                audio_engine.commands,
                store,
            );
            let is_signed_in = settings.auth_tokens.is_some();
            if is_signed_in {
                auth::configure_client(
                    &state.tidal_client,
                    &settings,
                    state.settings_file.clone(),
                    state.privileges.clone(),
                );
            }
            restore_country(&state);
            state.offline.set_quality_ceiling(&settings.max_quality);
            cx.set_global(state);
            OtherDevice::init(cx);
            Toaster::init(cx);
            Drawer::init(cx);
            Library::init(cx);
            Downloads::init(cx);
            OfflineDevice::init(
                settings.offline_device_registration,
                offline_device::is_blocked_by_environment(),
                cx,
            );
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
                player.set_can_stream_dash(can_route_dash_audio(&settings.proxy, &host_caps));
                player.restore(cx);
            });
            cx.set_global(GaplessSupport(sone_audio::audio::gapless_supported()));
            IdleInhibition::init(cx);
            SignalPathPanel::init(cx);
            SettingsHost::init(cx);
            ShortcutsModal::init(cx);
            tv::TvMode::init(is_tv_requested, cx);
            DeepLinks::init(cx);
            if let Some(url) = deep_link {
                DeepLinks::global(cx).update(cx, |deep_links, cx| deep_links.receive(url, cx));
            }
            cx.set_global(SignalPathSource(refresh_signal_path));
            MaximizedPlayer::init(player.clone(), cx);
            video::VideoPlayer::init(player.clone(), cx);
            AppSettings::init(player.clone(), cx);
            lyrics::start_offline_lyrics_sync(cx);
            MainWindow::init(player.clone(), title_bar_mode, is_signed_in, cx);
            MiniPlayer::init(player.clone(), cx);
            MenuHost::init(player.clone(), cx);
            MediaSession::init(player.clone(), cx);
            PlayReports::init(player.clone(), &settings, cx);
            Overlay::init(player.clone(), cx);
            McpHost::init(player.clone(), cx);
            Privileges::init(player.clone(), cx);
            Tray::init(player.clone(), &settings, cx);
            MainWindow::show(cx);
            allocator::trim_soon(cx);
        });
}

// libglvnd reads the variable once, in the first EGL call of the process. Removing it after that
// call keeps it from the programs the app starts.
fn disable_opengl() {
    if std::env::var_os(opengl::VENDOR_FILES_VARIABLE).is_some() {
        return;
    }
    std::env::set_var(opengl::VENDOR_FILES_VARIABLE, "/dev/null");
    opengl::load_vendors();
    std::env::remove_var(opengl::VENDOR_FILES_VARIABLE);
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
