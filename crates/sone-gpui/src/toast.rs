use std::time::Duration;

use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};

const TOAST_DURATION: Duration = Duration::from_secs(3);
const ENTER_DURATION: Duration = Duration::from_millis(250);
const ENTER_OFFSET: f32 = 12.;
const BOTTOM_OFFSET: f32 = 104.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Error,
}

struct Toast {
    id: usize,
    message: SharedString,
    kind: ToastKind,
    _dismiss_task: Task<()>,
}

#[derive(Default)]
pub struct Toaster {
    toasts: Vec<Toast>,
    next_id: usize,
}

struct GlobalToaster(Entity<Toaster>);

impl Global for GlobalToaster {}

impl Toaster {
    pub fn init(cx: &mut App) {
        let toaster = cx.new(|_| Self::default());
        cx.set_global(GlobalToaster(toaster));
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalToaster>().0.clone()
    }

    pub fn show(message: impl Into<SharedString>, kind: ToastKind, cx: &mut App) {
        Self::global(cx).update(cx, |this, cx| this.push(message.into(), kind, cx));
    }

    fn push(&mut self, message: SharedString, kind: ToastKind, cx: &mut Context<Self>) {
        let id = self.next_id;
        self.next_id += 1;
        let dismiss_task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOAST_DURATION).await;
            this.update(cx, |this, cx| this.dismiss(id, cx)).ok();
        });
        self.toasts.push(Toast {
            id,
            message,
            kind,
            _dismiss_task: dismiss_task,
        });
        cx.notify();
    }

    fn dismiss(&mut self, id: usize, cx: &mut Context<Self>) {
        self.toasts.retain(|toast| toast.id != id);
        cx.notify();
    }

    #[cfg(test)]
    pub fn messages(&self) -> Vec<(ToastKind, String)> {
        self.toasts
            .iter()
            .map(|toast| (toast.kind, toast.message.to_string()))
            .collect()
    }
}

fn render_badge(kind: ToastKind, theme: &DerivedTheme) -> impl IntoElement {
    let (icon, icon_color, background) = match kind {
        ToastKind::Success => ("icons/check.svg", theme.accent, theme.accent.alpha(0.15)),
        ToastKind::Error => (
            "icons/circle-alert.svg",
            theme.error,
            theme.error.alpha(0.15),
        ),
    };
    div()
        .size(px(20.))
        .flex_shrink_0()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(background)
        .child(svg().path(icon).size(px(12.)).text_color(icon_color))
}

impl Toaster {
    fn render_toast(
        &self,
        toast: &Toast,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let id = toast.id;
        let hover_text = theme.text_primary;
        div()
            .id(("toast", id))
            .debug_selector(|| format!("toast-{id}"))
            .occlude()
            .flex()
            .items_center()
            .gap(px(10.))
            .pl(px(14.))
            .pr(px(10.))
            .py(px(10.))
            .bg(theme.bg_surface)
            .border_1()
            .border_color(theme.bg_inset)
            .rounded_xl()
            .shadow_2xl()
            .max_w(px(380.))
            .min_w(px(220.))
            .child(render_badge(toast.kind, theme))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(13.))
                    .line_height(px(17.9))
                    .font_weight(TypeRole::BodyMedium.emphasized_weight())
                    .text_color(theme.text_secondary)
                    .child(toast.message.clone()),
            )
            .child(
                div()
                    .id("toast-dismiss")
                    .group("toast-dismiss")
                    .flex_shrink_0()
                    .p(px(2.))
                    .rounded(px(4.))
                    .cursor_pointer()
                    .child(
                        svg()
                            .path("icons/x.svg")
                            .size(px(14.))
                            .text_color(theme.text_faint)
                            .group_hover("toast-dismiss", move |style| {
                                style.text_color(hover_text)
                            }),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.dismiss(id, cx))),
            )
            .with_animation(
                ("toast-enter", id),
                Animation::new(ENTER_DURATION).with_easing(ease_out_quint()),
                |this, delta| {
                    this.opacity(delta)
                        .relative()
                        .top(px(ENTER_OFFSET * (1. - delta)))
                },
            )
    }
}

impl Render for Toaster {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let toasts: Vec<AnyElement> = self
            .toasts
            .iter()
            .rev()
            .map(|toast| self.render_toast(toast, &theme, cx).into_any_element())
            .collect();
        div()
            .absolute()
            .bottom(px(BOTTOM_OFFSET))
            .left_0()
            .right_0()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .children(toasts)
    }
}
