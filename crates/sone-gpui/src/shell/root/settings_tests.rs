use gpui_kit::{px, size, Entity, TestAppContext, VisualTestContext};

use super::session_tests::open_root;
use super::{RootView, Screen};
use crate::collection::test_support::{connect_library, wait_until};
use crate::deep_link::DeepLinks;
use crate::header::MenuEntry;
use crate::maximized_player::MaximizedPlayer;
use crate::now_playing::test_support::make_tracks;
use crate::now_playing::Drawer;
use crate::playback::PlaybackSource;
use crate::settings::AppSettings;
use crate::settings_sheet::{SettingsHost, TabId};
use crate::shell::Layout;
use crate::signal_path::SignalPathPanel;
use fake_tidal::FakeTidal;

fn open_signed_in_root(
    cx: &mut TestAppContext,
) -> (
    Entity<RootView>,
    Entity<Layout>,
    FakeTidal,
    &mut VisualTestContext,
) {
    let server = connect_library(cx, |_| {});
    let (root, _sink, _reports, cx) = open_root(cx);
    cx.simulate_resize(size(px(1200.), px(800.)));
    let layout = root.read_with(cx, |root, _| match &root.screen {
        Screen::Library(layout) => layout.clone(),
        Screen::Login(_) => panic!("the signed-in session starts in the library"),
    });
    (root, layout, server, cx)
}

fn make_source() -> PlaybackSource {
    PlaybackSource {
        kind: "playlist".into(),
        id: "p".into(),
        name: "Road".into(),
    }
}

fn open_settings(layout: &Entity<Layout>, cx: &mut VisualTestContext) {
    layout.update(cx, |layout, cx| {
        layout.open_entry_view(MenuEntry::Settings, cx)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn is_sheet_shown(cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds("settings-sheet").is_some()
}

#[gpui_kit::test]
fn the_settings_entry_opens_the_sheet_and_escape_closes_it(cx: &mut TestAppContext) {
    let (_root, layout, _server, cx) = open_signed_in_root(cx);
    assert!(!is_sheet_shown(cx));

    open_settings(&layout, cx);
    assert!(is_sheet_shown(cx));

    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(!is_sheet_shown(cx));
}

#[gpui_kit::test]
fn the_about_entry_opens_the_about_modal(cx: &mut TestAppContext) {
    let (_root, layout, _server, cx) = open_signed_in_root(cx);

    layout.update(cx, |layout, cx| {
        layout.open_entry_view(MenuEntry::About, cx)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(!is_sheet_shown(cx));
    assert!(layout.read_with(cx, |layout, cx| layout.about_modal.read(cx).is_open()));
}

#[gpui_kit::test]
fn the_proxy_bar_opens_the_network_tab_of_the_sheet(cx: &mut TestAppContext) {
    let (_root, _layout, _server, cx) = open_signed_in_root(cx);
    let unusable = sone_net::ProxySettings {
        enabled: true,
        host: "proxy.example".into(),
        port: 0,
        ..Default::default()
    };
    cx.update(|_, cx| {
        AppSettings::global(cx).update(cx, |settings, cx| settings.set_proxy(unusable, cx))
    });
    wait_until(cx, |cx| {
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.debug_bounds("proxy-notice-settings").is_some()
    });

    let position = cx.debug_bounds("proxy-notice-settings").unwrap().center();
    cx.simulate_click(position, Default::default());

    assert_eq!(
        cx.update(|_, cx| SettingsHost::global(cx).read(cx).open_tab()),
        Some(TabId::Network)
    );
}

#[gpui_kit::test]
fn a_link_received_while_signed_in_opens_its_page(cx: &mut TestAppContext) {
    let (_root, layout, _server, cx) = open_signed_in_root(cx);

    cx.update(|_, cx| {
        DeepLinks::global(cx).update(cx, |deep_links, cx| {
            deep_links.receive("tidal://album/9".into(), cx)
        })
    });

    assert_eq!(
        layout.read_with(cx, |layout, _| layout.current_view().clone()),
        crate::navigation::AppView::Album {
            album_id: 9,
            title: String::new()
        }
    );
}

#[gpui_kit::test]
fn escape_closes_the_sheet_before_the_drawer_and_fullscreen(cx: &mut TestAppContext) {
    let (_root, layout, _server, cx) = open_signed_in_root(cx);
    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.set_open(true, cx)));
    cx.update(|window, _| window.toggle_fullscreen());
    open_settings(&layout, cx);

    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(!is_sheet_shown(cx));
    assert!(cx.update(|_, cx| Drawer::global(cx).read(cx).is_open()));
    assert!(cx.update(|window, _| window.is_fullscreen()));

    cx.simulate_keystrokes("escape");
    assert!(!cx.update(|_, cx| Drawer::global(cx).read(cx).is_open()));
    assert!(cx.update(|window, _| window.is_fullscreen()));
}

#[gpui_kit::test]
fn the_sheet_sits_above_the_drawer_the_maximized_player_and_the_signal_path(
    cx: &mut TestAppContext,
) {
    let (root, layout, _server, cx) = open_signed_in_root(cx);
    let player = root.read_with(cx, |root, _| root.player.clone());
    player.update(cx, |player, cx| {
        player.play_queue(make_tracks(&[1]), 0, make_source(), cx)
    });
    cx.update(|_, cx| {
        MaximizedPlayer::init(player.clone(), cx);
        crate::video::VideoPlayer::init(player.clone(), cx);
        Drawer::global(cx).update(cx, |drawer, cx| drawer.set_open(true, cx));
        MaximizedPlayer::global(cx).update(cx, |state, cx| state.set_open(true, cx));
        SignalPathPanel::global(cx).update(cx, |panel, cx| panel.open(cx));
    });
    open_settings(&layout, cx);

    let close = cx.debug_bounds("settings-close").unwrap().center();
    cx.simulate_click(close, Default::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(!is_sheet_shown(cx));
    assert!(cx.update(|_, cx| Drawer::global(cx).read(cx).is_open()));
    assert!(cx.update(|_, cx| MaximizedPlayer::global(cx).read(cx).is_open()));
    assert!(cx.update(|_, cx| SignalPathPanel::global(cx).read(cx).is_open()));
}

#[gpui_kit::test]
fn escape_with_the_focus_behind_the_sheet_still_closes_only_the_sheet(cx: &mut TestAppContext) {
    let (_root, layout, _server, cx) = open_signed_in_root(cx);
    cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.set_open(true, cx)));
    open_settings(&layout, cx);
    let layout_focus = layout.read_with(cx, |layout, _| layout.focus_handle.clone());
    cx.update(|window, cx| window.focus(&layout_focus, cx));

    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(!is_sheet_shown(cx));
    assert!(cx.update(|_, cx| Drawer::global(cx).read(cx).is_open()));
}

#[gpui_kit::test]
fn shortcuts_do_nothing_while_the_sheet_is_open(cx: &mut TestAppContext) {
    let (_root, layout, _server, cx) = open_signed_in_root(cx);
    open_settings(&layout, cx);
    let layout_focus = layout.read_with(cx, |layout, _| layout.focus_handle.clone());
    cx.update(|window, cx| window.focus(&layout_focus, cx));
    let volume = layout.read_with(cx, |layout, cx| layout.player.read(cx).volume());

    cx.simulate_keystrokes("ctrl-down");
    assert_eq!(
        layout.read_with(cx, |layout, cx| layout.player.read(cx).volume()),
        volume
    );

    cx.update(|_, cx| SettingsHost::global(cx).update(cx, |host, cx| host.close(cx)));
    cx.simulate_keystrokes("ctrl-down");
    assert!(layout.read_with(cx, |layout, cx| layout.player.read(cx).volume()) < volume);
}
