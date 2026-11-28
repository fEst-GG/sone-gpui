//! Invariants about where certain code may appear. Cheap, and they catch the
//! classes of regression that runtime tests structurally cannot: a test can
//! observe what a proxied client *does*, but not that a second, unproxied one
//! was built somewhere else in the tree.
//!
//! Known limits of these guards, so nobody mistakes them for more than they are:
//!
//! - The exemptions are keyed on **basename**, not path. A future
//!   `sone-gpui/src/settings/proxy_http.rs` or `sone-gpui/src/main_window/main.rs`
//!   would inherit the exemption from anywhere in the tree, and the tree already
//!   has duplicate basenames (`mod.rs` many times over). Tighten to a full
//!   relative path the day a second file wants one of these names.
//! - Only `crates/*/src/` is scanned. Any crate's `tests/` and any build script
//!   are unguarded; a stray client built in a test helper would not be caught.
//! - This is substring matching over source text, not parsing. It raises the
//!   cost of a bypass; it does not make one impossible.
//! - `the_mirrored_reqwest_major_version_is_still_what_we_pin` matches the
//!   literal `0.13`, so pinning the dependency exactly (`version = "0.13.5"`)
//!   fails it spuriously. Red rather than green, so it is safe — just noisy,
//!   and the fix is to widen the match when someone actually pins that way.
//! - The `audio.rs` pair (`audio_does_not_decide_proxy_policy_for_itself`,
//!   `the_proxy_hook_is_attached_once_per_pipeline`) reads only the half of the
//!   file above its `#[cfg(test)]`, so the boundary is load-bearing. Moving it
//!   up silently unguards everything below, which is why
//!   `audio_rs_production_source` asserts there is exactly one such attribute
//!   rather than trusting the `find`. Adding a second one fails loudly there.
//! - `the_proxy_hook_is_attached_once_per_pipeline` strips comments before
//!   counting, because a commented decoy defeats a counting guard: a refactor note naming
//!   `watch_pipeline_sources(&pipe, route);` stood in for the deleted call and
//!   the suite stayed green. `without_comments` removes `//` to end of line and
//!   `/* … */` blocks entire — line-granular stripping left both the trailing
//!   `// …` and the block form working, each measured green with a clean
//!   `cargo check` while `build_appsink_pipeline` attached no hook at all.
//! - Its sibling `audio_does_not_decide_proxy_policy_for_itself` is **not**
//!   comment-stripped, and that is a choice rather than an oversight. It is the
//!   only guard covering where proxy policy is decided, so a decoy there would
//!   have nothing behind it; a production doc comment naming `ProxyType::Http`
//!   therefore fails it — red, and fixed by rewording the comment. Red-not-green
//!   was preferred to permitting a decoy in the one guard nothing else backs up.
//! - `the_proxy_hook_is_attached_once_per_pipeline` matches the literal binding
//!   `&pipe`, so a hook threaded through a differently-named variable stops
//!   being counted — but that moves the hooks count alone, so it fails red
//!   against an unchanged `pipelines`. The spelling that moves *both* counts is
//!   `gst::Pipeline::builder()`, and the `pipelines == 2` backstop is what
//!   catches it.

use std::fs;
use std::path::{Path, PathBuf};

fn rust_sources() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in fs::read_dir(dir).expect("read_dir").flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    for crate_dir in list_workspace_crates() {
        walk(&crate_dir.join("src"), &mut out);
    }
    out
}

fn list_workspace_crates() -> Vec<PathBuf> {
    fs::read_dir("..")
        .expect("read_dir crates")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect()
}

fn file_name(p: &Path) -> String {
    p.file_name().unwrap().to_string_lossy().to_string()
}

/// Does `body` mention `ident` as its own path segment?
///
/// Plain `body.contains("Client::new")` is useless here: `TidalClient::new` and
/// `DiscordIpcClient::new` both contain it, and `ScreenSaverProxy::new` (six
/// zbus proxies in `idle_inhibit/dbus.rs`) contains `Proxy::new`. Requiring the
/// preceding byte not to be an identifier character keeps `reqwest::Client::new`
/// and a bare `Client::new` while dropping `SomethingClient::new` — which is
/// the distinction the guards actually care about.
fn mentions_path_segment(body: &str, ident: &str) -> bool {
    body.match_indices(ident).any(|(at, _)| {
        at == 0
            || !body.as_bytes()[..at]
                .last()
                .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
    })
}

/// A guard whose glob matched nothing is worse than no guard, so prove the walk
/// reaches the files every other test in here reasons about — including nested
/// ones, since losing the `is_dir()` recursion would still leave the top-level
/// files of every crate and a green suite while `scrobble/`, `tidal_report/` and
/// every module directory of `sone-gpui` went unscanned. That is exactly where
/// a stray client lives.
#[test]
fn the_source_walk_recurses_and_sees_the_files_these_guards_are_about() {
    let sources = rust_sources();
    assert!(
        sources.len() > 300,
        "source walk found only {} files; the top level of crates/*/src has \
         under 100 and the tree several hundred, so this many means the \
         recursion is gone or the walk is not rooted at crates/",
        sources.len()
    );
    for expected in [
        "main.rs",
        "audio.rs",
        "proxy.rs",
        "proxy_http.rs",
        "lib.rs",
        "tidal_api.rs",
        "crypto.rs",
    ] {
        assert!(
            sources.iter().any(|p| file_name(p) == expected),
            "source walk never reached {expected}; these guards are vacuous"
        );
    }
    // Nested, and one of them three levels deep, so a single-level walk fails.
    for expected in [
        "scrobble/musicbrainz.rs",
        "tidal_report/event.rs",
        "auth/login/pkce.rs",
        "library/favorites_view/tests/updates.rs",
    ] {
        assert!(
            sources
                .iter()
                .any(|p| p.to_string_lossy().replace('\\', "/").ends_with(expected)),
            "source walk never reached {expected}; it is not recursing, so every \
             other guard here silently skips the subdirectories"
        );
    }
}

/// Every `reqwest::Client` in this process must come from `proxy_http.rs`,
/// because a client built anywhere else has no proxy attached and egresses
/// direct — the silent degradation this whole design exists to prevent.
///
/// The import is guarded as well as the call. `use reqwest::Client;` is what
/// makes a bare `Client::new()` compile, so refusing the import is the cheapest
/// place to stop it; the alternative is chasing every spelling
/// (`reqwest::blocking::Client::new`, `ClientBuilder::new`, an aliased import)
/// through substring matching forever.
#[test]
fn proxy_objects_and_http_clients_are_built_only_in_proxy_http() {
    for f in rust_sources() {
        if file_name(&f) == "proxy_http.rs" {
            continue;
        }
        let body = fs::read_to_string(&f).unwrap();

        for line in body.lines() {
            let t = line.trim_start();
            if t.starts_with("use reqwest::") && (t.contains("Client") || t.contains("Proxy")) {
                panic!(
                    "{}: `{}` — importing reqwest's Client or Proxy here is what \
                     makes an unproxied `Client::new()` possible. Spell the type \
                     `reqwest::Client` inline if a signature needs it; build it \
                     in proxy_http.rs.",
                    f.display(),
                    t.trim_end()
                );
            }
        }

        // `Client::default` is not padding: reqwest's Default impl is literally
        // `Self::new()` for both the async and blocking clients, so it builds a
        // fully functional unproxied client.
        for ident in [
            "Proxy::",
            "Client::builder",
            "Client::new",
            "Client::default",
            "ClientBuilder",
        ] {
            assert!(
                !mentions_path_segment(&body, ident),
                "{}: `{ident}` here bypasses the proxy plan and silently \
                 egresses direct; build it in proxy_http.rs",
                f.display()
            );
        }
    }
}

/// Every request the API client makes must go through `TidalClient::dispatch`.
///
/// `dispatch` is where a transport failure is recorded against the proxy that
/// carried it, so a `.send()` added anywhere else in that file is not a bug you
/// would see: the request works, the failure surfaces as it always did, and the
/// only thing lost is the observation — silently, for exactly the requests the
/// pre-login banner exists to explain.
///
/// Substring matching over source text, with the same limits as its siblings.
/// Comment lines are stripped, so the doc comment on `dispatch` (which names
/// `.send()` deliberately) does not count itself; a `.send()` hidden inside a
/// macro or spelled `send ()` would pass.
///
/// Falsified on both halves, because a guard that counts to one is vacuous if
/// its anchor has been renamed out from under it: the `dispatch` signature must
/// still be there, and the one surviving call must still be the one that hands
/// its outcome to `observe_at`.
#[test]
fn the_api_clients_requests_are_sent_in_exactly_one_place() {
    let f = rust_sources()
        .into_iter()
        .find(|p| file_name(p) == "tidal_api.rs")
        .expect("tidal_api.rs must be in the walk, or this guard is vacuous");
    let body = fs::read_to_string(&f).unwrap();

    assert!(
        body.contains("async fn dispatch("),
        "{}: `dispatch` is gone or renamed; this guard now proves nothing",
        f.display()
    );

    let sends: Vec<&str> = body
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .filter(|l| l.contains(".send()"))
        .collect();

    assert_eq!(
        sends.len(),
        1,
        "{}: {} `.send()` sites, expected exactly one (inside `dispatch`). \
         A request sent anywhere else loses the proxy observation: {:?}",
        f.display(),
        sends.len(),
        sends
    );
    assert!(
        sends[0].contains("observe_at("),
        "{}: the one `.send()` no longer reports to the cell: `{}`",
        f.display(),
        sends[0].trim()
    );
}

/// `Url::set_port` is a trap for proxy URIs: it drops the port from the
/// serialized string whenever it equals the scheme default, so an HTTP proxy on
/// port 80 turns into `http://host/` and the port is lost. URIs are built by
/// concatenation in `proxy.rs` instead.
///
/// `Url::parse` is the same trap one step earlier and is banned with it, which
/// is what the spec asked for: `Url::parse("http://h:80/")` normalises the port
/// away on its own, so reaching for it to "validate" a proxy URI reintroduces
/// the defect without ever calling the setter. The damage is invisible to a
/// string comparison — libcurl was measured dialling 1080 — so the lint is the
/// guard, not a test of the output.
///
/// The ban is global. `audio.rs` used to be exempt while its
/// `gstreamer_proxy_uri` helper *was* that defect; the helper is gone, so
/// there is no allowlist left to re-read.
#[test]
fn the_url_port_manglers_are_banned_outright() {
    let mut offenders = Vec::new();

    for f in rust_sources() {
        let body = fs::read_to_string(&f).unwrap();
        // `Url::parse` as a path segment, so `TidalUrl::parse` and the like do
        // not trip it; `.set_port(` needs no such care.
        if !body.contains(".set_port(") && !mentions_path_segment(&body, "Url::parse") {
            continue;
        }
        offenders.push(f.display().to_string());
    }

    assert!(
        offenders.is_empty(),
        "{offenders:?}: Url::set_port and Url::parse both drop a port equal \
         to the scheme default; build URIs by concatenation in proxy.rs."
    );
}

/// Mutating the environment is unsound once glib has threads, and glib reads
/// these back through `g_getenv` only after those threads exist. `main()` runs
/// single-threaded before the application starts, so it is the only sound
/// place for it.
///
/// This checks location, not ordering: it cannot tell whether the call in
/// `main.rs` actually precedes the first thread. Reviewing that is still on you.
#[test]
fn environment_is_mutated_only_in_main() {
    for f in rust_sources() {
        if file_name(&f) == "main.rs" {
            continue;
        }
        let body = fs::read_to_string(&f).unwrap();
        for needle in ["env::set_var", "env::remove_var"] {
            assert!(
                !body.contains(needle),
                "{}: {needle} is unsound once glib threads exist; move it to main.rs",
                f.display()
            );
        }
    }
}

/// `remember_launch_bypass` is `pub`, and its one-caller rule lives only in a
/// doc comment. Nothing stops a second call, and a second call is not a merge
/// conflict — it is a `OnceLock` whose FIRST write wins for the whole process.
///
/// The damage lands in the test suite before it lands in the app. The audio
/// crate's tests share one process, and its proxy snapshots
/// `launch_bypass_was_set()` at construction. So one call from anywhere in
/// that process, a test helper included, turns roughly ten of its tests red
/// depending on the order the harness happened to run them in, which is the
/// worst possible failure to hand somebody.
///
/// Scanning `crates/*/src/` only, like every guard here, so a call added under a
/// crate's `tests/` is still unguarded.
#[test]
fn the_launch_bypass_is_recorded_from_exactly_one_place() {
    const DEF: &str = "pub fn remember_launch_bypass(";
    const USE: &str = "remember_launch_bypass(";

    let mut defined = 0usize;
    let mut callers: Vec<String> = Vec::new();
    for f in rust_sources() {
        // Comments stripped, or `audio.rs`'s doc comment explaining this very
        // rule counts as a violation of it.
        let body = without_comments(&fs::read_to_string(&f).unwrap());
        let defs = body.matches(DEF).count();
        defined += defs;
        for _ in 0..(body.matches(USE).count() - defs) {
            callers.push(f.display().to_string().replace('\\', "/"));
        }
    }

    assert_eq!(
        defined, 1,
        "expected exactly one `remember_launch_bypass` definition in the scanned sources, \
         found {defined}; this guard subtracts the definition from its call \
         count and now has the wrong anchor"
    );
    assert!(
        callers.len() <= 1,
        "`remember_launch_bypass` is called {} times in the scanned sources: {callers:?}. \
         It writes a `OnceLock` whose first write wins for the process, and \
         `AudioProxy::new` reads it at construction — a second caller silently \
         decides the answer for every `AudioProxy` built afterwards, tests \
         included.",
        callers.len()
    );
    if let Some(caller) = callers.first() {
        assert!(
            caller.ends_with("src/main.rs"),
            "`remember_launch_bypass` is called from {caller}, not src/main.rs. It \
             has to run before any thread exists and while the environment it is \
             reading is still the one the user's shell set — `main()` before the \
             application starts is the only place that is true."
        );
    }
}

/// The proxy save claims its write-order generation right after queueing the settings,
/// outside the client build. Claimed inside `spawn_blocking`, overlapping saves could
/// leave an older `Direct` client in the cell after a newer save enabled the proxy.
#[test]
fn the_proxy_save_claims_its_generation_beside_the_write_not_inside_the_build() {
    const SAVE: &str = "sone-gpui/src/settings/proxy.rs";
    let body = fs::read_to_string(source_named(SAVE)).unwrap();

    let claims = body.match_indices(".claim()").count();
    assert_eq!(
        claims, 1,
        "{SAVE} has {claims} `.claim()` calls; this guard reasons about exactly \
         one, so a second would be unchecked"
    );
    let claim = body.find(".claim()").unwrap_or_else(|| {
        panic!(
            "no `.claim()` in {SAVE}: the proxy save is back to letting `apply` \
             claim for itself, which puts the cell's write order back in the \
             hands of the blocking pool"
        )
    });

    let spawn = body
        .find("tokio::task::spawn_blocking(")
        .unwrap_or_else(|| {
            panic!(
                "no `tokio::task::spawn_blocking(` in {SAVE}: the client build has \
                 moved, and this guard no longer knows where the claim must sit \
                 relative to it"
            )
        });
    assert!(
        claim < spawn,
        "{SAVE}: `.claim()` is inside or after the `spawn_blocking` call, so the \
         cell is ordered by whichever build reached the pool first rather than \
         by which save reached disk first"
    );

    let persist = body.find("self.save(").unwrap_or_else(|| {
        panic!("no `self.save(` in {SAVE}: the save no longer runs before the reconfigure")
    });
    assert!(
        persist < claim,
        "{SAVE}: the generation is claimed before the settings are queued for \
         writing, so the cell's order can still disagree with the order the \
         files were written in"
    );
}

/// `proxy::system_proxy_from_env` and `env_uri::parse_env_proxy` mirror the HTTP client 0.13.5,
/// so leaving 0.13 fails here until the mirror is checked against the new release.
#[test]
fn the_mirrored_reqwest_major_version_is_still_what_we_pin() {
    let toml = fs::read_to_string("../../Cargo.toml").expect("workspace Cargo.toml");
    let line = toml
        .lines()
        .find(|l| l.trim_start().starts_with("reqwest"))
        .expect("no reqwest dependency in the workspace Cargo.toml");
    assert!(
        line.contains("version = \"0.13\"") || line.contains("reqwest = \"0.13\""),
        "reqwest is pinned as `{}`, but `proxy::system_proxy_from_env` mirrors \
         0.13.5's environment detection — including the `ALL_PROXY` \
         precedence 0.12 reversed. Re-read it in the new release, update the \
         mirror and its doc comment, then update this guard.",
        line.trim()
    );
    for manifest in list_workspace_crates()
        .into_iter()
        .map(|member| member.join("Cargo.toml"))
    {
        let toml = fs::read_to_string(&manifest).unwrap();
        for line in toml
            .lines()
            .filter(|line| line.trim_start().starts_with("reqwest"))
        {
            assert!(
                line.contains("workspace = true"),
                "{}: `{}` pins reqwest outside the workspace, past the 0.13 \
                 check above; take it from `[workspace.dependencies]`.",
                manifest.display(),
                line.trim()
            );
        }
    }
}

/// The production half of `audio.rs`: everything above `#[cfg(test)]`.
///
/// Split deliberately — the module's own tests construct `ProxyType::Http`
/// settings, which is exactly the needle its guard bans in production code.
///
/// The split is only as good as its anchor, so every caller asserts there is
/// exactly one `#[cfg(test)]` first. A second one added partway up the file
/// would move this boundary upwards and silently stop guarding everything
/// below it — a `#[cfg(test)] fn` helper at the top of the file, with live
/// production code under it, was demonstrated leaving both guards green.
fn audio_rs_production_source() -> String {
    let body = fs::read_to_string("../sone-audio/src/audio.rs").expect("read audio.rs");
    assert_eq!(
        body.matches("#[cfg(test)]").count(),
        1,
        "audio.rs has more than one #[cfg(test)]; this split now silently \
         unguards everything below the first one — re-anchor before adding \
         another"
    );
    match body.find("#[cfg(test)]") {
        Some(i) => body[..i].to_string(),
        None => body,
    }
}

/// `body` with its comments removed — `//` to end of line, and `/* … */`
/// blocks entire.
///
/// Counting needles in raw source counts them in prose too, which is how a
/// guard gets defeated by a plausible refactor note rather than by a bypass.
/// Dropping whole `//` *lines* was not enough: the same decoy still worked as
/// a trailing `// …` after a live statement, or inside a `/* … */` block, and
/// both were measured green with a clean `cargo check` while
/// `build_appsink_pipeline` attached no proxy hook at all.
///
/// Still not a lexer, and deliberately not one: a `//` inside a string literal
/// (`"https://…"`) truncates that line here. That direction is safe — it can
/// only *remove* text, so a guard that counts needles can only fail red — and
/// `audio.rs`'s production half has no needle sharing a line with a URL.
fn without_comments(body: &str) -> String {
    let no_blocks = {
        let mut out = String::with_capacity(body.len());
        let mut rest = body;
        while let Some(open) = rest.find("/*") {
            out.push_str(&rest[..open]);
            match rest[open + 2..].find("*/") {
                // Keep the newlines, so line-oriented reading downstream is
                // not silently re-flowed by a multi-line comment.
                Some(close) => {
                    let block = &rest[open..open + 2 + close + 2];
                    out.extend(block.chars().filter(|c| *c == '\n'));
                    rest = &rest[open + 2 + close + 2..];
                }
                // Unterminated: everything after it is comment.
                None => return out,
            }
        }
        out.push_str(rest);
        out
    };
    no_blocks
        .lines()
        .map(|l| match l.find("//") {
            Some(at) => &l[..at],
            None => l,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Proxy policy is decided in `proxy.rs` and handed to the audio thread as a
/// `Route`. `audio.rs` reading the settings types back out means it is deciding
/// for itself, and the decision it reaches is not the one the rest of the app
/// is using.
///
/// `reqwest::Url` here is belt-and-braces — `the_url_port_manglers_are_banned_outright`
/// already bans `Url::parse` across every scanned source, so the two `ProxyType::`
/// needles are this guard's only unique contribution.
#[test]
fn audio_does_not_decide_proxy_policy_for_itself() {
    let body = audio_rs_production_source();
    for needle in ["reqwest::Url", "ProxyType::Http", "ProxyType::Socks5"] {
        assert!(
            !body.contains(needle),
            "audio.rs contains `{needle}` outside its tests: proxy decisions belong in proxy.rs"
        );
    }
}

/// Every pipeline gets the proxy hook, or the sources inside the one that
/// missed it egress from the user's real address while the UI says the proxy
/// is on.
///
/// Comments are stripped before counting, and that is not tidiness: deleting
/// the hook from `build_appsink_pipeline` and leaving a refactor note that
/// mentions `watch_pipeline_sources(&pipe, route);` was measured passing this
/// guard, with `cargo check` clean, while the appsink/DirectAlsa pipeline
/// attached no hook at all. The same decoy written as a trailing `// …` on a
/// live line, or inside a `/* … */` block, was measured passing the
/// line-granular version of the stripper; `without_comments` removes both.
#[test]
fn the_proxy_hook_is_attached_once_per_pipeline() {
    let body = without_comments(&audio_rs_production_source());
    let pipelines = body.matches("gst::Pipeline::new()").count();
    let hooks = body.matches("watch_pipeline_sources(&pipe").count();
    assert_eq!(
        hooks, pipelines,
        "every pipeline needs the hook: a per-element hook was measured \
         leaving the gapless second branch unproxied"
    );
    assert_eq!(
        pipelines, 2,
        "audio.rs is expected to build exactly two pipelines"
    );
}

/// An inline `uridecodebin` silently falls back to a 2 MB stream buffer
/// (`buffer-size` unset), which is what issue #225's stutter came from.
#[test]
fn uridecodebin_is_built_in_one_place() {
    let body = without_comments(&audio_rs_production_source());
    assert_eq!(
        body.matches("ElementFactory::make(\"uridecodebin\")")
            .count(),
        1,
        "build stream decoders through make_stream_decodebin so every one \
         gets the stream buffer budget"
    );
}

/// `drain_writer_rx` returns whether it swallowed a Shutdown. A caller that
/// ignores it leaves the writer running while the worker joins it forever.
#[test]
fn a_flush_never_swallows_a_writer_shutdown() {
    let body = without_comments(&audio_rs_production_source());
    let ignored = body
        .lines()
        .filter(|l| l.trim().starts_with("drain_writer_rx("))
        .count()
        + body.matches("{ drain_writer_rx(&rx);").count();
    assert_eq!(
        ignored, 0,
        "a Flush that drains a Shutdown must exit the writer, or the worker's join hangs"
    );
}

/// A blocking send from the appsink callback holds the sink's preroll lock,
/// so a writer that stops reading freezes `set_state(Null)` on the worker.
#[test]
fn the_appsink_never_blocks_on_the_writer() {
    let body = without_comments(&audio_rs_production_source());
    assert_eq!(
        body.matches(".send(WriterCommand::Data(").count(),
        0,
        "hand chunks to the writer through send_chunk, which gives up once \
         teardown bumps the generation"
    );
}

/// Both DirectAlsa teardowns (track change and Stop) must tell the appsink to
/// stop waiting on the writer before `set_state(Null)`, or a writer that is
/// not reading freezes the worker there.
#[test]
fn every_exclusive_teardown_closes_the_sink_first() {
    let body = without_comments(&audio_rs_production_source());
    assert_eq!(
        body.matches("sink_closing.store(true").count(),
        2,
        "set sink_closing before each DirectAlsa set_state(Null)"
    );
}

/// Every fault the ALSA writer reports goes through one helper that stays
/// silent once the writer is stopping. A stopping writer whose reopen fails
/// would otherwise toast an error and set `tearing_down` under the next
/// track's backend, which stops that track from advancing.
#[test]
fn the_writer_reports_faults_in_one_place() {
    let body = without_comments(&audio_rs_production_source());
    let start = body.find("fn spawn_alsa_writer(").expect("writer present");
    let end = body.find("fn direct_alsa_seek(").expect("seek present");
    let writer = &body[start..end];
    assert_eq!(
        writer.matches("emit(\"audio-error\"").count(),
        1,
        "emit writer faults through report_fault"
    );
    assert_eq!(
        writer.matches("tearing_down.close()").count(),
        1,
        "close tearing_down only through report_fault"
    );
}

/// A write that fails because the writer is stopping must end the writer
/// quietly. Reported as a device fault it pops a bogus "device disconnected"
/// toast and sets `tearing_down` under the next track's backend.
#[test]
fn a_stopped_write_is_never_reported_as_a_device_fault() {
    let body = without_comments(&audio_rs_production_source());
    assert_eq!(
        body.matches("if !write_silence(").count(),
        0,
        "write_silence must return a Result so a stop can be told apart from a fault"
    );
    assert_eq!(
        body.matches("Err(WRITE_STOPPED) =>").count(),
        11,
        "every write call site must handle WRITE_STOPPED before reporting an error"
    );
}

/// Music in exclusive mode keeps the writer's original pause: only a video session
/// takes paused audio back or records what the writer wrote.
#[test]
fn only_a_video_session_holds_or_records_in_the_exclusive_writer() {
    let body = without_comments(&audio_rs_production_source());
    for (needle, want) in [
        ("fn hold_pause(pcm: &alsa::PCM, paused: &AtomicBool, stop: &AtomicBool, silence_buf: &[u8], replay: &mut VideoReplay,", 1),
        ("Some(VideoReplay", 0),
        ("let mut video_replay: Option<VideoReplay> = None;", 1),
        ("sync_video_replay(&mut video_replay, is_video_active.load(Ordering::Acquire));", 2),
        ("write_silence(&pcm, &silence_buf, &stop, None)", 1),
        ("is_video_active.store(video_sink.is_some(), Ordering::Release);", 1),
        ("is_video_active.store(false, Ordering::Release);", 1),
    ] {
        assert_eq!(body.matches(needle).count(), want, "`{needle}`");
    }
}

/// Every worker-side writer stop goes through `shutdown_writer`, whose wait is
/// bounded. An ad-hoc Shutdown plus `join()` hung the audio thread for good.
#[test]
fn the_worker_never_waits_unbounded_on_the_writer() {
    let body = without_comments(&audio_rs_production_source());
    for (needle, want) in [
        ("try_send(WriterCommand::Shutdown)", 1),
        (".send(WriterCommand::Shutdown)", 0),
        ("WriterCommand::Shutdown,", 0),
        (".send(WriterCommand::Flush)", 0),
    ] {
        assert_eq!(
            body.matches(needle).count(),
            want,
            "`{needle}`: stop writers through shutdown_writer and never block \
             the worker on a send to the writer"
        );
    }
}

/// The part of a source file that ships: everything before its first test
/// module, and nothing for test files, which dial loopback servers directly.
fn production_half(path: &Path) -> String {
    let path_text = path.to_string_lossy().replace('\\', "/");
    if file_name(path) == "tests.rs" || path_text.contains("/tests/") {
        return String::new();
    }
    let body = fs::read_to_string(path).unwrap();
    match body.find("#[cfg(test)]") {
        Some(at) => body[..at].to_string(),
        None => body,
    }
}

fn source_named(suffix: &str) -> PathBuf {
    rust_sources()
        .into_iter()
        .find(|p| p.to_string_lossy().replace('\\', "/").ends_with(suffix))
        .unwrap_or_else(|| panic!("{suffix} must be in the walk, or its guard is vacuous"))
}

/// Raw sockets are dialed in one module and secured in its parent, because a
/// socket opened anywhere else reaches its host without the proxy plan. The
/// WebSocket is the one transport the HTTP client does not carry. The functions
/// that dial and negotiate encryption themselves are banned outright; only the
/// one that frames a stream it is handed is allowed.
#[test]
fn sockets_are_dialed_and_secured_only_in_proxy_stream() {
    for f in rust_sources() {
        let path = f.to_string_lossy().replace('\\', "/");
        if path.ends_with("sone-net/src/proxy_stream.rs")
            || path.ends_with("sone-net/src/proxy_stream/tunnel.rs")
        {
            continue;
        }
        let body = without_comments(&fs::read_to_string(&f).unwrap());
        for ident in [
            "connect_async",
            "client_async_tls",
            "tokio_tungstenite::connect",
        ] {
            assert!(
                !mentions_path_segment(&body, ident),
                "{}: `{ident}` dials its own socket, past the proxy plan; open \
                 the stream with `ProxiedHttp::connect_stream` and hand it to \
                 `client_async`",
                f.display()
            );
        }
        let production = without_comments(&production_half(&f));
        for ident in [
            "TcpStream::connect",
            "TcpSocket",
            "native_tls",
            "TlsConnector",
        ] {
            assert!(
                !mentions_path_segment(&production, ident),
                "{}: `{ident}` outside the proxy_stream module opens or secures a socket \
                 without consulting the proxy plan",
                f.display()
            );
        }
    }

    let anchors: [(&str, &[&str]); 2] = [
        (
            "sone-net/src/proxy_stream.rs",
            &["self.route()", "Route::Via", "tunnel(", "TlsConnector"],
        ),
        (
            "sone-net/src/proxy_stream/tunnel.rs",
            &["TcpStream::connect"],
        ),
    ];
    for (suffix, needles) in anchors {
        let body = without_comments(&production_half(&source_named(suffix)));
        for needle in needles {
            assert!(
                body.contains(needle),
                "{suffix} no longer contains `{needle}`; the route-following \
                 this guard protects has moved, so re-anchor it"
            );
        }
    }
}

/// The streaming privileges socket is opened from the stream the proxied
/// connect helper returns and from nothing else, and its address comes from the
/// host, whose request goes through the API client's one send path.
#[test]
fn the_privileges_socket_is_opened_through_the_proxied_stream() {
    let actor = without_comments(&production_half(&source_named(
        "sone-services/src/streaming_privileges/actor.rs",
    )));
    assert_eq!(actor.matches(".connect_stream(").count(), 1);
    assert_eq!(actor.matches("tokio_tungstenite::client_async(").count(), 1);
    assert_eq!(actor.matches("request_url()").count(), 1);

    let request = without_comments(&production_half(&source_named(
        "tidal-client/src/tidal_api/streaming_privileges.rs",
    )));
    assert!(
        request.contains(".execute("),
        "the socket address request no longer goes through `execute`"
    );
    assert!(
        !request.contains(".send()"),
        "the socket address request is sent past `TidalClient::dispatch`"
    );
}

// reqwest 0.13 reads the environment through hyper-util's matcher, which ships on its own
// version line, so a `cargo update` can change the mirrored rules without touching reqwest.
#[test]
fn the_mirrored_hyper_util_version_is_still_what_we_checked() {
    let lockfile = fs::read_to_string("../../Cargo.lock").expect("workspace Cargo.lock");
    let versions: Vec<&str> = lockfile
        .split("[[package]]")
        .filter(|package| package.contains("\nname = \"hyper-util\"\n"))
        .filter_map(|package| package.lines().find(|line| line.starts_with("version = ")))
        .collect();
    assert_eq!(
        versions,
        ["version = \"0.1.21\""],
        "`proxy::system_proxy_from_env` and `env_uri::parse_env_proxy` mirror \
         hyper-util 0.1.21's `client/proxy/matcher.rs`. Re-read it in the locked \
         release, update the mirror, then update this guard."
    );
}

#[test]
fn a_launch_forwarded_to_the_running_instance_touches_no_shared_state() {
    let body = without_comments(&fs::read_to_string("src/main.rs").expect("read main.rs"));
    let forward_offset = body
        .find("forward_launch(")
        .expect("launch forward present");
    for shared_state in [
        "create_dir_all(",
        "LogSettings::new(",
        "Crypto::new(",
        "settings::load(",
        "open_library_store(",
        "prepare_directory(",
    ] {
        let offset = body.find(shared_state).expect(shared_state);
        assert!(
            forward_offset < offset,
            "forward every launch to the running instance before `{shared_state}`"
        );
    }
}
