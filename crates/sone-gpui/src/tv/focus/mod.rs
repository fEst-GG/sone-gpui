mod geometry;
mod target;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::*;

use crate::menu::MenuTarget;
use crate::redraw::notify_after_draw;

pub use geometry::Direction;
use geometry::{calculate_reveal_offset, is_beside, pick_next};
pub use target::FocusTarget;

pub type PressHandler = Rc<dyn Fn(&mut Window, &mut App)>;
pub type ArrowHandler = Rc<dyn Fn(Direction, &mut Window, &mut App) -> bool>;
pub type TextHandler = Rc<dyn Fn(TextEdit, &mut App) -> bool>;

#[derive(Debug, Clone, PartialEq)]
pub enum TextEdit {
    Insert(String),
    DeleteBack,
    Clear,
}

struct Target {
    id: SharedString,
    bounds: Bounds<Pixels>,
    group: Option<SharedString>,
    is_group_remembered: bool,
    scrollers: Vec<ScrollHandle>,
    is_side: bool,
    is_entry: bool,
    is_default: bool,
    on_press: Option<PressHandler>,
    on_arrow: Option<ArrowHandler>,
    menu: Option<MenuTarget>,
    on_text: Option<TextHandler>,
}

#[derive(Default)]
struct RingState {
    current: Option<SharedString>,
    targets: Vec<Target>,
    remembered: HashMap<SharedString, SharedString>,
    content_focus: Option<SharedString>,
}

impl RingState {
    fn find(&self, id: &str) -> Option<&Target> {
        self.targets.iter().find(|target| target.id == id)
    }

    fn current_target(&self) -> Option<&Target> {
        self.find(self.current.as_deref()?)
    }

    fn set_current(&mut self, id: SharedString) {
        let (group, is_side) = match self.find(&id) {
            Some(target) => (target.group.clone(), target.is_side),
            None => (None, false),
        };
        if let Some(group) = group {
            self.remembered.insert(group, id.clone());
        }
        if !is_side {
            self.content_focus = Some(id.clone());
        }
        self.current = Some(id);
    }

    fn can_reach(&self, origin: &Target, candidate: &Target, direction: Direction) -> bool {
        if origin.is_side == candidate.is_side {
            return true;
        }
        match origin.is_side {
            true => direction == Direction::Right,
            false => direction == Direction::Left,
        }
    }

    fn resolve_entry<'a>(
        &'a self,
        origin: &Target,
        nearest: &'a Target,
        direction: Direction,
    ) -> &'a Target {
        let Some(group) = nearest
            .group
            .as_ref()
            .filter(|group| origin.group.as_ref() != Some(*group))
        else {
            return nearest;
        };
        let is_in_group = |target: &&Target| target.group.as_ref() == Some(group);
        if let Some(entry) = self
            .targets
            .iter()
            .filter(is_in_group)
            .find(|target| target.is_entry)
        {
            return entry;
        }
        self.remembered
            .get(group)
            .and_then(|id| self.find(id))
            .filter(|remembered| {
                nearest.is_group_remembered
                    || is_beside(origin.bounds, remembered.bounds, direction)
            })
            .unwrap_or(nearest)
    }
}

#[derive(Clone, Default)]
pub struct FocusRing(Rc<RefCell<RingState>>);

impl FocusRing {
    pub fn current(&self) -> Option<SharedString> {
        self.0.borrow().current.clone()
    }

    pub fn is_current(&self, id: &str) -> bool {
        self.0.borrow().current.as_deref() == Some(id)
    }

    pub fn focus_side_entry(&self) {
        let mut state = self.0.borrow_mut();
        if state.current_target().is_some_and(|target| target.is_side) {
            return;
        }
        let entry = state
            .targets
            .iter()
            .find(|target| target.is_side && target.is_entry)
            .map(|target| target.id.clone());
        if let Some(id) = entry {
            state.set_current(id);
        }
    }

    pub fn content_focus(&self) -> Option<SharedString> {
        self.0.borrow().content_focus.clone()
    }

    pub fn focus(&self, id: Option<SharedString>) {
        let mut state = self.0.borrow_mut();
        match id {
            Some(id) => state.set_current(id),
            None => state.current = None,
        }
    }

    pub fn move_focus(&self, direction: Direction) -> bool {
        let mut state = self.0.borrow_mut();
        let Some(origin) = state.current_target() else {
            let fallback = state.targets.iter().find(|target| match direction {
                Direction::Left => target.is_side && target.is_entry,
                _ => target.is_default,
            });
            let Some(id) = fallback.map(|target| target.id.clone()) else {
                return false;
            };
            state.set_current(id);
            return true;
        };
        let candidates: Vec<&Target> = state
            .targets
            .iter()
            .filter(|target| target.id != origin.id && state.can_reach(origin, target, direction))
            .collect();
        let content_target = match origin.is_side && direction == Direction::Right {
            true => state.content_focus.as_deref().and_then(|id| state.find(id)),
            false => None,
        };
        let boxes: Vec<Bounds<Pixels>> = candidates.iter().map(|target| target.bounds).collect();
        let next_target = match (content_target, pick_next(origin.bounds, &boxes, direction)) {
            (Some(target), _) => target,
            (None, Some(index)) => state.resolve_entry(origin, candidates[index], direction),
            (None, None) => return false,
        };
        for handle in &next_target.scrollers {
            let offset = calculate_reveal_offset(
                next_target.bounds,
                handle.bounds(),
                handle.offset(),
                handle.max_offset(),
            );
            if offset != handle.offset() {
                handle.set_offset(offset);
            }
        }
        let id = next_target.id.clone();
        state.set_current(id);
        true
    }

    pub fn current_bounds(&self) -> Option<Bounds<Pixels>> {
        self.0.borrow().current_target().map(|target| target.bounds)
    }

    pub fn current_menu(&self) -> Option<(MenuTarget, Bounds<Pixels>)> {
        let state = self.0.borrow();
        let target = state.current_target()?;
        Some((target.menu.clone()?, target.bounds))
    }

    pub fn text_handler(&self) -> Option<TextHandler> {
        self.0
            .borrow()
            .current_target()
            .and_then(|target| target.on_text.clone())
    }

    pub fn arrow_handler(&self) -> Option<ArrowHandler> {
        self.0
            .borrow()
            .current_target()
            .and_then(|target| target.on_arrow.clone())
    }

    pub fn press(&self, window: &mut Window, cx: &mut App) -> bool {
        let handler = self
            .0
            .borrow()
            .current_target()
            .and_then(|target| target.on_press.clone());
        match handler {
            Some(handler) => {
                handler(window, cx);
                true
            }
            None => false,
        }
    }

    pub fn render_frame_start(&self) -> impl IntoElement {
        let ring = self.clone();
        canvas(
            move |_, _, _| ring.0.borrow_mut().targets.clear(),
            |_, _, _, _| {},
        )
        .absolute()
        .size_0()
    }

    pub fn render_frame_end(&self) -> impl IntoElement {
        let ring = self.clone();
        canvas(
            move |_, window, cx| {
                let mut state = ring.0.borrow_mut();
                if state.current_target().is_some() {
                    return;
                }
                let fallback = state
                    .targets
                    .iter()
                    .find(|target| target.is_default)
                    .map(|target| target.id.clone());
                if let Some(id) = fallback {
                    state.set_current(id);
                    notify_after_draw(window, cx);
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0()
    }

    fn register(&self, target: Target) {
        self.0.borrow_mut().targets.push(target);
    }
}
