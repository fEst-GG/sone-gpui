use std::rc::Rc;

use gpui_kit::*;

use super::arrangement::ListSort;
use super::collect::{collect_entries, collect_folder_entries, collect_loved_entry};
use super::entry::LibraryEntry;
use super::query::LibraryQuery;
use super::LibraryPanel;
use crate::collection::Library;
use crate::offline::Downloads;

struct ListingKey {
    revision: u64,
    query: LibraryQuery,
    sort: ListSort,
    folder_id: Option<String>,
    user_id: Option<u64>,
}

impl ListingKey {
    fn matches(&self, panel: &LibraryPanel) -> bool {
        self.revision == panel.revision
            && self.sort == panel.sort
            && self.user_id == panel.user_id
            && self.query == panel.query
            && self.folder_id.as_deref() == panel.current_folder().map(|folder| folder.id.as_str())
    }
}

pub(super) struct Listing {
    key: ListingKey,
    entries: Rc<Vec<LibraryEntry>>,
}

impl LibraryPanel {
    pub(super) fn listing(&mut self, cx: &App) -> Rc<Vec<LibraryEntry>> {
        if let Some(listing) = self
            .listing
            .as_ref()
            .filter(|listing| listing.key.matches(self))
        {
            return listing.entries.clone();
        }
        let key = ListingKey {
            revision: self.revision,
            query: self.query.clone(),
            sort: self.sort,
            folder_id: self.current_folder().map(|folder| folder.id.clone()),
            user_id: self.user_id,
        };
        let entries = Rc::new(self.build_entries(cx));
        self.listing = Some(Listing {
            key,
            entries: entries.clone(),
        });
        #[cfg(test)]
        {
            self.listing_build_count += 1;
        }
        entries
    }

    fn build_entries(&self, cx: &App) -> Vec<LibraryEntry> {
        let library = Library::global(cx).read(cx);
        let downloads = Downloads::global(cx).read(cx);
        let mut entries = match (self.current_folder(), library.is_loading()) {
            (Some(folder), _) => {
                collect_folder_entries(library, downloads, &folder.id, self.user_id)
            }
            (None, true) => collect_loved_entry(library, downloads),
            (None, false) => collect_entries(library, downloads, self.user_id),
        };
        self.sort
            .sort(&mut entries, library, self.current_folder().is_none());
        entries.retain(|entry| self.query.matches(entry));
        entries
    }

    #[cfg(test)]
    pub fn listing_build_count(&self) -> usize {
        self.listing_build_count
    }
}
