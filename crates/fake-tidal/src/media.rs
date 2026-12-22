use serde_json::{json, Value};

use crate::collection::{FakeState, Reply};
use crate::request::FakeRequest;

const SEGMENT_COUNT: u8 = 4;
const SEGMENT_SIZE_BYTES: usize = 100_000;

#[derive(Debug, Clone)]
pub struct FakeMedia {
    pub segments: Vec<Vec<u8>>,
    pub is_protected: bool,
    pub is_preview: bool,
    pub has_content_protection: bool,
    pub best_format: Option<&'static str>,
}

#[derive(Debug, Clone, Default)]
pub struct FakeAlbum {
    pub title: String,
    pub track_ids: Vec<u64>,
}

impl FakeMedia {
    pub fn generate(track_id: u64) -> Self {
        let mut segments = vec![make_init_segment(b"fLaC")];
        for number in 1..=SEGMENT_COUNT {
            let mut word = track_id.wrapping_mul(0x9E37_79B9) ^ u64::from(number);
            let bytes = (0..SEGMENT_SIZE_BYTES).map(|_| {
                word ^= word << 13;
                word ^= word >> 7;
                word ^= word << 17;
                word as u8
            });
            segments.push(bytes.collect());
        }
        Self {
            segments,
            is_protected: false,
            is_preview: false,
            has_content_protection: false,
            best_format: None,
        }
    }

    pub fn with_sample_entry(mut self, sample_entry: &[u8; 4]) -> Self {
        self.segments[0] = make_init_segment(sample_entry);
        self
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.segments.concat()
    }
}

fn make_box(kind: &[u8; 4], content: &[u8]) -> Vec<u8> {
    let mut bytes = (content.len() as u32 + 8).to_be_bytes().to_vec();
    bytes.extend_from_slice(kind);
    bytes.extend_from_slice(content);
    bytes
}

fn make_init_segment(sample_entry: &[u8; 4]) -> Vec<u8> {
    let mut description = vec![0, 0, 0, 0, 0, 0, 0, 1];
    description.extend(make_box(sample_entry, &[0; 28]));
    let mut content = make_box(b"stsd", &description);
    for kind in [b"stbl", b"minf", b"mdia", b"trak", b"moov"] {
        content = make_box(kind, &content);
    }
    let mut bytes = make_box(b"ftyp", b"isom\0\0\0\0");
    bytes.extend(content);
    bytes
}

impl FakeState {
    pub fn media(&self, track_id: u64) -> FakeMedia {
        self.media
            .get(&track_id)
            .cloned()
            .unwrap_or_else(|| FakeMedia::generate(track_id))
    }

    pub(crate) fn describe_manifest(&self, track_id: &str, request: &FakeRequest) -> Reply {
        let id = track_id.parse().unwrap_or_default();
        let media = self.media(id);
        let formats = request.query_list("formats");
        let ranked_formats = ["FLAC_HIRES", "FLAC", "AACLC", "HEAACV1"];
        let best_index = media.best_format.map_or(0, |best_format| {
            ranked_formats
                .iter()
                .position(|format| *format == best_format)
                .expect("best_format names a known format")
        });
        let Some(format) = ranked_formats[best_index..]
            .iter()
            .copied()
            .find(|format| formats.iter().any(|other| other == format))
        else {
            return Reply::error(400, json!({ "errors": [] }));
        };
        if request.query("usage").is_empty() || request.query("uriScheme") != "DATA" {
            return Reply::error(400, json!({ "errors": [] }));
        }
        let manifest = self.make_manifest(id, &media, format);
        let mut attributes = json!({
            "uri": format!("data:application/dash+xml;base64,{}", encode_base64(manifest.as_bytes())),
            "formats": [format],
            "hash": format!("{id}-{format}"),
            "trackPresentation": if media.is_preview { "PREVIEW" } else { "FULL" },
            "trackAudioNormalizationData": { "replayGain": -6.5, "peakAmplitude": 0.9 },
            "albumAudioNormalizationData": { "replayGain": -7.5, "peakAmplitude": 1.0 },
        });
        if media.is_protected {
            attributes["drmData"] = json!({ "drmSystem": "WIDEVINE", "licenseUrl": "x" });
        }
        Reply::json(json!({
            "data": { "id": track_id, "type": "trackManifests", "attributes": attributes },
        }))
    }

    fn make_manifest(&self, id: u64, media: &FakeMedia, format: &str) -> String {
        let count = media.segments.len() - 1;
        let repeat = count.saturating_sub(2);
        let protection = match media.has_content_protection {
            true => "<ContentProtection schemeIdUri=\"urn:mpeg:dash:mp4protection:2011\"/>",
            false => "",
        };
        let base = format!("{}/media/{id}/{format}", self.origin);
        format!(
            "<?xml version='1.0' encoding='UTF-8'?><MPD type=\"static\"><Period id=\"0\">\
             <AdaptationSet id=\"0\" contentType=\"audio\" mimeType=\"audio/mp4\">{protection}\
             <Representation id=\"{format},44100,16\" codecs=\"flac\" bandwidth=\"790527\" \
             audioSamplingRate=\"44100\"><SegmentTemplate timescale=\"44100\" \
             initialization=\"{base}/0.mp4?token={}&amp;info=x\" \
             media=\"{base}/$Number$.mp4?token={}&amp;info=x\" startNumber=\"1\">\
             <SegmentTimeline><S d=\"176128\" r=\"{repeat}\"/><S d=\"90000\"/></SegmentTimeline>\
             </SegmentTemplate></Representation></AdaptationSet></Period></MPD>",
            self.media_token, self.media_token
        )
    }

    pub(crate) fn read_media(&self, request: &FakeRequest) -> Reply {
        let segments: Vec<&str> = request.path.trim_matches('/').split('/').collect();
        let ["media", id, _, file] = segments[..] else {
            return Reply::not_found();
        };
        if request.query("token") != self.media_token || request.query("info") != "x" {
            return Reply::error(403, json!({}));
        }
        let media = self.media(id.parse().unwrap_or_default());
        let number = file.trim_end_matches(".mp4").parse::<usize>();
        match number.ok().and_then(|number| media.segments.get(number)) {
            Some(bytes) => Reply::bytes(bytes.clone()),
            None => Reply::not_found(),
        }
    }

    pub(crate) fn apply_album(&self, id: &str, rest: &[&str], request: &FakeRequest) -> Reply {
        let key = id.parse().unwrap_or_default();
        if let (["tracks"], Some(ids)) = (rest, self.album_tracks.get(&key)) {
            return self.list_album_tracks(ids, request);
        }
        let Some(album) = self.albums.get(&key) else {
            return Reply::not_found();
        };
        match rest {
            [] => Reply::json(json!({
                "id": id.parse::<u64>().unwrap_or_default(),
                "title": album.title,
                "cover": self.album_cover_id(key),
                "numberOfTracks": album.track_ids.len(),
            })),
            ["tracks"] => {
                let items: Vec<Value> = album
                    .track_ids
                    .iter()
                    .skip(request.number("offset", 0))
                    .take(request.number("limit", 100))
                    .filter(|id| !self.unavailable_track_ids.contains(id))
                    .map(|id| self.describe("tracks", &id.to_string()))
                    .collect();
                Reply::json(json!({
                    "items": items,
                    "totalNumberOfItems": album.track_ids.len(),
                }))
            }
            _ => Reply::not_found(),
        }
    }
}

fn encode_base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for group in bytes.chunks(3) {
        let mut word = [0; 3];
        word[..group.len()].copy_from_slice(group);
        let word = u32::from_be_bytes([0, word[0], word[1], word[2]]);
        for position in 0..4 {
            let digit = ALPHABET[(word >> (18 - 6 * position)) as usize & 63];
            text.push(if position <= group.len() { digit } else { b'=' } as char);
        }
    }
    text
}
