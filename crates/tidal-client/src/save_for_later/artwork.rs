use std::collections::HashMap;

use serde_json::{json, Value};

pub(super) type Index<'a> = HashMap<(&'a str, &'a str), &'a Value>;

struct ArtworkFile<'a> {
    href: &'a str,
    width: u64,
}

pub(super) fn artwork_uuid(href: &str) -> Option<String> {
    let path = href.split(['?', '#']).next()?;
    path.match_indices("/images/").find_map(|(start, marker)| {
        let parts: Vec<&str> = path[start + marker.len()..].split('/').collect();
        let [uuid @ .., file] = parts.as_slice() else {
            return None;
        };
        let is_sized_file = uuid.len() == 5
            && uuid.iter().all(|part| !part.is_empty())
            && is_sized_image_name(file);
        is_sized_file.then(|| uuid.join("-"))
    })
}

fn is_sized_image_name(name: &str) -> bool {
    let Some((size, extension)) = name.split_once('.') else {
        return false;
    };
    let is_word = !extension.is_empty()
        && extension
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_');
    let is_size = size.split_once('x').is_some_and(|(width, height)| {
        [width, height]
            .iter()
            .all(|side| !side.is_empty() && side.bytes().all(|byte| byte.is_ascii_digit()))
    });
    is_word && is_size
}

pub(super) fn list_related<'a>(
    index: &Index<'a>,
    resource: &Value,
    relationship: &str,
) -> Vec<&'a Value> {
    resource
        .pointer(&format!("/relationships/{relationship}/data"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|reference| {
            let key = (
                reference.get("type")?.as_str()?,
                reference.get("id")?.as_str()?,
            );
            index.get(&key).copied()
        })
        .collect()
}

fn list_artwork_files<'a>(
    index: &Index<'a>,
    resource: &Value,
    relationship: &str,
) -> Vec<ArtworkFile<'a>> {
    let artworks = list_related(index, resource, relationship);
    let artwork = artworks
        .iter()
        .find(|artwork| artwork.pointer("/attributes/mediaType") == Some(&json!("IMAGE")))
        .or_else(|| artworks.first());
    let mut files: Vec<ArtworkFile> = artwork
        .and_then(|artwork| artwork.pointer("/attributes/files"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|file| {
            Some(ArtworkFile {
                href: file.get("href")?.as_str()?,
                width: file
                    .pointer("/meta/width")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
            })
        })
        .collect();
    files.sort_by_key(|file| file.width);
    files
}

pub(super) fn find_artwork_id(
    index: &Index,
    resource: &Value,
    relationship: &str,
) -> Option<String> {
    list_artwork_files(index, resource, relationship)
        .iter()
        .find_map(|file| artwork_uuid(file.href))
}

pub(super) fn build_mix_images(index: &Index, resource: &Value) -> Option<Value> {
    let files = list_artwork_files(index, resource, "coverArt");
    let first = files.first()?;
    let up_to = |max: u64| {
        files
            .iter()
            .rev()
            .find(|file| file.width <= max)
            .unwrap_or(first)
            .href
    };
    Some(json!({
        "SMALL": { "url": up_to(320) },
        "MEDIUM": { "url": up_to(640) },
        "LARGE": { "url": files[files.len() - 1].href },
    }))
}
