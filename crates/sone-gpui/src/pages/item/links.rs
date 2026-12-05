use serde_json::Value;

use super::{is_deep_link, title};
use crate::pages::json::JsonExt;

const REWIND_ID: &str = "rewind_url";
const REWIND_HOST: &str = "rewind.tidal.com/";
const REWIND_COVER_SIZES: [u32; 3] = [267, 533, 1024];
const PICK_ARTISTS_URL: &str = "tidal://pick-artists";
const MIGRATION_API_URL: &str = "https://api.tidal.com/v2/onboarding/tmm/migration";

fn deep_link_data(item: &Value) -> &Value {
    item.get("data").unwrap_or(item)
}

pub fn external_deep_link_url(item: &Value) -> Option<&str> {
    if !is_deep_link(item) {
        return None;
    }
    let data = deep_link_data(item);
    let url = data.text("url").or_else(|| data.text("id"))?;
    let scheme = url.split_once("://")?.0;
    (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")).then_some(url)
}

pub fn task_url(item: &Value) -> Option<&'static str> {
    if item.text("_itemType") != Some("TASK") && item.text("type") != Some("TASK") {
        return None;
    }
    deep_link_data(item)
        .list("actions")
        .iter()
        .find_map(|action| match action.text("url")? {
            PICK_ARTISTS_URL => Some("https://tidal.com/pick-artists"),
            MIGRATION_API_URL => {
                Some("https://offer.tidal.com/playlist/migration/26180fa2974a442282303354c30853f3")
            }
            _ => None,
        })
}

fn rewind_url(item: &Value) -> Option<&str> {
    let url = external_deep_link_url(item)?;
    let is_rewind = deep_link_data(item).text("id") == Some(REWIND_ID)
        || url
            .to_ascii_lowercase()
            .contains(&format!("//{REWIND_HOST}"));
    is_rewind.then_some(url)
}

fn is_year(text: &str) -> bool {
    text.len() == 4 && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn rewind_year(item: &Value) -> Option<String> {
    let url = rewind_url(item)?;
    let host_index = url.to_ascii_lowercase().find(REWIND_HOST);
    let from_url = host_index
        .and_then(|index| url[index + REWIND_HOST.len()..].split_once('/'))
        .map(|(year, _)| year)
        .filter(|year| is_year(year));
    from_url.map(str::to_string).or_else(|| {
        let title = title(item);
        let mut words = title.split(|c: char| !c.is_ascii_alphanumeric());
        words.find(|word| is_year(word)).map(str::to_string)
    })
}

pub fn rewind_cover_url(item: &Value, size: u32) -> Option<String> {
    let year = rewind_year(item)?;
    let size = REWIND_COVER_SIZES
        .into_iter()
        .find(|available| size <= *available)
        .unwrap_or(REWIND_COVER_SIZES[2]);
    Some(format!(
        "https://{REWIND_HOST}{year}/rewind_cover_{year}_{size}.jpg"
    ))
}
