use gpui_kit::*;

use super::button::{render_button, ButtonStyle};
use super::focus::{FocusRing, TextEdit, TextHandler};
use crate::appearance::DerivedTheme;

pub const FIRST_KEY_ID: &str = "tv-key-a";
const KEY_ROWS: [&str; 5] = ["abcdefg", "hijklmn", "opqrstu", "vwxyz'-", "1234567890"];

pub fn render_keyboard(
    ring: &FocusRing,
    page_scroll: &ScrollHandle,
    on_edit: TextHandler,
    theme: &DerivedTheme,
) -> Div {
    let render_key =
        |id: String, icon: Option<&'static str>, label: Option<SharedString>, edit: TextEdit| {
            let on_press = on_edit.clone();
            let on_text = on_edit.clone();
            let is_first_key = id == FIRST_KEY_ID;
            render_button(ring, id, icon, label, ButtonStyle::Plain, theme)
                .group("tv-keyboard")
                .scroller(page_scroll)
                .with_default(is_first_key)
                .on_press(move |_, cx| {
                    on_press(edit.clone(), cx);
                })
                .on_text(move |edit, cx| on_text(edit, cx))
        };
    let rows = KEY_ROWS.map(|row| {
        div().flex().gap_2().children(row.chars().map(|letter| {
            let text = letter.to_string();
            render_key(
                format!("tv-key-{letter}"),
                None,
                Some(text.clone().into()),
                TextEdit::Insert(text),
            )
        }))
    });
    let actions = div()
        .flex()
        .gap_2()
        .child(render_key(
            "tv-key-space".into(),
            Some("icons/space.svg"),
            None,
            TextEdit::Insert(" ".into()),
        ))
        .child(render_key(
            "tv-key-delete".into(),
            Some("icons/delete.svg"),
            None,
            TextEdit::DeleteBack,
        ))
        .child(render_key(
            "tv-key-clear".into(),
            Some("icons/x.svg"),
            None,
            TextEdit::Clear,
        ));
    div()
        .flex()
        .flex_col()
        .gap_2()
        .children(rows)
        .child(actions)
}

pub fn apply_edit(text: &mut String, edit: TextEdit) -> bool {
    match edit {
        TextEdit::Insert(characters) => text.push_str(&characters),
        TextEdit::DeleteBack => return text.pop().is_some(),
        TextEdit::Clear if text.is_empty() => return false,
        TextEdit::Clear => text.clear(),
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{apply_edit, TextEdit};

    #[test]
    fn edits_change_the_text_and_report_whether_anything_changed() {
        let mut text = String::new();
        let cases = [
            (TextEdit::DeleteBack, false, ""),
            (TextEdit::Insert("d".into()), true, "d"),
            (TextEdit::Insert("a".into()), true, "da"),
            (TextEdit::DeleteBack, true, "d"),
            (TextEdit::Clear, true, ""),
            (TextEdit::Clear, false, ""),
        ];
        for (edit, is_changed, expected) in cases {
            assert_eq!(apply_edit(&mut text, edit.clone()), is_changed, "{edit:?}");
            assert_eq!(text, expected, "{edit:?}");
        }
    }
}
