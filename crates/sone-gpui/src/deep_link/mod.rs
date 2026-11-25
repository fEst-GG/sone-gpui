#[cfg(test)]
mod tests;

use gpui_kit::*;

const SCHEME: &str = "tidal://";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeepLink {
    Album(u64),
    Artist(u64),
    Playlist(String),
    Mix(String),
    Track(u64),
}

impl DeepLink {
    pub fn parse(url: &str) -> Option<Self> {
        let path = url.strip_prefix(SCHEME)?;
        let path = path.split(['?', '#']).next()?;
        let mut parts = path.split('/').filter(|part| !part.is_empty());
        let (kind, id) = (parts.next()?, parts.next()?);
        let number = || id.parse::<u64>().ok();
        match kind.to_lowercase().as_str() {
            "track" => number().map(Self::Track),
            "album" => number().map(Self::Album),
            "artist" => number().map(Self::Artist),
            "playlist" => Some(Self::Playlist(id.to_string())),
            "mix" => Some(Self::Mix(id.to_string())),
            _ => None,
        }
    }
}

pub fn find_in_args(args: impl IntoIterator<Item = String>) -> Option<String> {
    args.into_iter().find(|arg| arg.starts_with(SCHEME))
}

struct ActiveDeepLinks(Entity<DeepLinks>);

impl Global for ActiveDeepLinks {}

#[derive(Default)]
pub struct DeepLinks {
    pending_url: Option<String>,
}

impl DeepLinks {
    pub fn init(cx: &mut App) {
        let deep_links = cx.new(|_| Self::default());
        cx.set_global(ActiveDeepLinks(deep_links));
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<ActiveDeepLinks>().0.clone()
    }

    pub fn receive(&mut self, url: String, cx: &mut Context<Self>) {
        self.pending_url = Some(url);
        cx.notify();
    }

    pub fn take_pending(&mut self) -> Option<String> {
        self.pending_url.take()
    }
}
