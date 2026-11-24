use std::collections::HashSet;

use rusqlite::{params, OptionalExtension, Row, Transaction};
use serde_json::Value;
use tidal_client::tidal_api::FavoriteKind;

use crate::{LibraryStore, StoreError};

#[derive(Debug, Clone, PartialEq)]
pub struct Favorite {
    pub id: String,
    pub added_at: String,
    pub item: Value,
}

impl LibraryStore {
    pub fn favorites(&self, kind: FavoriteKind) -> Result<Vec<Favorite>, StoreError> {
        let connection = self.lock();
        let mut statement = connection.prepare_cached(
            "SELECT item_id, added_at, item FROM favorites
             WHERE kind = ?1 ORDER BY added_at DESC, item_id",
        )?;
        let rows = statement.query_map(params![kind.as_str()], read_favorite)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn favorite_ids(&self, kind: FavoriteKind) -> Result<HashSet<String>, StoreError> {
        let connection = self.lock();
        let mut statement =
            connection.prepare_cached("SELECT item_id FROM favorites WHERE kind = ?1")?;
        let rows = statement.query_map(params![kind.as_str()], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn favorite_ids_without_item(
        &self,
        kind: FavoriteKind,
    ) -> Result<HashSet<String>, StoreError> {
        let connection = self.lock();
        let mut statement = connection
            .prepare_cached("SELECT item_id FROM favorites WHERE kind = ?1 AND item = 'null'")?;
        let rows = statement.query_map(params![kind.as_str()], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn find_favorite(
        &self,
        kind: FavoriteKind,
        id: &str,
    ) -> Result<Option<Favorite>, StoreError> {
        Ok(self
            .lock()
            .query_row(
                "SELECT item_id, added_at, item FROM favorites
                 WHERE kind = ?1 AND item_id = ?2",
                params![kind.as_str(), id],
                read_favorite,
            )
            .optional()?)
    }

    pub fn upsert_favorites(
        &self,
        kind: FavoriteKind,
        favorites: &[Favorite],
    ) -> Result<(), StoreError> {
        self.apply_favorites(kind, favorites, &[])
    }

    pub fn remove_favorites(&self, kind: FavoriteKind, ids: &[String]) -> Result<(), StoreError> {
        self.apply_favorites(kind, &[], ids)
    }

    pub fn apply_favorites(
        &self,
        kind: FavoriteKind,
        favorites: &[Favorite],
        removed_ids: &[String],
    ) -> Result<(), StoreError> {
        let mut connection = self.lock();
        let transaction = connection.transaction()?;
        remove_rows(&transaction, kind, removed_ids)?;
        upsert_rows(&transaction, kind, favorites)?;
        transaction.commit()?;
        Ok(())
    }
}

fn read_favorite(row: &Row) -> rusqlite::Result<Favorite> {
    Ok(Favorite {
        id: row.get(0)?,
        added_at: row.get(1)?,
        item: serde_json::from_str(&row.get::<_, String>(2)?).unwrap_or_default(),
    })
}

fn upsert_rows(
    transaction: &Transaction,
    kind: FavoriteKind,
    favorites: &[Favorite],
) -> Result<(), StoreError> {
    let mut statement = transaction.prepare_cached(
        "INSERT OR REPLACE INTO favorites (kind, item_id, added_at, item)
         VALUES (?1, ?2, ?3, ?4)",
    )?;
    for favorite in favorites {
        statement.execute(params![
            kind.as_str(),
            favorite.id,
            favorite.added_at,
            favorite.item.to_string()
        ])?;
    }
    Ok(())
}

fn remove_rows(
    transaction: &Transaction,
    kind: FavoriteKind,
    ids: &[String],
) -> Result<(), StoreError> {
    let mut statement =
        transaction.prepare_cached("DELETE FROM favorites WHERE kind = ?1 AND item_id = ?2")?;
    for id in ids {
        statement.execute(params![kind.as_str(), id])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tidal_client::tidal_api::FavoriteKind;

    use super::Favorite;
    use crate::LibraryStore;

    fn make_favorite(id: &str, added_at: &str) -> Favorite {
        Favorite {
            id: id.into(),
            added_at: added_at.into(),
            item: json!({ "title": id }),
        }
    }

    #[test]
    fn favorites_are_listed_newest_first_and_kept_apart_by_kind() {
        let store = LibraryStore::open_in_memory().unwrap();
        let (old, new) = (make_favorite("1", "2025"), make_favorite("2", "2026"));
        store
            .upsert_favorites(FavoriteKind::Track, &[old.clone(), new.clone()])
            .unwrap();
        store
            .upsert_favorites(FavoriteKind::Album, &[make_favorite("1", "2024")])
            .unwrap();

        assert_eq!(
            store.favorites(FavoriteKind::Track).unwrap(),
            vec![new.clone(), old]
        );
        store
            .remove_favorites(FavoriteKind::Track, &["1".into()])
            .unwrap();
        assert_eq!(store.favorites(FavoriteKind::Track).unwrap(), vec![new]);
        assert_eq!(store.favorite_ids(FavoriteKind::Album).unwrap().len(), 1);
    }
}
