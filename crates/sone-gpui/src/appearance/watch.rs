use gpui_kit::*;
use sone_core::theme_file::ThemeFile;
use sone_core::theme_watch::{watch_theme_file, WatchGuard};
use tokio::sync::mpsc::unbounded_channel;

use super::store::resolve_colors;
use super::{apply_colors, ActiveColors, ThemeStore};

pub struct ThemeReloaded;

pub struct ThemeWatcher {
    store: ThemeStore,
    _guard: Option<WatchGuard>,
    _task: Task<()>,
}

struct GlobalThemeWatcher(Entity<ThemeWatcher>);

impl Global for GlobalThemeWatcher {}

impl EventEmitter<ThemeReloaded> for ThemeWatcher {}

impl ThemeWatcher {
    pub fn start(store: ThemeStore, cx: &mut App) {
        let (changes, mut incoming) = unbounded_channel::<Option<ThemeFile>>();
        let guard = match watch_theme_file(store.sync(), store.path().to_path_buf(), move |file| {
            let _ = changes.send(file);
        }) {
            Ok(guard) => Some(guard),
            Err(message) => {
                log::warn!("[theme] {message}");
                None
            }
        };
        let watcher = cx.new(|cx| {
            let task = cx.spawn(async move |this: WeakEntity<Self>, cx| {
                while let Some(file) = incoming.recv().await {
                    if this.update(cx, |this, cx| this.handle(file, cx)).is_err() {
                        break;
                    }
                }
            });
            Self {
                store,
                _guard: guard,
                _task: task,
            }
        });
        cx.set_global(GlobalThemeWatcher(watcher));
    }

    pub fn global(cx: &App) -> Option<Entity<Self>> {
        cx.try_global::<GlobalThemeWatcher>()
            .map(|global| global.0.clone())
    }

    fn handle(&mut self, file: Option<ThemeFile>, cx: &mut Context<Self>) {
        let Some(file) = file else {
            let colors = ActiveColors::read(cx);
            if let Err(message) = self.store.save(&colors.accent, &colors.bg_base) {
                log::warn!("[theme] {message}");
            }
            return;
        };
        let (accent, bg_base) = resolve_colors(&file);
        apply_colors(&accent, &bg_base, cx);
        cx.refresh_windows();
        cx.emit(ThemeReloaded);
    }
}
