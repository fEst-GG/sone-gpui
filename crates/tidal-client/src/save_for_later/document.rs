use serde_json::Value;

use super::{SaveForLaterRef, SaveForLaterType};

#[derive(Debug, Default)]
pub(crate) struct SaveForLaterDocument {
    pub(crate) data: Vec<Value>,
    pub(crate) included: Vec<Value>,
    pub(crate) next_cursor: Option<String>,
}

pub(crate) fn read_next_cursor(doc: &Value) -> Option<String> {
    let links = doc.get("links")?;
    if let Some(cursor) = links
        .pointer("/meta/nextCursor")
        .and_then(Value::as_str)
        .filter(|cursor| !cursor.is_empty())
    {
        return Some(cursor.to_string());
    }
    let next = links.get("next")?.as_str()?;
    let query = next.split_once('?')?.1;
    let query = query.split_once('#').map_or(query, |(query, _)| query);
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| form_decode(key) == "page[cursor]")
        .map(|(_, value)| form_decode(value))
        .filter(|cursor| !cursor.is_empty())
}

fn form_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let escaped = bytes
            .get(index + 1..index + 3)
            .filter(|digits| digits.iter().all(u8::is_ascii_hexdigit))
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        match (bytes[index], escaped) {
            (b'%', Some(byte)) => {
                decoded.push(byte);
                index += 3;
                continue;
            }
            (b'+', _) => decoded.push(b' '),
            (byte, _) => decoded.push(byte),
        }
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn read_resource_key(resource: &Value) -> Option<(&str, &str)> {
    Some((
        resource.get("type")?.as_str()?,
        resource.get("id")?.as_str()?,
    ))
}

fn read_array(doc: &Value, key: &str) -> Vec<Value> {
    doc.get(key)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

pub(crate) fn read_refs(doc: &Value) -> Vec<SaveForLaterRef> {
    doc.get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|resource| {
            let (resource_type, id) = read_resource_key(resource)?;
            Some(SaveForLaterRef::new(
                SaveForLaterType::from_resource_type(resource_type)?,
                id,
            ))
        })
        .collect()
}

pub(crate) fn read_document(doc: Value) -> SaveForLaterDocument {
    SaveForLaterDocument {
        next_cursor: read_next_cursor(&doc),
        data: read_array(&doc, "data"),
        included: read_array(&doc, "included"),
    }
}

pub(crate) fn list_track_ids(page: &SaveForLaterDocument) -> Vec<String> {
    page.data
        .iter()
        .filter_map(read_resource_key)
        .filter(|(resource_type, _)| *resource_type == "tracks")
        .map(|(_, id)| id.to_string())
        .collect()
}

fn merge_relationships(old: &Value, new: &mut Value) {
    let Some(old_relationships) = old.get("relationships").and_then(Value::as_object) else {
        return;
    };
    let Some(resource) = new.as_object_mut() else {
        return;
    };
    let mut merged = old_relationships.clone();
    if let Some(Value::Object(new_relationships)) = resource.remove("relationships") {
        for (name, relationship) in new_relationships {
            if relationship.get("data").is_some() || !merged.contains_key(&name) {
                merged.insert(name, relationship);
            }
        }
    }
    resource.insert("relationships".into(), Value::Object(merged));
}

fn find_position(included: &[Value], key: (&str, &str)) -> Option<usize> {
    included
        .iter()
        .position(|resource| read_resource_key(resource) == Some(key))
}

pub(crate) fn merge_tracks_doc(page: &mut SaveForLaterDocument, tracks_doc: Value) {
    for mut resource in read_array(&tracks_doc, "data") {
        let Some(key) = read_resource_key(&resource).map(|(t, id)| (t.to_string(), id.to_string()))
        else {
            continue;
        };
        match find_position(&page.included, (&key.0, &key.1)) {
            Some(index) => {
                merge_relationships(&page.included[index], &mut resource);
                page.included[index] = resource;
            }
            None => page.included.push(resource),
        }
    }
    for resource in read_array(&tracks_doc, "included") {
        let Some(key) = read_resource_key(&resource) else {
            continue;
        };
        if find_position(&page.included, key).is_none() {
            page.included.push(resource);
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn next_cursor_reads_meta_then_next_link() {
        assert_eq!(
            read_next_cursor(&json!({"links":{"self":"/x","meta":{"nextCursor":"abc"}}}))
                .as_deref(),
            Some("abc")
        );
        assert_eq!(
            read_next_cursor(
                &json!({"links":{"self":"/x","next":"/x?include=items&page%5Bcursor%5D=q%2Fz"}})
            )
            .as_deref(),
            Some("q/z")
        );
        assert_eq!(read_next_cursor(&json!({"links":{"self":"/x"}})), None);
    }

    #[test]
    fn next_cursor_decodes_next_link_forms() {
        let next = |link: &str| read_next_cursor(&json!({"links":{"next":link}}));
        assert_eq!(
            next("/x?page[cursor]=a+b%3D%3D#f").as_deref(),
            Some("a b==")
        );
        assert_eq!(
            next("/x?page%5Bcursor%5D=%E2%9C%93%zz").as_deref(),
            Some("\u{2713}%zz")
        );
        assert_eq!(next("/x?page[cursor]=%+1").as_deref(), Some("% 1"));
        assert_eq!(next("/x?include=items").as_deref(), None);
    }

    #[test]
    fn refs_and_track_ids_come_from_the_data_array() {
        let doc = json!({"data":[
            {"id":"1","type":"tracks","meta":{"addedAt":"t"}},
            {"id":"2","type":"albums","meta":{"addedAt":"t"}},
            {"id":"3","type":"mixes"}
        ],"links":{"self":"/x"}});
        assert_eq!(
            read_refs(&doc),
            vec![
                SaveForLaterRef::new(SaveForLaterType::Track, "1"),
                SaveForLaterRef::new(SaveForLaterType::Album, "2"),
            ]
        );
        assert_eq!(list_track_ids(&read_document(doc)), vec!["1".to_string()]);
    }

    #[test]
    fn merging_replaces_a_track_and_dedupes_what_it_includes() {
        let mut page = read_document(json!({"data":[{"id":"1","type":"tracks"}],"included":[
            {"id":"1","type":"tracks","relationships":{"artists":{"data":[{"id":"9","type":"artists"}]}}},
            {"id":"a1","type":"artworks"}],"links":{"self":"/x"}}));
        merge_tracks_doc(
            &mut page,
            json!({"data":[{"id":"1","type":"tracks","relationships":{"albums":{"data":[{"id":"7","type":"albums"}]}}}],
            "included":[{"id":"7","type":"albums"},{"id":"a1","type":"artworks"}]}),
        );
        let count = |kind: &str| page.included.iter().filter(|r| r["type"] == kind).count();
        assert_eq!(count("tracks"), 1);
        assert_eq!(count("artworks"), 1);
        assert_eq!(count("albums"), 1);
        let track = page
            .included
            .iter()
            .find(|r| r["type"] == "tracks")
            .unwrap();
        assert_eq!(track["relationships"]["albums"]["data"][0]["id"], "7");
        assert_eq!(track["relationships"]["artists"]["data"][0]["id"], "9");
    }

    #[test]
    fn merging_keeps_data_over_a_links_only_relationship() {
        let mut page = read_document(json!({"data":[{"id":"1","type":"tracks"}],"included":[
            {"id":"1","type":"tracks","relationships":{"artists":{"data":[{"id":"9","type":"artists"}]}}}]}));
        merge_tracks_doc(
            &mut page,
            json!({"data":[{"id":"1","type":"tracks","relationships":{
            "artists":{"links":{"self":"/x"}},
            "albums":{"data":[{"id":"7","type":"albums"}]}}}],
            "included":[{"type":"albums"},{"id":"8"}]}),
        );
        let track = &page.included[0];
        assert_eq!(track["relationships"]["artists"]["data"][0]["id"], "9");
        assert_eq!(track["relationships"]["albums"]["data"][0]["id"], "7");
        assert_eq!(page.included.len(), 1);
    }
}
