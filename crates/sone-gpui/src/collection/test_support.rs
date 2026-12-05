use std::time::{Duration, Instant};

use fake_tidal::{FakeTidal, Fault};
use gpui_kit::{App, AppContext, TestAppContext, VisualTestContext};
use sone_net::proxy::{plan, HostCaps};
use sone_net::proxy_http::ProxiedHttp;
use sone_net::ProxySettings;
use sone_store::{Account, LibraryStore};
use tidal_client::tidal_api::{AuthTokens, BaseUrls, TidalClient};

use super::Library;
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::artwork::ArtworkCache;
use crate::backend::AppState;
use crate::deep_link::DeepLinks;
use crate::idle_inhibition::IdleInhibition;
use crate::maximized_player::MaximizedPlayer;
use crate::menu::MenuHost;
use crate::mini_player::MiniPlayer;
use crate::now_playing::Drawer;
use crate::offline::Downloads;
use crate::playback::Player;
use crate::privileges::OtherDevice;
use crate::settings_sheet::SettingsHost;
use crate::shortcuts_modal::ShortcutsModal;
use crate::signal_path::SignalPathPanel;
use crate::toast::Toaster;

const WAIT_LIMIT: Duration = Duration::from_secs(10);

fn install(state: AppState, cx: &mut App, fill: impl FnOnce(&LibraryStore)) {
    let account = Account {
        user_id: 1,
        country_code: state.tidal_client.country_code(),
    };
    state.collection.store().set_account(&account).unwrap();
    fill(state.collection.store());
    gpui_kit::init(cx);
    apply_theme(DEFAULT_THEME, cx);
    cx.set_global(state);
    cx.set_global(ArtworkCache::default());
    OtherDevice::init(cx);
    Toaster::init(cx);
    Drawer::init(cx);
    Library::init(cx);
    Downloads::init(cx);
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    IdleInhibition::init_without_backend(cx);
    SignalPathPanel::init(cx);
    SettingsHost::init(cx);
    ShortcutsModal::init(cx);
    crate::tv::TvMode::init(false, cx);
    DeepLinks::init(cx);
    MaximizedPlayer::init(player.clone(), cx);
    crate::video::VideoPlayer::init(player.clone(), cx);
    MiniPlayer::init(player.clone(), cx);
    MenuHost::init(player, cx);
}

pub fn open_library(cx: &mut TestAppContext, fill: impl FnOnce(&LibraryStore)) {
    cx.executor().allow_parking();
    cx.update(|cx| install(AppState::for_tests(), cx, fill));
    cx.run_until_parked();
}

pub fn connect_library(cx: &mut TestAppContext, fill: impl FnOnce(&LibraryStore)) -> FakeTidal {
    let state = AppState::for_tests();
    let server = state.block_on(FakeTidal::start());
    let caps = HostCaps::assume_all_present();
    let direct_plan = plan(&ProxySettings::default(), &caps).unwrap();
    let http = ProxiedHttp::from_plan(&direct_plan, &caps);
    let client = TidalClient::with_base_urls(
        http.clone(),
        BaseUrls {
            auth: server.url("/auth"),
            api_v1: server.url("/v1"),
            api_v2: server.url("/v2"),
            openapi: server.url("/openapi"),
        },
    );
    client.set_credentials("client", "secret");
    client.set_tokens(Some(AuthTokens {
        access_token: "token-0".into(),
        refresh_token: "refresh".into(),
        expires_in: 3600,
        token_type: "Bearer".into(),
        user_id: Some(1),
        issued_at_secs: None,
    }));
    cx.executor().allow_parking();
    cx.update(|cx| {
        install(
            state.with_tidal_client(client, http, server.url("/images")),
            cx,
            fill,
        )
    });
    cx.run_until_parked();
    server
}

pub const PLAYBACK_MANIFEST_QUERY: &str = "usage=PLAYBACK";

pub fn serve_next_legacy_stream(server: &FakeTidal, quality: &str) {
    serve_next_legacy_answer(server, serde_json::json!({ "audioQuality": quality }));
}

pub fn serve_next_preview_stream(server: &FakeTidal, reason: &str) {
    let answer = serde_json::json!({
        "audioQuality": "HIGH",
        "assetPresentation": "PREVIEW",
        "previewReason": reason,
    });
    serve_next_legacy_answer(server, answer);
}

fn serve_next_legacy_answer(server: &FakeTidal, mut answer: serde_json::Value) {
    use base64::Engine;
    let manifest =
        base64::engine::general_purpose::STANDARD.encode(r#"{"urls":["http://localhost/a"]}"#);
    answer["manifestMimeType"] = "application/vnd.tidal.bts".into();
    answer["manifest"] = manifest.into();
    server.fail_next(
        "GET",
        "playbackinfo",
        Fault::Status(200, answer.to_string()),
    );
}

pub fn fail_next_stream(server: &FakeTidal, fault: Fault) {
    let skips_legacy = matches!(
        fault,
        Fault::Status(429, _) | Fault::DropBeforeApply | Fault::DropAfterApply
    );
    if !skips_legacy {
        server.fail_next("GET", "playbackinfo", fault.clone());
    }
    server.fail_next("GET", PLAYBACK_MANIFEST_QUERY, fault);
}

pub fn sync_library(cx: &mut VisualTestContext, change: impl FnOnce(&LibraryStore)) {
    cx.update(|_, cx| {
        let library = Library::global(cx);
        change(library.read(cx).collection().store());
        library.update(cx, |library, cx| library.restore(cx));
    });
    cx.run_until_parked();
}

pub fn wait_until(
    cx: &mut VisualTestContext,
    mut is_met: impl FnMut(&mut VisualTestContext) -> bool,
) {
    let started_at = Instant::now();
    loop {
        cx.run_until_parked();
        if is_met(cx) {
            return;
        }
        assert!(
            started_at.elapsed() < WAIT_LIMIT,
            "the condition was never met"
        );
        std::thread::yield_now();
    }
}
