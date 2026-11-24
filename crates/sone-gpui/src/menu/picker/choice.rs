use gpui_kit::*;
use sone_store::ROOT_FOLDER_ID;

use super::{Picker, PickerEvent, PickerPurpose, PickerRow};

#[derive(Clone)]
pub enum Choice {
    Create,
    ShowAll,
    Back,
    Row(PickerRowRef),
    Root,
}

#[derive(Clone)]
pub struct PickerRowRef {
    pub(super) id: String,
    pub(super) title: String,
}

impl From<&PickerRow> for PickerRowRef {
    fn from(row: &PickerRow) -> Self {
        Self {
            id: row.id.clone(),
            title: row.title.clone(),
        }
    }
}

impl Picker {
    pub(super) fn list_choices(&self, cx: &App) -> Vec<Choice> {
        if self.is_showing_all {
            let rows = self.list_matching_rows(cx);
            return std::iter::once(Choice::Back)
                .chain(rows.iter().map(|row| Choice::Row(row.into())))
                .collect();
        }
        let mut choices = vec![Choice::Create, Choice::ShowAll];
        let recent_rows = self.list_recent_rows(cx);
        choices.extend(recent_rows.iter().map(|row| Choice::Row(row.into())));
        if matches!(self.purpose, PickerPurpose::MovePlaylist(_)) {
            choices.push(Choice::Root);
        }
        choices
    }

    pub(super) fn run_choice(
        &mut self,
        choice: Choice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match choice {
            Choice::Create => cx.emit(PickerEvent::CreationRequested),
            Choice::ShowAll => self.show_all(window, cx),
            Choice::Back => self.show_default(window, cx),
            Choice::Row(row) => self.choose(row.id, row.title, cx),
            Choice::Root => self.choose(ROOT_FOLDER_ID.into(), "Playlists".into(), cx),
        }
    }

    pub(super) fn handle_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let choices = self.list_choices(cx);
        match event.keystroke.key.as_str() {
            "down" => self.move_highlight(choices.len(), 1, cx),
            "up" => self.move_highlight(choices.len(), choices.len().saturating_sub(1), cx),
            "enter" => {
                if let Some(choice) = self.highlighted_index.and_then(|index| choices.get(index)) {
                    self.run_choice(choice.clone(), window, cx);
                }
            }
            "escape" => cx.emit(PickerEvent::Closed),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn move_highlight(&mut self, count: usize, step: usize, cx: &mut Context<Self>) {
        if count == 0 {
            return;
        }
        self.highlighted_index = Some(match self.highlighted_index {
            Some(index) => (index + step) % count,
            None if step == 1 => 0,
            None => count - 1,
        });
        cx.notify();
    }
}
