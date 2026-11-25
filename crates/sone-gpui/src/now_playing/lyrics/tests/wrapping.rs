use gpui_kit::{px, TestAppContext, VisualTestContext};

use super::{make_lyrics_body, make_selector, open_lyrics, play_at, wait_for_content, Harness};
use crate::appearance::SCROLLBAR_WIDTH;
use crate::now_playing::test_support::draw;

const TEXTS: [&str; 6] = [
    "Short one",
    "This is a very long lyric line that keeps going and going so it has to wrap across several rows",
    "Это очень длинная строка песни, которая должна переноситься по словам даже в узкой колонке",
    "Supercalifragilisticexpialidocious_Supercalifragilisticexpialidocious_Supercalifragilistic",
    "ПревысокопреосвященнейшеепредставительствосамоеДлинноеСловоБезПробеловИПереносов",
    "word ШИРОКИЙ_ШИРОКИЙ_ШИРОКИЙ_ШИРОКИЙ_ШИРОКИЙ end of the lyric line here",
];
const WIDTHS: [f32; 6] = [1100., 800., 600., 460., 380., 320.];

fn open_wrapping(cx: &mut TestAppContext) -> (Harness, &mut VisualTestContext) {
    let lines: Vec<(f32, &str)> = TEXTS
        .iter()
        .enumerate()
        .map(|(index, text)| (index as f32 * 4. + 1., *text))
        .collect();
    let body = make_lyrics_body(&lines, None, None, false);
    let (harness, cx) = open_lyrics(cx, 200, body, WIDTHS[0], |_, _| {});
    wait_for_content(cx);
    (harness, cx)
}

#[derive(Debug, PartialEq)]
struct Shape {
    row_count: usize,
    height: f32,
}

fn read_shape(index: usize, cx: &mut VisualTestContext) -> Shape {
    let viewport = cx.debug_bounds("lyrics-viewport").unwrap();
    let line = cx
        .debug_bounds(make_selector("lyrics-line", index))
        .unwrap();
    let mut row_count = 0;
    while let Some(row) = cx.debug_bounds(make_selector(&format!("lyrics-row-{index}"), row_count))
    {
        assert!(
            row.left() >= viewport.left() - px(0.5),
            "row {row_count} of line {index} starts left of the column"
        );
        assert!(
            row.right() <= viewport.right() - px(SCROLLBAR_WIDTH) + px(0.5),
            "row {row_count} of line {index} ends at {:?}, past the column end {:?}",
            row.right(),
            viewport.right() - px(SCROLLBAR_WIDTH)
        );
        row_count += 1;
    }
    Shape {
        row_count,
        height: f32::from(line.size.height),
    }
}

fn read_shapes(cx: &mut VisualTestContext) -> Vec<Shape> {
    draw(cx);
    (0..TEXTS.len())
        .map(|index| read_shape(index, cx))
        .collect()
}

#[gpui_kit::test]
fn a_line_wraps_and_measures_the_same_active_and_inactive_at_every_width(cx: &mut TestAppContext) {
    let (harness, cx) = open_wrapping(cx);
    let mut wrapped_rows = 0;
    for width in WIDTHS {
        cx.simulate_resize(gpui_kit::size(px(width), px(800.)));
        draw(cx);
        play_at(&harness, 0., cx);
        let inactive = read_shapes(cx);
        wrapped_rows += inactive.iter().map(|shape| shape.row_count).sum::<usize>();

        for index in 0..TEXTS.len() {
            play_at(&harness, index as f32 * 4. + 1.5, cx);
            assert_eq!(
                harness.view.read_with(cx, |view, _| view.active),
                Some(index)
            );
            let active = read_shapes(cx);
            assert_eq!(active, inactive, "width {width}, active line {index}");
        }
    }
    assert!(wrapped_rows > WIDTHS.len() * TEXTS.len() * 2);
}

#[gpui_kit::test]
fn an_unbreakable_word_is_split_into_rows_that_fit_the_column(cx: &mut TestAppContext) {
    let (harness, cx) = open_wrapping(cx);
    cx.simulate_resize(gpui_kit::size(px(320.), px(800.)));
    play_at(&harness, 13.5, cx);
    let shapes = read_shapes(cx);
    assert!(shapes[3].row_count >= 3);
    assert!(shapes[4].row_count >= 3);
}
