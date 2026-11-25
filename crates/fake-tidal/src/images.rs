use serde_json::json;

use crate::collection::{FakeState, Reply};
use crate::request::FakeRequest;

const PNG_PREFIX: &[u8] = b"\x89PNG\r\n\x1a\n";

impl FakeState {
    pub fn album_cover_id(&self, album_id: u64) -> String {
        format!("cv-{album_id}")
    }

    pub fn track_album_id(&self, track_id: u64) -> u64 {
        let album = self
            .albums
            .iter()
            .find(|(_, album)| album.track_ids.contains(&track_id));
        album.map_or(100 + track_id.div_ceil(2), |(album_id, _)| *album_id)
    }

    pub(crate) fn read_image(&self, request: &FakeRequest) -> Reply {
        match request.path.ends_with(".jpg") {
            true => Reply::bytes(make_image_bytes(&request.path)),
            false => Reply::error(404, json!({})),
        }
    }
}

pub fn make_image_bytes(path: &str) -> Vec<u8> {
    let color = path
        .bytes()
        .fold(0x811c_9dc5_u32, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
        })
        .to_be_bytes();
    let header = [0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0];
    let scanline = [0, color[0], color[1], color[2]];
    let mut data = vec![0x78, 0x01, 1, 4, 0, 0xfb, 0xff];
    data.extend(scanline);
    data.extend(compute_adler32(&scanline).to_be_bytes());
    let mut png = PNG_PREFIX.to_vec();
    for (kind, body) in [(b"IHDR", &header[..]), (b"IDAT", &data), (b"IEND", &[])] {
        let chunk = [&kind[..], body].concat();
        png.extend((body.len() as u32).to_be_bytes());
        png.extend(&chunk);
        png.extend(compute_crc32(&chunk).to_be_bytes());
    }
    png
}

fn compute_crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
            (crc >> 1) ^ (0xedb8_8320 * (crc & 1))
        })
    })
}

fn compute_adler32(bytes: &[u8]) -> u32 {
    let (low, high) = bytes.iter().fold((1, 0), |(low, high), byte| {
        let low = (low + u32::from(*byte)) % 65521;
        (low, (high + low) % 65521)
    });
    (high << 16) | low
}
