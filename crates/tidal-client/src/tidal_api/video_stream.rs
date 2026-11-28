use base64::Engine;
use serde::{Deserialize, Serialize};
use sone_core::{describe_json_error, SoneError};

use super::manifest::has_content_protection;
use super::TidalClient;

const EMU_MIME_TYPE: &str = "application/vnd.tidal.emu";
const DASH_MIME_TYPE: &str = "application/dash+xml";
const CLEAR_ENCRYPTION: &str = "NONE";

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct VideoStreamInfo {
    pub(crate) url: String,
    pub(crate) video_quality: String,
    pub(crate) manifest_mime_type: String,
    pub(crate) video_id: u64,
    pub(crate) is_protected: bool,
}

impl VideoStreamInfo {
    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn is_protected(&self) -> bool {
        self.is_protected
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlaybackInfo {
    video_id: u64,
    video_quality: String,
    manifest_mime_type: String,
    manifest: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EmuManifest {
    urls: Vec<String>,
    #[serde(default)]
    encryption_type: Option<String>,
    #[serde(default)]
    key_id: Option<String>,
}

impl TidalClient {
    pub async fn get_video_stream_url(
        &self,
        video_id: u64,
        video_quality: &str,
    ) -> Result<VideoStreamInfo, SoneError> {
        let cc = self.country_code();
        let body = self
            .api_get_body(
                &format!("/videos/{}/playbackinfopostpaywall", video_id),
                &[
                    ("countryCode", &cc),
                    ("videoquality", video_quality),
                    ("playbackmode", "STREAM"),
                    ("assetpresentation", "FULL"),
                ],
            )
            .await?;
        parse_playback_info(&body)
    }
}

fn parse_playback_info(body: &str) -> Result<VideoStreamInfo, SoneError> {
    let data = serde_json::from_str::<PlaybackInfo>(body)
        .map_err(|e| SoneError::Parse(describe_json_error(&e)))?;
    let manifest_bytes = base64::engine::general_purpose::STANDARD
        .decode(&data.manifest)
        .map_err(|e| SoneError::Parse(format!("Failed to decode manifest: {}", e)))?;
    let manifest = String::from_utf8(manifest_bytes)
        .map_err(|e| SoneError::Parse(format!("Invalid manifest encoding: {}", e)))?;
    let (url, is_protected) = match data.manifest_mime_type.as_str() {
        EMU_MIME_TYPE => read_emu_manifest(&manifest)?,
        DASH_MIME_TYPE if has_content_protection(&manifest) => (String::new(), true),
        other => {
            return Err(SoneError::Parse(format!(
                "Unsupported video manifest type: {other}"
            )))
        }
    };
    Ok(VideoStreamInfo {
        url,
        video_quality: data.video_quality,
        manifest_mime_type: data.manifest_mime_type,
        video_id: data.video_id,
        is_protected,
    })
}

fn read_emu_manifest(manifest: &str) -> Result<(String, bool), SoneError> {
    let emu = serde_json::from_str::<EmuManifest>(manifest)
        .map_err(|e| SoneError::Parse(format!("{} - Manifest: {}", e, manifest)))?;
    let is_encrypted = emu
        .encryption_type
        .as_deref()
        .is_some_and(|kind| kind != CLEAR_ENCRYPTION);
    let has_key = emu.key_id.as_deref().is_some_and(|key| !key.is_empty());
    let url = emu
        .urls
        .into_iter()
        .next()
        .ok_or(SoneError::Parse("No URL in video manifest".into()))?;
    Ok((url, is_encrypted || has_key))
}

#[cfg(test)]
mod tests {
    use base64::Engine;
    use fake_tidal::{FakeTidal, Fault};
    use serde_json::json;

    use crate::tidal_api::test_support::connect;

    const VIDEO_ID: u64 = 75;
    const HLS_URL: &str = "https://video.example/master.m3u8";

    fn serve_playback_info(server: &FakeTidal, mime_type: &str, manifest: &str) {
        let body = json!({
            "videoId": VIDEO_ID,
            "videoQuality": "HIGH",
            "manifestMimeType": mime_type,
            "manifest": base64::engine::general_purpose::STANDARD.encode(manifest),
        });
        server.fail_next(
            "GET",
            "playbackinfopostpaywall",
            Fault::Status(200, body.to_string()),
        );
    }

    #[tokio::test]
    async fn a_clear_hls_manifest_yields_its_playlist() {
        let server = FakeTidal::start().await;
        let manifest = json!({
            "mimeType": "application/vnd.apple.mpegurl",
            "urls": [HLS_URL],
            "encryptionType": "NONE",
        });
        serve_playback_info(&server, super::EMU_MIME_TYPE, &manifest.to_string());
        let client = connect(&server, "token-0");

        let info = client.get_video_stream_url(VIDEO_ID, "HIGH").await.unwrap();

        let request = &server.requests_to("GET", "/videos/75/playbackinfopostpaywall")[0];
        assert_eq!(request.query("videoquality"), "HIGH");
        assert_eq!(request.query("playbackmode"), "STREAM");
        assert_eq!((info.url(), info.is_protected()), (HLS_URL, false));
    }

    #[tokio::test]
    async fn encrypted_manifests_are_marked_protected() {
        let manifests = [
            (
                super::EMU_MIME_TYPE,
                json!({ "urls": [HLS_URL], "encryptionType": "OLD_AES" }).to_string(),
            ),
            (
                super::EMU_MIME_TYPE,
                json!({ "urls": [HLS_URL], "keyId": "a1b2" }).to_string(),
            ),
            (
                super::DASH_MIME_TYPE,
                "<MPD><ContentProtection schemeIdUri=\"urn:uuid:edef\"/></MPD>".to_string(),
            ),
        ];
        for (mime_type, manifest) in manifests {
            let server = FakeTidal::start().await;
            serve_playback_info(&server, mime_type, &manifest);
            let client = connect(&server, "token-0");

            let info = client.get_video_stream_url(VIDEO_ID, "HIGH").await.unwrap();

            assert!(info.is_protected(), "{manifest}");
        }
    }

    #[tokio::test]
    async fn an_unknown_manifest_type_is_an_error() {
        let server = FakeTidal::start().await;
        serve_playback_info(&server, "application/x-unknown", "{}");
        let client = connect(&server, "token-0");

        assert!(client.get_video_stream_url(VIDEO_ID, "HIGH").await.is_err());
    }
}
