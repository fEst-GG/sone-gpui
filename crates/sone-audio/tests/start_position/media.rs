use std::collections::HashMap;
use std::path::Path;

use gst::prelude::*;
use gstreamer as gst;

pub const SAMPLE_RATE: u32 = 44100;
pub const RAMP_OFFSET: i16 = 1000;
pub const RAMP_FRAMES_PER_STEP: u32 = 64;
const AAC_FRAME_SAMPLES: u32 = 1024;
const FRAMES_PER_SEGMENT: u32 = 86;

pub fn decode_ramp_secs(sample: i16) -> f32 {
    f32::from(sample - RAMP_OFFSET) * RAMP_FRAMES_PER_STEP as f32 / SAMPLE_RATE as f32
}

pub fn encode_ramp_flac(dir: &Path, duration_secs: u32) -> Vec<u8> {
    let frame_count = duration_secs * SAMPLE_RATE;
    let mut wav = Vec::with_capacity(44 + frame_count as usize * 4);
    let data_bytes = frame_count * 4;
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 4).to_le_bytes());
    wav.extend_from_slice(&4u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for frame in 0..frame_count {
        let sample = RAMP_OFFSET + (frame / RAMP_FRAMES_PER_STEP) as i16;
        wav.extend_from_slice(&sample.to_le_bytes());
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    let wav_path = dir.join("ramp.wav");
    let flac_path = dir.join("ramp.flac");
    std::fs::write(&wav_path, wav).expect("write wav");
    run_to_end(&format!(
        "filesrc location={} ! wavparse ! flacenc ! filesink location={}",
        wav_path.display(),
        flac_path.display()
    ));
    std::fs::read(flac_path).expect("read flac")
}

pub struct DashStream {
    pub files: HashMap<String, Vec<u8>>,
    segment_count: u32,
}

pub fn encode_dash(dir: &Path, segment_count: u32) -> Option<DashStream> {
    for element in ["fdkaacenc", "mp4mux", "dashdemux2"] {
        gst::ElementFactory::find(element)?;
    }
    let path = dir.join("fragmented.mp4");
    run_to_end(&format!(
        "audiotestsrc num-buffers={} samplesperbuffer={AAC_FRAME_SAMPLES} ! \
         audio/x-raw,rate={SAMPLE_RATE},channels=2 ! fdkaacenc ! \
         mp4mux fragment-duration=2000 streamable=true ! filesink location={}",
        segment_count * FRAMES_PER_SEGMENT,
        path.display()
    ));
    let bytes = std::fs::read(path).expect("read fragmented mp4");
    let mut files = HashMap::new();
    let mut init_segment = Vec::new();
    let mut segment = Vec::new();
    let mut number = 0;
    let mut offset = 0;
    while offset + 8 <= bytes.len() {
        let size = u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
        let kind = &bytes[offset + 4..offset + 8];
        let body = &bytes[offset..offset + size];
        match kind {
            b"ftyp" | b"moov" => init_segment.extend_from_slice(body),
            b"moof" => segment = body.to_vec(),
            b"mdat" => {
                segment.extend_from_slice(body);
                number += 1;
                files.insert(format!("/{number}.mp4"), std::mem::take(&mut segment));
            }
            _ => {}
        }
        offset += size;
    }
    files.insert("/init.mp4".into(), init_segment);
    Some(DashStream {
        files,
        segment_count: number,
    })
}

pub fn make_dash_uri(stream: &DashStream, base_url: &str) -> String {
    let segment_samples = FRAMES_PER_SEGMENT * AAC_FRAME_SAMPLES;
    let duration_secs = f64::from(stream.segment_count * segment_samples) / f64::from(SAMPLE_RATE);
    let repeat_count = stream.segment_count - 1;
    let manifest = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" profiles="urn:mpeg:dash:profile:isoff-main:2011" type="static" minBufferTime="PT2S" mediaPresentationDuration="PT{duration_secs:.3}S">
 <Period id="0">
  <AdaptationSet id="0" contentType="audio" mimeType="audio/mp4" segmentAlignment="true">
   <Representation id="AAC,44100" codecs="mp4a.40.2" bandwidth="320000" audioSamplingRate="{SAMPLE_RATE}">
    <SegmentTemplate timescale="{SAMPLE_RATE}" initialization="{base_url}/init.mp4" media="{base_url}/$Number$.mp4" startNumber="1">
     <SegmentTimeline><S d="{segment_samples}" r="{repeat_count}"/></SegmentTimeline>
    </SegmentTemplate>
   </Representation>
  </AdaptationSet>
 </Period>
</MPD>"#
    );
    format!(
        "data:application/dash+xml;base64,{}",
        gst::glib::base64_encode(manifest.as_bytes())
    )
}

fn run_to_end(description: &str) {
    let pipeline = gst::parse::launch(description).expect("encode pipeline");
    pipeline
        .set_state(gst::State::Playing)
        .expect("encode plays");
    let message = pipeline
        .bus()
        .expect("bus")
        .timed_pop_filtered(
            gst::ClockTime::from_seconds(60),
            &[gst::MessageType::Eos, gst::MessageType::Error],
        )
        .expect("encode finishes");
    pipeline.set_state(gst::State::Null).ok();
    assert!(
        matches!(message.view(), gst::MessageView::Eos(_)),
        "encode failed: {message:?}"
    );
}
