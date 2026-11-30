use tidal_client::tidal_api::TidalClient;

const VIDEO_QUALITY: &str = "HIGH";
const PROXY_REFUSAL: &str = "proxy blocked";
pub(super) const PROTECTED_MESSAGE: &str = "This video is protected and can't be played";
pub(super) const UNAVAILABLE_MESSAGE: &str = "This video can't be played right now";
pub(super) const PROXY_MESSAGE: &str = "Videos can't be played through a proxy";

pub(super) async fn resolve_video_uri(
    client: TidalClient,
    video_id: u64,
) -> Result<String, String> {
    let info = client
        .get_video_stream_url(video_id, VIDEO_QUALITY)
        .await
        .map_err(|error| {
            log::warn!(
                "[video] {video_id} could not be resolved: {}",
                error.log_safe()
            );
            UNAVAILABLE_MESSAGE.to_string()
        })?;
    if info.is_protected() {
        log::info!("[video] {video_id} is protected; refusing it");
        return Err(PROTECTED_MESSAGE.into());
    }
    log::debug!("[video] {video_id} resolved; starting playback");
    Ok(info.url().to_string())
}

pub(super) fn describe_failure(message: &str) -> &'static str {
    log::warn!("[video] playback failed: {message}");
    match message.contains(PROXY_REFUSAL) {
        true => PROXY_MESSAGE,
        false => UNAVAILABLE_MESSAGE,
    }
}
