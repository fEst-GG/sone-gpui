use gpui_kit::component::input::{Input, InputState};
use gpui_kit::{
    div, px, size, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, Keystroke, ParentElement, Render, Styled, TestAppContext, VisualTestContext,
    Window,
};

use super::tests::{current_view, first_view, make_second_view, open_layout, visit};
use super::Layout;
use crate::menu::{MenuHost, PlaylistDraft};
use crate::navigation::SidebarMode;
use crate::settings_sheet::{SettingsHost, TabId};
use crate::shortcuts::{self, ActionId, KeyCombo, Shortcuts};
use crate::shortcuts_modal::ShortcutsModal;

fn read_volume(layout: &Entity<Layout>, cx: &VisualTestContext) -> f32 {
    layout.read_with(cx, |layout, cx| layout.player.read(cx).volume())
}

fn press(cx: &mut VisualTestContext, keystroke: Keystroke) {
    cx.simulate_event(KeyDownEvent {
        keystroke,
        is_held: false,
        prefer_character_input: false,
    });
}

fn make_russian_m() -> Keystroke {
    Keystroke {
        modifiers: Default::default(),
        key: "m".into(),
        key_char: Some("ь".into()),
    }
}

#[gpui_kit::test]
fn a_bound_key_acts_on_the_player(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);

    cx.simulate_keystrokes("ctrl-down");

    assert_eq!(read_volume(&layout, cx), 0.9);
}

#[gpui_kit::test]
fn alt_arrows_walk_back_and_forward_through_the_history(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);
    visit(&layout, cx, &[first_view(), make_second_view()]);

    cx.simulate_keystrokes("alt-left");
    assert_eq!(current_view(&layout, cx), first_view());
    cx.simulate_keystrokes("alt-right");
    assert_eq!(current_view(&layout, cx), make_second_view());
}

#[gpui_kit::test]
fn the_russian_layout_triggers_the_same_binding(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);

    press(cx, make_russian_m());

    assert_eq!(read_volume(&layout, cx), 0.);
}

#[gpui_kit::test]
fn a_rebound_key_replaces_the_default(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);
    cx.update(|_, cx| {
        Shortcuts::global(cx).update(cx, |shortcuts, cx| {
            shortcuts
                .set_binding(ActionId::ToggleMute, Some(KeyCombo::plain("KeyN")), cx)
                .unwrap();
        });
    });

    cx.simulate_keystrokes("m");
    assert_eq!(read_volume(&layout, cx), 1.);
    cx.simulate_keystrokes("n");
    assert_eq!(read_volume(&layout, cx), 0.);
}

#[gpui_kit::test]
fn plain_keys_are_ignored_while_typing_but_modified_ones_still_fire(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);
    cx.simulate_keystrokes("ctrl-k");
    cx.update(|window, cx| window.draw(cx).clear(cx));

    cx.simulate_keystrokes("m");
    assert_eq!(read_volume(&layout, cx), 1.);

    cx.update(|_, cx| {
        Shortcuts::global(cx).update(cx, |shortcuts, cx| {
            let combo = KeyCombo::with("KeyN", true, false, false);
            shortcuts
                .set_binding(ActionId::ToggleMute, Some(combo), cx)
                .unwrap();
        });
    });
    cx.simulate_keystrokes("ctrl-n");
    assert_eq!(read_volume(&layout, cx), 0.);
}

#[gpui_kit::test]
fn nothing_fires_while_a_dialog_is_open(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);
    cx.update(|window, cx| {
        let draft = PlaylistDraft::New {
            track_ids: Vec::new(),
            folder_id: None,
        };
        MenuHost::open_playlist_dialog(draft, window, cx);
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(cx.update(|_, cx| MenuHost::global(cx).read(cx).is_open()));

    layout.update(cx, |layout, cx| {
        layout
            .player
            .update(cx, |player, cx| player.set_volume(0.5, cx));
    });
    cx.update(|window, cx| {
        let event = KeyDownEvent {
            keystroke: Keystroke::parse("ctrl-up").unwrap(),
            is_held: false,
            prefer_character_input: false,
        };
        let focus = layout.read(cx).focus_handle.clone();
        assert_eq!(shortcuts::resolve(&event, &focus, window, cx), None);
    });
}

#[gpui_kit::test]
fn a_held_key_repeats_volume_but_not_mute(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);
    let held = |keystroke: &'static str| KeyDownEvent {
        keystroke: Keystroke::parse(keystroke).unwrap(),
        is_held: true,
        prefer_character_input: false,
    };

    cx.simulate_event(held("m"));
    assert_eq!(read_volume(&layout, cx), 1.);
    cx.simulate_event(held("ctrl-down"));
    assert_eq!(read_volume(&layout, cx), 0.9);
}

struct FocusProbe {
    shell: FocusHandle,
    button: FocusHandle,
    input: Entity<InputState>,
}

impl Render for FocusProbe {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size(px(300.))
            .child(div().id("shell").size(px(50.)).track_focus(&self.shell))
            .child(div().id("button").size(px(50.)).track_focus(&self.button))
            .child(Input::new(&self.input))
    }
}

fn space() -> KeyDownEvent {
    KeyDownEvent {
        keystroke: Keystroke::parse("space").unwrap(),
        is_held: false,
        prefer_character_input: false,
    }
}

#[gpui_kit::test]
fn space_needs_the_shell_focused_and_no_input_focused(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    crate::collection::test_support::open_library(cx, |_| {});
    let (probe, cx) = cx.add_window_view(|window, cx| FocusProbe {
        shell: cx.focus_handle(),
        button: cx.focus_handle(),
        input: cx.new(|cx| InputState::new(window, cx)),
    });
    cx.simulate_resize(size(px(400.), px(400.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let resolve = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            let shell = probe.read(cx).shell.clone();
            shortcuts::resolve(&space(), &shell, window, cx)
        })
    };

    cx.update(|window, cx| {
        let handle = probe.read(cx).shell.clone();
        handle.focus(window, cx);
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(resolve(cx), Some(ActionId::PlayPause));

    cx.update(|window, cx| {
        let handle = probe.read(cx).button.clone();
        handle.focus(window, cx);
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(resolve(cx), None);

    cx.update(|window, cx| {
        let input = probe.read(cx).input.clone();
        input.update(cx, |input, cx| input.focus(window, cx));
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(resolve(cx), None);
}

fn is_modal_open(cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| ShortcutsModal::global(cx).read(cx).is_open())
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn the_question_mark_key_opens_and_closes_the_shortcuts_modal(cx: &mut TestAppContext) {
    let (_layout, cx) = open_layout(cx);

    cx.simulate_keystrokes("shift-/");
    draw(cx);
    assert!(is_modal_open(cx));

    cx.simulate_keystrokes("shift-/");
    assert!(!is_modal_open(cx));
}

#[gpui_kit::test]
fn the_user_menu_entry_opens_the_shortcuts_modal(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);

    layout.update(cx, |layout, cx| {
        layout.open_entry_view(crate::header::MenuEntry::Shortcuts, cx)
    });

    assert!(is_modal_open(cx));
}

#[gpui_kit::test]
fn a_key_pressed_while_capturing_does_not_run_its_shortcut(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);
    cx.simulate_keystrokes("shift-/");
    draw(cx);
    cx.update(|_, cx| {
        ShortcutsModal::global(cx).update(cx, |modal, cx| {
            modal.start_editing(ActionId::ToggleMute, cx)
        })
    });

    cx.simulate_keystrokes("ctrl-down");

    assert_eq!(read_volume(&layout, cx), 1.);
    assert!(cx.update(|_, cx| {
        Shortcuts::global(cx)
            .read(cx)
            .bindings()
            .get(ActionId::ToggleMute)
            .is_some_and(|combo| combo.code == "ArrowDown")
    }));
}

#[gpui_kit::test]
fn escape_closes_the_modal_before_the_settings_sheet(cx: &mut TestAppContext) {
    let (_layout, cx) = open_layout(cx);
    cx.update(|_, cx| {
        SettingsHost::global(cx).update(cx, |host, cx| host.open(TabId::Playback, cx));
        ShortcutsModal::global(cx).update(cx, |modal, cx| modal.open(cx));
    });

    cx.update(shortcuts::dismiss_topmost);
    assert!(!is_modal_open(cx));
    assert!(cx.update(|_, cx| SettingsHost::global(cx).read(cx).is_open()));

    cx.update(shortcuts::dismiss_topmost);
    assert!(!cx.update(|_, cx| SettingsHost::global(cx).read(cx).is_open()));
}

#[gpui_kit::test]
fn the_library_shortcuts_collapse_widen_and_fill_the_page(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let (layout, cx) = open_layout(cx);
    let mode = |layout: &Entity<Layout>, cx: &VisualTestContext| {
        layout.read_with(cx, |layout, cx| layout.sidebar.read(cx).mode())
    };
    assert_eq!(mode(&layout, cx), SidebarMode::Default);

    cx.simulate_keystrokes("alt-shift-l");
    assert_eq!(mode(&layout, cx), SidebarMode::Collapsed);
    cx.simulate_keystrokes("alt-shift-right");
    assert_eq!(mode(&layout, cx), SidebarMode::Default);
    cx.simulate_keystrokes("alt-shift-right");
    assert_eq!(mode(&layout, cx), SidebarMode::Expanded);

    cx.simulate_keystrokes("alt-shift-f");
    assert_eq!(mode(&layout, cx), SidebarMode::Fullscreen);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let chip = cx
        .debug_bounds("library-chip-playlists")
        .expect("library in the page area");
    assert!(chip.origin.x > px(60.));

    cx.simulate_keystrokes("alt-shift-left");
    assert_eq!(mode(&layout, cx), SidebarMode::Expanded);
    cx.simulate_keystrokes("alt-shift-left");
    assert_eq!(mode(&layout, cx), SidebarMode::Default);
}

#[gpui_kit::test]
fn any_navigation_brings_the_page_back_from_the_full_screen_library(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let (layout, cx) = open_layout(cx);
    visit(&layout, cx, &[first_view(), make_second_view()]);
    cx.simulate_keystrokes("alt-shift-f");

    cx.simulate_keystrokes("alt-left");

    let mode = layout.read_with(cx, |layout, cx| layout.sidebar.read(cx).mode());
    assert_eq!(mode, SidebarMode::Default);
}

#[gpui_kit::test]
fn alt_combinations_are_ignored_while_typing(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));
    let (layout, cx) = open_layout(cx);
    visit(&layout, cx, &[first_view(), make_second_view()]);
    cx.simulate_keystrokes("ctrl-k");
    cx.update(|window, cx| window.draw(cx).clear(cx));

    cx.simulate_keystrokes("alt-left alt-shift-l alt-shift-right");

    assert_eq!(current_view(&layout, cx), make_second_view());
    let mode = layout.read_with(cx, |layout, cx| layout.sidebar.read(cx).mode());
    assert_eq!(mode, SidebarMode::Default);
}
