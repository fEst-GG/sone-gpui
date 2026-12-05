use base64::Engine;
use serde::Deserialize;
use sone_core::SoneError;

use super::transport::check_status;
use super::{StreamInfo, TidalClient};

const FORMATS: [(&str, &str); 4] = [
    ("HEAACV1", "LOW"),
    ("AACLC", "HIGH"),
    ("FLAC", "LOSSLESS"),
    ("FLAC_HIRES", "HI_RES_LOSSLESS"),
];
const HI_RES_FORMAT: &str = "FLAC_HIRES";

#[derive(Debug, Clone, PartialEq)]
pub struct TrackManifest {
    pub uri: String,
    pub quality: String,
    pub is_protected: bool,
    pub is_preview: bool,
    pub track_replay_gain: Option<f64>,
    pub track_peak_amplitude: Option<f64>,
    pub album_replay_gain: Option<f64>,
    pub album_peak_amplitude: Option<f64>,
}

#[derive(Deserialize)]
struct Document {
    data: Resource,
}

#[derive(Deserialize)]
struct Resource {
    attributes: Attributes,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Attributes {
    #[serde(default)]
    uri: String,
    #[serde(default)]
    formats: Vec<String>,
    #[serde(default)]
    track_presentation: Option<String>,
    #[serde(default)]
    drm_data: Option<serde_json::Value>,
    #[serde(default)]
    track_audio_normalization_data: Option<NormalizationData>,
    #[serde(default)]
    album_audio_normalization_data: Option<NormalizationData>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NormalizationData {
    replay_gain: Option<f64>,
    peak_amplitude: Option<f64>,
}

fn list_formats(quality_ceiling: &str, has_secret: bool) -> Vec<&'static str> {
    let last = FORMATS
        .iter()
        .position(|(_, quality)| *quality == quality_ceiling)
        .unwrap_or(FORMATS.len() - 1);
    FORMATS[..=last]
        .iter()
        .map(|(format, _)| *format)
        .filter(|format| has_secret || *format != HI_RES_FORMAT)
        .collect()
}

impl TidalClient {
    pub async fn get_download_manifest(
        &self,
        track_id: u64,
        quality_ceiling: &str,
    ) -> Result<TrackManifest, SoneError> {
        self.get_manifest(track_id, quality_ceiling, "DOWNLOAD")
            .await
    }

    pub async fn get_playback_manifest(
        &self,
        track_id: u64,
        quality_ceiling: &str,
    ) -> Result<TrackManifest, SoneError> {
        self.get_manifest(track_id, quality_ceiling, "PLAYBACK")
            .await
    }

    async fn get_manifest(
        &self,
        track_id: u64,
        quality_ceiling: &str,
        usage: &str,
    ) -> Result<TrackManifest, SoneError> {
        let mut query = vec![
            ("manifestType", "MPEG_DASH"),
            ("uriScheme", "DATA"),
            ("usage", usage),
            ("adaptive", "false"),
        ];
        let formats = list_formats(quality_ceiling, self.has_client_secret());
        query.extend(formats.into_iter().map(|format| ("formats", format)));
        let response = self
            .execute(|client| {
                client
                    .get(format!(
                        "{}/trackManifests/{track_id}",
                        self.base_urls.openapi
                    ))
                    .query(&query)
                    .header("Accept", "application/vnd.api+json")
            })
            .await?;
        let body = check_status(response).await?;
        let document: Document = serde_json::from_str(&body)?;
        Ok(describe_manifest(document.data.attributes))
    }
}

fn describe_manifest(attributes: Attributes) -> TrackManifest {
    let quality = FORMATS
        .iter()
        .rev()
        .find(|(format, _)| attributes.formats.iter().any(|other| other == format))
        .map_or("", |(_, quality)| *quality);
    let track_gain = attributes
        .track_audio_normalization_data
        .unwrap_or_default();
    let album_gain = attributes
        .album_audio_normalization_data
        .unwrap_or_default();
    TrackManifest {
        uri: attributes.uri,
        quality: quality.into(),
        is_protected: attributes.drm_data.is_some_and(|data| !data.is_null()),
        is_preview: attributes.track_presentation.as_deref() != Some("FULL"),
        track_replay_gain: track_gain.replay_gain,
        track_peak_amplitude: track_gain.peak_amplitude,
        album_replay_gain: album_gain.replay_gain,
        album_peak_amplitude: album_gain.peak_amplitude,
    }
}

impl TrackManifest {
    pub fn decode(&self) -> Result<String, SoneError> {
        let unsupported = || SoneError::Parse("unsupported manifest address".into());
        let (media_type, data) = self
            .uri
            .strip_prefix("data:")
            .and_then(|rest| rest.split_once(','))
            .ok_or_else(unsupported)?;
        if !media_type.ends_with(";base64") {
            return Err(unsupported());
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|_| unsupported())?;
        String::from_utf8(bytes).map_err(|_| unsupported())
    }

    pub(crate) fn to_stream_info(&self) -> Option<StreamInfo> {
        if self.is_protected || self.is_preview {
            return None;
        }
        let manifest = self.decode().ok()?;
        if has_content_protection(&manifest) {
            return None;
        }
        let representation = manifest
            .split("<Representation")
            .nth(1)?
            .split('>')
            .next()?;
        let codec = read_attribute(representation, "codecs").map(shorten_codec);
        let sample_rate =
            read_attribute(representation, "audioSamplingRate").and_then(|rate| rate.parse().ok());
        let bit_depth = read_attribute(representation, "id")
            .and_then(|id| id.split(',').nth(2))
            .and_then(|depth| depth.parse().ok());
        Some(StreamInfo {
            url: String::new(),
            codec,
            bit_depth,
            sample_rate,
            audio_quality: Some(self.quality.clone()).filter(|quality| !quality.is_empty()),
            audio_mode: None,
            asset_presentation: None,
            preview_reason: None,
            manifest: Some(manifest),
            manifest_mime_type: None,
            manifest_hash: None,
            track_id: None,
            album_replay_gain: self.album_replay_gain,
            album_peak_amplitude: self.album_peak_amplitude,
            track_replay_gain: self.track_replay_gain,
            track_peak_amplitude: self.track_peak_amplitude,
        })
    }
}

pub(crate) fn has_content_protection(manifest: &str) -> bool {
    manifest.contains("ContentProtection")
}

fn read_attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    tag.split_whitespace().find_map(|pair| {
        let value = pair.strip_prefix(name)?.strip_prefix("=\"")?;
        value.split('"').next()
    })
}

fn shorten_codec(codecs: &str) -> String {
    let codecs = codecs.to_uppercase();
    match codecs.contains("FLAC") {
        true => "FLAC".into(),
        false => codecs.split('.').next().unwrap_or_default().into(),
    }
}

#[cfg(test)]
mod tests {
    use fake_tidal::{FakeMedia, FakeTidal};

    use super::super::test_support::connect;
    use super::list_formats;

    #[test]
    fn formats_follow_the_quality_ceiling() {
        assert_eq!(list_formats("HIGH", true), ["HEAACV1", "AACLC"]);
        assert_eq!(list_formats("LOSSLESS", true), ["HEAACV1", "AACLC", "FLAC"]);
        assert_eq!(list_formats("HI_RES_LOSSLESS", true).len(), 4);
        assert_eq!(list_formats("HI_RES", true).len(), 4);
        assert_eq!(list_formats("HI_RES_LOSSLESS", false).len(), 3);
    }

    #[tokio::test]
    async fn a_download_manifest_is_requested_and_decoded() {
        let server = FakeTidal::start().await;
        let client = connect(&server, "token-0");

        let manifest = client.get_download_manifest(7, "LOSSLESS").await.unwrap();

        let requests = server.requests_to("GET", "/trackManifests/7");
        assert_eq!(requests[0].query("usage"), "DOWNLOAD");
        assert_eq!(
            requests[0].query_list("formats"),
            ["HEAACV1", "AACLC", "FLAC"]
        );
        assert_eq!(manifest.quality, "LOSSLESS");
        assert_eq!(manifest.track_replay_gain, Some(-6.5));
        assert!(!manifest.is_protected);
        assert!(!manifest.is_preview);
        assert!(manifest.decode().unwrap().contains("<SegmentTemplate"));
    }

    #[tokio::test]
    async fn protection_and_previews_are_recognized() {
        let server = FakeTidal::start().await;
        let media = FakeMedia {
            is_protected: true,
            is_preview: true,
            ..FakeMedia::generate(7)
        };
        server.state().media.insert(7, media);
        let client = connect(&server, "token-0");

        let manifest = client.get_download_manifest(7, "HIGH").await.unwrap();

        assert!(manifest.is_protected);
        assert!(manifest.is_preview);
    }
}
