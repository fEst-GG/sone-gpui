use sone_audio::local_media::make_local_uri;
use sone_core::SoneError;
use sone_offline::OfflineLibrary;
use sone_store::OfflineMedia;
use tidal_client::stream_selection::{compute_norm_gain, resolve_stream_info};
use tidal_client::tidal_api::{StreamInfo, TidalClient};

use super::audio_engine::build_play_uri;

pub(super) struct PlayableStream {
    pub(super) uri: String,
    pub(super) stream_info: StreamInfo,
    pub(super) is_local: bool,
}

impl PlayableStream {
    pub(super) fn norm_gain(&self) -> f64 {
        let info = &self.stream_info;
        compute_norm_gain(
            info.track_replay_gain.or(info.album_replay_gain),
            info.track_peak_amplitude.or(info.album_peak_amplitude),
        )
    }
}

pub(super) async fn resolve_stream(
    client: TidalClient,
    offline: Option<OfflineLibrary>,
    track_id: u64,
    quality_ceiling: String,
) -> Result<PlayableStream, SoneError> {
    let local_media = tokio::task::spawn_blocking(move || offline?.find(track_id).ok()).await;
    if let Ok(Some(media)) = local_media {
        return Ok(PlayableStream {
            uri: make_local_uri(&track_id.to_string()),
            stream_info: describe_media(&media)?,
            is_local: true,
        });
    }
    let stream_info = resolve_stream_info(&client, track_id, &quality_ceiling).await?;
    Ok(PlayableStream {
        uri: build_play_uri(&stream_info),
        stream_info,
        is_local: false,
    })
}

fn describe_media(media: &OfflineMedia) -> Result<StreamInfo, SoneError> {
    let gain = media.normalization;
    Ok(serde_json::from_value(serde_json::json!({
        "url": "",
        "codec": media.codec,
        "bitDepth": media.bit_depth,
        "sampleRate": media.sample_rate,
        "audioQuality": media.quality,
        "trackReplayGain": gain.track_replay_gain,
        "trackPeakAmplitude": gain.track_peak_amplitude,
        "albumReplayGain": gain.album_replay_gain,
        "albumPeakAmplitude": gain.album_peak_amplitude,
    }))?)
}
