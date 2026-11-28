use super::super::*;
use sone_net::proxy::Route;
use std::io::{BufRead, BufReader, Write};
use std::time::{Duration, Instant};

fn record_requests() -> (u16, Arc<Mutex<Vec<String>>>) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().expect("local addr").port();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let log = Arc::clone(&requests);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let log = Arc::clone(&log);
            std::thread::spawn(move || {
                let mut reader = BufReader::new(&stream);
                let mut line = String::new();
                let mut request_line = None;
                while reader.read_line(&mut line).map(|n| n > 2).unwrap_or(false) {
                    request_line.get_or_insert_with(|| line.trim_end().to_string());
                    line.clear();
                }
                if let Some(request_line) = request_line {
                    log.lock().unwrap().push(request_line);
                }
                let mut stream = &stream;
                let _ = stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            });
        }
    });
    (port, requests)
}

fn make_manifest_uri(origin_port: u16) -> String {
    let base = format!("http://127.0.0.1:{origin_port}/audio");
    let manifest = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" profiles="urn:mpeg:dash:profile:isoff-main:2011" type="static" minBufferTime="PT4S" mediaPresentationDuration="PT12S">
 <Period id="0">
  <AdaptationSet id="0" contentType="audio" mimeType="audio/mp4" segmentAlignment="true">
   <Representation id="FLAC,44100,16" codecs="flac" bandwidth="1000000" audioSamplingRate="44100">
    <SegmentTemplate timescale="44100" initialization="{base}/init.mp4" media="{base}/$Number$.mp4" startNumber="1">
     <SegmentTimeline><S d="176400" r="2"/></SegmentTimeline>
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

#[test]
fn a_dash_stream_fetches_its_segments_through_the_proxy() {
    let _ = gst::init();
    if gst::ElementFactory::find("dashdemux").is_none() {
        return;
    }
    let (origin_port, origin_requests) = record_requests();
    let (proxy_port, proxy_requests) = record_requests();
    let route = Route::Via {
        uri: format!("http://127.0.0.1:{proxy_port}"),
        creds: None,
    };

    let pipe = gst::Pipeline::new();
    watch_pipeline_sources(&pipe, route);
    let decodebin = make_stream_decodebin(&make_manifest_uri(origin_port), &LocalMedia::default())
        .expect("stream decodebin");
    let sink = gst::ElementFactory::make("fakesink")
        .build()
        .expect("fakesink");
    pipe.add_many([&decodebin, &sink]).expect("add");
    let sink_pad = sink.static_pad("sink").expect("sink pad");
    decodebin.connect_pad_added(move |_, pad| {
        if !sink_pad.is_linked() {
            let _ = pad.link(&sink_pad);
        }
    });
    let _ = pipe.set_state(gst::State::Paused);

    let segment_target = format!("http://127.0.0.1:{origin_port}/audio/");
    let deadline = Instant::now() + Duration::from_secs(20);
    let bus = pipe.bus().expect("bus");
    while Instant::now() < deadline
        && !proxy_requests
            .lock()
            .unwrap()
            .iter()
            .any(|r| r.contains(&segment_target))
        && origin_requests.lock().unwrap().is_empty()
    {
        bus.timed_pop(gst::ClockTime::from_mseconds(50));
    }
    let _ = pipe.set_state(gst::State::Null);

    assert_eq!(*origin_requests.lock().unwrap(), Vec::<String>::new());
    assert!(
        proxy_requests
            .lock()
            .unwrap()
            .iter()
            .any(|r| r.starts_with("GET ") && r.contains(&segment_target)),
        "no segment request reached the proxy: {:?}",
        proxy_requests.lock().unwrap()
    );
}
