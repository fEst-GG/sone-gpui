use super::entry::{EntryTarget, LibraryEntry};
use crate::navigation::LibraryFilter;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Owner {
    You,
    Others,
}

impl Owner {
    pub const ALL: [Owner; 2] = [Owner::You, Owner::Others];

    pub fn label(self) -> &'static str {
        match self {
            Owner::You => "By you",
            Owner::Others => "By others",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct LibraryQuery {
    pub kind: Option<LibraryFilter>,
    pub owner: Option<Owner>,
    pub is_downloaded_only: bool,
    pub text: String,
}

impl LibraryQuery {
    pub fn toggle_kind(&mut self, kind: LibraryFilter) {
        self.kind = match self.kind == Some(kind) {
            true => None,
            false => Some(kind),
        };
        self.owner = None;
    }

    pub fn toggle_owner(&mut self, owner: Owner) {
        self.owner = match self.owner == Some(owner) {
            true => None,
            false => Some(owner),
        };
    }

    pub fn toggle_downloaded(&mut self) {
        self.is_downloaded_only = !self.is_downloaded_only;
    }

    pub fn clear_chips(&mut self) {
        *self = Self {
            text: std::mem::take(&mut self.text),
            ..Self::default()
        };
    }

    pub fn has_chips(&self) -> bool {
        self.kind.is_some() || self.is_downloaded_only
    }

    pub fn matches(&self, entry: &LibraryEntry) -> bool {
        let is_kind_matching = self.kind.is_none_or(|kind| entry.is_of_kind(kind));
        if entry.target == EntryTarget::Loved {
            return is_kind_matching;
        }
        let is_owner_matching = self.owner.is_none_or(|owner| match owner {
            Owner::You => entry.is_own,
            Owner::Others => !entry.is_own,
        });
        let is_downloaded_matching = !self.is_downloaded_only || entry.is_downloaded;
        let is_text_matching = self.text.is_empty()
            || entry
                .title
                .to_lowercase()
                .contains(&self.text.to_lowercase());
        is_kind_matching && is_owner_matching && is_downloaded_matching && is_text_matching
    }
}

#[cfg(test)]
mod tests {
    use super::super::entry::{EntryTarget, LibraryEntry};
    use super::{LibraryQuery, Owner};
    use crate::artwork::ImageKind;
    use crate::navigation::{LibraryFilter, PlaylistSummary};

    fn playlist(title: &str, is_own: bool, is_downloaded: bool) -> LibraryEntry {
        LibraryEntry {
            key: title.into(),
            target: EntryTarget::Playlist(PlaylistSummary::default()),
            title: title.into(),
            subtitle: String::new(),
            image: None,
            image_kind: ImageKind::Playlist,
            added_at: String::new(),
            creator: String::new(),
            is_own,
            is_downloaded,
            is_pinned: false,
        }
    }

    fn album(title: &str, is_downloaded: bool) -> LibraryEntry {
        LibraryEntry {
            target: EntryTarget::Album {
                album_id: 1,
                title: title.into(),
            },
            image_kind: ImageKind::Album,
            ..playlist(title, false, is_downloaded)
        }
    }

    fn titles<'a>(query: &LibraryQuery, entries: &'a [LibraryEntry]) -> Vec<&'a str> {
        entries
            .iter()
            .filter(|entry| query.matches(entry))
            .map(|entry| entry.title.as_str())
            .collect()
    }

    #[test]
    fn chips_combine_the_way_spotify_combines_them() {
        let entries = [
            playlist("Mine", true, false),
            playlist("Theirs", false, true),
            album("Record", true),
        ];
        let mut query = LibraryQuery::default();
        assert_eq!(titles(&query, &entries), ["Mine", "Theirs", "Record"]);

        query.toggle_kind(LibraryFilter::Playlists);
        assert_eq!(titles(&query, &entries), ["Mine", "Theirs"]);
        query.toggle_owner(Owner::You);
        assert_eq!(titles(&query, &entries), ["Mine"]);
        query.toggle_owner(Owner::Others);
        query.toggle_downloaded();
        assert_eq!(titles(&query, &entries), ["Theirs"]);

        query.toggle_kind(LibraryFilter::Albums);
        assert_eq!(query.owner, None);
        assert_eq!(titles(&query, &entries), ["Record"]);
        query.clear_chips();
        assert_eq!(titles(&query, &entries), ["Mine", "Theirs", "Record"]);
    }

    #[test]
    fn the_text_matches_titles_in_any_case_and_survives_clearing_the_chips() {
        let entries = [
            playlist("Вечерний джаз", true, false),
            playlist("Rock", true, false),
        ];
        let mut query = LibraryQuery {
            text: "ДЖАЗ".into(),
            ..LibraryQuery::default()
        };
        assert_eq!(titles(&query, &entries), ["Вечерний джаз"]);

        query.toggle_downloaded();
        query.clear_chips();

        assert_eq!(query.text, "ДЖАЗ");
        assert!(!query.has_chips());
    }
}
