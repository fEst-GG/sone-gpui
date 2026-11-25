use serde_json::Value;

use super::json::JsonExt;

const HERO_MIN_WIDTH: u64 = 640;

pub fn pick_avatar_href(files: &[Value]) -> Option<String> {
    let squares: Vec<&Value> = files
        .iter()
        .filter(|file| file.count("width").is_some() && file.count("width") == file.count("height"))
        .collect();
    let pool: Vec<&Value> = if squares.is_empty() {
        files.iter().collect()
    } else {
        squares
    };
    pool.last()?.text("href").map(str::to_string)
}

pub fn pick_hero_file(files: &[Value]) -> Option<&Value> {
    let first = files.first()?;
    let mut with_width: Vec<&Value> = files
        .iter()
        .filter(|file| file.count("width").is_some())
        .collect();
    if with_width.is_empty() {
        return Some(first);
    }
    with_width.sort_by_key(|file| file.count("width"));
    with_width
        .iter()
        .find(|file| file.count("width") >= Some(HERO_MIN_WIDTH))
        .or_else(|| with_width.last())
        .copied()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn files() -> Vec<Value> {
        vec![
            json!({ "href": "wide", "width": 1280, "height": 720 }),
            json!({ "href": "big", "width": 640, "height": 640 }),
            json!({ "href": "small", "width": 320, "height": 320 }),
        ]
    }

    #[test]
    fn the_avatar_is_the_smallest_square_rendition() {
        assert_eq!(pick_avatar_href(&files()).as_deref(), Some("small"));
        assert_eq!(
            pick_avatar_href(&[json!({ "href": "x" })]).as_deref(),
            Some("x")
        );
        assert_eq!(pick_avatar_href(&[]), None);
    }

    #[test]
    fn the_hero_is_the_smallest_rendition_of_at_least_640_pixels() {
        let href = |files: &[Value]| {
            pick_hero_file(files).and_then(|file| file.text("href").map(str::to_string))
        };
        assert_eq!(href(&files()).as_deref(), Some("big"));
        let small = vec![
            json!({ "href": "a", "width": 100 }),
            json!({ "href": "b", "width": 300 }),
        ];
        assert_eq!(href(&small).as_deref(), Some("b"));
        assert_eq!(href(&[json!({ "href": "z" })]).as_deref(), Some("z"));
    }
}
