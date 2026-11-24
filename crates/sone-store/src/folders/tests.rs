use super::{Folder, FolderContents, FolderEntry, FolderItem, ROOT_FOLDER_ID};
use crate::{ItemChanges, LibraryStore, Playlist, SyncState};

fn make_playlist(uuid: &str, title: &str) -> FolderEntry {
    FolderEntry {
        item: FolderItem::Playlist(Playlist {
            uuid: uuid.into(),
            title: title.into(),
            last_modified: title.into(),
            ..Default::default()
        }),
        added_at: "2026".into(),
    }
}

fn make_folder(id: &str, number_of_items: u32) -> FolderEntry {
    FolderEntry {
        item: FolderItem::Folder(Folder {
            id: id.into(),
            name: id.into(),
            last_modified: String::new(),
            number_of_items,
        }),
        added_at: "2026".into(),
    }
}

fn make_contents(folder_id: &str, entries: &[FolderEntry]) -> FolderContents {
    FolderContents {
        folder_id: folder_id.into(),
        entries: entries.to_vec(),
    }
}

#[test]
fn a_replaced_folder_reports_what_changed() {
    let store = LibraryStore::open_in_memory().unwrap();
    store
        .replace_folders(&[make_contents(
            ROOT_FOLDER_ID,
            &[make_playlist("a", "A"), make_playlist("b", "B")],
        )])
        .unwrap();

    let entries = [make_playlist("c", "C"), make_playlist("a", "Renamed")];
    let changes = store
        .replace_folders(&[make_contents(ROOT_FOLDER_ID, &entries)])
        .unwrap();

    assert_eq!(
        changes,
        ItemChanges {
            added_ids: vec!["c".into()],
            removed_ids: vec!["b".into()],
            updated_ids: vec!["a".into()],
        }
    );
    assert_eq!(store.folder_entries(ROOT_FOLDER_ID).unwrap(), entries);
    assert_eq!(store.playlist("b").unwrap(), None);
}

#[test]
fn a_playlist_moved_to_a_folder_is_updated_rather_than_removed() {
    let store = LibraryStore::open_in_memory().unwrap();
    store
        .replace_folders(&[
            make_contents(
                ROOT_FOLDER_ID,
                &[make_folder("f", 0), make_playlist("a", "A")],
            ),
            make_contents("f", &[]),
        ])
        .unwrap();

    let changes = store
        .replace_folders(&[
            make_contents(ROOT_FOLDER_ID, &[make_folder("f", 1)]),
            make_contents("f", &[make_playlist("a", "A")]),
        ])
        .unwrap();

    assert_eq!(changes.updated_ids, vec!["a"]);
    assert!(changes.added_ids.is_empty() && changes.removed_ids.is_empty());
    assert_eq!(store.folder_of_playlist("a").unwrap().as_deref(), Some("f"));
    assert_eq!(
        store.folder_entries(ROOT_FOLDER_ID).unwrap(),
        vec![make_folder("f", 1)]
    );
}

#[test]
fn a_removed_folder_takes_its_playlists_along() {
    let store = LibraryStore::open_in_memory().unwrap();
    store
        .replace_folders(&[
            make_contents(ROOT_FOLDER_ID, &[make_folder("f", 1)]),
            make_contents("f", &[make_folder("nested", 1)]),
            make_contents("nested", &[make_playlist("a", "A")]),
        ])
        .unwrap();

    let changes = store.remove_folder_entry("f").unwrap();

    assert_eq!(changes.removed_ids, vec!["f", "nested", "a"]);

    assert!(store.folder_entries(ROOT_FOLDER_ID).unwrap().is_empty());
    assert_eq!(store.playlist("a").unwrap(), None);
}

#[test]
fn a_folder_that_comes_back_is_read_again() {
    let store = LibraryStore::open_in_memory().unwrap();
    let root = make_contents(ROOT_FOLDER_ID, &[make_folder("f", 0)]);
    store.replace_folders(std::slice::from_ref(&root)).unwrap();
    let state = SyncState {
        etag: Some("7".into()),
        ..SyncState::default()
    };
    store.set_sync_state("folder:root", &state).unwrap();
    store.set_sync_state("folder:f", &state).unwrap();

    store
        .replace_folders(&[make_contents(ROOT_FOLDER_ID, &[])])
        .unwrap();
    store.replace_folders(&[root]).unwrap();

    assert_eq!(store.sync_state("folder:f").unwrap().etag, None);
    assert_eq!(store.sync_state("folder:root").unwrap(), state);
}

#[test]
fn a_new_entry_goes_below_the_folders() {
    let store = LibraryStore::open_in_memory().unwrap();
    store
        .replace_folders(&[make_contents(
            ROOT_FOLDER_ID,
            &[make_folder("f", 0), make_playlist("a", "A")],
        )])
        .unwrap();

    store
        .insert_folder_entry(ROOT_FOLDER_ID, &make_playlist("b", "B"))
        .unwrap();

    assert_eq!(
        store.folder_entries(ROOT_FOLDER_ID).unwrap(),
        vec![
            make_folder("f", 0),
            make_playlist("b", "B"),
            make_playlist("a", "A")
        ]
    );
}

#[test]
fn a_moved_playlist_is_listed_in_its_new_folder() {
    let store = LibraryStore::open_in_memory().unwrap();
    store
        .replace_folders(&[make_contents(
            ROOT_FOLDER_ID,
            &[
                make_folder("f", 0),
                make_playlist("a", "A"),
                make_playlist("b", "B"),
            ],
        )])
        .unwrap();

    store.move_playlist("a", "f").unwrap();

    assert_eq!(
        store.folder_entries("f").unwrap(),
        vec![make_playlist("a", "A")]
    );
    assert_eq!(
        store.folder_entries(ROOT_FOLDER_ID).unwrap(),
        vec![make_folder("f", 1), make_playlist("b", "B")]
    );

    store.move_playlist("a", ROOT_FOLDER_ID).unwrap();

    assert_eq!(
        store.folder_entries(ROOT_FOLDER_ID).unwrap(),
        vec![
            make_folder("f", 0),
            make_playlist("a", "A"),
            make_playlist("b", "B")
        ]
    );
}

#[test]
fn an_etag_lives_until_the_playlist_changes() {
    let store = LibraryStore::open_in_memory().unwrap();
    let make_root = |title| make_contents(ROOT_FOLDER_ID, &[make_playlist("a", title)]);
    store.replace_folders(&[make_root("A")]).unwrap();
    store.set_playlist_etag("a", Some("7")).unwrap();

    store.replace_folders(&[make_root("A")]).unwrap();
    assert_eq!(store.playlist_etag("a").unwrap().as_deref(), Some("7"));

    store.replace_folders(&[make_root("Renamed")]).unwrap();
    assert_eq!(store.playlist_etag("a").unwrap(), None);
}
