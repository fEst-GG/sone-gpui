#[cfg(target_os = "linux")]
use crate::clock_lock::{ClockLockProbe, SyncStatusControl};
use crate::close_flag::{CurrentCloseFlag, PipelineCloseFlag};
#[cfg(target_os = "linux")]
use crate::device_reservation::{retry_while_busy, DeviceReservation};
use crate::local_media::{is_local_uri, LocalMedia, MediaOpener};
#[cfg(target_os = "linux")]
use crate::rate_change::RateChangeGate;
use crate::replay::{sync_video_replay, PendingReplay, ReplayBuffer, VideoReplay};
use crate::signal_path::SignalPathTracker;
use crate::track_end::{TrackEndClaim, TrackEnding};
use crate::video::{
    is_video_pad, link_video_pad, make_video_decodebin, pad_stream_type, VideoSink,
};
use crate::EventSink;
use gst::prelude::*;
use gstreamer as gst;
use gstreamer_app as gst_app;
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;

mod playback_error;
mod stream_end;
mod track_restart;

use playback_error::{find_cause, report_error, PLAYBACK_ERROR};
use stream_end::StreamTracker;

/// Read the real GStreamer registry.
///
/// `gst::init()` is idempotent, and `main.rs` sets `GST_PLUGIN_PATH` before
/// `run()`, so calling this from `AppState::new` sees the same registry the
/// audio thread will. Note this adds a registry scan to the startup path,
/// where today `gst::init()` runs only on the audio thread.
pub fn probe_host_caps() -> sone_net::proxy::HostCaps {
    if let Err(e) = gst::init() {
        // A registry that cannot be read is not a reason to assume the best.
        // Reporting nothing present makes `route()` refuse the audio
        // capabilities, so the user is told rather than played unproxied.
        log::error!("[audio] GStreamer init failed; reporting no audio capability: {e}");
        return sone_net::proxy::HostCaps {
            has_dashdemux: false,
            has_curlhttpsrc: false,
            gst_version: (0, 0, 0),
        };
    }
    let (major, minor, micro, _nano) = gst::version();
    sone_net::proxy::HostCaps {
        has_dashdemux: gst::ElementFactory::find("dashdemux").is_some(),
        has_curlhttpsrc: gst::ElementFactory::find("curlhttpsrc").is_some(),
        gst_version: (major, minor, micro),
    }
}

/// Which audio tier a pipeline is playing. Both build sites already carry
/// `is_dash`, so nothing re-sniffs the URI — one source of truth.
fn capability_of(is_dash: bool) -> sone_net::proxy::Capability {
    if is_dash {
        sone_net::proxy::Capability::Dash
    } else {
        sone_net::proxy::Capability::Lossy
    }
}

/// The audio thread's proxy decision, held as settings plus capabilities so a
/// refusal stays a refusal.
///
/// Deliberately NOT a stored `Route`. A `Route` has two states and the answer
/// has three: proxied, direct, and refused. Collapsing the third into
/// `Route::NoProxy` is the defect the spec's stage 1a calls out by name, and
/// it would let a blocked tier stream on the user's own address.
#[derive(Clone)]
struct AudioProxy {
    settings: sone_net::ProxySettings,
    caps: sone_net::proxy::HostCaps,
    /// A bypass list that was in the environment at launch and stayed there.
    /// Read once from the process-global recorded in `main.rs`, then carried
    /// per-instance so the tests can set it without touching a `OnceLock`.
    launch_bypass: bool,
}

impl AudioProxy {
    fn new(settings: sone_net::ProxySettings, caps: sone_net::proxy::HostCaps) -> Self {
        Self {
            settings,
            caps,
            launch_bypass: sone_net::proxy::launch_bypass_was_set(),
        }
    }

    /// Test-only override. Production always takes the launch-time value;
    /// nothing may call `remember_launch_bypass` from a test, because it is a
    /// `OnceLock` shared by every test in the process and the first call wins
    /// for all of them.
    ///
    /// Compiled unconditionally rather than gated on the test cfg: that
    /// attribute is the anchor `audio_rs_production_source` splits this file
    /// on, and a second one partway up would move the boundary here and
    /// silently stop guarding every line below it. The attribute below keeps
    /// the dead-code check live in test builds, where the method is used.
    #[cfg_attr(not(test), allow(dead_code))]
    fn with_launch_bypass(mut self, v: bool) -> Self {
        self.launch_bypass = v;
        self
    }

    fn route_for(
        &self,
        c: sone_net::proxy::Capability,
    ) -> Result<sone_net::proxy::Route, sone_net::proxy::BlockReason> {
        let plan = sone_net::proxy::plan(&self.settings, &self.caps)
            .map_err(|e| sone_net::proxy::BlockReason::new(e.to_string()))?;

        // After the `Direct` check, never before it. `Direct` hands routing
        // back to the system, bypass list included, so a user with no proxy
        // configured and an ambient `no_proxy` must keep playing.
        //
        // The mechanism this guards against is `curlhttpsrc`: it reads
        // `no_proxy` when the element is constructed and forwards it as
        // CURLOPT_NOPROXY, which beats the `proxy` property we set, and the
        // variable cannot be removed once GTK's threads exist — so only a
        // restart clears it.
        //
        // The refusal is deliberately WIDER than that mechanism, and this is
        // the note that says so rather than a claim the two line up. Curl wins
        // source selection only while credentials are in play
        // (`promote_curl_source` restores its rank otherwise), and F6 records
        // `souphttpsrc` as immune to `no_proxy` — so a credential-free proxy
        // would in all likelihood route correctly through soup. It is refused
        // regardless, because nothing here verifies which factory will win at
        // build time: the rank is process-global, this module mutates it, and
        // the spec chose fail-closed over an argument about autoplugging.
        if self.launch_bypass && !matches!(plan, sone_net::proxy::ProxyPlan::Direct) {
            return Err(sone_net::proxy::BlockReason::new(
                "a proxy bypass list was set in the environment when SONE \
                 started; restart SONE to route audio through the proxy",
            ));
        }

        plan.route(c, &self.caps)
    }

    fn pipeline_route(
        &self,
        uri: &str,
        is_dash: bool,
    ) -> Result<sone_net::proxy::Route, sone_net::proxy::BlockReason> {
        if !is_local_uri(uri) {
            return self.route_for(capability_of(is_dash));
        }
        // A local track needs no route, but a streamed one can join its pipeline later.
        Ok(self
            .route_for(sone_net::proxy::Capability::Lossy)
            .or_else(|_| self.route_for(sone_net::proxy::Capability::Dash))
            .unwrap_or(sone_net::proxy::Route::NoProxy))
    }

    fn branch_route(
        &self,
        uri: &str,
        is_dash: bool,
    ) -> Result<sone_net::proxy::Route, sone_net::proxy::BlockReason> {
        if is_local_uri(uri) {
            return Ok(sone_net::proxy::Route::NoProxy);
        }
        let route = self.route_for(capability_of(is_dash))?;
        if matches!(route, sone_net::proxy::Route::Via { .. }) && !http_source_is_configurable() {
            return Err(sone_net::proxy::BlockReason::new(
                "this system's https source cannot be pointed at a proxy",
            ));
        }
        Ok(route)
    }
}

/// Whether a settings change alters what the audio thread may do.
///
/// Compares the `Result` across **both** capabilities. Three reasons, each of
/// which broke an earlier draft:
///
/// 1. "no proxy" and "blocked" are different answers that a bare `Route` cannot
///    tell apart, and the transition between them must force a teardown.
/// 2. Below GStreamer 1.26.10 every credentialed proxy leaves `Lossy` permanently
///    `Err`, and `BlockReason` carries no host — so two different proxies produce
///    byte-identical refusals there. Comparing only `Lossy` would report "no
///    change" when the user switches proxies mid-track; the `Dash` arm is what
///    catches it.
/// 3. Checking both removes the need to know which tier is playing — the worker
///    does not retain one, and inventing it was how the draft went wrong.
///
/// Strictly conservative: a spurious teardown costs one rebuild at the saved
/// position, and nothing else.
fn audio_route_differs(before: &AudioProxy, after: &AudioProxy) -> bool {
    [
        sone_net::proxy::Capability::Lossy,
        sone_net::proxy::Capability::Dash,
    ]
    .into_iter()
    .any(|c| before.route_for(c) != after.route_for(c))
}

/// The HTTP source elements this application can configure. Anything else the
/// hook sees — the `data:` URI source for a manifest, decoders, queues — is
/// left alone, because `set_property` panics on a property an element lacks.
const HTTP_SOURCE_FACTORIES: [&str; 2] = ["curlhttpsrc", "souphttpsrc"];

/// Apply one `Route` to one HTTP source element.
fn apply_route_to_source(source: &gst::Element, route: &sone_net::proxy::Route) {
    let Some(factory) = source.factory().map(|f| f.name().to_string()) else {
        return;
    };
    if !HTTP_SOURCE_FACTORIES.contains(&factory.as_str()) {
        return;
    }

    // `NoProxy` means the system's own configuration applies; these elements
    // read the environment themselves, so setting nothing is correct here.
    let sone_net::proxy::Route::Via { uri, creds } = route else {
        return;
    };

    source.set_property("proxy", uri);

    if let Some(c) = creds {
        source.set_property("proxy-id", &c.user);
        source.set_property("proxy-pw", &c.pass);
    }

    if factory == "curlhttpsrc" {
        // Both are `gint` on this element — a `u32` panics. Its defaults of 0
        // and -1 mean a dead-but-reachable proxy never produces a bus error.
        source.set_property("timeout", 15i32);
        source.set_property("retries", 3i32);
    }
}

/// Watch a whole pipeline for HTTP sources and configure each as it appears.
///
/// Pipeline-level rather than per-`uridecodebin`: the gapless path adds a second
/// branch later, and a per-element hook was measured leaving that branch's
/// source direct. One track also yields more than one source — a manifest
/// source and a per-stream segment source — so this must not be one-shot.
///
/// Takes the `Route` by value: the route is decided once, before the pipeline
/// exists, so the handler never locks on the streaming thread (the spec measured
/// a 13x preroll cost for a mutex here).
///
/// The captured value is therefore a snapshot. A pipeline that outlives a
/// settings change keeps it until `SetProxySettings` tears that pipeline down
/// and rebuilds it — this hook does not re-point a live source, and nothing
/// here should be read as claiming it does.
fn watch_pipeline_sources(pipeline: &gst::Pipeline, route: sone_net::proxy::Route) {
    pipeline.connect_deep_element_added(move |_pipeline, _bin, element| {
        // Check the factory first: this fires for every element in the graph.
        let is_source = element
            .factory()
            .map(|f| HTTP_SOURCE_FACTORIES.contains(&f.name().as_str()))
            .unwrap_or(false);
        if is_source {
            apply_route_to_source(element, &route);
        }
    });
}

/// Whether the element GStreamer would autoplug for an https URI is one this
/// application knows how to point at a proxy.
///
/// `apply_route_to_source` skips any factory outside `HTTP_SOURCE_FACTORIES`,
/// and for a *source* "skipped" means "unproxied". The allowlist is exhaustive
/// on a stock system, but which factory wins is decided by process-global rank,
/// which this very module mutates. Rather than trust that, ask — and let the
/// build sites refuse when the answer is no.
fn http_source_is_configurable() -> bool {
    let Ok(element) =
        gst::Element::make_from_uri(gst::URIType::Src, "https://example.invalid/probe", None)
    else {
        return false;
    };
    element
        .factory()
        .map(|f| HTTP_SOURCE_FACTORIES.contains(&f.name().as_str()))
        .unwrap_or(false)
}

/// Prefer the curl source only while credentials are in play.
///
/// Not optional: the soup source never answers a proxy's authentication
/// challenge on a CONNECT tunnel, and every streamed segment is HTTPS.
fn promote_curl_source(route: &sone_net::proxy::Route, original: Option<gst::Rank>) {
    let Some(factory) = gst::ElementFactory::find("curlhttpsrc") else {
        return;
    };
    if matches!(route, sone_net::proxy::Route::Via { creds: Some(_), .. }) {
        factory.set_rank(gst::Rank::PRIMARY + 100);
    } else if let Some(rank) = original {
        factory.set_rank(rank);
    }
}

type Reply<T> = mpsc::Sender<T>;

#[derive(Debug, Clone, Serialize)]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
}

// ── PCM types ──────────────────────────────────────────────────────────

/// Raw PCM chunk from GStreamer appsink
struct AudioChunk {
    data: Vec<u8>,
    format: PcmFormat,
    generation: u64,
}

#[derive(Clone, Debug, PartialEq)]
struct PcmFormat {
    sample_rate: u32,
    channels: u32,
    gst_format: String,
    bytes_per_sample: u32,
}

// NOTE (2b): the old `NextTrack` / `PendingAdvance` slot structs (used by the
// 2a `about-to-finish` machinery) were removed in 2b-A1.

/// 2b-A2: the prerolled next-track branch. Built on the attach executor thread
/// and stored in the shared `Arc<Mutex<Option<NextBinState>>>` that the worker
/// (dedup/replace/gating), the executor (attach/detach), and the notify
/// handler (2b-A3 advance) all read.
struct NextBinState {
    /// The legacy `uridecodebin` for the next track. Linked through
    /// `branch_queue` → `concat sink_1`. Owned here so detach can null + remove it.
    bin: gst::Element,
    /// The per-branch upstream queue (C1) decoupling this decoder from concat's
    /// gate so it pre-buffers while the current track plays.
    branch_queue: gst::Element,
    /// The URI this branch is decoding. Read on promotion so the worker's
    /// `current_uri` follows a gapless advance — without it a route change after
    /// an advance would re-issue the previous track.
    uri: String,
    track_id: u64,
    qid: String,
    // Read by HandleGaplessAdvance to apply gain + emit `track-advanced` on the switch.
    norm_gain: f64,
    replay_gain: f64,
    peak_amplitude: f64,
}

/// Jobs for the serialized attach/detach executor thread (C3). Pad-slot
/// operations on `concat` must never race, so they are all funneled through
/// this single thread's mpsc. The worker dispatches and returns immediately;
/// the executor does the blocking `pipeline.add` / `sync_state_with_parent` /
/// `set_state(Null)` work off the worker thread.
enum AttachJob {
    /// Build a second `uridecodebin → branch_queue → concat sink_1`, preroll it,
    /// and store the resulting `NextBinState` into the shared slot.
    Attach {
        pipeline: gst::Pipeline,
        concat: gst::Element,
        /// The `route_generation` the target pipeline was built under — i.e.
        /// the route its `watch_pipeline_sources` hook applies. The executor
        /// compares it against the current generation and refuses when they
        /// differ: the hook is what actually configures this branch's source,
        /// so a pipeline older than the route would fetch the next track on
        /// the route the user just replaced.
        build_generation: u64,
        uri: String,
        is_dash: bool,
        track_id: u64,
        qid: String,
        norm_gain: f64,
        replay_gain: f64,
        peak_amplitude: f64,
    },
    /// Tear down a specific bin (+ its branch queue): set Null, release the
    /// concat request pad whose peer is the queue, and remove from the pipeline.
    /// Captured `pipeline`/`concat` clones are Normal-only (per C5 — the worker
    /// never dispatches this on DirectAlsa).
    Detach {
        pipeline: gst::Pipeline,
        concat: gst::Element,
        bin: gst::Element,
        branch_queue: gst::Element,
    },
}

/// Commands to the ALSA writer thread
enum WriterCommand {
    Data(AudioChunk),
    EndOfTrack {
        ending: TrackEnding,
        generation: u64,
        close_flag: PipelineCloseFlag,
    },
    FormatHint(PcmFormat),
    Resampling {
        from: u32,
        to: u32,
    },
    PendingPromotion {
        from: String,
        generation: u64,
    },
    Flush,
    // Queued commands stay: the seek's own audio may already be among them.
    SeekFlush,
    Shutdown,
}

const WRITER_SEND_POLL: std::time::Duration = std::time::Duration::from_millis(50);

/// Hands a chunk to the writer, waiting while it is busy but giving up once
/// this pipeline is being torn down. A plain blocking send here stalls the
/// pipeline's state change forever behind a writer that is not reading (#233).
/// Keyed on teardown, not the generation: a seek bumps the generation while
/// the pipeline keeps running, and giving up there pauses the stream.
fn send_chunk(
    tx: &crossbeam_channel::Sender<WriterCommand>,
    chunk: AudioChunk,
    closing: &AtomicBool,
    poll: std::time::Duration,
) -> Result<(), gst::FlowError> {
    let mut cmd = WriterCommand::Data(chunk);
    loop {
        match tx.send_timeout(cmd, poll) {
            Ok(()) => return Ok(()),
            Err(crossbeam_channel::SendTimeoutError::Disconnected(_)) => {
                return Err(gst::FlowError::Error)
            }
            Err(crossbeam_channel::SendTimeoutError::Timeout(back)) => {
                if closing.load(Ordering::Acquire) {
                    return Err(gst::FlowError::Flushing);
                }
                cmd = back;
            }
        }
    }
}

const WRITER_SHUTDOWN_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(500);

/// Stops an ALSA writer without ever blocking past `timeout`. The stop flag is
/// authoritative: a Shutdown can be swallowed by a Flush or refused by a full
/// queue, and the bus watcher's sender means the writer never sees a
/// disconnect. A writer still running at the deadline is handed back.
fn shutdown_writer(
    tx: Option<crossbeam_channel::Sender<WriterCommand>>,
    handle: Option<JoinHandle<()>>,
    stop: Option<Arc<AtomicBool>>,
    paused: &AtomicBool,
    timeout: std::time::Duration,
) -> Option<JoinHandle<()>> {
    if let Some(stop) = &stop {
        stop.store(true, Ordering::Release);
    }
    paused.store(false, Ordering::Release);
    if let Some(tx) = &tx {
        let _ = tx.try_send(WriterCommand::Shutdown);
    }
    let handle = handle?;
    let deadline = std::time::Instant::now() + timeout;
    while !handle.is_finished() {
        if std::time::Instant::now() >= deadline {
            log::warn!("[audio] writer did not exit within {timeout:?}, leaving it to finish");
            return Some(handle);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    handle.join().ok();
    None
}

const WRITER_REAP_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(1000);
const PREROLL_TIMEOUT: gst::ClockTime = gst::ClockTime::from_seconds(10);

/// Gives writers that missed their shutdown deadline a bounded chance to exit
/// before the device is opened again. Their stop flag is already set, so a
/// writer stuck in one slow ALSA call leaves as soon as that call returns.
fn reap_lingering_writers(lingering: &mut Vec<JoinHandle<()>>, timeout: std::time::Duration) {
    if lingering.is_empty() {
        return;
    }
    let deadline = std::time::Instant::now() + timeout;
    while lingering.iter().any(|h| !h.is_finished()) && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let (done, running): (Vec<_>, Vec<_>) = std::mem::take(lingering)
        .into_iter()
        .partition(|h| h.is_finished());
    for h in done {
        h.join().ok();
    }
    *lingering = running;
    if !lingering.is_empty() {
        log::warn!(
            "[audio] {} previous exclusive writer(s) still running; the device may be busy",
            lingering.len()
        );
    }
}

#[cfg(target_os = "linux")]
#[derive(Debug, PartialEq)]
enum ResumeOutcome {
    Resumed,
    Failed,
    Stopped,
}

/// Waits out a suspended device (`resume` keeps returning EAGAIN until the
/// system wakes), but gives up as soon as the writer is told to stop.
#[cfg(target_os = "linux")]
fn retry_resume(mut resume: impl FnMut() -> Result<(), i32>, stop: &AtomicBool) -> ResumeOutcome {
    loop {
        match resume() {
            Ok(()) => return ResumeOutcome::Resumed,
            Err(libc::EAGAIN) => {
                if stop.load(Ordering::Acquire) {
                    return ResumeOutcome::Stopped;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(_) => return ResumeOutcome::Failed,
        }
    }
}

/// Active playback backend — determines command dispatch.
/// The ALSA writer sender + thread handle live as separate state variables
/// so they persist across PlayUrl calls (track changes keep DAC open).
enum PlaybackBackend {
    /// Normal: full GStreamer pipeline with autoaudiosink.
    /// `concat` sits at the head (per-branch `queue` → concat → chain → sink)
    /// so the next track's decoder can preroll ahead for gapless (2b).
    Normal {
        pipeline: gst::Pipeline,
        concat: gst::Element,
        user_volume_el: Option<gst::Element>,
        norm_volume_el: Option<gst::Element>,
    },
    /// Exclusive/Bit-perfect: GStreamer decode → appsink, ALSA writer is external
    DirectAlsa {
        pipeline: gst::Pipeline,
        user_volume_el: Option<gst::Element>,
        norm_volume_el: Option<gst::Element>,
        /// This pipeline's appsink gives up waiting on the writer once set.
        sink_closing: Arc<AtomicBool>,
        stream_tracker: Arc<StreamTracker>,
    },
}

impl PlaybackBackend {
    fn user_volume_el(&self) -> Option<&gst::Element> {
        match self {
            PlaybackBackend::Normal { user_volume_el, .. }
            | PlaybackBackend::DirectAlsa { user_volume_el, .. } => user_volume_el.as_ref(),
        }
    }

    fn norm_volume_el(&self) -> Option<&gst::Element> {
        match self {
            PlaybackBackend::Normal { norm_volume_el, .. }
            | PlaybackBackend::DirectAlsa { norm_volume_el, .. } => norm_volume_el.as_ref(),
        }
    }

    /// The backend's GStreamer pipeline. Both variants own a `gst::Pipeline`.
    fn pipeline(&self) -> &gst::Pipeline {
        match self {
            PlaybackBackend::Normal { pipeline, .. }
            | PlaybackBackend::DirectAlsa { pipeline, .. } => pipeline,
        }
    }

    /// The head `concat` element. Normal-only — gapless never runs on
    /// DirectAlsa (the mode gate prevents this path), so calling it on
    /// DirectAlsa is a programming error.
    #[allow(dead_code)]
    fn concat(&self) -> &gst::Element {
        match self {
            PlaybackBackend::Normal { concat, .. } => concat,
            PlaybackBackend::DirectAlsa { .. } => {
                panic!("PlaybackBackend::concat() called on DirectAlsa — gapless is normal-only")
            }
        }
    }
}

// ── Helper functions ───────────────────────────────────────────────────

fn parse_pcm_format(caps: &gst::CapsRef) -> Option<PcmFormat> {
    let s = caps.structure(0)?;
    if !s.name().as_str().starts_with("audio/") {
        return None;
    }
    let format = s.get::<&str>("format").ok()?;
    let rate = s.get::<i32>("rate").ok()? as u32;
    let channels = s.get::<i32>("channels").ok()? as u32;
    let bps = match format {
        "S16LE" => 2,
        "S24LE" => 3,
        "S24_32LE" | "S32LE" | "F32LE" => 4,
        other => {
            log::warn!("[audio] unsupported PCM format: {other}");
            return None;
        }
    };
    Some(PcmFormat {
        sample_rate: rate,
        channels,
        gst_format: format.to_string(),
        bytes_per_sample: bps,
    })
}

#[cfg(target_os = "linux")]
fn gst_format_to_alsa(gst_format: &str) -> alsa::pcm::Format {
    match gst_format {
        "S16LE" => alsa::pcm::Format::S16LE,
        "S24LE" => alsa::pcm::Format::S243LE,
        "S24_32LE" => alsa::pcm::Format::S24LE,
        "S32LE" => alsa::pcm::Format::S32LE,
        "F32LE" => alsa::pcm::Format::FloatLE,
        _ => alsa::pcm::Format::S32LE,
    }
}

#[cfg(target_os = "linux")]
fn alsa_format_to_gst(alsa_fmt: alsa::pcm::Format) -> (&'static str, u32) {
    // Inverse of gst_format_to_alsa. The ALSA/GStreamer 24-bit naming is swapped:
    //   ALSA S24LE  = 24-in-32 container = GStreamer S24_32LE (4 bytes/sample)
    //   ALSA S243LE = packed 24-bit       = GStreamer S24LE   (3 bytes/sample)
    match alsa_fmt {
        alsa::pcm::Format::S32LE => ("S32LE", 4),
        alsa::pcm::Format::S24LE => ("S24_32LE", 4),
        alsa::pcm::Format::S243LE => ("S24LE", 3),
        alsa::pcm::Format::S16LE => ("S16LE", 2),
        alsa::pcm::Format::FloatLE => ("F32LE", 4),
        _ => ("S32LE", 4),
    }
}

/// Converts perceptual linear volume (0.0 to 1.0 from the UI)
/// into an audio amplitude curve (cubic taper, ~50 dB range).
#[inline]
fn slider_to_amplitude(slider_val: f64) -> f64 {
    slider_val.clamp(0.0, 1.0).powi(3)
}

/// Applies a normalization gain across all volume sinks: the GStreamer
/// `norm_vol` element (if present), the local `current_norm_gain` mirror, the
/// combined-volume atom (read by the ALSA writer), and the signal-path tracker.
/// Shared by `SetNormalizationGain` and the gapless `HandleGaplessAdvance` path.
fn apply_normalization_gain(
    gain: f64,
    current_norm_gain: &mut f64,
    norm_volume_el: Option<&gst::Element>,
    combined_vol: &Arc<AtomicU32>,
    current_volume: f64,
    signal_path: &SignalPathTracker,
) {
    *current_norm_gain = gain;
    if let Some(el) = norm_volume_el {
        el.set_property("volume", gain);
    }
    let amp = slider_to_amplitude(current_volume);
    combined_vol.store(((amp * gain) as f32).to_bits(), Ordering::Relaxed);
    signal_path.set_norm_gain_factor(gain as f32);
}

/// Compressed lookahead per stream. DASH buffers after `qtdemux` on timestamped
/// data, so the duration binds there. Progressive bytes carry no timestamps, so
/// the byte budget binds instead. Unset, `buffer-size` falls back to 2 MB.
pub(crate) const STREAM_BUFFER_DURATION_NS: i64 = 30_000_000_000;
/// Covers 30 s of uncompressed 24/192 stereo (34.56 MB), so on DASH the
/// duration, not this, is what binds.
pub(crate) const STREAM_BUFFER_SIZE_BYTES: i32 = 40 * 1024 * 1024;
const BRANCH_QUEUE_DURATION_NS: u64 = 3_000_000_000;

fn make_branch_queue() -> Result<gst::Element, String> {
    gst::ElementFactory::make("queue")
        .property("max-size-time", BRANCH_QUEUE_DURATION_NS)
        .property("max-size-buffers", 0u32)
        .property("max-size-bytes", 0u32)
        .build()
        .map_err(|e| format!("Failed to create branch queue: {e}"))
}

pub(crate) fn make_stream_decodebin(
    uri: &str,
    local_media: &LocalMedia,
) -> Result<gst::Element, String> {
    let decodebin = gst::ElementFactory::make("uridecodebin")
        .property("uri", uri)
        .property("buffer-duration", STREAM_BUFFER_DURATION_NS)
        .property("buffer-size", STREAM_BUFFER_SIZE_BYTES)
        .property("use-buffering", true)
        .build()
        .map_err(|e| format!("Failed to create uridecodebin: {e}"))?;
    if is_local_uri(uri) {
        local_media.connect(&decodebin, uri)?;
    }
    Ok(decodebin)
}

/// 2b-A2: build + preroll the next-track branch on the executor thread.
///
/// Mirrors the first branch's wiring (sink_0): legacy `uridecodebin` →
/// per-branch `queue` → `concat sink_1`. The branch queue (C1) decouples this
/// decoder from concat's back-pressure on the inactive sink pad so it
/// pre-buffers ahead while the current track plays.
///
/// Returns the constructed elements so the caller can stash them in
/// `NextBinState`. On any error the partially-added elements are removed so the
/// pipeline isn't left with a dangling half-attached bin.
fn attach_next_bin(
    pipeline: &gst::Pipeline,
    concat: &gst::Element,
    uri: &str,
    is_dash: bool,
    local_media: &LocalMedia,
) -> Result<(gst::Element, gst::Element), String> {
    let udb = make_stream_decodebin(uri, local_media)?;
    // No route here: this bin joins a pipeline whose `watch_pipeline_sources`
    // hook already configures every HTTP source that appears under it.
    let branch_queue = make_branch_queue()?;
    let branch_duration = stream_end::can_end_early(uri, None)
        .then(|| stream_end::hold_back_early_end(&branch_queue));

    if let Err(e) = pipeline.add_many([&udb, &branch_queue]) {
        return Err(format!("Failed to add next bin elements: {e}"));
    }

    // Link branch_queue.src → concat sink_1 (sink_0 is taken by the first
    // branch, so this request deterministically gets sink_1).
    let concat_sink = match concat.request_pad_simple("sink_%u") {
        Some(p) => p,
        None => {
            let _ = pipeline.remove_many([&udb, &branch_queue]);
            return Err("concat refused next sink pad".to_string());
        }
    };
    let queue_src = match branch_queue.static_pad("src") {
        Some(p) => p,
        None => {
            concat.release_request_pad(&concat_sink);
            let _ = pipeline.remove_many([&udb, &branch_queue]);
            return Err("next branch queue has no src pad".to_string());
        }
    };
    if let Err(e) = queue_src.link(&concat_sink) {
        concat.release_request_pad(&concat_sink);
        let _ = pipeline.remove_many([&udb, &branch_queue]);
        return Err(format!("Failed to link next queue→concat: {e}"));
    }

    // uridecodebin(B) → branch_queue (dynamic). Mirror sink_0's pad_added guard:
    // skip already-linked + non-audio pads.
    let branch_queue_weak = branch_queue.downgrade();
    udb.connect_pad_added(move |_src, src_pad| {
        let Some(branch_queue) = branch_queue_weak.upgrade() else {
            return;
        };
        let Some(sink_pad) = branch_queue.static_pad("sink") else {
            return;
        };
        if sink_pad.is_linked() {
            return;
        }
        if let Some(caps) = src_pad.current_caps() {
            if let Some(s) = caps.structure(0) {
                if !s.name().as_str().starts_with("audio/") {
                    return;
                }
            }
        }
        if let Err(e) = src_pad.link(&sink_pad) {
            log::error!("Failed to link next uridecodebin pad: {e:?}");
        }
    });

    // Preroll-before-PLAYING (fixes the `not-linked` race on async/network/DASH
    // sources). Going straight to PLAYING via `sync_state_with_parent` lets the
    // demuxer's streaming thread emit its decoded src pad AND push the first
    // buffer before the `pad_added` handler above links it into `branch_queue` —
    // the buffer hits an unlinked pad and `not-linked` (-1) propagates up to the
    // demuxer ("GstDashDemux: streaming stopped, reason not-linked"). Local files
    // decode instantly so the link always wins, masking the bug.
    //
    // Instead, bring B up to PAUSED only and BLOCK until the async preroll
    // settles (`get_state` returns once the state change is ASYNC-DONE). In
    // PAUSED no data flows past the prerolled pad, so `pad_added` fires and links
    // during preroll — guaranteeing the link is in place before any buffer moves.
    // Only then promote to PLAYING. `concat` back-pressures the inactive sink pad,
    // so the branch holds prerolled and switches in gap-free at sink_0's EOS.
    if let Err(e) = branch_queue.set_state(gst::State::Paused) {
        log::error!("next branch queue set Paused failed: {e}");
    }
    if let Err(e) = udb.set_state(gst::State::Paused) {
        log::error!("next uridecodebin set Paused failed: {e}");
    }
    // Wait for the preroll to complete so pad_added has fired + linked. Bounded
    // so a stalled network source can't hang the executor thread.
    let (ret, cur, pend) = udb.state(gst::ClockTime::from_seconds(15));
    log::debug!("[audio] gapless: next bin preroll state ret={ret:?} cur={cur:?} pend={pend:?}");
    if let Some(branch_duration) = &branch_duration {
        branch_duration.refresh();
    }

    // Preroll done + pad linked: now safe to promote to PLAYING.
    if let Err(e) = branch_queue.sync_state_with_parent() {
        log::error!("next branch queue sync_state failed: {e}");
    }
    if let Err(e) = udb.sync_state_with_parent() {
        log::error!("next uridecodebin sync_state failed: {e}");
    }
    log::debug!("[audio] gapless: attached next bin (is_dash={is_dash})");

    Ok((udb, branch_queue))
}

/// 2b-A2: tear down a next-track branch on the executor thread.
///
/// Sets the bin + its branch queue to Null, finds the `concat` sink pad whose
/// peer's parent is this bin's queue, unlinks + releases that request pad, then
/// removes both elements from the pipeline. Only ever called with Normal-mode
/// `pipeline`/`concat` clones (the worker gates dispatch — never DirectAlsa, C5).
fn detach_bin(
    pipeline: &gst::Pipeline,
    concat: &gst::Element,
    bin: &gst::Element,
    branch_queue: &gst::Element,
) {
    // Order matters. Unlink + release the concat request pad FIRST, BEFORE
    // nulling the bin. The branch queue's src is linked to concat's INACTIVE sink
    // pad, which concat hard-blocks (it only pulls from the active pad). If we
    // null the bin while still linked, its streaming threads are stuck pushing
    // into that blocked pad and the NULL transition can't complete — the
    // `set_state(Null)` call blocks the executor thread indefinitely on a live
    // network source. Releasing the pad first unblocks them so NULL completes.
    let sink_pads: Vec<gst::Pad> = concat
        .sink_pads()
        .into_iter()
        .filter(|pad| {
            pad.peer()
                .and_then(|peer| peer.parent_element())
                .is_some_and(|parent| &parent == branch_queue)
        })
        .collect();
    for pad in sink_pads {
        if let Some(peer) = pad.peer() {
            let _ = peer.unlink(&pad);
        }
        concat.release_request_pad(&pad);
    }

    // Now drive both elements to NULL and BLOCK until the (possibly async)
    // transition actually completes. Removing/dropping an element still mid-
    // transition disposes it in a non-NULL state, which emits GStreamer
    // CRITICALs ("Trying to dispose element … in PLAYING instead of the NULL
    // state") + GST_IS_ELEMENT assertion failures. `get_state` with a bounded
    // timeout guarantees we only `remove_many` once both are truly NULL.
    let _ = bin.set_state(gst::State::Null);
    let _ = branch_queue.set_state(gst::State::Null);
    let (br, bcur, _) = bin.state(gst::ClockTime::from_seconds(10));
    let (qr, qcur, _) = branch_queue.state(gst::ClockTime::from_seconds(10));
    log::debug!("[audio] gapless: next bin NULL wait bin={br:?}/{bcur:?} queue={qr:?}/{qcur:?}");

    let _ = pipeline.remove_many([bin, branch_queue]);
    log::debug!("[audio] gapless: detached next bin");
}

/// 2b-A2: the serialized attach/detach executor loop (C3). One dedicated thread
/// owns this so pad-slot operations on `concat` are strictly ordered and never
/// block the worker command thread. `next_bin` is the shared slot the worker /
/// executor / notify handler (2b-A3) all read.
fn run_attach_executor(
    job_rx: mpsc::Receiver<AttachJob>,
    next_bin: Arc<Mutex<Option<NextBinState>>>,
    audio_proxy: Arc<Mutex<AudioProxy>>,
    route_generation: Arc<AtomicU64>,
    local_media: LocalMedia,
) {
    for job in job_rx {
        match job {
            AttachJob::Attach {
                pipeline,
                concat,
                build_generation,
                uri,
                is_dash,
                track_id,
                qid,
                norm_gain,
                replay_gain,
                peak_amplitude,
            } => {
                // Snapshot before the route is even read: if a settings change
                // lands from here on, this branch is built under a route that is
                // no longer current and must not be armed.
                let generation_at_start = route_generation.load(Ordering::Acquire);
                // The route below is recomputed from the current settings, but
                // it is not what configures this branch: the target pipeline's
                // hook is, and that hook holds the route of `build_generation`.
                // Refuse before `attach_next_bin`, because that call prerolls —
                // up to fifteen seconds of the next track on the old route.
                //
                // Nothing to detach here: this job built nothing, and the slot
                // it would otherwise clear belongs to the pipeline that is now
                // current (`SetProxySettings` already detached anything left on
                // the stale one), so dropping that reference without detaching
                // would strand a branch already linked to concat.
                if build_generation != generation_at_start {
                    log::warn!(
                        "[proxy] refusing to preroll onto a pipeline built under the previous route"
                    );
                    continue;
                }
                let route = {
                    let ap = audio_proxy.lock().unwrap_or_else(|p| p.into_inner());
                    ap.branch_route(&uri, is_dash)
                };
                if let Err(blocked) = route {
                    // A branch we may not proxy is a branch we must not preroll.
                    log::warn!("[proxy] refusing to preroll next track: {}", blocked.cause);
                    if let Ok(mut guard) = next_bin.lock() {
                        *guard = None;
                    }
                    continue;
                }

                match attach_next_bin(&pipeline, &concat, &uri, is_dash, &local_media) {
                    Ok((bin, branch_queue)) => {
                        // Re-read the generation and store under ONE hold of the
                        // `next_bin` mutex, the same one `SetProxySettings` bumps
                        // and takes under. Two independent synchronisation points
                        // leave this legal interleaving: the settings change takes
                        // an empty slot (detaching nothing) and this thread then
                        // stores a branch built under the route it just replaced.
                        let mut guard = match next_bin.lock() {
                            Ok(g) => g,
                            Err(poisoned) => poisoned.into_inner(),
                        };
                        if route_generation.load(Ordering::Acquire) != generation_at_start {
                            // The branch is already in the pipeline and linked to
                            // concat's sink_1, so concat would switch to it at the
                            // boundary whether or not this slot names it. Dropping
                            // the reference is not enough — it has to be detached.
                            drop(guard);
                            log::warn!(
                                "[proxy] discarding a next branch prerolled under the previous route"
                            );
                            detach_bin(&pipeline, &concat, &bin, &branch_queue);
                            continue;
                        }
                        *guard = Some(NextBinState {
                            bin,
                            branch_queue,
                            uri,
                            track_id,
                            qid,
                            norm_gain,
                            replay_gain,
                            peak_amplitude,
                        });
                    }
                    Err(e) => {
                        // Preload failure is non-fatal: leave the slot empty so
                        // the natural track boundary falls back to playNext.
                        log::warn!("[audio] gapless: attach_next_bin failed: {e}");
                        if let Ok(mut guard) = next_bin.lock() {
                            *guard = None;
                        }
                    }
                }
            }
            AttachJob::Detach {
                pipeline,
                concat,
                bin,
                branch_queue,
            } => {
                detach_bin(&pipeline, &concat, &bin, &branch_queue);
            }
        }
    }
}

/// Probe which GStreamer format strings an ALSA device supports.
/// Returns a list like `["S32LE", "S24_32LE", "S16LE"]`.
#[cfg(target_os = "linux")]
fn probe_supported_gst_formats(pcm: &alsa::PCM) -> Vec<&'static str> {
    use alsa::pcm::{Format, HwParams};

    let Ok(hwp) = HwParams::any(pcm) else {
        return vec!["S32LE"]; // safe fallback
    };
    let probe: &[(Format, &str)] = &[
        (Format::S32LE, "S32LE"),
        (Format::S24LE, "S24_32LE"), // ALSA S24LE = GStreamer S24_32LE
        (Format::S243LE, "S24LE"),   // ALSA S243LE = GStreamer S24LE
        (Format::FloatLE, "F32LE"),
        (Format::S16LE, "S16LE"),
    ];
    let supported: Vec<&str> = probe
        .iter()
        .filter(|(f, _)| hwp.test_format(*f).is_ok())
        .map(|(_, name)| *name)
        .collect();
    if supported.is_empty() {
        vec!["S32LE"] // safe fallback
    } else {
        supported
    }
}

/// Pick the bit-perfect capsfilter format for a given source.
/// Priority:
///   1. Pass-through if the DAC supports the source format directly (zero conversion work).
///   2. Narrowest lossless promotion the DAC supports (container widening or, for S24_32LE,
///      shrinking to S24LE which holds the same 24 audio bits in 3 bytes).
///   3. Lossy fallback: DAC's first probed format (widest per probe order).
///
/// In case 3, the writer's `resolve_pending` still emits a truthful from→to toast.
#[cfg(target_os = "linux")]
fn pick_capsfilter_format(source: &str, dac_supported: &[String]) -> String {
    // 1. Pass-through.
    if dac_supported.iter().any(|f| f == source) {
        return source.to_string();
    }
    // 2. Narrowest lossless promotion. audioconvert with dithering=none does pure
    //    integer bit-shift conversions between these formats — no quantization.
    //    S24_32LE → S24LE is safe because audioconvert writes a zero pad byte
    //    upstream; stripping it preserves the 24 audio bits exactly.
    let promotions: &[&str] = match source {
        "S16LE" => &["S24LE", "S24_32LE", "S32LE"],
        "S24LE" => &["S24_32LE", "S32LE"],
        "S24_32LE" => &["S24LE", "S32LE"], // S24LE = same 24 bits, narrower container
        _ => &[], // S32LE, F32LE, unknowns: no lossless integer alternative
    };
    if let Some(p) = promotions
        .iter()
        .find(|p| dac_supported.iter().any(|f| f == *p))
    {
        return (*p).to_string();
    }
    // 3. Lossy fallback — DAC's preferred (widest) format. PendingPromotion still
    //    fires from pad_added so the writer surfaces a truthful toast.
    dac_supported
        .first()
        .cloned()
        .unwrap_or_else(|| "S32LE".to_string())
}

/// Probe which standard sample rates an ALSA device supports.
/// Tests common audiophile rates and returns those that pass.
#[cfg(target_os = "linux")]
fn probe_supported_rates(pcm: &alsa::PCM) -> Vec<u32> {
    use alsa::pcm::HwParams;

    let Ok(hwp) = HwParams::any(pcm) else {
        return vec![44100, 48000]; // safe fallback
    };
    let candidates: &[u32] = &[
        44100, 48000, 88200, 96000, 176400, 192000, 352800, 384000, 705600, 768000,
    ];
    let supported: Vec<u32> = candidates
        .iter()
        .copied()
        .filter(|&r| hwp.test_rate(r).is_ok())
        .collect();
    if supported.is_empty() {
        vec![44100, 48000] // safe fallback
    } else {
        supported
    }
}

// ── ALSA writer thread ─────────────────────────────────────────────────

#[cfg(target_os = "linux")]
fn configure_alsa_hwparams(
    pcm: &alsa::PCM,
    fmt: &PcmFormat,
    bit_perfect: bool,
) -> Result<PcmFormat, String> {
    use alsa::pcm::{Access, Format, HwParams};
    use alsa::ValueOr;

    let hwp = HwParams::any(pcm).map_err(|e| format!("HwParams::any failed: {e}"))?;
    hwp.set_access(Access::RWInterleaved)
        .map_err(|e| format!("set_access: {e}"))?;

    // Probe and log all supported formats
    let probe_formats: &[(Format, &str)] = &[
        (Format::S32LE, "S32LE (32-bit)"),
        (Format::S24LE, "S24LE (24-in-32)"),
        (Format::S243LE, "S24_3LE (24-bit packed)"),
        (Format::FloatLE, "F32LE (float)"),
        (Format::S16LE, "S16LE (16-bit)"),
    ];
    let supported: Vec<&str> = probe_formats
        .iter()
        .filter(|(f, _)| hwp.test_format(*f).is_ok())
        .map(|(_, name)| *name)
        .collect();
    log::debug!("[audio] DAC supported formats: [{}]", supported.join(", "));

    let requested = gst_format_to_alsa(&fmt.gst_format);

    let alsa_fmt = if bit_perfect {
        hwp.set_format(requested)
            .map_err(|e| format!("set_format({}): {e}", fmt.gst_format))?;
        requested
    } else {
        // Ranked fallback: requested first, then descending quality
        let fallbacks: &[Format] = &[
            Format::S32LE,
            Format::S24LE,  // 24-in-32 container
            Format::S243LE, // 24-bit packed
            Format::FloatLE,
            Format::S16LE,
        ];
        let mut candidates: Vec<Format> = Vec::with_capacity(6);
        candidates.push(requested);
        for &f in fallbacks {
            if f != requested {
                candidates.push(f);
            }
        }
        let mut chosen = None;
        for &candidate in &candidates {
            if hwp.test_format(candidate).is_ok() {
                hwp.set_format(candidate)
                    .map_err(|e| format!("set_format after test: {e}"))?;
                chosen = Some(candidate);
                break;
            }
        }
        chosen.ok_or_else(|| {
            "Audio device does not support any compatible sample format".to_string()
        })?
    };

    if bit_perfect {
        hwp.set_rate_resample(false)
            .map_err(|e| format!("set_rate_resample: {e}"))?;
    }
    hwp.set_rate(fmt.sample_rate, ValueOr::Nearest)
        .map_err(|e| {
            if bit_perfect {
                log::warn!(
                    "[audio] bit-perfect set_rate({}) failed: {e}",
                    fmt.sample_rate
                );
                format!(
                    "DAC doesn't support {}kHz — turn off bit-perfect mode for compatibility",
                    fmt.sample_rate / 1000
                )
            } else {
                format!("set_rate({}): {e}", fmt.sample_rate)
            }
        })?;
    if bit_perfect {
        let actual_rate = hwp.get_rate().map_err(|e| format!("get_rate: {e}"))?;
        if actual_rate != fmt.sample_rate {
            log::warn!(
                "[audio] bit-perfect rate mismatch: DAC negotiated {}Hz, track requires {}Hz",
                actual_rate,
                fmt.sample_rate
            );
            return Err(format!(
                "DAC doesn't support {}kHz — turn off bit-perfect mode for compatibility",
                fmt.sample_rate / 1000
            ));
        }
    }
    // Negotiate channel count. Some DACs (USB pro interfaces like Focusrite /
    // Audient) expose only a fixed channel count and reject 2ch stereo. Test the
    // requested count; if unsupported, fall back to the device's native minimum.
    let hw_channels = if hwp.test_channels(fmt.channels).is_ok() {
        fmt.channels
    } else {
        match hwp.get_channels_min() {
            Ok(n) if n > 0 => {
                log::info!(
                    "[audio] DAC rejects {}ch, using device-native {}ch",
                    fmt.channels,
                    n
                );
                n
            }
            _ => {
                return Err(format!(
                    "DAC rejects {}ch and exposes no usable channel count",
                    fmt.channels
                ))
            }
        }
    };
    hwp.set_channels(hw_channels)
        .map_err(|e| format!("set_channels({hw_channels}): {e}"))?;
    hwp.set_buffer_time_near(500_000, ValueOr::Nearest)
        .map_err(|e| format!("set_buffer_time: {e}"))?;
    hwp.set_period_time_near(50_000, ValueOr::Nearest)
        .map_err(|e| format!("set_period_time: {e}"))?;
    pcm.hw_params(&hwp).map_err(|e| format!("hw_params: {e}"))?;

    // Configure sw_params: pre-fill buffer before DMA starts.
    // snd_pcm_hw_params() resets start_threshold to 1 (immediate start on first
    // writei), which causes underruns when the writer can't keep up from frame one.
    // Match GStreamer alsasink: start_threshold = buffer_size (full pre-fill).
    {
        let swp = pcm
            .sw_params_current()
            .map_err(|e| format!("sw_params_current: {e}"))?;
        let hwp_active = pcm
            .hw_params_current()
            .map_err(|e| format!("hw_params_current for sw: {e}"))?;
        let buffer_frames = hwp_active
            .get_buffer_size()
            .map_err(|e| format!("get_buffer_size: {e}"))?;
        let period_frames = hwp_active
            .get_period_size()
            .map_err(|e| format!("get_period_size: {e}"))?;
        // start_threshold: largest period-aligned value ≤ buffer_size.
        // With our time-near requests this equals buffer_size, but the
        // rounding guards against odd driver negotiations.
        let start = (buffer_frames / period_frames) * period_frames;
        swp.set_start_threshold(start as alsa::pcm::Frames)
            .map_err(|e| format!("set_start_threshold: {e}"))?;
        swp.set_avail_min(period_frames as alsa::pcm::Frames)
            .map_err(|e| format!("set_avail_min: {e}"))?;
        pcm.sw_params(&swp).map_err(|e| format!("sw_params: {e}"))?;
        log::debug!(
            "[audio] sw_params committed: start_threshold={}, avail_min={}",
            start,
            period_frames
        );
    }

    // Log final negotiated hw_params
    if let Ok(active) = pcm.hw_params_current() {
        let rate = active.get_rate().unwrap_or(0);
        let channels = active.get_channels().unwrap_or(0);
        let buffer_frames = active.get_buffer_size().unwrap_or(0);
        let period_frames = active.get_period_size().unwrap_or(0);
        log::debug!(
            "[audio] hw_params committed: rate={}Hz, channels={}, buffer={} frames, period={} frames",
            rate, channels, buffer_frames, period_frames
        );
    }

    let (gst_fmt_str, bps) = alsa_format_to_gst(alsa_fmt);
    if alsa_fmt != requested {
        log::info!(
            "[audio] format fallback: {} -> {} (DAC doesn't support {})",
            fmt.gst_format,
            gst_fmt_str,
            fmt.gst_format
        );
    }
    let actual_rate = pcm
        .hw_params_current()
        .and_then(|p| p.get_rate())
        .unwrap_or(fmt.sample_rate);
    Ok(PcmFormat {
        sample_rate: actual_rate,
        channels: hw_channels,
        gst_format: gst_fmt_str.to_string(),
        bytes_per_sample: bps,
    })
}

#[cfg(target_os = "linux")]
type AlsaWriterParts = (
    crossbeam_channel::Sender<WriterCommand>,
    JoinHandle<()>,
    PcmFormat,
    Vec<&'static str>,
    Vec<u32>,
);

#[cfg(target_os = "linux")]
#[allow(clippy::too_many_arguments)]
fn spawn_alsa_writer(
    device: &str,
    reservation: Option<DeviceReservation>,
    clock_probe: Option<Box<dyn ClockLockProbe>>,
    pre_roll_millis: Arc<AtomicU32>,
    initial_format: &PcmFormat,
    event_sink: Arc<dyn EventSink>,
    tearing_down: CurrentCloseFlag,
    track_end: TrackEndClaim,
    frames_written: Arc<AtomicU64>,
    current_sample_rate: Arc<AtomicU32>,
    writer_gen: Arc<AtomicU64>,
    paused: Arc<AtomicBool>,
    is_video_active: Arc<AtomicBool>,
    is_seek_pending: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    bit_perfect: bool,
    combined_vol: Arc<AtomicU32>,
    signal_path: Arc<SignalPathTracker>,
    decoded_cell: Arc<Mutex<Option<crate::pipeline_probe::PadCaps>>>,
    output_cell: Arc<Mutex<Option<crate::pipeline_probe::PadCaps>>>,
) -> Result<AlsaWriterParts, String> {
    let device = device.to_string();
    let initial_format = initial_format.clone();
    let (tx, rx) = crossbeam_channel::bounded::<WriterCommand>(256);

    // Open device eagerly to detect EBUSY immediately
    let opener = || alsa::PCM::new(&device, alsa::Direction::Playback, false);
    let open_result = match &reservation {
        Some(_) => retry_while_busy(opener),
        None => opener(),
    };
    let pcm = open_result.map_err(|e| {
        let msg = e.to_string();
        if msg.contains("busy") || msg.contains("EBUSY") {
            "device_busy".to_string()
        } else {
            format!("Failed to open ALSA device: {e}")
        }
    })?;

    let supported_gst_formats = probe_supported_gst_formats(&pcm);
    log::debug!(
        "[alsa-writer] DAC supported GStreamer formats: {:?}",
        supported_gst_formats
    );

    let supported_rates = probe_supported_rates(&pcm);
    log::debug!("[alsa-writer] DAC supported rates: {:?}", supported_rates);

    // Adjust initial format to something the DAC actually supports.
    // This is a placeholder — the real format arrives via FormatHint/pad_added
    // once GStreamer decodes the stream. We just need the DAC to accept it.
    let initial_format = {
        let mut fmt = initial_format;
        if !supported_gst_formats.contains(&fmt.gst_format.as_str()) {
            let best = supported_gst_formats[0]; // probe orders by quality (S32>S24>S16)
            let (_, bps) = alsa_format_to_gst(gst_format_to_alsa(best));
            log::info!(
                "[alsa-writer] DAC doesn't support {}, using {} for initial config",
                fmt.gst_format,
                best
            );
            fmt.gst_format = best.to_string();
            fmt.bytes_per_sample = bps;
        }
        if !supported_rates.is_empty() && !supported_rates.contains(&fmt.sample_rate) {
            let fallback = supported_rates[0]; // first probed rate (44100 typically)
            log::info!(
                "[alsa-writer] DAC doesn't support {}Hz, using {}Hz for initial config",
                fmt.sample_rate,
                fallback
            );
            fmt.sample_rate = fallback;
        }
        fmt
    };

    let requested_for_fallback = initial_format.clone();
    let initial_format = configure_alsa_hwparams(&pcm, &initial_format, bit_perfect)?;
    pcm.prepare().map_err(|e| format!("pcm.prepare: {e}"))?;
    current_sample_rate.store(initial_format.sample_rate, Ordering::Relaxed);
    let negotiated_fmt = initial_format.clone();

    signal_path.set_output(
        &initial_format.gst_format,
        initial_format.sample_rate,
        initial_format.channels,
    );
    if !bit_perfect && requested_for_fallback.gst_format != initial_format.gst_format {
        signal_path.record_format_fallback(
            &requested_for_fallback.gst_format,
            &initial_format.gst_format,
        );
    }

    let signal_path_thread = Arc::clone(&signal_path);
    let handle = std::thread::Builder::new()
        .name("alsa-writer".into())
        .spawn(move || {
            // Declared before `pcm`, so the card is handed back only once the
            // PCM is closed.
            let _reservation = reservation;
            let sp = signal_path_thread;
            let mut pcm = pcm; // rebind as mutable for format-change reopen
            let mut current_fmt = initial_format;
            let mut rate_gate = RateChangeGate::new(clock_probe, pre_roll_millis, current_fmt.sample_rate);
            let mut held_chunk: Option<AudioChunk> = None;
            let period_duration = std::time::Duration::from_millis(50);

            let silence_frames = (current_fmt.sample_rate as usize * 50) / 1000;
            let mut silence_buf = vec![0u8; silence_frames * current_fmt.channels as usize * current_fmt.bytes_per_sample as usize];

            // Bit-perfect promotion announcement: pad_added sends only the source format,
            // writer emits the toast once the actually-negotiated `current_fmt` is known.
            let mut pending_promotion_from: Option<String> = None;
            let resolve_pending = |pending: &mut Option<String>, current: &PcmFormat| {
                if let Some(from) = pending.take() {
                    if from != current.gst_format {
                        log::info!("[alsa-writer] bit-depth promotion: {from} -> {}", current.gst_format);
                        sp.record_bit_depth_promotion(&from, &current.gst_format);
                        event_sink.emit(
                            "audio-bit-depth-changed",
                            serde_json::json!({ "from": from, "to": current.gst_format }),
                        ).ok();
                    } else {
                        log::debug!("[alsa-writer] bit-perfect: no promotion needed ({from})");
                    }
                }
            };

            // Recover from ALSA errors (XRUN, suspend, etc.)
            /// A write that ended because the writer is stopping. Never an
            /// `audio-error`: the device is fine, the writer is just leaving.
            const WRITE_STOPPED: &str = "stopped";

            /// Reports a writer fault unless the writer is stopping: its errors
            /// then belong to no track, and `tearing_down` already belongs to
            /// the next one (it suppresses that track's `track-finished`).
            fn report_fault(
                event_sink: &Arc<dyn EventSink>,
                tearing_down: &CurrentCloseFlag,
                track_end: &TrackEndClaim,
                generation: &AtomicU64,
                stop: &AtomicBool,
                payload: serde_json::Value,
                tear_down: bool,
            ) {
                if stop.load(Ordering::Acquire) { return; }
                // Claimed so a restart elsewhere stands down, but reported even
                // when the track already ended: the device itself failed.
                track_end.try_claim(generation.load(Ordering::Acquire));
                event_sink.emit("audio-error", payload).ok();
                if tear_down { tearing_down.close(); }
            }

            enum Recovery { Recovered, Unrecoverable, Stopped }

            fn alsa_recover(pcm: &alsa::PCM, errno: i32, stop: &AtomicBool) -> Recovery {
                if errno == libc::EPIPE {
                    log::warn!("[alsa-writer] XRUN, recovering");
                    pcm.prepare().ok();
                    Recovery::Recovered
                } else if errno == libc::ESTRPIPE {
                    match retry_resume(|| pcm.resume().map_err(|e| e.errno()), stop) {
                        ResumeOutcome::Resumed => Recovery::Recovered,
                        ResumeOutcome::Stopped => Recovery::Stopped,
                        ResumeOutcome::Failed if pcm.prepare().is_ok() => Recovery::Recovered,
                        ResumeOutcome::Failed => Recovery::Unrecoverable,
                    }
                } else {
                    Recovery::Unrecoverable
                }
            }

            fn write_bytes(pcm: &alsa::PCM, data: &[u8], fmt: &PcmFormat, fw: &AtomicU64, silence_buf: &[u8], stop: &AtomicBool, mut history: Option<&mut ReplayBuffer>) -> Result<(), &'static str> {
                let frame_size = fmt.channels as usize * fmt.bytes_per_sample as usize;
                if frame_size == 0 { return Ok(()); }
                let mut offset = 0;
                while offset < data.len() {
                    if stop.load(Ordering::Acquire) { return Err(WRITE_STOPPED); }
                    let result = {
                        let io = pcm.io_bytes();
                        io.writei(&data[offset..])
                    }; // io dropped here — flag cleared before any recovery
                    // `frames_written` belongs to the next writer once we are stopping.
                    if stop.load(Ordering::Acquire) { return Err(WRITE_STOPPED); }
                    match result {
                        Ok(0) => break, // sub-frame remnant
                        Ok(frames) => {
                            record_written(&mut history, pcm, &data[offset..offset + frames * frame_size]);
                            offset += frames * frame_size;
                            fw.fetch_add(frames as u64, Ordering::Relaxed);
                        }
                        Err(e) => {
                            let errno = e.errno();
                            match alsa_recover(pcm, errno, stop) {
                                Recovery::Recovered => {
                                    let kick_frames = (fmt.sample_rate as usize * 50) / 1000;
                                    let kick_bytes = kick_frames * frame_size;
                                    let kick = &silence_buf[..kick_bytes.min(silence_buf.len())];
                                    let io = pcm.io_bytes();
                                    if let Ok(frames) = io.writei(kick) {
                                        record_written(&mut history, pcm, &kick[..frames * frame_size]);
                                    }
                                }
                                Recovery::Stopped => return Err(WRITE_STOPPED),
                                Recovery::Unrecoverable if errno == libc::ENODEV => {
                                    return Err("device_disconnected");
                                }
                                Recovery::Unrecoverable => {
                                    log::error!("[alsa-writer] write error: {e}");
                                    return Err("write_error");
                                }
                            }
                        }
                    }
                }
                Ok(())
            }

            fn record_written(history: &mut Option<&mut ReplayBuffer>, pcm: &alsa::PCM, bytes: &[u8]) {
                let Some(history) = history.as_deref_mut() else { return };
                if !history.has_capacity() {
                    let ring_frames = pcm.hw_params_current().and_then(|hw| hw.get_buffer_size()).unwrap_or(0);
                    let ring_bytes = usize::try_from(pcm.frames_to_bytes(ring_frames)).unwrap_or(0);
                    history.set_capacity(2 * ring_bytes);
                }
                history.record(bytes);
            }

            fn write_silence(pcm: &alsa::PCM, buf: &[u8], stop: &AtomicBool, mut history: Option<&mut ReplayBuffer>) -> Result<(), &'static str> {
                let record = |history: &mut Option<&mut ReplayBuffer>, frames: usize| {
                    let len = usize::try_from(pcm.frames_to_bytes(frames as alsa::pcm::Frames)).unwrap_or(0);
                    record_written(history, pcm, &buf[..len.min(buf.len())]);
                };
                let result = {
                    let io = pcm.io_bytes();
                    io.writei(buf)
                }; // io dropped here
                if stop.load(Ordering::Acquire) { return Err(WRITE_STOPPED); }
                match result {
                    Ok(frames) => {
                        record(&mut history, frames);
                        Ok(())
                    }
                    Err(e) => match alsa_recover(pcm, e.errno(), stop) {
                        Recovery::Recovered => {
                            let io = pcm.io_bytes();
                            if let Ok(frames) = io.writei(buf) {
                                record(&mut history, frames);
                            }
                            Ok(())
                        }
                        Recovery::Stopped => Err(WRITE_STOPPED),
                        Recovery::Unrecoverable => {
                            log::error!("[alsa-writer] silence write error: {e}");
                            Err("device_disconnected")
                        }
                    },
                }
            }

            /// Scale raw PCM samples in-place by a volume multiplier.
            fn apply_volume(data: &mut [u8], fmt: &PcmFormat, vol: f32) {
                if (vol - 1.0).abs() < f32::EPSILON {
                    return; // unity gain — no-op
                }
                match fmt.gst_format.as_str() {
                    "S16LE" => {
                        for chunk in data.as_chunks_mut::<2>().0 {
                            let s = i16::from_le_bytes([chunk[0], chunk[1]]);
                            let v = (s as f32 * vol).round() as i32;
                            let clamped = v.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
                            chunk.copy_from_slice(&clamped.to_le_bytes());
                        }
                    }
                    "S32LE" => {
                        for chunk in data.as_chunks_mut::<4>().0 {
                            let s = i32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                            let v = (s as f64 * vol as f64).round() as i64;
                            let clamped = v.clamp(i32::MIN as i64, i32::MAX as i64) as i32;
                            chunk.copy_from_slice(&clamped.to_le_bytes());
                        }
                    }
                    "S24_32LE" => {
                        for chunk in data.as_chunks_mut::<4>().0 {
                            let s = i32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                            let v = (s as f64 * vol as f64).round() as i64;
                            let clamped = v.clamp(-8_388_608, 8_388_607) as i32;
                            chunk.copy_from_slice(&clamped.to_le_bytes());
                        }
                    }
                    "S24LE" => {
                        for chunk in data.as_chunks_mut::<3>().0 {
                            let raw = chunk[0] as i32 | (chunk[1] as i32) << 8 | (chunk[2] as i8 as i32) << 16;
                            let v = (raw as f64 * vol as f64).round() as i64;
                            let clamped = v.clamp(-8_388_608, 8_388_607) as i32;
                            chunk[0] = clamped as u8;
                            chunk[1] = (clamped >> 8) as u8;
                            chunk[2] = (clamped >> 16) as u8;
                        }
                    }
                    "F32LE" => {
                        for chunk in data.as_chunks_mut::<4>().0 {
                            let s = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                            chunk.copy_from_slice(&(s * vol).clamp(-1.0, 1.0).to_le_bytes());
                        }
                    }
                    _ => {}
                }
            }

            /// Close and reopen ALSA device with new format.
            /// Some hardware (e.g. XMOS USB controllers) can't reconfigure
            /// HW params in-place after snd_pcm_drop() — need full close+reopen.
            fn reopen_alsa(
                device: &str,
                fmt: &PcmFormat,
                sr: &AtomicU32,
                sbuf: &mut Vec<u8>,
                bit_perfect: bool,
                rate_gate: &mut RateChangeGate,
            ) -> Result<(alsa::PCM, PcmFormat), String> {
                let pcm = alsa::PCM::new(device, alsa::Direction::Playback, false)
                    .map_err(|e| format!("Failed to reopen ALSA device: {e}"))?;
                let negotiated = configure_alsa_hwparams(&pcm, fmt, bit_perfect)?;
                pcm.prepare().map_err(|e| format!("pcm.prepare: {e}"))?;
                let previous_rate = sr.swap(negotiated.sample_rate, Ordering::Relaxed);
                if previous_rate != negotiated.sample_rate {
                    rate_gate.arm(negotiated.sample_rate);
                }
                let silence_frames = (negotiated.sample_rate as usize * 50) / 1000;
                *sbuf = vec![0u8; silence_frames * negotiated.channels as usize * negotiated.bytes_per_sample as usize];
                Ok((pcm, negotiated))
            }

            /// Returns whether a `Shutdown` was among the dropped commands.
            #[must_use]
            fn drain_writer_rx(rx: &crossbeam_channel::Receiver<WriterCommand>, is_seek_pending: &AtomicBool) -> bool {
                while let Ok(cmd) = rx.try_recv() {
                    match cmd {
                        WriterCommand::Shutdown => return true,
                        WriterCommand::SeekFlush => is_seek_pending.store(false, Ordering::Release),
                        _ => {}
                    }
                }
                false
            }

            fn take_back(pcm: &alsa::PCM, history: &mut ReplayBuffer) -> Vec<u8> {
                let Ok(ring_frames) = pcm.hw_params_current().and_then(|hw| hw.get_buffer_size()) else {
                    log::warn!("[alsa-writer] the ring size is unknown; the paused audio plays out");
                    return Vec::new();
                };
                let queued_frames = pcm.delay().unwrap_or(0).clamp(0, ring_frames);
                let len = usize::try_from(pcm.frames_to_bytes(queued_frames)).unwrap_or(0);
                pcm.drop().ok();
                pcm.prepare().ok();
                let unplayed_bytes = history.take_tail(len);
                if unplayed_bytes.len() < len {
                    log::warn!("[alsa-writer] {len} queued bytes, {} recorded; resuming short", unplayed_bytes.len());
                }
                unplayed_bytes
            }

            fn write_replay(pcm: &alsa::PCM, unplayed_bytes: &[u8], fmt: &PcmFormat, silence_buf: &[u8], stop: &AtomicBool, history: &mut ReplayBuffer) -> Result<(), &'static str> {
                pcm.drop().ok();
                pcm.prepare().ok();
                write_bytes(pcm, unplayed_bytes, fmt, &AtomicU64::new(0), silence_buf, stop, Some(history))
            }

            fn has_queued_audio(pcm: &alsa::PCM) -> bool {
                let Ok(hw) = pcm.hw_params_current() else { return false };
                let (Ok(ring_frames), Ok(period_frames)) = (hw.get_buffer_size(), hw.get_period_size()) else { return false };
                pcm.state() == alsa::pcm::State::Running
                    && pcm.avail().is_ok_and(|avail| avail < ring_frames - 2 * period_frames)
            }

            enum WaitInterruption { Stopped, StaleChunk, Paused, Fault }

            fn check_interruption(stop: &AtomicBool, paused: &AtomicBool, is_seek_pending: &AtomicBool, writer_gen: &AtomicU64, generation: u64) -> Result<(), WaitInterruption> {
                if stop.load(Ordering::Acquire) { return Err(WaitInterruption::Stopped); }
                if generation < writer_gen.load(Ordering::Acquire) || is_seek_pending.load(Ordering::Acquire) { return Err(WaitInterruption::StaleChunk); }
                if paused.load(Ordering::Acquire) { return Err(WaitInterruption::Paused); }
                Ok(())
            }

            // A restart at the same rate keeps the DAC locked, so the silence queued while waiting
            // for the lock can be dropped. The pre-roll's silence is meant to be played.
            fn settle_dac(gate: &mut RateChangeGate, pcm: &alsa::PCM, fmt: &PcmFormat, silence_buf: &[u8], stop: &AtomicBool, check: impl Fn() -> Result<(), WaitInterruption>, is_video: bool) -> Result<(), WaitInterruption> {
                // Waiting would put a video's sound behind its picture.
                if is_video {
                    gate.cancel();
                    return Ok(());
                }
                if let Some(clock_gate) = gate.clock_gate() {
                    let mut has_written_silence = false;
                    clock_gate.wait(|| pcm.state() == alsa::pcm::State::Running, || {
                        check()?;
                        has_written_silence = true;
                        match write_silence(pcm, silence_buf, stop, None) {
                            Ok(()) => {
                                // Otherwise the stream starts only once the whole ring is full.
                                if pcm.state() == alsa::pcm::State::Prepared { pcm.start().ok(); }
                                Ok(())
                            }
                            Err(WRITE_STOPPED) => Err(WaitInterruption::Stopped),
                            Err(_) => Err(WaitInterruption::Fault),
                        }
                    })?;
                    if has_written_silence {
                        pcm.drop().ok();
                        pcm.prepare().ok();
                    }
                }
                let frame_size = (fmt.channels * fmt.bytes_per_sample) as usize;
                let chunk_frames = (silence_buf.len() / frame_size.max(1)) as u64;
                gate.write_pre_roll(chunk_frames, |frames| {
                    check()?;
                    let zeros = &silence_buf[..frames as usize * frame_size];
                    match write_bytes(pcm, zeros, fmt, &AtomicU64::new(0), silence_buf, stop, None) {
                        Ok(()) => Ok(()),
                        Err(WRITE_STOPPED) => Err(WaitInterruption::Stopped),
                        Err(_) => Err(WaitInterruption::Fault),
                    }
                })
            }

            // A video's picture freezes the moment it pauses. Without a hardware pause the
            // queued audio would keep playing into the pause, so it is taken back and written
            // again on resume.
            fn hold_pause(pcm: &alsa::PCM, paused: &AtomicBool, stop: &AtomicBool, silence_buf: &[u8], replay: &mut VideoReplay, generation: u64) -> Result<(), &'static str> {
                let can_hw = pcm.state() == alsa::pcm::State::Running
                    && pcm.hw_params_current().map(|p| p.can_pause()).unwrap_or(false);
                if can_hw {
                    pcm.pause(true).ok();
                } else if replay.pending.as_ref().is_none_or(|pending| pending.generation != generation) {
                    let bytes = take_back(pcm, &mut replay.history);
                    replay.pending = Some(PendingReplay { generation, bytes });
                }
                while paused.load(Ordering::Acquire) && !stop.load(Ordering::Acquire) {
                    if can_hw {
                        std::thread::sleep(std::time::Duration::from_millis(50));
                    } else {
                        write_silence(pcm, silence_buf, stop, Some(&mut replay.history))?;
                    }
                }
                if stop.load(Ordering::Acquire) { return Err(WRITE_STOPPED); }
                if can_hw {
                    pcm.pause(false).ok();
                } else {
                    pcm.drop().ok();
                    pcm.prepare().ok();
                }
                Ok(())
            }

            log::info!(
                "[alsa-writer] started, device={device}, format={}, rate={}Hz, channels={}, bps={}, combined_vol={}",
                current_fmt.gst_format, current_fmt.sample_rate, current_fmt.channels, current_fmt.bytes_per_sample,
                f32::from_bits(combined_vol.load(Ordering::Relaxed))
            );

            is_seek_pending.store(false, Ordering::Release);
            let mut video_replay: Option<VideoReplay> = None;
            'main: loop {
                if stop.load(Ordering::Acquire) { break 'main; }
                sync_video_replay(&mut video_replay, is_video_active.load(Ordering::Acquire));
                let received = match held_chunk.take() {
                    Some(chunk) => Ok(WriterCommand::Data(chunk)),
                    None => rx.recv_timeout(period_duration),
                };
                // Before acting on it: a stopping writer must not reopen the
                // device or touch state the next writer now owns.
                if stop.load(Ordering::Acquire) { break 'main; }
                match received {
                    Ok(WriterCommand::Data(mut chunk)) => {
                        if chunk.generation < writer_gen.load(Ordering::Acquire) {
                            continue; // discard stale data from old pipeline
                        }
                        if is_seek_pending.load(Ordering::Acquire) {
                            continue;
                        }

                        // Pause: freeze output immediately, spin until resumed
                        if let Some(replay) = video_replay.as_mut().filter(|_| paused.load(Ordering::Acquire)) {
                            match hold_pause(&pcm, &paused, &stop, &silence_buf, replay, chunk.generation) {
                                Ok(()) => {}
                                Err(WRITE_STOPPED) => break 'main,
                                Err(_) => {
                                    *decoded_cell.lock().unwrap() = None;
                                    *output_cell.lock().unwrap() = None;
                                    report_fault(&event_sink, &tearing_down, &track_end, &writer_gen, &stop, serde_json::json!({ "kind": "device_disconnected" }), true);
                                    break 'main;
                                }
                            }
                            if chunk.generation < writer_gen.load(Ordering::Acquire)
                                || is_seek_pending.load(Ordering::Acquire)
                            {
                                replay.pending = None;
                                continue;
                            }
                        } else if paused.load(Ordering::Acquire) {
                            let can_hw = pcm.state() == alsa::pcm::State::Running
                                && pcm.hw_params_current().map(|p| p.can_pause()).unwrap_or(false);
                            if can_hw { pcm.pause(true).ok(); }

                            while paused.load(Ordering::Acquire) && !stop.load(Ordering::Acquire) {
                                if can_hw {
                                    // HW pause: DAC frozen, nothing to feed — just sleep
                                    std::thread::sleep(std::time::Duration::from_millis(50));
                                } else {
                                    // SW pause: blocking writei paces the thread (~50ms per period)
                                    match write_silence(&pcm, &silence_buf, &stop, None) {
                                        Ok(()) => {}
                                        Err(WRITE_STOPPED) => break 'main,
                                        Err(_) => {
                                            *decoded_cell.lock().unwrap() = None;
                                            *output_cell.lock().unwrap() = None;
                                            report_fault(&event_sink, &tearing_down, &track_end, &writer_gen, &stop, serde_json::json!({ "kind": "device_disconnected" }), true);
                                            break 'main;
                                        }
                                    }
                                }
                            }
                            // Leave without un-pausing the DAC into a stale buffer.
                            if stop.load(Ordering::Acquire) { break 'main; }

                            if can_hw {
                                pcm.pause(false).ok();
                            } else {
                                // Clear silence from ring buffer after software pause
                                pcm.drop().ok();
                                pcm.prepare().ok();
                            }

                            // Re-check generation — may have changed during pause (track change)
                            if chunk.generation < writer_gen.load(Ordering::Acquire) {
                                continue;
                            }
                        }

                        if let Some(replay) = video_replay.as_mut() {
                            let unplayed_bytes = replay
                                .pending
                                .take()
                                .filter(|pending| pending.generation == chunk.generation && chunk.format == current_fmt)
                                .map(|pending| pending.bytes)
                                .unwrap_or_default();
                            if !unplayed_bytes.is_empty() {
                                match write_replay(&pcm, &unplayed_bytes, &current_fmt, &silence_buf, &stop, &mut replay.history) {
                                    Ok(()) => {}
                                    Err(WRITE_STOPPED) => break 'main,
                                    Err(kind) => {
                                        report_fault(&event_sink, &tearing_down, &track_end, &writer_gen, &stop, serde_json::json!({ "kind": kind }), true);
                                        break;
                                    }
                                }
                            }
                        }

                        if chunk.format != current_fmt {
                            log::info!("[alsa-writer] format change: {current_fmt:?} -> {:?}", chunk.format);
                            sp.set_decoded(&chunk.format.gst_format, chunk.format.sample_rate, chunk.format.channels);
                            drop(pcm);
                            if let Some(replay) = video_replay.as_mut() {
                                *replay = VideoReplay::default();
                            }
                            match reopen_alsa(&device, &chunk.format, &current_sample_rate, &mut silence_buf, bit_perfect, &mut rate_gate) {
                                Ok((new_pcm, negotiated)) => {
                                    pcm = new_pcm;
                                    if negotiated.gst_format != chunk.format.gst_format
                                        || negotiated.channels != chunk.format.channels {
                                        log::error!(
                                            "[alsa-writer] format mismatch after reopen: chunk={}/{}ch, ALSA={}/{}ch",
                                            chunk.format.gst_format, chunk.format.channels,
                                            negotiated.gst_format, negotiated.channels
                                        );
                                        report_fault(&event_sink, &tearing_down, &track_end, &writer_gen, &stop, serde_json::json!({ "kind": "device_changed" }), true);
                                        return;
                                    }
                                    sp.set_output(&negotiated.gst_format, negotiated.sample_rate, negotiated.channels);
                                    if !bit_perfect && chunk.format.gst_format != negotiated.gst_format {
                                        sp.record_format_fallback(&chunk.format.gst_format, &negotiated.gst_format);
                                    } else {
                                        sp.clear_format_fallback();
                                    }
                                    current_fmt = negotiated;
                                }
                                Err(e) => {
                                    log::error!("[alsa-writer] reopen failed: {e}");
                                    report_fault(&event_sink, &tearing_down, &track_end, &writer_gen, &stop, serde_json::json!({ "kind": "format_change_failed", "message": e }), true);
                                    return; // pcm already dropped, just exit thread
                                }
                            }
                        }
                        {
                            let generation = chunk.generation;
                            let check = || check_interruption(&stop, &paused, &is_seek_pending, &writer_gen, generation);
                            match settle_dac(&mut rate_gate, &pcm, &current_fmt, &silence_buf, &stop, check, video_replay.is_some()) {
                                Ok(()) => {}
                                Err(WaitInterruption::Stopped) => break 'main,
                                Err(WaitInterruption::StaleChunk) => continue,
                                Err(WaitInterruption::Paused) => {
                                    held_chunk = Some(chunk);
                                    continue;
                                }
                                Err(WaitInterruption::Fault) => {
                                    *decoded_cell.lock().unwrap() = None;
                                    *output_cell.lock().unwrap() = None;
                                    report_fault(&event_sink, &tearing_down, &track_end, &writer_gen, &stop, serde_json::json!({ "kind": "device_disconnected" }), true);
                                    break 'main;
                                }
                            }
                        }
                        resolve_pending(&mut pending_promotion_from, &current_fmt);
                        let vol = f32::from_bits(combined_vol.load(Ordering::Relaxed));
                        apply_volume(&mut chunk.data, &current_fmt, vol);
                        match write_bytes(&pcm, &chunk.data, &current_fmt, &frames_written, &silence_buf, &stop, video_replay.as_mut().map(|replay| &mut replay.history)) {
                            Ok(()) => {}
                            Err(WRITE_STOPPED) => break 'main,
                            Err(kind) => {
                                report_fault(&event_sink, &tearing_down, &track_end, &writer_gen, &stop, serde_json::json!({ "kind": kind }), true);
                                break;
                            }
                        }
                    }

                    Ok(WriterCommand::FormatHint(new_fmt)) => {
                        sp.set_decoded(&new_fmt.gst_format, new_fmt.sample_rate, new_fmt.channels);
                        if new_fmt != current_fmt {
                            log::info!("[alsa-writer] format hint: {current_fmt:?} -> {new_fmt:?}");
                            let requested = new_fmt.clone();
                            drop(pcm);
                            if let Some(replay) = video_replay.as_mut() {
                                *replay = VideoReplay::default();
                            }
                            match reopen_alsa(&device, &new_fmt, &current_sample_rate, &mut silence_buf, bit_perfect, &mut rate_gate) {
                                Ok((new_pcm, negotiated)) => {
                                    pcm = new_pcm;
                                    // Format fallback is allowed here (handled below); a
                                    // CHANNEL mismatch is not — it would misframe writes.
                                    if negotiated.channels != requested.channels {
                                        log::error!(
                                            "[alsa-writer] channel mismatch after format-hint reopen: requested={}ch, ALSA={}ch",
                                            requested.channels, negotiated.channels
                                        );
                                        report_fault(&event_sink, &tearing_down, &track_end, &writer_gen, &stop, serde_json::json!({ "kind": "device_changed" }), true);
                                        return;
                                    }
                                    sp.set_output(&negotiated.gst_format, negotiated.sample_rate, negotiated.channels);
                                    if !bit_perfect && requested.gst_format != negotiated.gst_format {
                                        sp.record_format_fallback(&requested.gst_format, &negotiated.gst_format);
                                    } else {
                                        sp.clear_format_fallback();
                                    }
                                    current_fmt = negotiated;
                                }
                                Err(e) => {
                                    log::error!("[alsa-writer] reopen for format hint failed: {e}");
                                    report_fault(&event_sink, &tearing_down, &track_end, &writer_gen, &stop, serde_json::json!({ "kind": "format_change_failed", "message": e }), true);
                                    return;
                                }
                            }
                        }
                        resolve_pending(&mut pending_promotion_from, &current_fmt);
                    }

                    Ok(WriterCommand::Resampling { from, to }) => {
                        log::info!("[alsa-writer] resampling: {}kHz -> {}kHz", from / 1000, to / 1000);
                        sp.record_resample(from, to);
                        event_sink.emit("audio-resampled",
                            serde_json::json!({ "from": from, "to": to })).ok();
                    }

                    Ok(WriterCommand::PendingPromotion { from, generation }) => {
                        if generation < writer_gen.load(Ordering::Acquire) {
                            continue; // stale promotion from old pipeline
                        }
                        // Last-write-wins: overwrites any prior unresolved pending.
                        // resolve_pending will fire sp.record_bit_depth_promotion()
                        // once the actually-negotiated format is known.
                        pending_promotion_from = Some(from);
                    }

                    Ok(WriterCommand::EndOfTrack { ending, generation, close_flag }) => {
                        if generation < writer_gen.load(Ordering::Acquire) {
                            continue; // stale EOS from old pipeline
                        }
                        if let Some(replay) = video_replay.as_mut().filter(|_| paused.load(Ordering::Acquire)) {
                            match hold_pause(&pcm, &paused, &stop, &silence_buf, replay, generation) {
                                Ok(()) => {}
                                Err(WRITE_STOPPED) => break 'main,
                                Err(_) => {
                                    *decoded_cell.lock().unwrap() = None;
                                    *output_cell.lock().unwrap() = None;
                                    report_fault(&event_sink, &tearing_down, &track_end, &writer_gen, &stop, serde_json::json!({ "kind": "device_disconnected" }), true);
                                    break 'main;
                                }
                            }
                            if generation < writer_gen.load(Ordering::Acquire) {
                                replay.pending = None;
                                continue;
                            }
                        }
                        if let Some(replay) = video_replay.as_mut() {
                            let is_seeking = is_seek_pending.load(Ordering::Acquire);
                            let unplayed_bytes = replay
                                .pending
                                .take()
                                .filter(|pending| pending.generation == generation && !is_seeking)
                                .map(|pending| pending.bytes)
                                .unwrap_or_default();
                            if !unplayed_bytes.is_empty() {
                                match write_replay(&pcm, &unplayed_bytes, &current_fmt, &silence_buf, &stop, &mut replay.history) {
                                    Ok(()) => {}
                                    Err(WRITE_STOPPED) => break 'main,
                                    Err(kind) => {
                                        report_fault(&event_sink, &tearing_down, &track_end, &writer_gen, &stop, serde_json::json!({ "kind": kind }), true);
                                        break;
                                    }
                                }
                            }
                        }
                        match write_silence(&pcm, &silence_buf, &stop, video_replay.as_mut().map(|replay| &mut replay.history)) {
                            Ok(()) => {}
                            Err(WRITE_STOPPED) => break 'main,
                            Err(_) => {
                                *decoded_cell.lock().unwrap() = None;
                                *output_cell.lock().unwrap() = None;
                                report_fault(&event_sink, &tearing_down, &track_end, &writer_gen, &stop, serde_json::json!({ "kind": "device_disconnected" }), true);
                                break 'main;
                            }
                        }

                        if generation < writer_gen.load(Ordering::Acquire) {
                            continue;
                        }
                        match ending {
                            TrackEnding::Failed => {}
                            _ if close_flag.is_closed() || !track_end.try_claim(generation) => {}
                            TrackEnding::EndedEarly(description) => {
                                stream_end::report_early_end(&event_sink, &description);
                            }
                            TrackEnding::Finished => {
                                log::debug!("[alsa-writer] emitting track-finished");
                                event_sink.emit("track-finished", ()).ok();
                            }
                        }

                        // Idle silence loop — keep DAC clock alive between tracks
                        log::debug!("[alsa-writer] entering idle silence loop");
                        loop {
                            sync_video_replay(&mut video_replay, is_video_active.load(Ordering::Acquire));
                            match write_silence(&pcm, &silence_buf, &stop, video_replay.as_mut().map(|replay| &mut replay.history)) {
                                Ok(()) => {}
                                Err(WRITE_STOPPED) => break 'main,
                                Err(_) => {
                                    *decoded_cell.lock().unwrap() = None;
                                    *output_cell.lock().unwrap() = None;
                                    report_fault(&event_sink, &tearing_down, &track_end, &writer_gen, &stop, serde_json::json!({ "kind": "device_disconnected" }), true);
                                    break 'main;
                                }
                            }
                            let received = rx.try_recv();
                            if stop.load(Ordering::Acquire) { break 'main; }
                            match received {
                                Ok(WriterCommand::Data(mut chunk)) => {
                                    if chunk.generation < writer_gen.load(Ordering::Acquire) {
                                        continue; // discard stale data, stay in idle
                                    }
                                    if chunk.format != current_fmt {
                                        sp.set_decoded(&chunk.format.gst_format, chunk.format.sample_rate, chunk.format.channels);
                                        // reopen_alsa drops old PCM — buffer cleared implicitly
                                        drop(pcm);
                                        if let Some(replay) = video_replay.as_mut() {
                                            *replay = VideoReplay::default();
                                        }
                                        match reopen_alsa(&device, &chunk.format, &current_sample_rate, &mut silence_buf, bit_perfect, &mut rate_gate) {
                                            Ok((new_pcm, negotiated)) => {
                                                pcm = new_pcm;
                                                if negotiated.gst_format != chunk.format.gst_format
                                                    || negotiated.channels != chunk.format.channels {
                                                    log::error!(
                                                        "[alsa-writer] format mismatch after reopen (idle): chunk={}/{}ch, ALSA={}/{}ch",
                                                        chunk.format.gst_format, chunk.format.channels,
                                                        negotiated.gst_format, negotiated.channels
                                                    );
                                                    report_fault(&event_sink, &tearing_down, &track_end, &writer_gen, &stop, serde_json::json!({ "kind": "device_changed" }), true);
                                                    return;
                                                }
                                                sp.set_output(&negotiated.gst_format, negotiated.sample_rate, negotiated.channels);
                                                if !bit_perfect && chunk.format.gst_format != negotiated.gst_format {
                                                    sp.record_format_fallback(&chunk.format.gst_format, &negotiated.gst_format);
                                                } else {
                                                    sp.clear_format_fallback();
                                                }
                                                current_fmt = negotiated;
                                            }
                                            Err(e) => {
                                                log::error!("[alsa-writer] reopen failed in idle: {e}");
                                                report_fault(&event_sink, &tearing_down, &track_end, &writer_gen, &stop, serde_json::json!({ "kind": "format_change_failed", "message": e }), false);
                                                return;
                                            }
                                        }
                                    } else {
                                        // Same format — flush stale silence from ring buffer
                                        pcm.drop().ok();
                                        pcm.prepare().ok();
                                    }
                                    {
                                        let generation = chunk.generation;
                                        let check = || check_interruption(&stop, &paused, &is_seek_pending, &writer_gen, generation);
                                        match settle_dac(&mut rate_gate, &pcm, &current_fmt, &silence_buf, &stop, check, video_replay.is_some()) {
                                            Ok(()) => {}
                                            Err(WaitInterruption::Stopped) => break 'main,
                                            Err(WaitInterruption::StaleChunk) => continue,
                                            Err(WaitInterruption::Paused) => {
                                                held_chunk = Some(chunk);
                                                break;
                                            }
                                            Err(WaitInterruption::Fault) => {
                                                *decoded_cell.lock().unwrap() = None;
                                                *output_cell.lock().unwrap() = None;
                                                report_fault(&event_sink, &tearing_down, &track_end, &writer_gen, &stop, serde_json::json!({ "kind": "device_disconnected" }), true);
                                                break 'main;
                                            }
                                        }
                                    }
                                    resolve_pending(&mut pending_promotion_from, &current_fmt);
                                    let vol = f32::from_bits(combined_vol.load(Ordering::Relaxed));
                                    apply_volume(&mut chunk.data, &current_fmt, vol);
                                    match write_bytes(&pcm, &chunk.data, &current_fmt, &frames_written, &silence_buf, &stop, video_replay.as_mut().map(|replay| &mut replay.history)) {
                                        Ok(()) => {}
                                        Err(WRITE_STOPPED) => break 'main,
                                        Err(kind) => {
                                            report_fault(&event_sink, &tearing_down, &track_end, &writer_gen, &stop, serde_json::json!({ "kind": kind }), false);
                                            break 'main;
                                        }
                                    }
                                    break; // back to main loop
                                }
                                Ok(WriterCommand::Shutdown) => break 'main,
                                Ok(command @ (WriterCommand::Flush | WriterCommand::SeekFlush)) => {
                                    is_seek_pending.store(false, Ordering::Release);
                                    if let Some(replay) = video_replay.as_mut() {
                                        replay.pending = None;
                                    }
                                    let got_shutdown = matches!(command, WriterCommand::Flush) && drain_writer_rx(&rx, &is_seek_pending);
                                    pcm.drop().ok();
                                    if got_shutdown { break 'main; }
                                    pcm.prepare().ok();
                                    pending_promotion_from = None;
                                    break;
                                }
                                Ok(WriterCommand::FormatHint(new_fmt)) => {
                                    sp.set_decoded(&new_fmt.gst_format, new_fmt.sample_rate, new_fmt.channels);
                                    if new_fmt != current_fmt {
                                        log::info!("[alsa-writer] format hint (idle): {current_fmt:?} -> {new_fmt:?}");
                                        let requested = new_fmt.clone();
                                        drop(pcm);
                                        if let Some(replay) = video_replay.as_mut() {
                                            *replay = VideoReplay::default();
                                        }
                                        match reopen_alsa(&device, &new_fmt, &current_sample_rate, &mut silence_buf, bit_perfect, &mut rate_gate) {
                                            Ok((new_pcm, negotiated)) => {
                                                pcm = new_pcm;
                                                if negotiated.channels != requested.channels {
                                                    log::error!(
                                                        "[alsa-writer] channel mismatch after format-hint reopen (idle): requested={}ch, ALSA={}ch",
                                                        requested.channels, negotiated.channels
                                                    );
                                                    report_fault(&event_sink, &tearing_down, &track_end, &writer_gen, &stop, serde_json::json!({ "kind": "device_changed" }), true);
                                                    return;
                                                }
                                                sp.set_output(&negotiated.gst_format, negotiated.sample_rate, negotiated.channels);
                                                if !bit_perfect && requested.gst_format != negotiated.gst_format {
                                                    sp.record_format_fallback(&requested.gst_format, &negotiated.gst_format);
                                                } else {
                                                    sp.clear_format_fallback();
                                                }
                                                current_fmt = negotiated;
                                            }
                                            Err(e) => {
                                                log::error!("[alsa-writer] reopen for format hint failed (idle): {e}");
                                                report_fault(&event_sink, &tearing_down, &track_end, &writer_gen, &stop, serde_json::json!({ "kind": "format_change_failed", "message": e }), false);
                                                return;
                                            }
                                        }
                                    }
                                    resolve_pending(&mut pending_promotion_from, &current_fmt);
                                }
                                Ok(WriterCommand::Resampling { from, to }) => {
                                    sp.record_resample(from, to);
                                }
                                Ok(WriterCommand::PendingPromotion { from, generation }) => {
                                    if generation < writer_gen.load(Ordering::Acquire) {
                                        continue;
                                    }
                                    pending_promotion_from = Some(from);
                                }
                                Ok(_) => {}
                                Err(crossbeam_channel::TryRecvError::Empty) => {}
                                Err(crossbeam_channel::TryRecvError::Disconnected) => break 'main,
                            }
                        }
                    }

                    Ok(command @ (WriterCommand::Flush | WriterCommand::SeekFlush)) => {
                        is_seek_pending.store(false, Ordering::Release);
                        if let Some(replay) = video_replay.as_mut() {
                            replay.pending = None;
                        }
                        let got_shutdown = matches!(command, WriterCommand::Flush) && drain_writer_rx(&rx, &is_seek_pending);
                        pcm.drop().ok();
                        if got_shutdown { break 'main; }
                        pcm.prepare().ok();
                        pending_promotion_from = None;
                    }

                    Ok(WriterCommand::Shutdown) => {
                        log::debug!("[alsa-writer] shutdown");
                        pcm.drop().ok();
                        break;
                    }

                    Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                        if let Some(replay) = video_replay.as_mut() {
                            if paused.load(Ordering::Acquire) {
                                match hold_pause(&pcm, &paused, &stop, &silence_buf, replay, writer_gen.load(Ordering::Acquire)) {
                                    Ok(()) => continue,
                                    Err(WRITE_STOPPED) => break 'main,
                                    Err(_) => {
                                        *decoded_cell.lock().unwrap() = None;
                                        *output_cell.lock().unwrap() = None;
                                        report_fault(&event_sink, &tearing_down, &track_end, &writer_gen, &stop, serde_json::json!({ "kind": "device_disconnected" }), true);
                                        break 'main;
                                    }
                                }
                            }
                            if has_queued_audio(&pcm) {
                                continue;
                            }
                        }
                        match write_silence(&pcm, &silence_buf, &stop, video_replay.as_mut().map(|replay| &mut replay.history)) {
                            Ok(()) => {}
                            Err(WRITE_STOPPED) => break 'main,
                            Err(_) => {
                                *decoded_cell.lock().unwrap() = None;
                                *output_cell.lock().unwrap() = None;
                                report_fault(&event_sink, &tearing_down, &track_end, &writer_gen, &stop, serde_json::json!({ "kind": "device_disconnected" }), true);
                                break 'main;
                            }
                        }
                    }

                    Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
                        log::debug!("[alsa-writer] channel disconnected");
                        pcm.drop().ok();
                        break;
                    }
                }
            }

            log::info!("[alsa-writer] thread exiting");
        })
        .map_err(|e| format!("Failed to spawn ALSA writer thread: {e}"))?;

    Ok((
        tx,
        handle,
        negotiated_fmt,
        supported_gst_formats,
        supported_rates,
    ))
}

/// Flushing seek on a DirectAlsa pipeline. `frames_written` is the only
/// position this backend reports, and the writer has to be unpaused to take
/// the Flush and to keep draining the appsink while the seek waits on the
/// streaming thread. A paused track stays paused.
#[allow(clippy::too_many_arguments)]
fn direct_alsa_seek(
    pipeline: &gst::Pipeline,
    stream_tracker: &StreamTracker,
    generation: u64,
    position_secs: f32,
    paused: &AtomicBool,
    is_seek_pending: Option<&AtomicBool>,
    writer_tx: Option<&crossbeam_channel::Sender<WriterCommand>>,
    frames_written: &AtomicU64,
    sample_rate: &AtomicU32,
) -> Result<(), String> {
    let was_paused = paused.load(Ordering::Acquire);
    let is_seek_pending = is_seek_pending.filter(|_| writer_tx.is_some());
    if let Some(is_seek_pending) = is_seek_pending {
        is_seek_pending.store(true, Ordering::Release);
    }
    paused.store(false, Ordering::Release);
    if let Some(tx) = writer_tx {
        let is_sent = tx
            .send_timeout(WriterCommand::SeekFlush, WRITER_SHUTDOWN_TIMEOUT)
            .is_ok();
        if let Some(is_seek_pending) = is_seek_pending.filter(|_| !is_sent) {
            is_seek_pending.store(false, Ordering::Release);
        }
    }
    let pos = gst::ClockTime::from_nseconds((position_secs as f64 * 1_000_000_000.0) as u64);
    let seek_frames = (position_secs as f64 * sample_rate.load(Ordering::Relaxed) as f64) as u64;
    frames_written.store(seek_frames, Ordering::Relaxed);
    let result = pipeline
        .seek_simple(gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE, pos)
        .map_err(|e| format!("Seek failed: {e}"));
    if result.is_err() {
        stream_tracker.set_generation(generation);
    }
    if was_paused {
        paused.store(true, Ordering::Release);
    }
    result
}

struct PendingStart {
    generation: u64,
    position_secs: f32,
    is_playing: bool,
    has_prerolled: bool,
}

fn send_after_preroll(
    pipeline: &gst::Pipeline,
    commands: &mpsc::Sender<AudioCommand>,
    command: AudioCommand,
) {
    let pipeline = pipeline.clone();
    let commands = commands.clone();
    std::thread::spawn(move || loop {
        let (result, current, pending) = pipeline.state(PREROLL_TIMEOUT);
        log::debug!("[audio] start: preroll {result:?} {current:?} {pending:?}");
        if result != Ok(gst::StateChangeSuccess::Async) {
            let _ = commands.send(command);
            return;
        }
    });
}

fn seek_accurately(pipeline: &gst::Pipeline, position_secs: f32) -> Result<(), String> {
    let pos = gst::ClockTime::from_nseconds((position_secs as f64 * 1_000_000_000.0) as u64);
    // ACCURATE, not KEY_UNIT: on DASH a key-unit seek snaps back to the
    // segment start (seconds early).
    pipeline
        .seek_simple(gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE, pos)
        .map_err(|e| format!("Seek failed: {e}"))
}

// ── Audio command protocol ─────────────────────────────────────────────

enum AudioCommand {
    PlayUrl {
        uri: String,
        /// Where the new pipeline should start. `Some` keeps it paused until
        /// the seek to that position has settled, so nothing before it is heard.
        start_secs: Option<f32>,
        video_sink: Option<Arc<dyn VideoSink>>,
        reply: Reply<Result<(), String>>,
    },
    Pause {
        reply: Reply<Result<(), String>>,
    },
    Resume {
        reply: Reply<Result<(), String>>,
    },
    Stop {
        reply: Reply<Result<(), String>>,
    },
    SetVolume {
        level: f32,
        reply: Reply<Result<(), String>>,
    },
    SetNormalizationGain {
        gain: f64,
        reply: Reply<Result<(), String>>,
    },
    Seek {
        position_secs: f32,
        reply: Reply<Result<(), String>>,
    },
    SeekToStart {
        generation: u64,
    },
    FinishStart {
        generation: u64,
    },
    GetPosition {
        reply: Reply<Result<f32, String>>,
    },
    IsFinished {
        reply: Reply<Result<bool, String>>,
    },
    SetExclusiveMode {
        enabled: bool,
        device: Option<String>,
        reply: Reply<Result<(), String>>,
    },
    SetBitPerfect {
        enabled: bool,
        reply: Reply<Result<(), String>>,
    },
    SetProxySettings {
        settings: sone_net::ProxySettings,
        reply: Reply<()>,
    },
    SetGapless {
        enabled: bool,
        reply: Reply<Result<(), String>>,
    },
    // 2b-A2: fields drive the preroll attach (uri, gating metadata, qid).
    SetNextTrack {
        uri: String,
        norm_gain: f64,
        track_id: u64,
        qid: String,
        replay_gain: f64,
        peak_amplitude: f64,
        is_dash: bool,
        reply: Reply<Result<(), String>>,
    },
    ClearNextTrack {
        reply: Reply<Result<(), String>>,
    },
    /// 2b-A3: emitted by concat's notify::active-pad handler once it has verified
    /// (by pad identity) that concat switched to the prerolled next branch.
    /// Fieldless (C6) — the handler reads everything from the `next_bin` slot.
    HandleGaplessAdvance,
    /// 2b-A3: forwarded by the Normal bus watcher when an Error originates inside
    /// the prerolled next bin. The worker detaches that bin (gated on
    /// !next_active) without disturbing the currently-playing track.
    HandleNextBinError,
    ListDevices {
        reply: Reply<Result<Vec<AudioDevice>, String>>,
    },
}

// ── AudioPlayer (public API unchanged) ─────────────────────────────────

#[derive(Clone)]
pub struct AudioPlayer {
    cmd_tx: mpsc::Sender<AudioCommand>,
    /// Latest exclusive ALSA device set via `SetExclusiveMode`. Mirrored from
    /// the audio thread so the pipeline probe can read it without messaging.
    exclusive_device: Arc<Mutex<Option<String>>>,
    dac_pre_roll_millis: Arc<AtomicU32>,
    decoded_caps_cell: Arc<Mutex<Option<crate::pipeline_probe::PadCaps>>>,
    output_caps_cell: Arc<Mutex<Option<crate::pipeline_probe::PadCaps>>>,
    local_media: LocalMedia,
}

impl AudioPlayer {
    pub fn new(
        event_sink: Arc<dyn EventSink>,
        signal_path: Arc<SignalPathTracker>,
        proxy_settings: sone_net::ProxySettings,
    ) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel::<AudioCommand>();
        // Clone a self-sender into the worker so the Normal bus thread can send
        // HandleGaplessAdvance back to this loop (Task 3). `cmd_tx` itself is
        // owned by AudioPlayer, not the worker closure.
        let cmd_tx_worker = cmd_tx.clone();
        let exclusive_device: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let exclusive_device_thread = exclusive_device.clone();
        let dac_pre_roll_millis = Arc::new(AtomicU32::new(0));
        #[cfg(target_os = "linux")]
        let dac_pre_roll_millis_thread = Arc::clone(&dac_pre_roll_millis);
        let decoded_caps_cell: Arc<Mutex<Option<crate::pipeline_probe::PadCaps>>> =
            Arc::new(Mutex::new(None));
        let output_caps_cell: Arc<Mutex<Option<crate::pipeline_probe::PadCaps>>> =
            Arc::new(Mutex::new(None));
        let decoded_cell_thread = Arc::clone(&decoded_caps_cell);
        let output_cell_thread = Arc::clone(&output_caps_cell);
        let local_media = LocalMedia::default();
        let shared_local_media = local_media.clone();

        std::thread::spawn(move || {
            // GST_PLUGIN_PATH is set in main(), before any thread exists.
            gst::init().expect("Failed to initialize GStreamer");

            // Captured once, before anything promotes it. Re-reading this at a
            // later call site would bake the promoted rank in as "original" and
            // the rank would never come back down.
            let original_curl_rank =
                gst::ElementFactory::find("curlhttpsrc").map(|factory| factory.rank());
            let probed = probe_host_caps();

            // Seed from the settings the constructor already received. Without
            // this, nothing pushes a route until the user next presses Save, and
            // a launch with a saved proxy would play every track direct. Moved in
            // by value: `audio_proxy` below is the one live copy the worker reads,
            // and `SetProxySettings` replaces it, so a second shared cell would
            // only be written and never read.
            let audio_proxy = Arc::new(Mutex::new(AudioProxy::new(proxy_settings, probed)));

            // Promotion follows whichever tier is routable; when both are, the
            // routes are identical, so either answers the credentials question.
            {
                let ap = audio_proxy
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let probe_route = ap
                    .route_for(sone_net::proxy::Capability::Lossy)
                    .or_else(|_| ap.route_for(sone_net::proxy::Capability::Dash))
                    .unwrap_or(sone_net::proxy::Route::NoProxy);
                promote_curl_source(&probe_route, original_curl_rank);
            }

            let mut backend: Option<PlaybackBackend> = None;
            // ALSA writer state — lives outside PlaybackBackend so it persists across track changes
            let mut writer_tx: Option<crossbeam_channel::Sender<WriterCommand>> = None;
            let mut writer_thread: Option<JoinHandle<()>> = None;
            let mut writer_stop: Option<Arc<AtomicBool>> = None;
            // Writers that missed their shutdown deadline, kept so the next
            // open of the device can wait for them to let go of it.
            let mut lingering_writers: Vec<JoinHandle<()>> = Vec::new();
            let mut writer_fmt: Option<PcmFormat> = None;
            let mut writer_supported_fmts: Option<Vec<&'static str>> = None;
            let mut writer_supported_rates: Option<Vec<u32>> = None;
            let mut writer_device: Option<String> = None;
            // Track the mode the live writer was spawned in. `bit_perfect` is
            // baked into the writer thread at spawn (it drives reopen format
            // negotiation), so a same-device exclusive↔bit-perfect toggle must
            // force a respawn rather than reuse a stale-mode writer.
            let mut writer_bit_perfect: Option<bool> = None;
            let frames_written = Arc::new(AtomicU64::new(0));
            let current_sample_rate = Arc::new(AtomicU32::new(48000));
            let writer_gen = Arc::new(AtomicU64::new(0));
            let paused = Arc::new(AtomicBool::new(false));
            let is_video_active = Arc::new(AtomicBool::new(false));
            let is_seek_pending = Arc::new(AtomicBool::new(false));
            let combined_vol = Arc::new(AtomicU32::new(1.0_f32.to_bits()));

            let eos = Arc::new(AtomicBool::new(false));
            let tearing_down = CurrentCloseFlag::default();
            let track_end = TrackEndClaim::default();
            let has_uri = AtomicBool::new(false);

            let mut exclusive = false;
            let mut bit_perfect = false;
            let mut device: Option<String> = None;

            let mut current_volume: f64 = 1.0;
            let mut current_norm_gain: f64 = 1.0;
            let mut track_generation: u64 = 0;
            let mut pending_start: Option<PendingStart> = None;
            let mut start_generation: u64 = 0;
            // 2b: under `concat` (adjust-base=true), `query_position(TIME)` re-bases
            // to ~0 at each track boundary — it is per-track, NOT cumulative. So the
            // 2a `position_offset_ns` capture/subtract mechanism is gone (C2).

            // Gapless state. `gapless_setting` defaults to true and is pushed
            // from saved settings at startup via `set_gapless` (the worker has
            // no access to AppState). `cmd_tx_worker` is the self-sender the
            // Normal bus thread clones for gapless advance handling (2b-A3).
            let mut gapless_setting: bool = true;
            let cmd_tx_worker = cmd_tx_worker;

            // 2b-A2: the prerolled next bin. Shared between this worker (dedup /
            // replace / gating), the attach executor (which fills it), and the
            // notify::active-pad handler (2b-A3 advance). Locking is brief and
            // never held across a blocking GStreamer call: the worker locks only
            // to read `track_id`/`qid` for dedup or to overwrite the slot on
            // dispatch; the executor locks only to store/clear after the
            // (off-thread) attach completes. No lock is held across `pipeline.add`
            // / `sync_state_with_parent` / `set_state(Null)` → no deadlock path.
            let next_bin: Arc<Mutex<Option<NextBinState>>> = Arc::new(Mutex::new(None));
            // Set true by 2b-A3's notify handler while concat is switching to the
            // next bin; gates detach/replace (C5) so we never tear down a bin
            // mid-advance. Read by 2b-A3.
            let next_active = Arc::new(AtomicBool::new(false));
            // 2b-A3: the (uridecodebin, branch_queue) of the CURRENTLY-PLAYING
            // track's branch (concat sink_0 at build time). On a gapless advance
            // this finished branch is detached and replaced by the promoted next
            // branch. None when no Normal pipeline is live (or DirectAlsa).
            let mut current_branch: Option<(gst::Element, gst::Element)> = None;
            // The URI of whatever is playing now. The worker otherwise retains
            // none: `uri` is local to the `PlayUrl` arm, and the only surviving
            // state is `has_uri`. Without it a route change mid-track has nothing
            // to re-issue, and this whole path is a no-op.
            let mut current_uri: Option<String> = None;
            let mut current_video_sink: Option<Arc<dyn VideoSink>> = None;
            // Bumped by every `SetProxySettings`. The executor snapshots it before
            // it starts prerolling and re-reads it under the `next_bin` mutex
            // before storing, so a branch built under the previous route is
            // discarded instead of being armed as the next playing track.
            let route_generation = Arc::new(AtomicU64::new(0));
            // The generation the live pipeline's hook was built under. Sampled
            // at each build in `PlayUrl`, carried in every `AttachJob::Attach`,
            // and compared there: `SetProxySettings` bumps the generation and
            // only then queues the rebuild on the self-sender, so a
            // `SetNextTrack` landing in that gap is served by the pipeline that
            // is about to be replaced.
            let mut pipeline_route_generation: u64 = 0;

            // Serialized attach/detach executor thread (C3). The worker dispatches
            // jobs here and returns immediately — it never blocks on pad-slot ops.
            let (attach_tx, attach_rx) = mpsc::channel::<AttachJob>();
            {
                let next_bin_exec = Arc::clone(&next_bin);
                let audio_proxy_exec = Arc::clone(&audio_proxy);
                let route_generation_exec = Arc::clone(&route_generation);
                let local_media_exec = local_media.clone();
                std::thread::spawn(move || {
                    run_attach_executor(
                        attach_rx,
                        next_bin_exec,
                        audio_proxy_exec,
                        route_generation_exec,
                        local_media_exec,
                    )
                });
            }

            // Follow-ups an arm issues to the worker itself. They run before
            // the next frontend command, which was sent after the one that
            // caused them.
            let mut follow_up_commands: VecDeque<AudioCommand> = VecDeque::new();
            while let Some(cmd) = follow_up_commands
                .pop_front()
                .or_else(|| cmd_rx.recv().ok())
            {
                match cmd {
                    AudioCommand::PlayUrl {
                        uri,
                        start_secs,
                        video_sink,
                        reply,
                    } => {
                        pending_start = None;
                        let start_state = match start_secs {
                            Some(_) => gst::State::Paused,
                            None => gst::State::Playing,
                        };
                        let result = (|| -> Result<(), String> {
                            // ── Teardown old backend (GStreamer pipeline only) ──
                            if let Some(old_backend) = backend.take() {
                                tearing_down.close();

                                match old_backend {
                                    PlaybackBackend::Normal {
                                        pipeline,
                                        user_volume_el,
                                        ..
                                    } => {
                                        if let Some(bus) = pipeline.bus() {
                                            bus.set_flushing(true);
                                        }
                                        let old_pipe = pipeline;
                                        std::thread::spawn(move || {
                                            // Fade out
                                            if let Some(ref vol) = user_volume_el {
                                                for i in (0..=10).rev() {
                                                    vol.set_property(
                                                        "volume",
                                                        slider_to_amplitude(current_volume)
                                                            * (i as f64 / 10.0),
                                                    );
                                                    std::thread::sleep(
                                                        std::time::Duration::from_millis(10),
                                                    );
                                                }
                                            }
                                            old_pipe.set_state(gst::State::Null).ok();
                                        });
                                    }
                                    PlaybackBackend::DirectAlsa {
                                        pipeline,
                                        sink_closing,
                                        ..
                                    } => {
                                        // Unblock writer if paused, then bump generation —
                                        // writer instantly discards stale Data, channel
                                        // drains fast, pipeline can reach Null without blocking.
                                        paused.store(false, Ordering::Release);
                                        track_generation += 1;
                                        writer_gen.store(track_generation, Ordering::Release);
                                        if let Some(ref tx) = writer_tx {
                                            let _ = tx.send_timeout(
                                                WriterCommand::Flush,
                                                std::time::Duration::from_millis(200),
                                            );
                                        }
                                        if let Some(bus) = pipeline.bus() {
                                            bus.set_flushing(true);
                                        }
                                        sink_closing.store(true, Ordering::Release);
                                        pipeline.set_state(gst::State::Null).ok();
                                        let _ = pipeline.state(gst::ClockTime::from_mseconds(500));
                                        drop(pipeline);
                                    }
                                }

                                log::debug!("[audio] teardown: complete");
                            }
                            // 2b-A3 (detach matrix): the whole old pipeline is being
                            // torn down (its elements die with it), so we don't dispatch
                            // an executor detach — just null the gapless slots. The
                            // executor detach would be moot (and could race the new
                            // pipeline). Clearing `next_active` releases any in-flight
                            // advance gate, which is correct on a hard re-play.
                            if let Ok(mut g) = next_bin.lock() {
                                *g = None;
                            }
                            next_active.store(false, Ordering::Release);
                            current_branch = None;

                            tearing_down.begin_next_pipeline();
                            is_video_active.store(video_sink.is_some(), Ordering::Release);
                            eos.store(false, Ordering::SeqCst);
                            has_uri.store(true, Ordering::SeqCst);
                            frames_written.store(0, Ordering::Relaxed);

                            *decoded_cell_thread.lock().unwrap() = None;
                            *output_cell_thread.lock().unwrap() = None;
                            signal_path.reset_for_track();
                            if exclusive || bit_perfect {
                                signal_path.set_backend("DirectAlsa", device.clone());
                            } else {
                                signal_path.set_backend("Normal", None);
                            }
                            signal_path.set_audio_modes(exclusive, bit_perfect);

                            // One decision for both arms below. Each used to
                            // sniff the URI for itself, and neither could see
                            // the other's answer.
                            let is_dash = uri.starts_with("data:application/dash");
                            let route = {
                                let ap = audio_proxy.lock().unwrap_or_else(|p| p.into_inner());
                                ap.pipeline_route(&uri, is_dash)
                            };
                            let route = match route {
                                Ok(r) => r,
                                Err(blocked) => {
                                    // Refuse rather than play direct. This is the
                                    // containment boundary: the gapless advance
                                    // path reaches no UI command, so a
                                    // command-layer check cannot cover it.
                                    log::warn!("[proxy] refusing playback: {}", blocked.cause);
                                    return Err(format!("proxy blocked: {}", blocked.cause));
                                }
                            };
                            if !is_local_uri(&uri)
                                && matches!(route, sone_net::proxy::Route::Via { .. })
                                && !http_source_is_configurable()
                            {
                                return Err("proxy blocked: this system's https source \
                                            cannot be pointed at a proxy"
                                    .to_string());
                            }
                            if video_sink.is_some()
                                && matches!(route, sone_net::proxy::Route::Via { .. })
                            {
                                return Err("proxy blocked: the video demuxer fetches its \
                                            segments past the proxy"
                                    .to_string());
                            }
                            // Stamp the pipeline both arms below are about to
                            // build with the generation this route came from.
                            pipeline_route_generation = route_generation.load(Ordering::Acquire);

                            if exclusive || bit_perfect {
                                // ── DirectAlsa path ──
                                #[cfg(not(target_os = "linux"))]
                                return Err("Exclusive/bit-perfect mode requires Linux".into());

                                #[cfg(target_os = "linux")]
                                {
                                    let dev = device.as_deref().ok_or_else(|| {
                                        "No audio device selected for exclusive mode".to_string()
                                    })?;

                                    let default_fmt = PcmFormat {
                                        sample_rate: 48000,
                                        channels: 2,
                                        gst_format: "S32LE".to_string(),
                                        bytes_per_sample: 4,
                                    };

                                    // Bump generation again: the old appsink may have
                                    // pushed chunks (stamped gen N+1) from its internal
                                    // queue between the Flush and set_state(Null).
                                    // Gen N+2 causes the writer to discard them instantly
                                    // instead of writing each to ALSA at audio rate (~85ms).
                                    track_generation += 1;
                                    writer_gen.store(track_generation, Ordering::Release);

                                    // Reuse writer if alive, otherwise spawn new one
                                    let writer_alive = writer_thread
                                        .as_ref()
                                        .map(|h| !h.is_finished())
                                        .unwrap_or(false);

                                    let device_changed = writer_device.as_deref() != Some(dev);
                                    let mode_changed = writer_bit_perfect != Some(bit_perfect);

                                    if !writer_alive
                                        || writer_tx.is_none()
                                        || device_changed
                                        || mode_changed
                                    {
                                        lingering_writers.extend(shutdown_writer(
                                            writer_tx.take(),
                                            writer_thread.take(),
                                            writer_stop.take(),
                                            &paused,
                                            WRITER_SHUTDOWN_TIMEOUT,
                                        ));
                                        reap_lingering_writers(
                                            &mut lingering_writers,
                                            WRITER_REAP_TIMEOUT,
                                        );
                                        let stop = Arc::new(AtomicBool::new(false));
                                        let (
                                            tx,
                                            handle,
                                            negotiated_fmt,
                                            supported_gst_fmts,
                                            supported_rates,
                                        ) = spawn_alsa_writer(
                                            dev,
                                            DeviceReservation::acquire(dev),
                                            SyncStatusControl::open(dev).map(|control| {
                                                Box::new(control) as Box<dyn ClockLockProbe>
                                            }),
                                            Arc::clone(&dac_pre_roll_millis_thread),
                                            &default_fmt,
                                            event_sink.clone(),
                                            tearing_down.clone(),
                                            track_end.clone(),
                                            Arc::clone(&frames_written),
                                            Arc::clone(&current_sample_rate),
                                            Arc::clone(&writer_gen),
                                            Arc::clone(&paused),
                                            Arc::clone(&is_video_active),
                                            Arc::clone(&is_seek_pending),
                                            Arc::clone(&stop),
                                            bit_perfect,
                                            Arc::clone(&combined_vol),
                                            Arc::clone(&signal_path),
                                            Arc::clone(&decoded_cell_thread),
                                            Arc::clone(&output_cell_thread),
                                        )?;
                                        writer_tx = Some(tx);
                                        writer_thread = Some(handle);
                                        writer_stop = Some(stop);
                                        writer_fmt = Some(negotiated_fmt);
                                        writer_supported_fmts = Some(supported_gst_fmts);
                                        writer_supported_rates = Some(supported_rates);
                                        writer_device = Some(dev.to_string());
                                        writer_bit_perfect = Some(bit_perfect);
                                    }

                                    let wtx = writer_tx.as_ref().unwrap().clone();

                                    // Build appsink pipeline
                                    let fmt_for_pipeline =
                                        writer_fmt.as_ref().unwrap_or(&default_fmt);
                                    let supported_fmts_for_pipeline =
                                        writer_supported_fmts.as_deref().unwrap_or(&["S32LE"]);
                                    let supported_rates_for_pipeline = writer_supported_rates
                                        .as_deref()
                                        .unwrap_or(&[44100, 48000]);
                                    let sink_closing = Arc::new(AtomicBool::new(false));
                                    let stream_tracker = Arc::new(StreamTracker::default());
                                    let (pipe, u_vol, n_vol) =
                                        build_appsink_pipeline(AppsinkPipelineConfig {
                                            uri: &uri,
                                            local_media: &local_media,
                                            is_dash,
                                            route,
                                            exclusive,
                                            bit_perfect,
                                            writer_tx: wtx.clone(),
                                            writer_gen: Arc::clone(&writer_gen),
                                            sink_closing: Arc::clone(&sink_closing),
                                            stream_tracker: Arc::clone(&stream_tracker),
                                            negotiated_fmt: fmt_for_pipeline,
                                            supported_gst_formats: supported_fmts_for_pipeline,
                                            supported_rates: supported_rates_for_pipeline,
                                            decoded_cell: Arc::clone(&decoded_cell_thread),
                                            output_cell: Arc::clone(&output_cell_thread),
                                            video_sink: video_sink.clone(),
                                        })?;

                                    // Start pipeline directly — errors come via bus watcher
                                    pipe.set_state(start_state)
                                        .map_err(|e| format!("Failed to start playback: {e}"))?;

                                    // Bus watcher: decode errors + EOS → forward to writer
                                    let eos_flag = Arc::clone(&eos);
                                    let event_sink = event_sink.clone();
                                    let writer_tx_bus = wtx;
                                    let bus_gen = Arc::clone(&writer_gen);
                                    let bus_tracker = Arc::clone(&stream_tracker);
                                    let bus_pipeline = pipe.downgrade();
                                    let can_end_early =
                                        stream_end::can_end_early(&uri, video_sink.as_ref());
                                    let tearing_down_bus = tearing_down.flag();
                                    let track_end_bus = track_end.clone();
                                    if let Some(bus) = pipe.bus() {
                                        std::thread::spawn(move || {
                                            for msg in bus.iter_timed(gst::ClockTime::NONE) {
                                                match msg.view() {
                                                    gst::MessageView::Eos(..) => {
                                                        eos_flag.store(true, Ordering::SeqCst);
                                                        let end = bus_tracker.take_end();
                                                        let duration = bus_pipeline
                                                            .upgrade()
                                                            .filter(|_| can_end_early)
                                                            .and_then(|pipeline| {
                                                                pipeline.query_duration()
                                                            });
                                                        let ending =
                                                            stream_end::describe_early_end(
                                                                end.position,
                                                                duration,
                                                            )
                                                            .map_or(
                                                                TrackEnding::Finished,
                                                                TrackEnding::EndedEarly,
                                                            );
                                                        writer_tx_bus
                                                            .send(WriterCommand::EndOfTrack {
                                                                ending,
                                                                generation: end.generation,
                                                                close_flag: tearing_down_bus
                                                                    .clone(),
                                                            })
                                                            .ok();
                                                    }
                                                    gst::MessageView::Error(err) => {
                                                        let err_msg = err.error().to_string();
                                                        let debug_str = err
                                                            .debug()
                                                            .map(|s| s.to_string())
                                                            .unwrap_or_default();
                                                        log::error!(
                                                            "GStreamer error: {} (debug: {})",
                                                            err_msg,
                                                            debug_str
                                                        );
                                                        eos_flag.store(true, Ordering::SeqCst);
                                                        if !tearing_down_bus.is_closed()
                                                            && track_end_bus.try_claim(
                                                                bus_gen.load(Ordering::Acquire),
                                                            )
                                                        {
                                                            report_error(
                                                                &event_sink,
                                                                PLAYBACK_ERROR,
                                                                &err_msg,
                                                                find_cause(err.src(), &debug_str),
                                                            );
                                                        }
                                                        writer_tx_bus
                                                            .send(WriterCommand::EndOfTrack {
                                                                ending: TrackEnding::Failed,
                                                                generation: bus_gen
                                                                    .load(Ordering::Acquire),
                                                                close_flag: tearing_down_bus
                                                                    .clone(),
                                                            })
                                                            .ok();
                                                        break;
                                                    }
                                                    gst::MessageView::Buffering(b) => {
                                                        log::debug!(
                                                            "[audio] direct-alsa: buffering {}%",
                                                            b.percent()
                                                        );
                                                    }
                                                    _ => {}
                                                }
                                            }
                                        });
                                    }

                                    backend = Some(PlaybackBackend::DirectAlsa {
                                        pipeline: pipe,
                                        user_volume_el: u_vol,
                                        norm_volume_el: n_vol,
                                        sink_closing,
                                        stream_tracker,
                                    });
                                }
                            } else {
                                // ── Normal path (unchanged) ──
                                // Shut down any lingering ALSA writer from a mode switch
                                lingering_writers.extend(shutdown_writer(
                                    writer_tx.take(),
                                    writer_thread.take(),
                                    writer_stop.take(),
                                    &paused,
                                    WRITER_SHUTDOWN_TIMEOUT,
                                ));
                                // The sound server can't take a DAC an old writer still holds.
                                reap_lingering_writers(&mut lingering_writers, WRITER_REAP_TIMEOUT);

                                let pipe = gst::Pipeline::new();
                                watch_pipeline_sources(&pipe, route);
                                // 2b: music takes a legacy `uridecodebin` per branch. `concat`
                                // does the gapless switching, so music needs no uridecodebin3 /
                                // about-to-finish. Legacy uridecodebin handles Tidal
                                // `data:application/dash+xml` URIs and works on GStreamer
                                // < 1.24.
                                let uridecodebin = match video_sink {
                                    Some(_) => make_video_decodebin(&uri)?,
                                    None => make_stream_decodebin(&uri, &local_media)?,
                                };
                                // Per-branch upstream queue (C1): decouples the decoder from
                                // concat's gate so the next branch can pre-buffer ahead while
                                // the current track plays. With one branch it's a passthrough.
                                let branch_queue = make_branch_queue()?;
                                let branch_duration =
                                    stream_end::can_end_early(&uri, video_sink.as_ref())
                                        .then(|| stream_end::hold_back_early_end(&branch_queue));
                                // `concat` at the head of the chain. With a single sink pad it
                                // is a passthrough (identical signal path to the old direct
                                // chain); the gapless second branch attaches in 2b-A2.
                                let concat = gst::ElementFactory::make("concat")
                                    .name("gapless-concat")
                                    .build()
                                    .map_err(|e| format!("Failed to create concat: {e}"))?;
                                let audioconvert = gst::ElementFactory::make("audioconvert")
                                    .build()
                                    .map_err(|e| format!("Failed to create audioconvert: {e}"))?;
                                let audioresample = gst::ElementFactory::make("audioresample")
                                    .build()
                                    .map_err(|e| format!("Failed to create audioresample: {e}"))?;
                                let norm_vol = gst::ElementFactory::make("volume")
                                    .property("volume", current_norm_gain)
                                    .build()
                                    .map_err(|e| format!("Failed to create norm volume: {e}"))?;
                                let user_vol = gst::ElementFactory::make("volume")
                                    .property("volume", slider_to_amplitude(current_volume))
                                    .build()
                                    .map_err(|e| format!("Failed to create user volume: {e}"))?;
                                let sink = gst::ElementFactory::make("autoaudiosink")
                                    .build()
                                    .map_err(|e| format!("Failed to create autoaudiosink: {e}"))?;

                                pipe.add_many([
                                    &uridecodebin,
                                    &branch_queue,
                                    &concat,
                                    &audioconvert,
                                    &audioresample,
                                    &norm_vol,
                                    &user_vol,
                                    &sink,
                                ])
                                .map_err(|e| format!("Failed to add elements: {e}"))?;
                                // Static chain: concat → audioconvert → … → sink.
                                // (uridecodebin → branch_queue is dynamic via pad_added;
                                // branch_queue.src → concat sink_0 is linked below.)
                                gst::Element::link_many([
                                    &concat,
                                    &audioconvert,
                                    &audioresample,
                                    &norm_vol,
                                    &user_vol,
                                    &sink,
                                ])
                                .map_err(|e| format!("Failed to link chain: {e}"))?;

                                // N2: connect notify::active-pad BEFORE requesting sink_0.
                                // gstconcat fires `notify` synchronously inside
                                // request_pad_simple when current_sinkpad is NULL; the
                                // first-fire-suppressing counter absorbs that.
                                //
                                // 2b-A3 (C4): on every subsequent fire we gate on
                                // active-pad IDENTITY, not a bare counter. We read
                                // `concat.active-pad` and only treat it as a gapless
                                // advance when its peer's parent is the currently-prerolled
                                // next bin's `branch_queue`. A transition to `None` (final
                                // EOS) or to a stale/unknown pad is ignored. This makes the
                                // handler robust across attach/detach churn.
                                let notify_count = Arc::new(AtomicU32::new(0));
                                let next_bin_notify = Arc::clone(&next_bin);
                                let next_active_notify = Arc::clone(&next_active);
                                let cmd_tx_notify = cmd_tx_worker.clone();
                                concat.connect_notify(Some("active-pad"), move |concat, _pspec| {
                                    let prev = notify_count.fetch_add(1, Ordering::AcqRel);
                                    if prev == 0 {
                                        // Initial sink_0 activation from request_pad_simple.
                                        log::debug!("[gapless-diag] notify active-pad fire #1 (initial sink_0), suppressed");
                                        return;
                                    }
                                    // Read the new active pad. None → final EOS transition; ignore.
                                    let Some(active_pad) = concat.property::<Option<gst::Pad>>("active-pad")
                                    else {
                                        // Dump concat's sink-pad situation so we can tell WHY it
                                        // went terminal: did sink_1 exist at all (timing), and was
                                        // it linked / already-EOS?
                                        let pads: Vec<String> = concat
                                            .sink_pads()
                                            .into_iter()
                                            .map(|p| {
                                                let linked = p.peer().is_some();
                                                format!("{}(linked={linked})", p.name())
                                            })
                                            .collect();
                                        log::debug!(
                                            "[gapless-diag] notify active-pad fire #{} → None (terminal). concat sink pads: [{}]",
                                            prev + 1,
                                            pads.join(", ")
                                        );
                                        return;
                                    };
                                    log::debug!("[gapless-diag] notify active-pad fire #{} → pad {}", prev + 1, active_pad.name());
                                    // Identity: the active pad's peer (a queue src) must belong
                                    // to the prerolled next bin's branch_queue. This is the only
                                    // transition we treat as a gapless advance.
                                    let peer_parent =
                                        active_pad.peer().and_then(|p| p.parent_element());
                                    let is_next = {
                                        match next_bin_notify.lock() {
                                            Ok(guard) => guard.as_ref().is_some_and(|nb| {
                                                peer_parent
                                                    .as_ref()
                                                    .is_some_and(|parent| parent == &nb.branch_queue)
                                            }),
                                            Err(_) => false,
                                        }
                                    };
                                    if !is_next {
                                        // Stale pad / not our next bin → not an advance.
                                        log::debug!("[gapless-diag] notify active-pad: peer_parent does NOT match next_bin.branch_queue (next_bin present={}); not an advance", next_bin_notify.lock().map(|g| g.is_some()).unwrap_or(false));
                                        return;
                                    }
                                    log::debug!("[gapless-diag] notify active-pad: MATCH next bin → dispatching HandleGaplessAdvance");
                                    // Mark the advance in-flight (gates detach/replace, C5)
                                    // and hand off to the worker. Keep this minimal — we're
                                    // on the streaming thread.
                                    next_active_notify.store(true, Ordering::Release);
                                    let _ = cmd_tx_notify.send(AudioCommand::HandleGaplessAdvance);
                                });

                                // Request concat sink_0 and link the branch queue into it.
                                let concat_sink_0 = concat
                                    .request_pad_simple("sink_%u")
                                    .ok_or_else(|| "concat refused initial sink pad".to_string())?;
                                let queue_src = branch_queue
                                    .static_pad("src")
                                    .ok_or_else(|| "branch queue has no src pad".to_string())?;
                                queue_src
                                    .link(&concat_sink_0)
                                    .map_err(|e| format!("Failed to link queue→concat: {e}"))?;

                                // Pad probe on audioconvert.sink — captures the codec's raw output
                                // (pre-conversion). audioconvert.src would show the post-promotion
                                // format when the downstream capsfilter is locked, which is misleading.
                                if let Some(sink_pad) = audioconvert.static_pad("sink") {
                                    let cell = Arc::clone(&decoded_cell_thread);
                                    sink_pad.add_probe(
                                        gst::PadProbeType::EVENT_DOWNSTREAM,
                                        move |_pad, info| {
                                            if let Some(gst::PadProbeData::Event(ref event)) =
                                                info.data
                                            {
                                                if let gst::EventView::Caps(caps_event) =
                                                    event.view()
                                                {
                                                    let caps = caps_event.caps();
                                                    if let Some(fmt) = parse_pcm_format(caps) {
                                                        if let Ok(mut guard) = cell.lock() {
                                                            *guard = Some(
                                                                crate::pipeline_probe::PadCaps {
                                                                    format: fmt.gst_format.clone(),
                                                                    rate: fmt.sample_rate,
                                                                    channels: fmt.channels,
                                                                },
                                                            );
                                                        }
                                                    }
                                                }
                                            }
                                            gst::PadProbeReturn::Ok
                                        },
                                    );
                                }

                                // autoaudiosink is a bin — its real child sink
                                // (pulsesink/pipewiresink/alsasink) is added asynchronously.
                                // Hook child-added to attach a CAPS probe on the real sink's pad.
                                // Race trade-off: if the child is added BEFORE this signal handler
                                // is connected, the initial CAPS event is missed and output_cell
                                // stays None until the next caps event (e.g., format renegotiation)
                                // or until the 2s heartbeat triggers a refresh; the diagram
                                // gracefully shows "—" until then. In practice the connect happens
                                // before the pipeline transitions to PAUSED, so the race is rare.
                                if let Ok(sink_bin) = sink.clone().dynamic_cast::<gst::Bin>() {
                                    let output_cell = Arc::clone(&output_cell_thread);
                                    sink_bin.connect_element_added(move |_bin, element| {
                                        let cell = Arc::clone(&output_cell);
                                        if let Some(sink_pad) = element.static_pad("sink") {
                                            sink_pad.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, move |_pad, info| {
                                                if let Some(gst::PadProbeData::Event(ref event)) = info.data {
                                                    if let gst::EventView::Caps(caps_event) = event.view() {
                                                        let caps = caps_event.caps();
                                                        if let Some(fmt) = parse_pcm_format(caps) {
                                                            if let Ok(mut guard) = cell.lock() {
                                                                *guard = Some(crate::pipeline_probe::PadCaps {
                                                                    format: fmt.gst_format.clone(),
                                                                    rate: fmt.sample_rate,
                                                                    channels: fmt.channels,
                                                                });
                                                            }
                                                        }
                                                    }
                                                }
                                                gst::PadProbeReturn::Ok
                                            });
                                        }
                                    });
                                }

                                // uridecodebin(A) → branch_queue (dynamic). The branch
                                // queue's src is already linked to concat sink_0.
                                let branch_queue_weak = branch_queue.downgrade();
                                let pipeline_weak = pipe.downgrade();
                                let pad_video_sink = video_sink.clone();
                                uridecodebin.connect_pad_added(move |_src, src_pad| {
                                    if is_video_pad(src_pad) {
                                        link_video_pad(
                                            pad_video_sink.as_ref(),
                                            &pipeline_weak,
                                            src_pad,
                                        );
                                        return;
                                    }
                                    let Some(branch_queue) = branch_queue_weak.upgrade() else {
                                        return;
                                    };
                                    let Some(sink_pad) = branch_queue.static_pad("sink") else {
                                        return;
                                    };
                                    if sink_pad.is_linked() {
                                        return;
                                    }
                                    if pad_stream_type(src_pad)
                                        .is_some_and(|kind| !kind.contains(gst::StreamType::AUDIO))
                                    {
                                        return;
                                    }
                                    if let Err(e) = src_pad.link(&sink_pad) {
                                        log::error!("Failed to link uridecodebin pad: {e:?}");
                                    }
                                });

                                pipe.set_state(start_state)
                                    .map_err(|e| format!("Failed to start playback: {e}"))?;

                                // Bus watcher (normal mode). 2b: the StreamStart arm
                                // (2a gapless trigger) is gone; advance is driven by
                                // concat's notify::active-pad (2b-A3). The bus keeps
                                // Eos / Error / Buffering.
                                let eos_flag = Arc::clone(&eos);
                                let tearing_down_flag = tearing_down.flag();
                                let event_sink = event_sink.clone();
                                // 2b-A3: next-bin error isolation. The bus thread reads
                                // the shared next_bin to decide whether an Error message
                                // originated inside the prerolled next branch (parent
                                // walk). If so it forwards HandleNextBinError to the
                                // worker (which detaches it) and keeps the current track
                                // playing — NO audio-error, no teardown.
                                let next_bin_bus = Arc::clone(&next_bin);
                                let cmd_tx_bus = cmd_tx_worker.clone();
                                if let Some(bus) = pipe.bus() {
                                    std::thread::spawn(move || {
                                        for msg in bus.iter_timed(gst::ClockTime::NONE) {
                                            match msg.view() {
                                                gst::MessageView::Eos(..) => {
                                                    log::debug!("[gapless-diag] bus EOS (terminal) → emitting track-finished (concat did NOT switch to a next branch)");
                                                    eos_flag.store(true, Ordering::SeqCst);
                                                    if !tearing_down_flag.is_closed() {
                                                        event_sink.emit("track-finished", ()).ok();
                                                    }
                                                    break;
                                                }
                                                gst::MessageView::Error(err) => {
                                                    let err_msg = err.error().to_string();
                                                    let debug_str = err
                                                        .debug()
                                                        .map(|s| s.to_string())
                                                        .unwrap_or_default();
                                                    log::error!(
                                                        "GStreamer error: {} (debug: {})",
                                                        err_msg,
                                                        debug_str
                                                    );

                                                    // Did this error originate inside the
                                                    // prerolled next bin? Walk the src's
                                                    // parent chain and compare against the
                                                    // next bin's element.
                                                    let is_next_bin_error = {
                                                        let next_el = next_bin_bus
                                                            .lock()
                                                            .ok()
                                                            .and_then(|g| {
                                                                g.as_ref().map(|nb| nb.bin.clone())
                                                            });
                                                        match (err.src(), next_el) {
                                                            (Some(src), Some(next_el)) => {
                                                                let mut cur: Option<gst::Object> =
                                                                    Some(src.clone());
                                                                let mut found = false;
                                                                while let Some(obj) = cur.take() {
                                                                    if let Ok(el) = obj
                                                                        .clone()
                                                                        .downcast::<gst::Element>(
                                                                    ) {
                                                                        if el == next_el {
                                                                            found = true;
                                                                            break;
                                                                        }
                                                                        cur = el.parent();
                                                                    } else {
                                                                        cur = obj.parent();
                                                                    }
                                                                }
                                                                found
                                                            }
                                                            _ => false,
                                                        }
                                                    };

                                                    if is_next_bin_error {
                                                        // Isolate: detach the bad next bin,
                                                        // keep the current track playing. The
                                                        // natural EOS will fall back to
                                                        // track-finished → playNext fresh.
                                                        log::warn!(
                                                            "[audio] gapless: next-bin bus error, isolating: {err_msg}"
                                                        );
                                                        let _ = cmd_tx_bus
                                                            .send(AudioCommand::HandleNextBinError);
                                                        // Do NOT set eos / emit audio-error /
                                                        // break — current track is unaffected.
                                                        continue;
                                                    }

                                                    eos_flag.store(true, Ordering::SeqCst);
                                                    if !tearing_down_flag.is_closed() {
                                                        let is_busy = err_msg.contains("busy")
                                                            || debug_str.contains("busy")
                                                            || err_msg.contains("EBUSY")
                                                            || debug_str.contains("EBUSY");
                                                        let kind = if is_busy {
                                                            "device_busy"
                                                        } else {
                                                            PLAYBACK_ERROR
                                                        };
                                                        report_error(
                                                            &event_sink,
                                                            kind,
                                                            &err_msg,
                                                            find_cause(err.src(), &debug_str),
                                                        );
                                                    }
                                                    break;
                                                }
                                                gst::MessageView::AsyncDone(..) => {
                                                    if let Some(branch_duration) = &branch_duration
                                                    {
                                                        branch_duration.refresh();
                                                    }
                                                }
                                                gst::MessageView::Application(message) => {
                                                    let Some(description) =
                                                        stream_end::read_early_end(message)
                                                    else {
                                                        continue;
                                                    };
                                                    eos_flag.store(true, Ordering::SeqCst);
                                                    if !tearing_down_flag.is_closed() {
                                                        stream_end::report_early_end(
                                                            &event_sink,
                                                            &description,
                                                        );
                                                    }
                                                    break;
                                                }
                                                gst::MessageView::Buffering(b) => {
                                                    log::debug!(
                                                        "[audio] normal: buffering {}%",
                                                        b.percent()
                                                    );
                                                }
                                                _ => {}
                                            }
                                        }
                                    });
                                }

                                backend = Some(PlaybackBackend::Normal {
                                    pipeline: pipe,
                                    concat,
                                    user_volume_el: Some(user_vol),
                                    norm_volume_el: Some(norm_vol),
                                });

                                // 2b-A3: this is the sink_0 branch — the currently
                                // playing track. On a gapless advance it gets detached
                                // and replaced by the promoted next branch.
                                current_branch = Some((uridecodebin, branch_queue));
                            }

                            // A seek sent before the pipeline has prerolled is
                            // silently dropped, so the start position waits for
                            // the preroll. The wait runs off the worker, the sole
                            // receiver of its own command channel.
                            if let Some(position_secs) = start_secs {
                                start_generation += 1;
                                pending_start = Some(PendingStart {
                                    generation: start_generation,
                                    position_secs,
                                    is_playing: true,
                                    has_prerolled: false,
                                });
                                if let Some(backend) = backend.as_ref() {
                                    send_after_preroll(
                                        backend.pipeline(),
                                        &cmd_tx_worker,
                                        AudioCommand::SeekToStart {
                                            generation: start_generation,
                                        },
                                    );
                                }
                            }
                            Ok(())
                        })();
                        // Retained only on success: a failed build leaves no
                        // pipeline, and re-issuing a URI that never played would
                        // resume something that was never torn down.
                        if result.is_ok() {
                            current_uri = Some(uri);
                            current_video_sink = video_sink;
                        }
                        reply.send(result).ok();
                    }

                    AudioCommand::Pause { reply } => {
                        if let Some(start) = pending_start.as_mut() {
                            start.is_playing = false;
                            reply.send(Ok(())).ok();
                            continue;
                        }
                        let result = match backend.as_ref() {
                            Some(PlaybackBackend::Normal { pipeline, .. }) => pipeline
                                .set_state(gst::State::Paused)
                                .map(|_| ())
                                .map_err(|e| format!("Failed to pause: {e}")),
                            Some(PlaybackBackend::DirectAlsa { pipeline, .. }) => {
                                // The writer must keep draining until the pipeline
                                // is paused: the appsink callback blocks in `send`
                                // while holding the sink's preroll lock, which the
                                // PLAYING→PAUSED transition needs. Freezing the
                                // writer first deadlocks this thread (#233).
                                let (_, cur, pending) = pipeline.state(gst::ClockTime::ZERO);
                                let target = if pending == gst::State::VoidPending {
                                    cur
                                } else {
                                    pending
                                };
                                if target != gst::State::Paused {
                                    paused.store(false, Ordering::Release);
                                }
                                let result = pipeline
                                    .set_state(gst::State::Paused)
                                    .map(|_| ())
                                    .map_err(|e| format!("Failed to pause decode: {e}"));
                                if result.is_ok() {
                                    paused.store(true, Ordering::Release);
                                }
                                result
                            }
                            None => Err("No active pipeline".into()),
                        };
                        reply.send(result).ok();
                    }

                    AudioCommand::Resume { reply } => {
                        if let Some(start) = pending_start.as_mut() {
                            start.is_playing = true;
                            reply.send(Ok(())).ok();
                            continue;
                        }
                        let result = match backend.as_ref() {
                            Some(PlaybackBackend::Normal { pipeline, .. }) => pipeline
                                .set_state(gst::State::Playing)
                                .map(|_| ())
                                .map_err(|e| format!("Failed to resume: {e}")),
                            Some(PlaybackBackend::DirectAlsa { pipeline, .. }) => {
                                paused.store(false, Ordering::Release);
                                pipeline
                                    .set_state(gst::State::Playing)
                                    .map(|_| ())
                                    .map_err(|e| format!("Failed to resume decode: {e}"))
                            }
                            None => Err("No active pipeline".into()),
                        };
                        reply.send(result).ok();
                    }

                    AudioCommand::Stop { reply } => {
                        pending_start = None;
                        is_video_active.store(false, Ordering::Release);
                        tearing_down.close();
                        // 2b-A3 (detach matrix): Stop tears down the whole pipeline,
                        // so the next-bin + current-branch elements die with it. Just
                        // null the gapless slots (no executor detach — moot, and it
                        // would race the impending set_state(Null)).
                        if let Ok(mut g) = next_bin.lock() {
                            *g = None;
                        }
                        next_active.store(false, Ordering::Release);
                        current_branch = None;
                        // Cleared with `has_uri` below: nothing is playing, so a
                        // later route change has nothing to resume.
                        current_uri = None;
                        current_video_sink = None;
                        let result = match backend.take() {
                            Some(PlaybackBackend::Normal { pipeline, .. }) => {
                                if let Some(bus) = pipeline.bus() {
                                    bus.set_flushing(true);
                                }
                                eos.store(false, Ordering::SeqCst);
                                has_uri.store(false, Ordering::SeqCst);
                                std::thread::spawn(move || {
                                    pipeline.set_state(gst::State::Null).ok();
                                });
                                *decoded_cell_thread.lock().unwrap() = None;
                                *output_cell_thread.lock().unwrap() = None;
                                Ok(())
                            }
                            Some(PlaybackBackend::DirectAlsa {
                                pipeline,
                                sink_closing,
                                ..
                            }) => {
                                // Bump generation so writer discards stale data,
                                // then unblock and shut down
                                paused.store(false, Ordering::Release);
                                track_generation += 1;
                                writer_gen.store(track_generation, Ordering::Release);
                                if let Some(bus) = pipeline.bus() {
                                    bus.set_flushing(true);
                                }
                                // Lets a blocked appsink callback give up, so the
                                // pipeline reaches Null even while the writer is
                                // not reading.
                                sink_closing.store(true, Ordering::Release);
                                pipeline.set_state(gst::State::Null).ok();
                                let _ = pipeline.state(gst::ClockTime::from_mseconds(500));
                                drop(pipeline);
                                lingering_writers.extend(shutdown_writer(
                                    writer_tx.take(),
                                    writer_thread.take(),
                                    writer_stop.take(),
                                    &paused,
                                    WRITER_SHUTDOWN_TIMEOUT,
                                ));
                                eos.store(false, Ordering::SeqCst);
                                has_uri.store(false, Ordering::SeqCst);
                                *decoded_cell_thread.lock().unwrap() = None;
                                *output_cell_thread.lock().unwrap() = None;
                                Ok(())
                            }
                            None => {
                                // Clean up orphaned writer (e.g. pipeline build failed after spawn)
                                lingering_writers.extend(shutdown_writer(
                                    writer_tx.take(),
                                    writer_thread.take(),
                                    writer_stop.take(),
                                    &paused,
                                    WRITER_SHUTDOWN_TIMEOUT,
                                ));
                                Ok(())
                            }
                        };
                        reply.send(result).ok();
                    }

                    AudioCommand::SetVolume { level, reply } => {
                        current_volume = level as f64;
                        let amplitude = slider_to_amplitude(current_volume);
                        if let Some(vol) = backend.as_ref().and_then(|b| b.user_volume_el()) {
                            vol.set_property("volume", amplitude);
                        }
                        combined_vol.store(
                            ((amplitude * current_norm_gain) as f32).to_bits(),
                            Ordering::Relaxed,
                        );
                        signal_path.set_user_volume(amplitude as f32);
                        reply.send(Ok(())).ok();
                    }

                    AudioCommand::SetNormalizationGain { gain, reply } => {
                        apply_normalization_gain(
                            gain,
                            &mut current_norm_gain,
                            backend.as_ref().and_then(|b| b.norm_volume_el()),
                            &combined_vol,
                            current_volume,
                            &signal_path,
                        );
                        reply.send(Ok(())).ok();
                    }

                    AudioCommand::Seek {
                        position_secs,
                        reply,
                    } => {
                        // 2b-A3 (detach matrix): a flush seek must NOT detach the
                        // prerolled next branch. Empirically verified on GStreamer
                        // 1.24.2 (python-gi, concat + dual uridecodebin→queue): a
                        // `seek_simple(FLUSH|ACCURATE)` on the pipeline forwards the
                        // FLUSH_START/FLUSH_STOP + new SEGMENT only to concat's ACTIVE
                        // sink pad (sink_0). The inactive prerolled branch on sink_1
                        // sees ZERO flush events, stays linked + PLAYING, and concat
                        // still switches to it at the active branch's EOS (gapless
                        // advance intact). Detaching here was the bug: it threw away a
                        // valid preroll on every seek, forcing a frontend rebuild (gap)
                        // at the boundary. Concat re-bases running time per active
                        // segment, so the seek touches only the current track; the next
                        // branch's relationship to concat is unaffected. Leave it armed.
                        if let Some(start) = pending_start.as_mut() {
                            start.position_secs = position_secs;
                            if !start.has_prerolled {
                                reply.send(Ok(())).ok();
                                continue;
                            }
                            start_generation += 1;
                            start.generation = start_generation;
                        }
                        let result = match backend.as_ref() {
                            Some(PlaybackBackend::Normal { pipeline, .. }) => {
                                seek_accurately(pipeline, position_secs)
                            }
                            Some(PlaybackBackend::DirectAlsa {
                                pipeline,
                                stream_tracker,
                                ..
                            }) => {
                                track_generation += 1;
                                writer_gen.store(track_generation, Ordering::Release);
                                direct_alsa_seek(
                                    pipeline,
                                    stream_tracker,
                                    track_generation,
                                    position_secs,
                                    &paused,
                                    is_video_active
                                        .load(Ordering::Acquire)
                                        .then_some(&*is_seek_pending),
                                    writer_tx.as_ref(),
                                    &frames_written,
                                    &current_sample_rate,
                                )
                            }
                            None => Err("No active pipeline".into()),
                        };
                        if let (Some(start), Some(backend)) = (&pending_start, backend.as_ref()) {
                            send_after_preroll(
                                backend.pipeline(),
                                &cmd_tx_worker,
                                AudioCommand::FinishStart {
                                    generation: start.generation,
                                },
                            );
                        }
                        reply.send(result).ok();
                    }

                    AudioCommand::SeekToStart { generation } => {
                        let Some(start) = pending_start
                            .as_mut()
                            .filter(|start| start.generation == generation)
                        else {
                            continue;
                        };
                        start.has_prerolled = true;
                        let position_secs = start.position_secs;
                        let result = match backend.as_ref() {
                            Some(PlaybackBackend::Normal { pipeline, .. }) => {
                                seek_accurately(pipeline, position_secs)
                            }
                            Some(PlaybackBackend::DirectAlsa {
                                pipeline,
                                stream_tracker,
                                ..
                            }) => {
                                track_generation += 1;
                                writer_gen.store(track_generation, Ordering::Release);
                                direct_alsa_seek(
                                    pipeline,
                                    stream_tracker,
                                    track_generation,
                                    position_secs,
                                    &paused,
                                    is_video_active
                                        .load(Ordering::Acquire)
                                        .then_some(&*is_seek_pending),
                                    writer_tx.as_ref(),
                                    &frames_written,
                                    &current_sample_rate,
                                )
                            }
                            None => Ok(()),
                        };
                        if let Err(e) = result {
                            log::warn!("[audio] start at {position_secs}s failed: {e}");
                        }
                        if let Some(backend) = backend.as_ref() {
                            send_after_preroll(
                                backend.pipeline(),
                                &cmd_tx_worker,
                                AudioCommand::FinishStart { generation },
                            );
                        }
                    }

                    AudioCommand::FinishStart { generation } => {
                        let Some(start) =
                            pending_start.take_if(|start| start.generation == generation)
                        else {
                            continue;
                        };
                        let result = match backend.as_ref() {
                            Some(PlaybackBackend::DirectAlsa { .. }) if !start.is_playing => {
                                paused.store(true, Ordering::Release);
                                Ok(())
                            }
                            Some(PlaybackBackend::DirectAlsa { pipeline, .. }) => {
                                paused.store(false, Ordering::Release);
                                pipeline.set_state(gst::State::Playing).map(|_| ())
                            }
                            Some(PlaybackBackend::Normal { pipeline, .. }) if start.is_playing => {
                                pipeline.set_state(gst::State::Playing).map(|_| ())
                            }
                            _ => Ok(()),
                        };
                        if let Err(e) = result {
                            log::warn!("[audio] start did not play: {e}");
                        }
                    }

                    AudioCommand::GetPosition { reply } => {
                        let pos = track_restart::read_position_secs(
                            pending_start.as_ref(),
                            backend.as_ref(),
                            &frames_written,
                            &current_sample_rate,
                        );
                        reply.send(Ok(pos)).ok();
                    }

                    AudioCommand::IsFinished { reply } => {
                        let finished =
                            eos.load(Ordering::SeqCst) || !has_uri.load(Ordering::SeqCst);
                        reply.send(Ok(finished)).ok();
                    }

                    AudioCommand::SetExclusiveMode {
                        enabled,
                        device: dev,
                        reply,
                    } => {
                        exclusive = enabled;
                        if let Some(d) = dev {
                            device = Some(d);
                        }
                        if !enabled {
                            bit_perfect = false;
                        }
                        if !enabled && writer_tx.is_some() {
                            let is_writer_alive =
                                writer_thread.as_ref().is_some_and(|h| !h.is_finished());
                            let restart = current_uri
                                .clone()
                                .zip(backend.as_ref())
                                .filter(|_| {
                                    is_writer_alive
                                        && !tearing_down.flag().is_closed()
                                        && track_end.try_claim(track_generation)
                                })
                                .map(|(uri, backend)| {
                                    let duration_secs =
                                        backend.pipeline().query_duration::<gst::ClockTime>().map(
                                            |duration| duration.nseconds() as f32 / 1_000_000_000.0,
                                        );
                                    let position_secs = track_restart::read_position_secs(
                                        pending_start.as_ref(),
                                        Some(backend),
                                        &frames_written,
                                        &current_sample_rate,
                                    );
                                    let is_paused = track_restart::is_playback_paused(
                                        pending_start.as_ref(),
                                        Some(backend),
                                        &paused,
                                    );
                                    (
                                        uri,
                                        track_restart::clamp_before_end(
                                            position_secs,
                                            duration_secs,
                                        ),
                                        is_paused,
                                    )
                                });
                            // Stopped first, so the writer is gone even when the
                            // rebuild is refused before reaching the normal output.
                            let (stop_tx, _stop_rx) = mpsc::channel();
                            follow_up_commands.push_back(AudioCommand::Stop { reply: stop_tx });
                            if let Some((uri, position_secs, is_paused)) = restart {
                                track_restart::queue_restart(
                                    |cmd| follow_up_commands.push_back(cmd),
                                    uri,
                                    current_video_sink.clone(),
                                    position_secs,
                                    is_paused,
                                    event_sink.clone(),
                                    "exclusive output off",
                                );
                            }
                        }
                        // Mirror the device into the shared cell so the
                        // pipeline probe can read it without messaging.
                        if let Ok(mut cell) = exclusive_device_thread.lock() {
                            *cell = if enabled { device.clone() } else { None };
                        }
                        // 2b-A3 (detach matrix): enabling exclusive invalidates any
                        // Normal-pipeline next bin. Detach it (gated on !next_active).
                        if enabled && !next_active.load(Ordering::Acquire) {
                            if let (
                                Some(stale),
                                Some(PlaybackBackend::Normal {
                                    pipeline, concat, ..
                                }),
                            ) = (
                                next_bin.lock().ok().and_then(|mut g| g.take()),
                                backend.as_ref(),
                            ) {
                                let _ = attach_tx.send(AttachJob::Detach {
                                    pipeline: pipeline.clone(),
                                    concat: concat.clone(),
                                    bin: stale.bin,
                                    branch_queue: stale.branch_queue,
                                });
                            }
                        }
                        reply.send(Ok(())).ok();
                    }

                    AudioCommand::SetBitPerfect { enabled, reply } => {
                        bit_perfect = enabled;
                        if enabled {
                            exclusive = true;
                        }
                        // 2b-A3 (detach matrix): enabling bit-perfect invalidates any
                        // Normal-pipeline next bin. Detach it (gated on !next_active).
                        if enabled && !next_active.load(Ordering::Acquire) {
                            if let (
                                Some(stale),
                                Some(PlaybackBackend::Normal {
                                    pipeline, concat, ..
                                }),
                            ) = (
                                next_bin.lock().ok().and_then(|mut g| g.take()),
                                backend.as_ref(),
                            ) {
                                let _ = attach_tx.send(AttachJob::Detach {
                                    pipeline: pipeline.clone(),
                                    concat: concat.clone(),
                                    bin: stale.bin,
                                    branch_queue: stale.branch_queue,
                                });
                            }
                        }
                        reply.send(Ok(())).ok();
                    }

                    AudioCommand::SetProxySettings { settings, reply } => {
                        let probed = probe_host_caps();
                        // Kept to answer one question below: does this change alter
                        // what the audio thread may do? Taken by replacement so the
                        // cell is never briefly empty.
                        let previous = {
                            let mut ap = audio_proxy
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner());
                            std::mem::replace(&mut *ap, AudioProxy::new(settings, probed))
                        };

                        {
                            // Promotion follows whichever tier is routable. On 1.24
                            // with credentials that is Dash, so curlhttpsrc is
                            // promoted process-wide on a host where its progressive
                            // seek is broken -- harmless only because Lossy refuses
                            // separately at the build site. The promotion and the
                            // refusal are load-bearing for each other.
                            let ap = audio_proxy.lock().unwrap_or_else(|p| p.into_inner());
                            let probe_route = ap
                                .route_for(sone_net::proxy::Capability::Lossy)
                                .or_else(|_| ap.route_for(sone_net::proxy::Capability::Dash))
                                .unwrap_or(sone_net::proxy::Route::NoProxy);
                            promote_curl_source(&probe_route, original_curl_rank);
                        }

                        // Detach unconditionally. A branch prerolled under the
                        // previous settings already holds an open source with up
                        // to fifteen seconds buffered; left alone it becomes the
                        // next playing track, still routed the old way.
                        //
                        // Deliberately not conditional on "did the route change".
                        // Comparing routes cannot see off -> blocked (both would
                        // have to be spelled the same), and a spurious detach
                        // costs one re-preroll and nothing else.
                        //
                        // The bump and the take are one critical section on the
                        // `next_bin` mutex, and the executor reads that generation
                        // and stores under the same one. Split apart, the executor
                        // can store a branch built under the old route immediately
                        // after this take found the slot empty — and nothing
                        // downstream would ever refuse it: the gapless advance that
                        // promotes it reaches no UI command, and `SetNextTrack`'s
                        // dedup makes it sticky once it is armed.
                        let stale = {
                            let mut guard = match next_bin.lock() {
                                Ok(g) => g,
                                Err(poisoned) => poisoned.into_inner(),
                            };
                            route_generation.fetch_add(1, Ordering::AcqRel);
                            // Mid-advance the slot belongs to HandleGaplessAdvance
                            // (C5) — the generation still has to move, so the bump
                            // sits outside this gate.
                            if next_active.load(Ordering::Acquire) {
                                None
                            } else {
                                guard.take()
                            }
                        };
                        if let (
                            Some(stale),
                            Some(PlaybackBackend::Normal {
                                pipeline, concat, ..
                            }),
                        ) = (stale, backend.as_ref())
                        {
                            let _ = attach_tx.send(AttachJob::Detach {
                                pipeline: pipeline.clone(),
                                concat: concat.clone(),
                                bin: stale.bin,
                                branch_queue: stale.branch_queue,
                            });
                        }

                        // The playing pipeline carries the route it was built with:
                        // `watch_pipeline_sources` snapshotted it by value, and no
                        // later command re-applies one. So the only way to stop a
                        // track streaming on the previous route is to rebuild it —
                        // which is also what replaces the stale hook, and with it
                        // every branch that would have been attached under it.
                        //
                        // Gated on `backend.is_some()`, not on a play/pause flag: a
                        // paused pipeline still holds an open source.
                        //
                        // `eos` is the one exception, and it is not a play/pause
                        // flag. FOUR bus handlers set it — the terminal EOS arm and
                        // the Error arm of each mode's watcher — and it is cleared
                        // only where a track starts or playback is torn down:
                        // `PlayUrl`, `HandleGaplessAdvance`, and both backend arms
                        // of `Stop`. So it means playback ended, by completion or by
                        // failure; it does NOT mean the source drained.
                        //
                        // The failure shape is the one that reaches here, and it is
                        // the containment hole. An Error arm sets `eos`, emits
                        // `audio-error` and breaks WITHOUT tearing anything down, so
                        // the pipeline is left standing in PLAYING with
                        // `backend = Some` and a source still open on the route it
                        // was built with; the user gets a toast and nothing else
                        // moves. Change the route now and that source keeps its old
                        // one for as long as the backend lives.
                        //
                        // The clean-EOS shape barely exists by comparison: the bus
                        // emits `track-finished`, the frontend's listener calls
                        // `playNext`, and `playNext` invokes `stop_track` before it
                        // inspects the queue at all, so that backend is gone within
                        // milliseconds. (Repeat-one returns above that call, and it
                        // re-plays immediately, which clears `eos`.)
                        //
                        // Rebuilding is the wrong answer in either shape: it would
                        // re-open the stream, seek to the duration, EOS again and
                        // emit a second `track-finished` — which the frontend turns
                        // into `playNext`, i.e. autoplay radio starting while the UI
                        // reads stopped. Driving the pipeline to NULL is what
                        // actually releases the stale-route source, and it resumes
                        // nothing.
                        let current = audio_proxy
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        let route_changed = audio_route_differs(&previous, &current);
                        drop(current);
                        if !route_changed {
                            // No rebuild is coming, and the hook on the live
                            // pipeline still carries what a fresh build would
                            // compute — so the bump above did not make it stale.
                            // Without this, a save that changes nothing would
                            // refuse every later preroll on the playing track.
                            pipeline_route_generation = route_generation.load(Ordering::Acquire);
                        }
                        if route_changed && backend.is_some() {
                            if eos.load(Ordering::SeqCst) {
                                // Queued on the self-sender for the same reason the
                                // rebuild below is re-issued that way: this arm is
                                // an inline closure, and `Stop` is another arm of
                                // the same match rather than a function.
                                //
                                // It lands at the BACK of the worker queue, so a
                                // user-initiated `PlayUrl` enqueued while this arm
                                // was running is processed first and this `Stop`
                                // then tears down the track it just started, with
                                // the UI reading playing. Milliseconds wide, and
                                // the same class of window the rebuild path below
                                // already carries — named here, not guarded.
                                let (stop_tx, _stop_rx) = mpsc::channel();
                                let _ = cmd_tx_worker.send(AudioCommand::Stop { reply: stop_tx });
                            } else if let Some(uri) = current_uri.clone() {
                                track_restart::queue_restart(
                                    |cmd| {
                                        let _ = cmd_tx_worker.send(cmd);
                                    },
                                    uri,
                                    current_video_sink.clone(),
                                    track_restart::read_position_secs(
                                        pending_start.as_ref(),
                                        backend.as_ref(),
                                        &frames_written,
                                        &current_sample_rate,
                                    ),
                                    track_restart::is_playback_paused(
                                        pending_start.as_ref(),
                                        backend.as_ref(),
                                        &paused,
                                    ),
                                    event_sink.clone(),
                                    "proxy route changed mid-track",
                                );
                            }
                        }

                        reply.send(()).ok();
                    }

                    AudioCommand::SetGapless { enabled, reply } => {
                        // 2b-A2: drives SetNextTrack's effective-gapless gate.
                        gapless_setting = enabled;
                        // 2b-A3 (detach matrix): disabling gapless invalidates any
                        // prerolled next bin. Detach it (gated on !next_active).
                        if !enabled && !next_active.load(Ordering::Acquire) {
                            if let (
                                Some(stale),
                                Some(PlaybackBackend::Normal {
                                    pipeline, concat, ..
                                }),
                            ) = (
                                next_bin.lock().ok().and_then(|mut g| g.take()),
                                backend.as_ref(),
                            ) {
                                let _ = attach_tx.send(AttachJob::Detach {
                                    pipeline: pipeline.clone(),
                                    concat: concat.clone(),
                                    bin: stale.bin,
                                    branch_queue: stale.branch_queue,
                                });
                            }
                        }
                        let _ = reply.send(Ok(()));
                    }

                    // 2b-A2: preroll the next track via a second uridecodebin
                    // attached to concat sink_1, OFF the worker thread (C3). The
                    // worker only validates gating + dedup + records intent, then
                    // dispatches to the attach executor and replies immediately.
                    AudioCommand::SetNextTrack {
                        uri,
                        norm_gain,
                        track_id,
                        qid,
                        replay_gain,
                        peak_amplitude,
                        is_dash,
                        reply,
                    } => {
                        // Effective gapless = setting on AND normal mode (C5: never
                        // attach a concat branch under exclusive/bit-perfect — the
                        // DirectAlsa path has no concat).
                        let effective_gapless = gapless_setting && !exclusive && !bit_perfect;

                        // Normal-mode pipeline/concat clones for the executor. If the
                        // backend isn't Normal (or absent), we can't (and mustn't,
                        // C5) touch concat — treat as "no preroll".
                        let normal_clones = match backend.as_ref() {
                            Some(PlaybackBackend::Normal {
                                pipeline, concat, ..
                            }) => Some((pipeline.clone(), concat.clone())),
                            _ => None,
                        };
                        log::debug!("[gapless-diag] SetNextTrack track={track_id}: effective_gapless={effective_gapless} (setting={gapless_setting} excl={exclusive} bp={bit_perfect}), backend_normal={}", normal_clones.is_some());

                        if !effective_gapless || normal_clones.is_none() {
                            // Gapless off / wrong mode: detach any existing next_bin
                            // (gated on !next_active per C5) and do nothing else.
                            if !next_active.load(Ordering::Acquire) {
                                if let Some(stale) = next_bin.lock().ok().and_then(|mut g| g.take())
                                {
                                    if let Some(PlaybackBackend::Normal {
                                        pipeline, concat, ..
                                    }) = backend.as_ref()
                                    {
                                        let _ = attach_tx.send(AttachJob::Detach {
                                            pipeline: pipeline.clone(),
                                            concat: concat.clone(),
                                            bin: stale.bin,
                                            branch_queue: stale.branch_queue,
                                        });
                                    }
                                    // If not Normal we can't detach via concat; the
                                    // bin was attached under Normal so backend is
                                    // Normal here in practice. Drop silently otherwise.
                                }
                            }
                            let _ = reply.send(Ok(()));
                            continue;
                        }

                        let (pipeline, concat) = normal_clones.unwrap();

                        // Dedup (C5): if an existing next_bin targets the same track,
                        // just refresh its stored qid (so the eventual track-advanced
                        // payload matches the frontend queue) — no re-attach.
                        {
                            let mut guard = next_bin.lock().unwrap();
                            if let Some(existing) = guard.as_mut() {
                                if existing.track_id == track_id {
                                    existing.qid = qid.clone();
                                    drop(guard);
                                    let _ = reply.send(Ok(()));
                                    continue;
                                }
                            }
                        }

                        // A different next track is requested. Only replace if concat
                        // isn't already switching (C5) — otherwise let 2b-A3's advance
                        // complete and skip.
                        if next_active.load(Ordering::Acquire) {
                            let _ = reply.send(Ok(()));
                            continue;
                        }

                        // Detach the stale (different) bin, then attach the new one.
                        // Both jobs are serialized on the executor, so detach-then-
                        // attach is ordered correctly.
                        if let Some(stale) = next_bin.lock().ok().and_then(|mut g| g.take()) {
                            let _ = attach_tx.send(AttachJob::Detach {
                                pipeline: pipeline.clone(),
                                concat: concat.clone(),
                                bin: stale.bin,
                                branch_queue: stale.branch_queue,
                            });
                        }

                        log::debug!(
                            "[gapless-diag] SetNextTrack: dispatching ATTACH for track {track_id}"
                        );
                        let _ = attach_tx.send(AttachJob::Attach {
                            pipeline,
                            concat,
                            build_generation: pipeline_route_generation,
                            uri,
                            is_dash,
                            track_id,
                            qid,
                            norm_gain,
                            replay_gain,
                            peak_amplitude,
                        });
                        let _ = reply.send(Ok(()));
                    }

                    // 2b-A2: detach the prerolled next bin (gated on !next_active per
                    // C5 — if concat is already switching, leave it for 2b-A3).
                    AudioCommand::ClearNextTrack { reply } => {
                        if !next_active.load(Ordering::Acquire) {
                            if let Some(stale) = next_bin.lock().ok().and_then(|mut g| g.take()) {
                                if let Some(PlaybackBackend::Normal {
                                    pipeline, concat, ..
                                }) = backend.as_ref()
                                {
                                    let _ = attach_tx.send(AttachJob::Detach {
                                        pipeline: pipeline.clone(),
                                        concat: concat.clone(),
                                        bin: stale.bin,
                                        branch_queue: stale.branch_queue,
                                    });
                                }
                            }
                        }
                        let _ = reply.send(Ok(()));
                    }

                    // 2b-A3: concat switched its active pad to the prerolled next
                    // branch (verified by the notify identity gate). Run the
                    // now-playing cascade: detach the finished branch, promote the
                    // next branch to current, apply its normalization gain, and emit
                    // `track-advanced`. Fieldless (C6): all data comes from the
                    // single `next_bin` slot, which we `take()` — the empty-take
                    // guard makes a double-advance a no-op.
                    AudioCommand::HandleGaplessAdvance => {
                        let promoted = match next_bin.lock().ok().and_then(|mut g| g.take()) {
                            Some(p) => p,
                            None => {
                                // Spurious / double advance (e.g. a stray notify, or
                                // the slot was already taken/cleared). Release the gate
                                // and ignore.
                                log::debug!(
                                    "[audio] gapless: HandleGaplessAdvance with empty next_bin — ignoring"
                                );
                                next_active.store(false, Ordering::Release);
                                continue;
                            }
                        };

                        // Detach the now-finished current branch (sink_0). Safe to
                        // detach now that concat has switched away from it. Gated to
                        // Normal (C5) — the worker never reaches here on DirectAlsa
                        // (gapless is mode-gated off), but be defensive.
                        if let (
                            Some((old_bin, old_queue)),
                            Some(PlaybackBackend::Normal {
                                pipeline, concat, ..
                            }),
                        ) = (current_branch.take(), backend.as_ref())
                        {
                            let _ = attach_tx.send(AttachJob::Detach {
                                pipeline: pipeline.clone(),
                                concat: concat.clone(),
                                bin: old_bin,
                                branch_queue: old_queue,
                            });
                        }

                        // Promote the next branch to current. The URI moves with
                        // it: this branch is the playing track now, and a route
                        // change from here must rebuild *this* one.
                        current_branch = Some((promoted.bin, promoted.branch_queue));
                        current_uri = Some(promoted.uri);

                        // Apply the promoted track's normalization gain across the
                        // shared volume chain (concat is upstream of norm_vol, so the
                        // gain applies to the now-active branch).
                        apply_normalization_gain(
                            promoted.norm_gain,
                            &mut current_norm_gain,
                            backend.as_ref().and_then(|b| b.norm_volume_el()),
                            &combined_vol,
                            current_volume,
                            &signal_path,
                        );
                        signal_path.reset_for_track();

                        // Emit track-advanced (unchanged payload, C4). The lib.rs
                        // listener stores rg/peak + scrobbles; the frontend reconciles
                        // its queue by trackId/qid.
                        let _ = event_sink.emit(
                            "track-advanced",
                            serde_json::json!({
                                "trackId": promoted.track_id,
                                "qid": promoted.qid,
                                "replayGain": promoted.replay_gain,
                                "peakAmplitude": promoted.peak_amplitude,
                            }),
                        );

                        // A new track is now playing on the same pipeline: clear EOS,
                        // keep has_uri true. The boundary is resolved.
                        eos.store(false, Ordering::SeqCst);
                        has_uri.store(true, Ordering::SeqCst);
                        next_active.store(false, Ordering::Release);
                    }

                    // 2b-A3: a prerolled next bin reported a decode error on the bus.
                    // Detach it (gated on !next_active per C5) without touching the
                    // current track — the natural boundary falls back to playNext.
                    AudioCommand::HandleNextBinError => {
                        if !next_active.load(Ordering::Acquire) {
                            if let (
                                Some(stale),
                                Some(PlaybackBackend::Normal {
                                    pipeline, concat, ..
                                }),
                            ) = (
                                next_bin.lock().ok().and_then(|mut g| g.take()),
                                backend.as_ref(),
                            ) {
                                let _ = attach_tx.send(AttachJob::Detach {
                                    pipeline: pipeline.clone(),
                                    concat: concat.clone(),
                                    bin: stale.bin,
                                    branch_queue: stale.branch_queue,
                                });
                            }
                        }
                    }

                    AudioCommand::ListDevices { reply } => {
                        let result = list_alsa_devices_inner();
                        reply.send(result).ok();
                    }
                }
            }
        });

        Self {
            cmd_tx,
            exclusive_device,
            dac_pre_roll_millis,
            decoded_caps_cell,
            output_caps_cell,
            local_media: shared_local_media,
        }
    }

    pub fn set_media_opener(&self, opener: Arc<dyn MediaOpener>) {
        self.local_media.set_opener(opener);
    }

    fn send_cmd<T>(&self, build: impl FnOnce(Reply<T>) -> AudioCommand) -> T {
        let (tx, rx) = mpsc::channel();
        let cmd = build(tx);
        self.cmd_tx.send(cmd).expect("Audio thread dead");
        rx.recv().expect("Audio thread dead")
    }

    /// For commands whose reply is always `Ok`: queued in order without waiting,
    /// so a busy or stalled audio thread can't block the caller.
    fn post_cmd(
        &self,
        build: impl FnOnce(Reply<Result<(), String>>) -> AudioCommand,
    ) -> Result<(), String> {
        let (tx, _rx) = mpsc::channel();
        self.cmd_tx
            .send(build(tx))
            .map_err(|_| "Audio thread dead".to_string())
    }

    /// For read-only queries: gives up after `timeout` instead of hanging. The
    /// late reply goes to a dropped receiver, which the worker ignores.
    fn query_cmd<T>(
        &self,
        timeout: std::time::Duration,
        build: impl FnOnce(Reply<Result<T, String>>) -> AudioCommand,
    ) -> Result<T, String> {
        let (tx, rx) = mpsc::channel();
        self.cmd_tx
            .send(build(tx))
            .map_err(|_| "Audio thread dead".to_string())?;
        match rx.recv_timeout(timeout) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => Err("Audio thread busy".into()),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err("Audio thread dead".into()),
        }
    }

    pub fn play_url(&self, uri: &str, start_secs: Option<f32>) -> Result<(), String> {
        self.send_cmd(|reply| AudioCommand::PlayUrl {
            uri: uri.to_string(),
            start_secs,
            video_sink: None,
            reply,
        })
    }
    pub fn play_video(&self, uri: &str, sink: Arc<dyn VideoSink>) -> Result<(), String> {
        self.send_cmd(|reply| AudioCommand::PlayUrl {
            uri: uri.to_string(),
            start_secs: None,
            video_sink: Some(sink),
            reply,
        })
    }
    pub fn pause(&self) -> Result<(), String> {
        self.send_cmd(|reply| AudioCommand::Pause { reply })
    }
    pub fn resume(&self) -> Result<(), String> {
        self.send_cmd(|reply| AudioCommand::Resume { reply })
    }
    pub fn stop(&self) -> Result<(), String> {
        self.send_cmd(|reply| AudioCommand::Stop { reply })
    }
    pub fn set_volume(&self, level: f32) -> Result<(), String> {
        self.post_cmd(|reply| AudioCommand::SetVolume { level, reply })
    }
    pub fn set_normalization_gain(&self, gain: f64) -> Result<(), String> {
        self.post_cmd(|reply| AudioCommand::SetNormalizationGain { gain, reply })
    }
    pub fn seek(&self, position_secs: f32) -> Result<(), String> {
        self.send_cmd(|reply| AudioCommand::Seek {
            position_secs,
            reply,
        })
    }
    pub fn get_position(&self) -> Result<f32, String> {
        self.query_cmd(std::time::Duration::from_secs(2), |reply| {
            AudioCommand::GetPosition { reply }
        })
    }
    pub fn is_finished(&self) -> Result<bool, String> {
        // Generous: a timeout here fails a resume outright.
        self.query_cmd(std::time::Duration::from_secs(5), |reply| {
            AudioCommand::IsFinished { reply }
        })
    }
    pub fn set_exclusive_mode(&self, enabled: bool, device: Option<String>) -> Result<(), String> {
        self.post_cmd(|reply| AudioCommand::SetExclusiveMode {
            enabled,
            device,
            reply,
        })
    }
    pub fn set_bit_perfect(&self, enabled: bool) -> Result<(), String> {
        self.post_cmd(|reply| AudioCommand::SetBitPerfect { enabled, reply })
    }
    pub fn set_dac_pre_roll(&self, pre_roll: std::time::Duration) {
        let pre_roll_millis = u32::try_from(pre_roll.as_millis()).unwrap_or(u32::MAX);
        self.dac_pre_roll_millis
            .store(pre_roll_millis, Ordering::Relaxed);
    }
    pub fn set_proxy_settings(&self, settings: sone_net::ProxySettings) {
        self.send_cmd(|reply| AudioCommand::SetProxySettings { settings, reply });
    }
    pub fn set_gapless(&self, enabled: bool) -> Result<(), String> {
        self.post_cmd(|reply| AudioCommand::SetGapless { enabled, reply })
    }
    #[allow(clippy::too_many_arguments)]
    pub fn set_next_track(
        &self,
        uri: String,
        norm_gain: f64,
        track_id: u64,
        qid: String,
        replay_gain: f64,
        peak_amplitude: f64,
        is_dash: bool,
    ) -> Result<(), String> {
        self.send_cmd(|reply| AudioCommand::SetNextTrack {
            uri,
            norm_gain,
            track_id,
            qid,
            replay_gain,
            peak_amplitude,
            is_dash,
            reply,
        })
    }
    pub fn clear_next_track(&self) -> Result<(), String> {
        self.post_cmd(|reply| AudioCommand::ClearNextTrack { reply })
    }
    pub fn list_devices(&self) -> Result<Vec<AudioDevice>, String> {
        self.send_cmd(|reply| AudioCommand::ListDevices { reply })
    }

    pub(crate) fn snapshot_decoded_caps(&self) -> Option<crate::pipeline_probe::PadCaps> {
        self.decoded_caps_cell.lock().ok()?.clone()
    }

    pub(crate) fn snapshot_output_caps(&self) -> Option<crate::pipeline_probe::PadCaps> {
        self.output_caps_cell.lock().ok()?.clone()
    }

    /// Returns the ALSA device string for DirectAlsa, or None for Normal mode.
    pub(crate) fn exclusive_device(&self) -> Option<String> {
        self.exclusive_device.lock().ok()?.clone()
    }
}

// ── Appsink pipeline builder ───────────────────────────────────────────

/// audioconvert `mix-matrix` that maps a stereo source (in0=L, in1=R) onto the
/// first two of `out_channels` outputs at unity gain, silencing the rest. This
/// keeps L/R bit-exact on the device's first output pair (the monitor outs) and
/// fills the extra channels with digital silence — the GStreamer equivalent of
/// an ALSA `ttable.0.0 1; ttable.1.1 1` route. Coefficient leaves MUST be f32
/// (the property's leaf type is G_TYPE_FLOAT; f64 is rejected).
#[cfg(target_os = "linux")]
fn stereo_pad_mix_matrix(out_channels: u32) -> gst::Array {
    let rows = (0..out_channels).map(|o| {
        let cols = (0..2u32).map(move |i| if o == i { 1.0f32 } else { 0.0f32 });
        gst::Array::new(cols)
    });
    gst::Array::new(rows)
}

#[cfg(target_os = "linux")]
struct AppsinkPipelineConfig<'a> {
    uri: &'a str,
    local_media: &'a LocalMedia,
    // Both decided by the caller: one tier decision serves this arm and the
    // normal one, so nothing here re-sniffs the URI.
    is_dash: bool,
    route: sone_net::proxy::Route,
    exclusive: bool,
    bit_perfect: bool,
    writer_tx: crossbeam_channel::Sender<WriterCommand>,
    writer_gen: Arc<AtomicU64>,
    // Set by teardown before Null, so the appsink stops waiting on the writer.
    sink_closing: Arc<AtomicBool>,
    stream_tracker: Arc<StreamTracker>,
    // The ALSA writer's negotiated device format. Its channel count drives the
    // stereo→Nch upmix (mix-matrix) and the capsfilter / appsink channel pin
    // when the DAC exposes only a fixed channel count (> 2).
    negotiated_fmt: &'a PcmFormat,
    supported_gst_formats: &'a [&'a str],
    supported_rates: &'a [u32],
    decoded_cell: Arc<Mutex<Option<crate::pipeline_probe::PadCaps>>>,
    output_cell: Arc<Mutex<Option<crate::pipeline_probe::PadCaps>>>,
    video_sink: Option<Arc<dyn VideoSink>>,
}

#[cfg(target_os = "linux")]
fn build_appsink_pipeline(
    config: AppsinkPipelineConfig<'_>,
) -> Result<(gst::Pipeline, Option<gst::Element>, Option<gst::Element>), String> {
    let AppsinkPipelineConfig {
        uri,
        local_media,
        is_dash,
        route,
        exclusive,
        bit_perfect,
        writer_tx,
        writer_gen,
        sink_closing,
        stream_tracker,
        negotiated_fmt,
        supported_gst_formats,
        supported_rates,
        decoded_cell,
        output_cell,
        video_sink,
    } = config;
    use gst_app::prelude::*;

    let pipe = gst::Pipeline::new();
    watch_pipeline_sources(&pipe, route);
    let uridecodebin = match video_sink {
        Some(_) => make_video_decodebin(uri)?,
        None => make_stream_decodebin(uri, local_media)?,
    };
    let device_channels = negotiated_fmt.channels;
    let audioconvert = gst::ElementFactory::make("audioconvert")
        .build()
        .map_err(|e| format!("Failed to create audioconvert: {e}"))?;
    // Fixed-channel DAC: the device opened at > 2ch but the source is stereo.
    // Install a stereo→Nch silence-pad mix-matrix at BUILD time (before caps
    // negotiate) so the first caps event resolves directly to the device count
    // — avoids a 2ch transient that would thrash the ALSA writer.
    if device_channels > 2 {
        audioconvert.set_property("mix-matrix", stereo_pad_mix_matrix(device_channels));
        log::info!(
            "[audio] stereo→{device_channels}ch silence-pad mix-matrix installed for fixed-channel DAC"
        );
    }

    let appsink = gst_app::AppSink::builder()
        .max_buffers(20)
        .sync(false)
        .build();

    // DASH: constrain appsink to DAC-supported formats (and, for non-bit-perfect,
    // rates) for BOTH modes. The pad_added capsfilter relock is gated by
    // `if !is_dash` (DASH renegotiates caps mid-stream and would fight the lock),
    // so without this constraint a non-bit-perfect DASH chain has no protection
    // and source-format chunks (e.g. S24_32LE on a DAC that only supports S32LE)
    // reach the writer, triggering the strict format-mismatch teardown in the
    // Data handler.
    //
    // RATE is constrained ONLY in non-bit-perfect mode. There, an audioresample
    // element bridges any source rate to a DAC-supported one, so the constraint
    // is always satisfiable. In bit-perfect mode there is deliberately NO
    // resampler (audioconvert can't change rate), so pinning the rate to the
    // DAC's list makes GStreamer fail negotiation outright when the source rate
    // isn't supported — surfacing as the opaque "Internal data stream error" on
    // the bus instead of the actionable "turn off bit-perfect" message. Leaving
    // rate unconstrained lets the source rate pass through to the appsink; its
    // CAPS probe then hands the writer a FormatHint, the writer attempts the ALSA
    // reopen at that exact rate, and configure_alsa_hwparams emits the friendly
    // "DAC doesn't support XkHz — turn off bit-perfect mode" toast (matching the
    // non-DASH/BTS path).
    if is_dash {
        let mut caps_builder = gst::Caps::builder("audio/x-raw")
            .field(
                "format",
                gst::List::new(supported_gst_formats.iter().copied()),
            )
            .field("channels", device_channels as i32);
        let rate_list: Vec<i32> = supported_rates.iter().map(|&r| r as i32).collect();
        if !bit_perfect && !rate_list.is_empty() {
            caps_builder = caps_builder.field("rate", gst::List::new(rate_list));
        }
        appsink.set_caps(Some(&caps_builder.build()));
        log::debug!(
            "[audio] DASH appsink caps = formats:{:?} rates:{} (bit_perfect={bit_perfect})",
            supported_gst_formats,
            if bit_perfect {
                "passthrough".to_string()
            } else {
                format!("{supported_rates:?}")
            }
        );
    }

    log::debug!(
        "[audio] building appsink pipeline: exclusive={exclusive} bit_perfect={bit_perfect}"
    );

    let (u_vol, n_vol, capsfilter_weak_from_build): (
        Option<gst::Element>,
        Option<gst::Element>,
        Option<gst::glib::WeakRef<gst::Element>>,
    ) = if bit_perfect {
        audioconvert.set_property_from_str("dithering", "none");
        audioconvert.set_property_from_str("noise-shaping", "none");

        if is_dash {
            // DASH: no capsfilter — appsink caps constrain format,
            // audioconvert passes through rate changes
            pipe.add_many([&uridecodebin, &audioconvert, appsink.upcast_ref()])
                .map_err(|e| format!("Failed to add elements: {e}"))?;
            gst::Element::link_many([&audioconvert, appsink.upcast_ref()])
                .map_err(|e| format!("Failed to link bit-perfect DASH chain: {e}"))?;
            (None, None, None)
        } else {
            // BTS: capsfilter for dynamic locking (preserves exact decoded format)
            let capsfilter = gst::ElementFactory::make("capsfilter")
                .build()
                .map_err(|e| format!("Failed to create capsfilter: {e}"))?;
            let cf_weak = capsfilter.downgrade();
            pipe.add_many([
                &uridecodebin,
                &audioconvert,
                &capsfilter,
                appsink.upcast_ref(),
            ])
            .map_err(|e| format!("Failed to add elements: {e}"))?;
            gst::Element::link_many([&audioconvert, &capsfilter, appsink.upcast_ref()])
                .map_err(|e| format!("Failed to link bit-perfect chain: {e}"))?;
            (None, None, Some(cf_weak))
        }
    } else {
        // Exclusive (non-bit-perfect): volume applied in ALSA writer thread.
        // Rate constrained to DAC-supported rates — audioresample converts unsupported rates.
        let audioresample = gst::ElementFactory::make("audioresample")
            .build()
            .map_err(|e| format!("Failed to create audioresample: {e}"))?;
        // Construct capsfilter EMPTY so it imposes no FORMAT constraint until
        // pad_added relocks it with the chosen format. Seeding a format here
        // makes src_pad.link() trigger downstream negotiation against the seed
        // BEFORE the relock runs — audioconvert then commits to converting (e.g.
        // S16LE→S32LE) and the writer reopens ALSA at the wrong format. (The
        // channel count is handled separately by the build-time mix-matrix,
        // which is orthogonal to format negotiation.) Matches the bit-perfect
        // BTS pattern where the capsfilter is also built empty.
        let capsfilter = gst::ElementFactory::make("capsfilter")
            .build()
            .map_err(|e| format!("Failed to create capsfilter: {e}"))?;
        let cf_weak = capsfilter.downgrade();

        pipe.add_many([
            &uridecodebin,
            &audioconvert,
            &audioresample,
            &capsfilter,
            appsink.upcast_ref(),
        ])
        .map_err(|e| format!("Failed to add elements: {e}"))?;
        gst::Element::link_many([
            &audioconvert,
            &audioresample,
            &capsfilter,
            appsink.upcast_ref(),
        ])
        .map_err(|e| format!("Failed to link exclusive chain: {e}"))?;

        (None, None, Some(cf_weak))
    };

    // Capsfilter weak ref captured at element creation (line ~1903/1925).
    // DON'T use audioconvert.src.peer.parent_element — the chain length differs
    // between bit-perfect (audioconvert→capsfilter) and non-bit-perfect
    // (audioconvert→audioresample→capsfilter), so peer-walk would target the
    // wrong element in non-bit-perfect mode.
    let capsfilter_weak = capsfilter_weak_from_build;

    // Pad probe on audioconvert.sink — captures the codec's raw output
    // (pre-conversion). audioconvert.src would show the post-promotion
    // format when the downstream capsfilter is locked, which is misleading.
    if let Some(sink_pad) = audioconvert.static_pad("sink") {
        let cell = Arc::clone(&decoded_cell);
        sink_pad.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, move |_pad, info| {
            if let Some(gst::PadProbeData::Event(ref event)) = info.data {
                if let gst::EventView::Caps(caps_event) = event.view() {
                    let caps = caps_event.caps();
                    if let Some(fmt) = parse_pcm_format(caps) {
                        if let Ok(mut guard) = cell.lock() {
                            *guard = Some(crate::pipeline_probe::PadCaps {
                                format: fmt.gst_format.clone(),
                                rate: fmt.sample_rate,
                                channels: fmt.channels,
                            });
                        }
                    }
                }
            }
            gst::PadProbeReturn::Ok
        });
    }

    // Connect uridecodebin's dynamic pad to audioconvert
    let convert_weak = audioconvert.downgrade();
    let supported_fmts_for_closure: Vec<String> = supported_gst_formats
        .iter()
        .map(|s| s.to_string())
        .collect();
    let supported_rates_for_closure: Vec<u32> = supported_rates.to_vec();
    let resample_tx = writer_tx.clone();
    let is_bit_perfect = bit_perfect;
    // pad_added runs on the GStreamer streaming thread; clone writer_gen up front
    // since `writer_gen` itself is moved into the appsink callback later.
    let pad_gen = Arc::clone(&writer_gen);
    let pipeline_weak = pipe.downgrade();
    let relock_audio_format = Arc::new(move |src_pad: &gst::Pad| {
        // Detect if resampling will occur (non-bit-perfect exclusive only)
        if !is_bit_perfect {
            if let Some(caps) = src_pad.current_caps() {
                if let Some(s) = caps.structure(0) {
                    if let Ok(native_rate) = s.get::<i32>("rate") {
                        let native = native_rate as u32;
                        if !supported_rates_for_closure.contains(&native) {
                            let closest = supported_rates_for_closure
                                .iter()
                                .copied()
                                .min_by_key(|&r| (r as i64 - native as i64).unsigned_abs())
                                .unwrap_or(48000);
                            let _ = resample_tx.try_send(WriterCommand::Resampling {
                                from: native,
                                to: closest,
                            });
                        }
                    }
                }
            }
        }

        // Format selection: both bit-perfect AND non-bit-perfect prefer the
        // narrowest lossless option from pick_capsfilter_format. Difference:
        // bit-perfect also emits PendingPromotion so the writer can fire a
        // truthful from→to toast; non-bit-perfect just relies on FormatHint.
        if !is_dash {
            if let Some(caps) = src_pad.current_caps() {
                if let Some(s) = caps.structure(0) {
                    if let (Ok(rate), Ok(channels), Ok(format)) = (
                        s.get::<i32>("rate"),
                        s.get::<i32>("channels"),
                        s.get::<&str>("format"),
                    ) {
                        // The build-time mix-matrix assumes a stereo source (SONE
                        // only ever streams stereo). Surface it loudly if a
                        // non-stereo source ever reaches a multichannel-only DAC,
                        // where the [device][2] matrix would fail to negotiate.
                        if device_channels > 2 && channels != 2 {
                            log::error!(
                                "[audio] {channels}ch source on a {device_channels}ch-only DAC: \
                                 stereo-pad mix-matrix cannot negotiate this layout"
                            );
                        }

                        // Bit-perfect: announce source format so the writer
                        // can emit a truthful promotion toast once negotiation lands.
                        if is_bit_perfect {
                            let _ = resample_tx.try_send(WriterCommand::PendingPromotion {
                                from: format.to_string(),
                                generation: pad_gen.load(Ordering::Acquire),
                            });
                        }

                        let chosen = pick_capsfilter_format(format, &supported_fmts_for_closure);

                        if let Some(ref cf_weak) = capsfilter_weak {
                            if let Some(cf) = cf_weak.upgrade() {
                                let locked = if is_bit_perfect {
                                    // Bit-perfect: single rate (no audioresample work).
                                    gst::Caps::builder("audio/x-raw")
                                        .field("format", chosen.as_str())
                                        .field("rate", rate)
                                        .field("channels", device_channels as i32)
                                        .build()
                                } else {
                                    // Non-bit-perfect: rate stays a list so audioresample
                                    // can pick a DAC-supported rate when source rate isn't.
                                    let rate_list: Vec<i32> = supported_rates_for_closure
                                        .iter()
                                        .map(|&r| r as i32)
                                        .collect();
                                    gst::Caps::builder("audio/x-raw")
                                        .field("format", chosen.as_str())
                                        .field("channels", device_channels as i32)
                                        .field("rate", gst::List::new(rate_list))
                                        .build()
                                };
                                log::info!("[audio] capsfilter locked to {locked}");
                                cf.set_property("caps", &locked);

                                // Belt-and-braces: notify the writer explicitly so it
                                // reopens ALSA at the chosen format. The appsink CAPS
                                // probe will also fire FormatHint when the new caps
                                // event reaches it; both arrive at the writer's mpsc
                                // and the writer dedups via the current_fmt comparison.
                                if !is_bit_perfect {
                                    let bps: u32 = match chosen.as_str() {
                                        "S16LE" => 2,
                                        "S24LE" => 3,
                                        "S24_32LE" | "S32LE" | "F32LE" => 4,
                                        _ => 4,
                                    };
                                    let hint_fmt = PcmFormat {
                                        gst_format: chosen.clone(),
                                        sample_rate: rate as u32,
                                        channels: device_channels,
                                        bytes_per_sample: bps,
                                    };
                                    let _ =
                                        resample_tx.try_send(WriterCommand::FormatHint(hint_fmt));
                                }
                            }
                        }
                    }
                }
            }
        }
    });
    uridecodebin.connect_pad_added(move |_src, src_pad| {
        if is_video_pad(src_pad) {
            link_video_pad(video_sink.as_ref(), &pipeline_weak, src_pad);
            return;
        }
        let Some(convert) = convert_weak.upgrade() else {
            return;
        };
        let Some(sink_pad) = convert.static_pad("sink") else {
            return;
        };
        if sink_pad.is_linked() {
            return;
        }

        if pad_stream_type(src_pad).is_some_and(|kind| !kind.contains(gst::StreamType::AUDIO)) {
            return;
        }

        let is_relocked = Arc::new(Mutex::new(false));
        let probe_relock = Arc::clone(&relock_audio_format);
        let probe_is_relocked = Arc::clone(&is_relocked);
        let probe_id =
            src_pad.add_probe(
                gst::PadProbeType::EVENT_DOWNSTREAM,
                move |pad, info| match &info.data {
                    Some(gst::PadProbeData::Event(event))
                        if event.type_() == gst::EventType::Caps =>
                    {
                        let mut is_relocked = probe_is_relocked
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        if !*is_relocked {
                            *is_relocked = true;
                            probe_relock(pad);
                        }
                        gst::PadProbeReturn::Remove
                    }
                    _ => gst::PadProbeReturn::Ok,
                },
            );
        if let Err(e) = src_pad.link(&sink_pad) {
            log::error!("Failed to link uridecodebin pad: {e:?}");
            if let Some(probe_id) = probe_id {
                src_pad.remove_probe(probe_id);
            }
            return;
        }
        // The lock holds a resent CAPS event in the probe until this relock has set the capsfilter.
        let mut is_relocked = is_relocked
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if src_pad.has_current_caps() && !*is_relocked {
            *is_relocked = true;
            relock_audio_format(src_pad);
        }
    });

    // Pad probe: intercept CAPS events for preemptive ALSA format changes (DASH renegotiation)
    let probe_tx = writer_tx.clone();
    if let Some(sink_pad) = appsink.static_pad("sink") {
        let output_cell_for_probe = Arc::clone(&output_cell);
        sink_pad.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, move |_pad, info| {
            if let Some(gst::PadProbeData::Event(ref event)) = info.data {
                if let gst::EventView::Caps(caps_event) = event.view() {
                    let caps = caps_event.caps();
                    if let Some(fmt) = parse_pcm_format(caps) {
                        log::debug!("[audio] CAPS event on appsink: {fmt:?}");
                        if let Ok(mut guard) = output_cell_for_probe.lock() {
                            *guard = Some(crate::pipeline_probe::PadCaps {
                                format: fmt.gst_format.clone(),
                                rate: fmt.sample_rate,
                                channels: fmt.channels,
                            });
                        }
                        let _ = probe_tx.try_send(WriterCommand::FormatHint(fmt));
                    }
                }
            }
            gst::PadProbeReturn::Ok
        });
    }

    if let Some(sink_pad) = appsink.static_pad("sink") {
        stream_tracker.follow(&sink_pad, writer_gen);
    }

    // Appsink callback: extract PCM and forward to ALSA writer
    appsink.set_callbacks(
        gst_app::AppSinkCallbacks::builder()
            .new_sample(move |sink| {
                let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                let buffer = sample.buffer().ok_or(gst::FlowError::Error)?;
                let caps = sample.caps().ok_or(gst::FlowError::Error)?;
                let format = parse_pcm_format(caps).ok_or(gst::FlowError::Error)?;

                let map = buffer.map_readable().map_err(|_| gst::FlowError::Error)?;
                let data = map.as_slice().to_vec();
                let generation = stream_tracker.generation();

                send_chunk(
                    &writer_tx,
                    AudioChunk {
                        data,
                        format,
                        generation,
                    },
                    &sink_closing,
                    WRITER_SEND_POLL,
                )
                .map(|_| gst::FlowSuccess::Ok)
            })
            .build(),
    );

    Ok((pipe, u_vol, n_vol))
}

// ── Device enumeration ─────────────────────────────────────────────────

/// Enumerate ALSA hardware devices. Does NOT use the audio pipeline,
/// so it is safe to call from any thread.
pub fn list_alsa_devices() -> Result<Vec<AudioDevice>, String> {
    list_alsa_devices_inner()
}

fn list_alsa_devices_inner() -> Result<Vec<AudioDevice>, String> {
    gst::init().map_err(|e| format!("GStreamer init failed: {e}"))?;
    let monitor = gst::DeviceMonitor::new();
    let caps = gst::Caps::new_empty_simple("audio/x-raw");
    monitor.add_filter(Some("Audio/Sink"), Some(&caps));
    monitor
        .start()
        .map_err(|e| format!("Failed to start device monitor: {e}"))?;

    // GStreamer 1.28+ starts providers async, so devices() may initially be empty.
    // On older versions start() blocks and devices are available immediately.
    let devices = {
        let mut devs = monitor.devices();
        let mut waited = 0u32;
        while devs.is_empty() && waited < 2000 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            devs = monitor.devices();
            waited += 100;
        }
        devs
    };

    monitor.stop();

    log::debug!(
        "[list_alsa_devices] DeviceMonitor found {} devices",
        devices.len()
    );

    let mut result = Vec::new();
    for dev in &devices {
        let Some(props) = dev.properties() else {
            continue;
        };

        let api = props.get::<String>("device.api").unwrap_or_default();
        if api != "alsa" {
            continue;
        }

        let path = props.get::<String>("api.alsa.path").ok().or_else(|| {
            let card = props.get::<String>("alsa.card").ok()?;
            let dev_num = props.get::<String>("alsa.device").ok()?;
            Some(format!("hw:{card},{dev_num}"))
        });

        if let Some(path) = path {
            let name = dev.display_name().to_string();
            log::debug!("[list_alsa_devices] found: '{}' -> {}", name, path);
            result.push(AudioDevice { id: path, name });
        }
    }

    log::debug!("[list_alsa_devices] returning {} devices", result.len());
    Ok(result)
}

/// Gapless (2b architecture) needs the `concat` element. The chain is legacy
/// `uridecodebin` then a per-branch `queue` then `concat`, which handle Tidal
/// `data:application/dash+xml` on any GStreamer with the legacy dash demuxer
/// (no GStreamer 1.24 or uridecodebin3 requirement). `concat` ships in
/// coreelements, so this is effectively always true.
pub fn gapless_supported() -> bool {
    gst::ElementFactory::find("concat").is_some()
}

#[cfg(test)]
mod proxy_source_tests {
    #[cfg(target_os = "linux")]
    mod clock_wait;
    mod dash_segments;
    #[cfg(target_os = "linux")]
    mod exclusive_writer;
    mod local_tracks;
    #[cfg(target_os = "linux")]
    mod pre_roll;
    #[cfg(target_os = "linux")]
    mod video_streams;

    use super::*;
    use sone_net::proxy::{BlockReason, Capability, HostCaps, Route};

    #[test]
    fn the_probe_reports_the_registry_not_the_stand_in() {
        let probed = probe_host_caps();
        let (major, minor, micro, _nano) = gst::version();

        // The stand-in claims exactly the version floor, so asserting a
        // plausible version would pass against it. Assert the real one.
        assert_eq!(
            probed.gst_version,
            (major, minor, micro),
            "probe must report the linked GStreamer, not an assumption"
        );
        assert_eq!(
            probed.has_dashdemux,
            gst::ElementFactory::find("dashdemux").is_some()
        );
        assert_eq!(
            probed.has_curlhttpsrc,
            gst::ElementFactory::find("curlhttpsrc").is_some()
        );
    }

    fn http_proxy() -> sone_net::ProxySettings {
        sone_net::ProxySettings {
            enabled: true,
            proxy_type: sone_net::ProxyType::Http,
            host: "proxy.example".into(),
            port: 3128,
            username: None,
            password: None,
        }
    }

    #[test]
    fn a_usable_proxy_routes_both_tiers_identically() {
        let p = AudioProxy::new(http_proxy(), HostCaps::assume_all_present());
        let lossy = p
            .route_for(Capability::Lossy)
            .expect("lossy is routable here");
        let dash = p
            .route_for(Capability::Dash)
            .expect("dash is routable here");
        // They share one scheme arm, so when both succeed they are the same
        // value. This test exists to catch the day that stops being true.
        assert_eq!(lossy, dash);
        assert!(matches!(lossy, Route::Via { .. }));
    }

    #[test]
    fn a_tier_that_cannot_be_proxied_is_an_error_not_a_direct_route() {
        // The defect this type exists to prevent: collapsing "blocked" into
        // "no proxy" lets a refused tier stream on the user's own address.
        let mut caps = HostCaps::assume_all_present();
        caps.has_dashdemux = false;
        let p = AudioProxy::new(http_proxy(), caps);

        assert!(matches!(
            p.route_for(Capability::Dash),
            Err(BlockReason { .. })
        ));
        assert!(
            p.route_for(Capability::Lossy).is_ok(),
            "lossy proxies fine here and must keep playing"
        );
    }

    #[test]
    fn settings_that_form_no_plan_are_an_error_not_a_direct_route() {
        let mut bad = http_proxy();
        bad.port = 0;
        let p = AudioProxy::new(bad, HostCaps::assume_all_present());
        for c in [Capability::Lossy, Capability::Dash] {
            assert!(matches!(p.route_for(c), Err(BlockReason { .. })));
        }
    }

    #[test]
    fn a_disabled_proxy_routes_directly_and_is_never_an_error() {
        let mut off = http_proxy();
        off.enabled = false;
        let p = AudioProxy::new(off, HostCaps::assume_all_present());
        for c in [Capability::Lossy, Capability::Dash] {
            assert_eq!(
                p.route_for(c).expect("direct is not a refusal"),
                Route::NoProxy
            );
        }
    }

    use sone_net::proxy::Creds;

    fn make(name: &str) -> Option<gst::Element> {
        let _ = gst::init();
        gst::ElementFactory::make(name).build().ok()
    }

    fn via(creds: Option<Creds>) -> Route {
        Route::Via {
            uri: "http://proxy.example:3128".into(),
            creds,
        }
    }

    #[test]
    fn both_credential_properties_are_set_together() {
        let src = make("souphttpsrc").expect("souphttpsrc is a base dependency");
        apply_route_to_source(
            &src,
            &via(Some(Creds {
                user: "bob".into(),
                pass: String::new(),
            })),
        );
        // This element normalizes the URI through GstUri on write, so the
        // readback gains a trailing slash. Measured, not assumed.
        assert_eq!(
            src.property::<Option<String>>("proxy").as_deref(),
            Some("http://proxy.example:3128/")
        );
        // It authenticates only when it has both properties, so an empty
        // password must still produce a pair rather than half of one.
        assert_eq!(
            src.property::<Option<String>>("proxy-id").as_deref(),
            Some("bob")
        );
        assert_eq!(
            src.property::<Option<String>>("proxy-pw").as_deref(),
            Some("")
        );
    }

    #[test]
    fn the_curl_source_receives_the_uri_byte_exact() {
        let Some(src) = make("curlhttpsrc") else {
            panic!("curlhttpsrc missing: it is a declared dependency of this app");
        };
        // Unlike souphttpsrc this one does not rewrite the value, so it is the
        // element that proves the port survives. Port 80 reaching libcurl
        // without its port is the original defect: libcurl then dials 1080.
        apply_route_to_source(
            &src,
            &Route::Via {
                uri: "http://127.0.0.1:80".into(),
                creds: None,
            },
        );
        assert_eq!(
            src.property::<Option<String>>("proxy").as_deref(),
            Some("http://127.0.0.1:80")
        );
    }

    #[test]
    fn a_noproxy_route_leaves_the_source_alone() {
        let src = make("souphttpsrc").expect("souphttpsrc is a base dependency");
        apply_route_to_source(&src, &Route::NoProxy);
        // This element's `proxy` defaults to an empty string, not NULL.
        assert!(src
            .property::<Option<String>>("proxy")
            .unwrap_or_default()
            .is_empty());
    }

    #[test]
    fn the_curl_source_gets_a_bounded_timeout_and_retry_count() {
        let Some(src) = make("curlhttpsrc") else {
            panic!("curlhttpsrc missing: it is a declared dependency of this app");
        };
        // Left at 0 and -1 a dead-but-reachable proxy produces no bus error at
        // all: playback stalls and nothing can be reported. Both are `gint` on
        // 1.24 and 1.26 alike — a `u32` panics on the streaming thread.
        apply_route_to_source(&src, &via(None));
        assert_eq!(src.property::<i32>("timeout"), 15);
        assert_eq!(src.property::<i32>("retries"), 3);
    }

    #[test]
    fn a_source_without_proxy_properties_is_left_untouched() {
        let src = make("dataurisrc").expect("dataurisrc is a base dependency");
        // The manifest for high-resolution audio arrives as a `data:` URI, and
        // the hook does see this element. `set_property` panics on a property
        // an element lacks, so the factory filter is load-bearing.
        apply_route_to_source(&src, &via(None));
    }

    #[test]
    fn the_autoplugged_https_source_is_one_we_can_configure() {
        let _ = gst::init();
        // If this is ever false on a supported host, the build sites refuse and
        // the user is told -- rather than streaming direct through a source
        // whose `proxy` property was never set because we did not recognise it.
        assert!(
            http_source_is_configurable(),
            "the winning https source is outside HTTP_SOURCE_FACTORIES"
        );
    }

    #[test]
    fn the_curl_source_is_promoted_only_while_credentials_are_in_use() {
        let _ = gst::init();
        let Some(curl) = gst::ElementFactory::find("curlhttpsrc") else {
            panic!("curlhttpsrc missing: it is a declared dependency of this app");
        };
        let original = curl.rank();

        promote_curl_source(
            &via(Some(Creds {
                user: "bob".into(),
                pass: "hunter2".into(),
            })),
            Some(original),
        );
        assert!(gst::ElementFactory::find("curlhttpsrc").unwrap().rank() > original);

        // Without credentials the soup source is correct: it handles more
        // authentication schemes and ignores an ambient `no_proxy`.
        promote_curl_source(&via(None), Some(original));
        assert_eq!(
            gst::ElementFactory::find("curlhttpsrc").unwrap().rank(),
            original,
            "rank must return to its pristine value, not merely go down"
        );

        promote_curl_source(&Route::NoProxy, Some(original));
        assert_eq!(
            gst::ElementFactory::find("curlhttpsrc").unwrap().rank(),
            original
        );
    }

    #[test]
    fn a_blocked_tier_yields_no_route_to_hand_a_pipeline() {
        // The contract the build sites rely on: when a tier is refused there is
        // no `Route` value at all, so there is nothing to accidentally apply.
        let mut caps = HostCaps::assume_all_present();
        caps.has_dashdemux = false;
        let p = AudioProxy::new(http_proxy(), caps);

        let err = p
            .route_for(capability_of(true))
            .expect_err("dash must be refused without the legacy demuxer");
        assert!(
            !err.cause.is_empty(),
            "a refusal must carry a reason to show"
        );

        p.route_for(capability_of(false))
            .expect("lossy must still play");
    }

    #[test]
    fn the_dash_flag_is_not_inverted_on_the_way_to_a_capability() {
        // Both build sites derive the flag from this one prefix and hand the
        // result to `capability_of`. Inverting it there is silent: the refusals
        // still fire, just for the wrong tier, so hi-res would stream direct on
        // a host where only lossy is routable.
        let dash_uri = "data:application/dash+xml;base64,PE1QRD4=";
        let lossy_uri = "https://audio.example/track.flac";

        assert!(dash_uri.starts_with("data:application/dash"));
        assert!(!lossy_uri.starts_with("data:application/dash"));

        assert_eq!(
            capability_of(dash_uri.starts_with("data:application/dash")),
            Capability::Dash
        );
        assert_eq!(
            capability_of(lossy_uri.starts_with("data:application/dash")),
            Capability::Lossy
        );
    }

    #[test]
    fn the_pipeline_hook_configures_a_source_added_after_it_was_installed() {
        let _ = gst::init();
        // The hook is the whole containment mechanism for both build sites, and
        // it runs on the streaming thread where a failure is invisible. Adding
        // the source *after* the connect is the case that matters: every real
        // source appears long after the pipeline is built.
        let pipe = gst::Pipeline::new();
        watch_pipeline_sources(
            &pipe,
            via(Some(Creds {
                user: "bob".into(),
                pass: "hunter2".into(),
            })),
        );

        let src = make("souphttpsrc").expect("souphttpsrc is a base dependency");
        let bin = gst::Bin::new();
        bin.add(&src).expect("bin accepts the source");
        // Nested, so this also proves the signal reaches through a sub-bin --
        // which is how an adaptive demuxer's segment source actually arrives.
        pipe.add(&bin).expect("pipeline accepts the bin");

        assert_eq!(
            src.property::<Option<String>>("proxy").as_deref(),
            Some("http://proxy.example:3128/"),
            "a source added after the hook was installed must still be routed"
        );
        assert_eq!(
            src.property::<Option<String>>("proxy-id").as_deref(),
            Some("bob")
        );
    }

    #[test]
    fn a_stale_pipeline_is_refused_before_the_next_branch_is_prerolled() {
        let _ = gst::init();
        // `SetProxySettings` bumps the generation and only then queues the
        // rebuild on the self-sender, so a `SetNextTrack` landing in that gap is
        // served by the pipeline that is about to be replaced — whose hook still
        // applies the route the user just left. The refusal therefore has to
        // come before `attach_next_bin`, which prerolls up to fifteen seconds of
        // the next track.
        let Some(concat) = make("concat") else {
            panic!("concat ships in coreelements, and gapless is gated on it");
        };
        let pipeline = gst::Pipeline::new();
        pipeline.add(&concat).expect("pipeline accepts concat");

        let next_bin: Arc<Mutex<Option<NextBinState>>> = Arc::new(Mutex::new(None));
        let audio_proxy = Arc::new(Mutex::new(AudioProxy::new(
            sone_net::ProxySettings::default(),
            HostCaps::assume_all_present(),
        )));
        let route_generation = Arc::new(AtomicU64::new(7));
        let (tx, rx) = mpsc::channel::<AttachJob>();
        let executor = {
            let next_bin = Arc::clone(&next_bin);
            let route_generation = Arc::clone(&route_generation);
            std::thread::spawn(move || {
                run_attach_executor(
                    rx,
                    next_bin,
                    audio_proxy,
                    route_generation,
                    LocalMedia::default(),
                )
            })
        };

        // A file that does not exist: nothing is fetched, and the preroll
        // failing changes nothing here — `attach_next_bin` reports Ok once the
        // branch is linked into the pipeline.
        let job = |build_generation: u64, track_id: u64| AttachJob::Attach {
            pipeline: pipeline.clone(),
            concat: concat.clone(),
            build_generation,
            uri: "file:///nonexistent/sone-gapless-guard.flac".into(),
            is_dash: false,
            track_id,
            qid: track_id.to_string(),
            norm_gain: 1.0,
            replay_gain: f64::NAN,
            peak_amplitude: f64::NAN,
        };

        // The first job carries the current generation and must attach. Without
        // it a refusal proves nothing: a branch that could not be built here at
        // all would leave the same empty pipeline behind.
        tx.send(job(7, 1)).expect("the executor is running");
        tx.send(job(6, 2)).expect("the executor is running");
        drop(tx);
        executor
            .join()
            .expect("the executor thread finishes with the sender");

        let armed = next_bin
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
            .expect("the current-generation job must arm the slot");
        assert_eq!(
            armed.track_id, 1,
            "a job stamped with an older pipeline must not take the slot"
        );
        assert_eq!(
            pipeline.children().len(),
            3,
            "the stale job must add nothing: concat plus one branch (a \
             uridecodebin and its queue) is everything that may be here"
        );

        detach_bin(&pipeline, &concat, &armed.bin, &armed.branch_queue);
    }

    #[test]
    fn a_settings_change_that_alters_the_route_requires_a_rebuild() {
        let caps = HostCaps::assume_all_present();
        let off = AudioProxy::new(
            sone_net::ProxySettings {
                enabled: false,
                ..http_proxy()
            },
            caps,
        );
        let on = AudioProxy::new(http_proxy(), caps);
        assert!(
            audio_route_differs(&off, &on),
            "off -> proxied must force a rebuild"
        );
    }

    #[test]
    fn off_to_blocked_is_detected_as_a_change() {
        // The comparison a bare `Route` cannot make: both sides would spell
        // themselves `NoProxy`, so a route-equality test reports "no change"
        // and the direct stream continues.
        let caps = HostCaps::assume_all_present();
        let off = AudioProxy::new(
            sone_net::ProxySettings {
                enabled: false,
                ..http_proxy()
            },
            caps,
        );
        let blocked = AudioProxy::new(
            sone_net::ProxySettings {
                port: 0,
                ..http_proxy()
            },
            caps,
        );
        assert!(
            audio_route_differs(&off, &blocked),
            "off -> blocked must force a teardown, not be mistaken for no change"
        );
    }

    #[test]
    fn one_blocked_configuration_to_a_different_one_is_still_a_change() {
        // On any host below GStreamer 1.26.10 -- every non-Flatpak target in the
        // spec's table -- `route(Lossy)` is permanently Err for every credentialed
        // proxy. A comparison that treats two refusals as equal would let a user
        // switch from proxy A to proxy B mid-track and keep streaming through A.
        let mut caps = HostCaps::assume_all_present();
        caps.gst_version = (1, 24, 2);
        let with_creds = |host: &str| sone_net::ProxySettings {
            username: Some("bob".into()),
            password: Some("hunter2".into()),
            host: host.into(),
            ..http_proxy()
        };
        let a = AudioProxy::new(with_creds("proxy-a.example"), caps);
        let b = AudioProxy::new(with_creds("proxy-b.example"), caps);
        assert!(
            a.route_for(Capability::Lossy).is_err(),
            "precondition: lossy is gated below 1.26.10 when credentials are present"
        );
        // `BlockReason` carries no host, so the two Lossy refusals are byte
        // identical -- it is the `Dash` arm that catches this, which is exactly
        // why both capabilities have to be compared. A single-capability check
        // on `Lossy` would report "no change" and keep streaming through A.
        assert!(
            audio_route_differs(&a, &b),
            "a different blocked configuration is still a change"
        );
    }

    #[test]
    fn an_ambient_bypass_list_at_launch_blocks_audio_until_restart() {
        // `curlhttpsrc` reads `no_proxy` when the element is constructed and
        // forwards it as CURLOPT_NOPROXY, which overrides the `proxy` property
        // we set -- measured going direct. The variable can only be removed
        // before GTK threads exist, so within this session the honest answer
        // is to refuse and say why.
        let caps = HostCaps::assume_all_present();
        let p = AudioProxy::new(http_proxy(), caps).with_launch_bypass(true);

        for c in [Capability::Lossy, Capability::Dash] {
            let err = p.route_for(c).expect_err("a bypass list must block audio");
            assert!(
                err.cause.contains("restart"),
                "the reason must tell the user what to do, got: {}",
                err.cause
            );
        }
    }

    #[test]
    fn a_bypass_list_is_irrelevant_when_the_proxy_is_off() {
        // Direct means the system's own configuration applies -- including its
        // bypass list. Refusing here would break playback for a user who is not
        // proxying at all.
        let mut off = http_proxy();
        off.enabled = false;
        let p = AudioProxy::new(off, HostCaps::assume_all_present()).with_launch_bypass(true);
        for c in [Capability::Lossy, Capability::Dash] {
            assert_eq!(
                p.route_for(c).expect("direct is unaffected"),
                Route::NoProxy
            );
        }
    }

    /// Serves `body` to every connection until the test process exits. Sends
    /// `Accept-Ranges: none` so the source never splits the download, and
    /// handles repeat connections because the plugged HTTP source may differ
    /// (a parallel test promotes curlhttpsrc process-wide).
    fn serve_once_per_connection(body: Vec<u8>) -> u16 {
        use std::io::{BufRead, BufReader, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().expect("local addr").port();
        let body = Arc::new(body);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let body = Arc::clone(&body);
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(&stream);
                    let mut line = String::new();
                    while reader.read_line(&mut line).map(|n| n > 2).unwrap_or(false) {
                        line.clear();
                    }
                    let mut stream = &stream;
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: audio/flac\r\nContent-Length: {}\r\n\
                         Accept-Ranges: none\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(&body);
                });
            }
        });
        port
    }

    #[test]
    fn a_progressive_stream_buffers_past_the_old_two_megabyte_cap() {
        let _ = gst::init();

        // White noise barely compresses, so 40 s at 192 kHz is ~46 MB: well
        // past both the old 2 MB cap and 25 s of uncompressed 24/192.
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("noise.flac");
        let encode = gst::parse::launch(&format!(
            "audiotestsrc wave=white-noise num-buffers=7500 ! audioconvert ! \
             audio/x-raw,rate=192000,channels=2 ! flacenc ! filesink location={}",
            path.display()
        ))
        .expect("encode pipeline");
        encode.set_state(gst::State::Playing).expect("encode plays");
        let bus = encode.bus().expect("bus");
        let msg = bus
            .timed_pop_filtered(
                gst::ClockTime::from_seconds(60),
                &[gst::MessageType::Eos, gst::MessageType::Error],
            )
            .expect("encode finishes");
        assert!(
            matches!(msg.view(), gst::MessageView::Eos(_)),
            "encode failed: {msg:?}"
        );
        encode.set_state(gst::State::Null).ok();

        let port = serve_once_per_connection(std::fs::read(&path).expect("read flac"));
        let pipeline = gst::Pipeline::new();
        let udb = make_stream_decodebin(
            &format!("http://127.0.0.1:{port}/noise.flac"),
            &LocalMedia::default(),
        )
        .expect("stream decodebin");
        let sink = gst::ElementFactory::make("fakesink")
            .property("sync", true)
            .build()
            .expect("fakesink");
        pipeline.add_many([&udb, &sink]).expect("add");
        let sink_pad = sink.static_pad("sink").expect("sink pad");
        udb.connect_pad_added(move |_, pad| {
            if !sink_pad.is_linked() {
                let _ = pad.link(&sink_pad);
            }
        });
        pipeline.set_state(gst::State::Paused).expect("pause");

        const WANT: u32 = 25 * 1_152_000;
        let mut level = 0u32;
        let mut queue = None;
        for _ in 0..150 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            queue = udb
                .downcast_ref::<gst::Bin>()
                .expect("uridecodebin is a bin")
                .iterate_recurse()
                .into_iter()
                .flatten()
                .find(|e| e.factory().is_some_and(|f| f.name() == "queue2"));
            if let Some(q) = &queue {
                level = q.property::<u32>("current-level-bytes");
                if level >= WANT {
                    break;
                }
            }
        }
        let max_bytes = queue
            .as_ref()
            .map(|q| q.property::<u32>("max-size-bytes"))
            .unwrap_or(0);
        pipeline.set_state(gst::State::Null).ok();

        assert!(level >= WANT, "queue2 held only {level} bytes");
        assert_eq!(max_bytes, STREAM_BUFFER_SIZE_BYTES as u32);
    }

    #[test]
    fn a_branch_holds_a_few_seconds_of_decoded_audio() {
        gst::init().expect("gst init");
        let pipeline = gst::Pipeline::new();
        let source = gst::ElementFactory::make("audiotestsrc")
            .build()
            .expect("audiotestsrc");
        let queue = make_branch_queue().expect("branch queue");
        let sink = gst::ElementFactory::make("fakesink")
            .build()
            .expect("fakesink");
        pipeline
            .add_many([&source, &queue, &sink])
            .expect("add elements");
        gst::Element::link_many([&source, &queue, &sink]).expect("link elements");
        let (full_sender, full_receiver) = std::sync::mpsc::channel();
        queue.connect("overrun", false, move |_| {
            let _ = full_sender.send(());
            None
        });

        pipeline.set_state(gst::State::Paused).expect("pause");
        full_receiver
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("the queue fills");
        let level_ns = queue.property::<u64>("current-level-time");
        pipeline.set_state(gst::State::Null).ok();

        let level_secs = level_ns / 1_000_000_000;
        assert!((2..=4).contains(&level_secs), "{level_secs} s");
    }

    fn test_chunk(generation: u64) -> AudioChunk {
        AudioChunk {
            data: vec![0; 8],
            format: PcmFormat {
                sample_rate: 44_100,
                channels: 2,
                gst_format: "S16LE".into(),
                bytes_per_sample: 2,
            },
            generation,
        }
    }

    /// Runs `f` on its own thread so a regression that blocks fails the test
    /// instead of hanging the suite.
    fn within<T: Send + 'static>(
        limit: std::time::Duration,
        f: impl FnOnce() -> T + Send + 'static,
    ) -> T {
        let (done_tx, done_rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = done_tx.send(f());
        });
        done_rx
            .recv_timeout(limit)
            .expect("still blocked past the limit")
    }

    #[test]
    fn a_chunk_send_gives_up_once_the_sink_is_closing() {
        let (tx, _rx) = crossbeam_channel::bounded::<WriterCommand>(1);
        tx.send(WriterCommand::Flush).unwrap();
        let closing = Arc::new(AtomicBool::new(false));
        let close = Arc::clone(&closing);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(100));
            close.store(true, Ordering::Release);
        });
        let result = within(std::time::Duration::from_secs(2), move || {
            send_chunk(&tx, test_chunk(1), &closing, WRITER_SEND_POLL)
        });
        assert_eq!(result, Err(gst::FlowError::Flushing));
    }

    #[derive(Default)]
    struct RecordingSink(Mutex<Vec<String>>);

    impl EventSink for RecordingSink {
        fn emit_json(&self, event: &str, _payload: String) {
            self.0.lock().unwrap().push(event.to_string());
        }
    }

    #[cfg(target_os = "linux")]
    fn spawn_null_writer(
        reservation: Option<DeviceReservation>,
        event_sink: Arc<dyn EventSink>,
        tearing_down: CurrentCloseFlag,
        track_end: TrackEndClaim,
    ) -> AlsaWriterParts {
        spawn_test_writer(
            "null",
            reservation,
            None,
            &WriterState::default(),
            event_sink,
            tearing_down,
            track_end,
        )
    }

    #[cfg(target_os = "linux")]
    #[derive(Default)]
    struct WriterState {
        frames_written: Arc<AtomicU64>,
        writer_gen: Arc<AtomicU64>,
        paused: Arc<AtomicBool>,
        is_seek_pending: Arc<AtomicBool>,
        stop: Arc<AtomicBool>,
        pre_roll_millis: Arc<AtomicU32>,
        is_video_active: Arc<AtomicBool>,
    }

    #[cfg(target_os = "linux")]
    fn spawn_test_writer(
        device: &str,
        reservation: Option<DeviceReservation>,
        clock_probe: Option<Box<dyn ClockLockProbe>>,
        state: &WriterState,
        event_sink: Arc<dyn EventSink>,
        tearing_down: CurrentCloseFlag,
        track_end: TrackEndClaim,
    ) -> AlsaWriterParts {
        let initial_format = PcmFormat {
            sample_rate: 48_000,
            channels: 2,
            gst_format: "S32LE".into(),
            bytes_per_sample: 4,
        };
        spawn_alsa_writer(
            device,
            reservation,
            clock_probe,
            Arc::clone(&state.pre_roll_millis),
            &initial_format,
            Arc::clone(&event_sink),
            tearing_down,
            track_end,
            Arc::clone(&state.frames_written),
            Arc::default(),
            Arc::clone(&state.writer_gen),
            Arc::clone(&state.paused),
            Arc::clone(&state.is_video_active),
            Arc::clone(&state.is_seek_pending),
            Arc::clone(&state.stop),
            false,
            Arc::new(AtomicU32::new(1.0_f32.to_bits())),
            Arc::new(SignalPathTracker::new(event_sink)),
            Arc::default(),
            Arc::default(),
        )
        .unwrap()
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_writer_that_outlives_its_pipeline_reports_only_the_current_track() {
        let sink = Arc::new(RecordingSink::default());
        let event_sink: Arc<dyn EventSink> = sink.clone();
        let current_flag = CurrentCloseFlag::default();
        let (tx, handle, format, ..) = spawn_null_writer(
            None,
            event_sink,
            current_flag.clone(),
            TrackEndClaim::default(),
        );
        let finished_count = || {
            let events = sink.0.lock().unwrap();
            events
                .iter()
                .filter(|name| *name == "track-finished")
                .count()
        };
        let wait_for_finished = |count: usize| {
            let deadline = std::time::Instant::now() + TEST_LIMIT;
            while finished_count() < count {
                assert!(
                    std::time::Instant::now() < deadline,
                    "track {count} never finished"
                );
                std::thread::yield_now();
            }
        };
        let finish_track = |close_flag: PipelineCloseFlag, generation: u64| {
            tx.send(WriterCommand::Data(AudioChunk {
                data: vec![0; 8],
                format: format.clone(),
                generation,
            }))
            .unwrap();
            tx.send(WriterCommand::EndOfTrack {
                ending: TrackEnding::Finished,
                generation,
                close_flag,
            })
            .unwrap();
        };

        let old_flag = current_flag.flag();
        finish_track(old_flag.clone(), 0);
        wait_for_finished(1);

        current_flag.close();
        current_flag.begin_next_pipeline();
        finish_track(current_flag.flag(), 1);
        wait_for_finished(2);

        finish_track(old_flag, 2);
        tx.send(WriterCommand::Shutdown).unwrap();
        handle.join().unwrap();
        assert_eq!(finished_count(), 2);
    }

    const TEST_SHUTDOWN: std::time::Duration = std::time::Duration::from_millis(200);
    const TEST_LIMIT: std::time::Duration = std::time::Duration::from_millis(2200);

    #[test]
    fn a_writer_that_takes_shutdown_is_joined() {
        let (tx, rx) = crossbeam_channel::bounded::<WriterCommand>(4);
        let handle = std::thread::spawn(move || {
            while let Ok(cmd) = rx.recv() {
                if let WriterCommand::Shutdown = cmd {
                    break;
                }
            }
        });
        let left = within(TEST_LIMIT, move || {
            let paused = AtomicBool::new(false);
            let stop = Arc::new(AtomicBool::new(false));
            shutdown_writer(Some(tx), Some(handle), Some(stop), &paused, TEST_SHUTDOWN)
        });
        assert!(left.is_none(), "a writer that took Shutdown must be joined");
    }

    #[test]
    fn a_writer_behind_a_full_queue_exits_on_its_stop_flag() {
        let (tx, rx) = crossbeam_channel::bounded::<WriterCommand>(1);
        tx.send(WriterCommand::Flush).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            let _rx = rx;
            while !seen.load(Ordering::Acquire) {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        });
        let left = within(TEST_LIMIT, move || {
            let paused = AtomicBool::new(false);
            shutdown_writer(Some(tx), Some(handle), Some(stop), &paused, TEST_SHUTDOWN)
        });
        assert!(
            left.is_none(),
            "the stop flag must end a writer the queue can't reach"
        );
    }

    #[test]
    fn a_paused_writer_still_exits() {
        let (tx, rx) = crossbeam_channel::bounded::<WriterCommand>(4);
        let paused = Arc::new(AtomicBool::new(true));
        let spinning = Arc::clone(&paused);
        let handle = std::thread::spawn(move || {
            while spinning.load(Ordering::Acquire) {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            while let Ok(cmd) = rx.recv() {
                if let WriterCommand::Shutdown = cmd {
                    break;
                }
            }
        });
        let left = within(TEST_LIMIT, move || {
            shutdown_writer(Some(tx), Some(handle), None, &paused, TEST_SHUTDOWN)
        });
        assert!(
            left.is_none(),
            "shutdown must unpause the writer so it reads Shutdown"
        );
    }

    #[test]
    fn a_writer_that_takes_shutdown_but_never_exits_is_handed_back_in_time() {
        let (tx, rx) = crossbeam_channel::bounded::<WriterCommand>(4);
        let release = Arc::new(std::sync::Barrier::new(2));
        let held = Arc::clone(&release);
        let handle = std::thread::spawn(move || {
            while let Ok(cmd) = rx.recv() {
                if let WriterCommand::Shutdown = cmd {
                    held.wait();
                    break;
                }
            }
        });
        let left = within(TEST_LIMIT, move || {
            let paused = AtomicBool::new(false);
            shutdown_writer(Some(tx), Some(handle), None, &paused, TEST_SHUTDOWN)
        });
        let left = left.expect("a writer that never exits must be handed back, not joined");
        release.wait();
        left.join().unwrap();
    }

    #[test]
    fn a_wedged_writer_is_handed_back_in_time() {
        let (tx, rx) = crossbeam_channel::bounded::<WriterCommand>(4);
        let release = Arc::new(std::sync::Barrier::new(2));
        let held = Arc::clone(&release);
        let handle = std::thread::spawn(move || {
            let _rx = rx;
            held.wait();
        });
        let left = within(TEST_LIMIT, move || {
            let paused = AtomicBool::new(false);
            let stop = Arc::new(AtomicBool::new(false));
            shutdown_writer(Some(tx), Some(handle), Some(stop), &paused, TEST_SHUTDOWN)
        });
        let left = left.expect("a wedged writer must be handed back, not joined");
        release.wait();
        left.join().unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn resume_retry_returns_once_the_device_comes_back() {
        let stop = AtomicBool::new(false);
        let mut tries = 0;
        let outcome = retry_resume(
            || {
                tries += 1;
                if tries <= 3 {
                    Err(libc::EAGAIN)
                } else {
                    Ok(())
                }
            },
            &stop,
        );
        assert_eq!(outcome, ResumeOutcome::Resumed);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn resume_retry_ends_when_the_writer_is_stopped() {
        let stop = Arc::new(AtomicBool::new(false));
        let setter = Arc::clone(&stop);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(50));
            setter.store(true, Ordering::Release);
        });
        let outcome = within(std::time::Duration::from_secs(1), move || {
            retry_resume(|| Err(libc::EAGAIN), &stop)
        });
        assert_eq!(outcome, ResumeOutcome::Stopped);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn resume_retry_fails_on_other_errors() {
        let stop = AtomicBool::new(false);
        assert_eq!(
            retry_resume(|| Err(libc::EIO), &stop),
            ResumeOutcome::Failed
        );
    }

    #[test]
    fn lingering_writers_that_finish_are_reaped_early() {
        let mut lingering = vec![std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(50));
        })];
        let started = std::time::Instant::now();
        reap_lingering_writers(&mut lingering, std::time::Duration::from_secs(1));
        assert!(lingering.is_empty(), "a finished writer must be reaped");
        assert!(
            started.elapsed() < std::time::Duration::from_secs(1),
            "reaping must not wait out the deadline once every writer is done"
        );
    }

    #[test]
    fn lingering_writer_still_running_at_the_deadline_is_kept() {
        let release = Arc::new(std::sync::Barrier::new(2));
        let held = Arc::clone(&release);
        let mut lingering = vec![std::thread::spawn(move || {
            held.wait();
        })];
        let started = std::time::Instant::now();
        reap_lingering_writers(&mut lingering, std::time::Duration::from_millis(200));
        assert_eq!(
            lingering.len(),
            1,
            "a writer still running must be kept, not joined"
        );
        assert!(started.elapsed() >= std::time::Duration::from_millis(200));
        release.wait();
        lingering.pop().unwrap().join().unwrap();
    }

    /// A seek bumps the generation while the pipeline keeps running. Giving up
    /// there returns Flushing, which pauses the stream for good if the seek
    /// then fails — so a slow writer is waited for until teardown.
    #[test]
    fn a_chunk_send_keeps_waiting_through_a_seek() {
        let (tx, rx) = crossbeam_channel::bounded::<WriterCommand>(1);
        tx.send(WriterCommand::Flush).unwrap();
        let reader = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(150));
            let _ = rx.recv();
            let _ = rx.recv();
        });
        let closing = Arc::new(AtomicBool::new(false));
        let result = within(std::time::Duration::from_secs(2), move || {
            send_chunk(&tx, test_chunk(1), &closing, WRITER_SEND_POLL)
        });
        assert_eq!(result, Ok(()));
        reader.join().unwrap();
    }

    #[test]
    fn a_chunk_send_to_a_gone_writer_is_an_error() {
        let (tx, rx) = crossbeam_channel::bounded::<WriterCommand>(1);
        drop(rx);
        let closing = AtomicBool::new(false);
        assert_eq!(
            send_chunk(&tx, test_chunk(1), &closing, WRITER_SEND_POLL),
            Err(gst::FlowError::Error)
        );
    }
}
