mod appearance;
mod artwork;
mod assets;
mod auth;
mod backend;
mod navigation;
mod player;
mod shell;

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::*;
use sone_core::crypto::Crypto;
use sone_net::proxy_http::ProxiedHttp;

use artwork::ArtworkCache;
use assets::AppAssets;
use backend::AppState;
use shell::RootView;

fn main() {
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

    gpui_kit::application()
        .with_assets(AppAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            if let Err(e) = assets::register_fonts(cx) {
                log::error!("the bundled UI font could not be loaded: {e}");
            }
            appearance::apply_theme(appearance::DEFAULT_THEME, cx);
            let state = AppState::new(runtime, http, settings_path.clone(), Arc::clone(&crypto));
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
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(1200.), px(800.)), cx)),
                titlebar: Some(TitlebarOptions {
                    title: Some("SONE".into()),
                    ..Default::default()
                }),
                app_id: Some("sone-gpui".into()),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, |_, cx| {
                cx.new(|cx| RootView::new(is_signed_in, settings.volume, cx))
            })
            .expect("failed to open window");
        });
}
