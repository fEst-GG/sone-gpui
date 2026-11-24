use serde_json::Value;

use super::json::JsonExt;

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
}
