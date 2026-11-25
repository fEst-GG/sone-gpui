use serde_json::Value;
use tidal_client::tidal_api::{TidalClient, TidalTrack};

use crate::pages::loading::PageError;

#[derive(Debug, Clone, PartialEq)]
pub struct Credit {
    pub role: String,
    pub names: String,
}

pub async fn fetch_mix_tracks(
    client: TidalClient,
    mix_id: String,
) -> Result<Vec<TidalTrack>, PageError> {
    let mix = client.get_mix_items(&mix_id).await?;
    Ok(mix.tracks)
}

pub async fn fetch_credits(client: TidalClient, track_id: u64) -> Result<Vec<Credit>, PageError> {
    let credits = client.get_track_credits(track_id).await?;
    let credits = serde_json::to_value(credits)?;
    Ok(parse_credits(&credits))
}

pub async fn fetch_artist_bio(client: TidalClient, artist_id: u64) -> Result<String, PageError> {
    Ok(client.get_artist_bio(artist_id).await?)
}

fn parse_credits(credits: &Value) -> Vec<Credit> {
    let Some(credits) = credits.as_array() else {
        return Vec::new();
    };
    credits
        .iter()
        .map(|credit| {
            let names: Vec<&str> = credit
                .get("contributors")
                .and_then(Value::as_array)
                .map(|contributors| {
                    contributors
                        .iter()
                        .filter_map(|contributor| contributor.get("name").and_then(Value::as_str))
                        .collect()
                })
                .unwrap_or_default();
            Credit {
                role: credit
                    .get("creditType")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                names: names.join(", "),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{parse_credits, Credit};

    #[test]
    fn a_credit_lists_its_contributors_in_one_line() {
        let credits = json!([
            { "creditType": "Producer", "contributors": [{ "name": "A", "id": 9 }, { "name": "B" }] },
            { "creditType": "Mixer", "contributors": [] }
        ]);
        assert_eq!(
            parse_credits(&credits),
            [
                Credit {
                    role: "Producer".into(),
                    names: "A, B".into()
                },
                Credit {
                    role: "Mixer".into(),
                    names: String::new()
                }
            ]
        );
        assert!(parse_credits(&json!({})).is_empty());
    }
}
