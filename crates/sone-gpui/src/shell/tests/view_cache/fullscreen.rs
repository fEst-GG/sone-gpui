use gpui_kit::{px, size, Modifiers, TestAppContext, VisualTestContext};

use sone_store::{FolderContents, FolderEntry, FolderItem, Playlist, ROOT_FOLDER_ID};

use super::open;
use crate::collection::test_support::sync_library;
use crate::navigation::SidebarMode;

const PLAYLISTS: usize = 40;

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    cx.run_until_parked();
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn count_cell_rows(cx: &mut VisualTestContext) -> (usize, f32) {
    let mut tops = Vec::new();
    let mut rightmost = 0f32;
    let mut selectors = vec!["sidebar-loved-tracks".to_string()];
    selectors.extend((0..PLAYLISTS).map(|index| format!("sidebar-playlist-p{index}")));
    for selector in selectors {
        let selector: &'static str = Box::leak(selector.into_boxed_str());
        let Some(bounds) = cx.debug_bounds(selector) else {
            continue;
        };
        tops.push(f32::from(bounds.top()).round() as i64);
        rightmost = rightmost.max(f32::from(bounds.right()));
    }
    tops.sort_unstable();
    tops.dedup();
    (tops.len(), rightmost)
}

fn check_fullscreen_wraps(cx: &mut TestAppContext, view: &'static str, width: f32) {
    let (fixture, cx) = open(cx);
    cx.update(|_, cx| cx.set_reduce_motion(false));
    sync_library(cx, |store| {
        let entries = (0..PLAYLISTS)
            .map(|index| FolderEntry {
                item: FolderItem::Playlist(Playlist {
                    uuid: format!("p{index}"),
                    title: format!("Playlist {index}"),
                    creator_id: Some(1),
                    ..Playlist::default()
                }),
                added_at: String::new(),
            })
            .collect();
        let root = FolderContents {
            folder_id: ROOT_FOLDER_ID.into(),
            entries,
        };
        store.replace_folders(&[root]).unwrap();
    });
    cx.simulate_resize(size(px(width), px(1200.)));
    click(cx, "library-enlarge");
    click(cx, "library-sort");
    click(cx, view);
    let (sidebar_rows, _) = count_cell_rows(cx);
    assert!(sidebar_rows > 1);

    fixture.layout.update(cx, |layout, cx| {
        layout
            .sidebar
            .update(cx, |sidebar, cx| sidebar.toggle_fullscreen(cx))
    });
    for _ in 0..30 {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(16));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    let (rows, rightmost) = count_cell_rows(cx);
    assert!(rows > 1, "the grid is one row");
    assert!(rightmost <= width, "a cell ends at {rightmost}");
}

#[gpui_kit::test]
fn the_fullscreen_grid_wraps_to_the_page_width(cx: &mut TestAppContext) {
    check_fullscreen_wraps(cx, "view-option-Grid", 1280.);
}

#[gpui_kit::test]
fn the_fullscreen_compact_grid_wraps_to_the_page_width(cx: &mut TestAppContext) {
    check_fullscreen_wraps(cx, "view-option-CompactGrid", 1300.);
}

fn measure_cell_width(cx: &mut VisualTestContext) -> f32 {
    f32::from(cx.debug_bounds("sidebar-loved-tracks").unwrap().size.width)
}

enum Entry {
    Shortcut,
    Buttons,
}

fn check_cell_width(
    cx: &mut TestAppContext,
    view: &'static str,
    minimum: f32,
    scale: f32,
    entry: Entry,
) {
    let (fixture, cx) = open(cx);
    cx.update(|_, cx| cx.set_reduce_motion(false));
    cx.simulate_scale_factor_change(scale);
    cx.simulate_resize(size(px(1280.), px(720.)));
    click(cx, "library-sort");
    click(cx, view);
    let sidebar_width = measure_cell_width(cx);
    match entry {
        Entry::Shortcut => cx.simulate_keystrokes("alt-shift-f"),
        Entry::Buttons => {
            click(cx, "library-enlarge");
            click(cx, "library-fullscreen");
        }
    }
    for _ in 0..30 {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(16));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    let is_fullscreen = fixture
        .layout
        .read_with(cx, |layout, cx| layout.sidebar.read(cx).is_fullscreen());
    assert!(is_fullscreen);
    let panel_mode = fixture.layout.read_with(cx, |layout, cx| {
        let panel = layout.sidebar.read(cx).panel().clone();
        panel.read(cx).mode()
    });
    assert_eq!(panel_mode, SidebarMode::Fullscreen);

    let width = measure_cell_width(cx);

    assert!(
        width >= minimum && width < 2. * minimum,
        "{width} at scale {scale}"
    );
    assert!(width > sidebar_width.min(minimum - 1.));
}

#[gpui_kit::test]
fn fullscreen_grid_cells_are_big_by_shortcut_at_scale_one(cx: &mut TestAppContext) {
    check_cell_width(cx, "view-option-Grid", 180., 1., Entry::Shortcut);
}

#[gpui_kit::test]
fn fullscreen_grid_cells_are_big_by_shortcut_at_scale_two(cx: &mut TestAppContext) {
    check_cell_width(cx, "view-option-Grid", 180., 2., Entry::Shortcut);
}

#[gpui_kit::test]
fn fullscreen_grid_cells_are_big_by_buttons_at_scale_one(cx: &mut TestAppContext) {
    check_cell_width(cx, "view-option-Grid", 180., 1., Entry::Buttons);
}

#[gpui_kit::test]
fn fullscreen_grid_cells_are_big_by_buttons_at_scale_two(cx: &mut TestAppContext) {
    check_cell_width(cx, "view-option-Grid", 180., 2., Entry::Buttons);
}

#[gpui_kit::test]
fn fullscreen_compact_grid_cells_are_medium_by_shortcut(cx: &mut TestAppContext) {
    check_cell_width(cx, "view-option-CompactGrid", 96., 1., Entry::Shortcut);
}

#[gpui_kit::test]
fn fullscreen_compact_grid_cells_are_medium_by_buttons(cx: &mut TestAppContext) {
    check_cell_width(cx, "view-option-CompactGrid", 96., 2., Entry::Buttons);
}
