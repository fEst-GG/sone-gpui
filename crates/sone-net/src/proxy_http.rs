//! The one HTTP client SONE's reqwest consumers share.
//!
//! Holding a `Result` rather than a `Client` is deliberate: there is no way to
//! obtain a client when the plan is blocked, so no consumer can fall back to a
//! direct one. reqwest auto-detects the system proxy, so a client "without a
//! proxy" would egress.

use crate::env_uri::parse_env_proxy;
use crate::proxy::{
    BlockReason, Capability, EnvScheme, HostCaps, ProxyPlan, Route, SystemProxyEnv,
};
use sone_core::percent;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use tokio::sync::watch;

/// Captured system proxies, already built. Parsing a value and constructing
/// its proxy object are one step, so nothing is parsed twice.
type CapturedProxies = SystemProxyEnv<Result<reqwest::Proxy, BlockReason>>;

pub fn build_client(p: &ProxyPlan, env: &HostCaps) -> Result<reqwest::Client, BlockReason> {
    build_client_with(p, env, captured_system_proxy)
}

/// The system's proxy configuration as it stood before startup scrubbed it.
///
/// The parser is supplied here because proxy objects are built only in this
/// file. `parse_env_proxy` reads the value first: `Proxy::http` accepts values
/// such as `ftp://host` that detection drops, and fills in ports differently.
fn captured_system_proxy() -> CapturedProxies {
    crate::proxy::system_proxy_from_env(crate::proxy::scrubbed_env(), parse_captured_proxy)
}

fn parse_captured_proxy(
    scheme: EnvScheme,
    uri: &str,
) -> Option<Result<reqwest::Proxy, BlockReason>> {
    let Some(proxy) = parse_env_proxy(uri) else {
        log::warn!("[proxy] captured system proxy is not a proxy URI reqwest reads");
        return None;
    };
    let built = match scheme {
        EnvScheme::Http => reqwest::Proxy::http(proxy.to_uri()),
        EnvScheme::Https => reqwest::Proxy::https(proxy.to_uri()),
    };
    Some(built.map_err(|e| {
        let cause = sone_core::error::format_error_chain(&e);
        BlockReason::new(format!("captured system proxy unusable: {cause}"))
    }))
}

fn derive_route(
    client: &Result<reqwest::Client, BlockReason>,
    p: &ProxyPlan,
    env: &HostCaps,
) -> Result<Route, BlockReason> {
    match client {
        Ok(_) => p.route(Capability::Api, env),
        Err(reason) => Err(reason.clone()),
    }
}

/// The system's configuration arrives as a thunk only the `Direct` arm calls,
/// so tests can hand it in: the real capture is a process-wide cell written once.
fn build_client_with(
    p: &ProxyPlan,
    env: &HostCaps,
    system: impl FnOnce() -> CapturedProxies,
) -> Result<reqwest::Client, BlockReason> {
    let mut builder = reqwest::Client::builder().timeout(Duration::from_secs(30));

    match p.route(Capability::Api, env)? {
        // Direct means the system's own configuration applies. Ordinarily
        // reqwest auto-detects that from the environment and there is nothing
        // to do — but if SONE scrubbed those variables at startup, which it
        // does whenever the proxy was on at launch, that environment is now
        // empty and auto-detection finds nothing.
        //
        // That is the mid-session *disable*: a user whose shell exports
        // `http_proxy` launches with SONE's proxy on, we remove it, they turn
        // SONE's proxy off — and without this their traffic would go direct
        // instead of through the proxy their system is configured for. We
        // destroyed the information `Direct` depends on, so we hand it back.
        Route::NoProxy => builder = restore_system_proxy(builder, system())?,
        Route::Via { uri, creds } => {
            // Credentials never travel in the URI: `Route::Via` keeps them
            // apart and `basic_auth` is the only thing that reunites them.
            let mut obj = reqwest::Proxy::all(&uri).map_err(|e| {
                let cause = sone_core::error::format_error_chain(&e);
                BlockReason::new(format!("proxy unusable ({uri}): {cause}"))
            })?;
            // `basic_auth` writes the credentials into the proxy URL, whose
            // user info keeps a `%` unescaped, and hyper-util percent-decodes
            // it again, so a literal `%41` would arrive as `A`.
            if let Some(c) = creds {
                obj = obj.basic_auth(&percent::encode(&c.user), &percent::encode(&c.pass));
            }
            builder = builder.proxy(obj);
        }
    }

    builder.build().map_err(|e| {
        let cause = sone_core::error::format_error_chain(&e);
        BlockReason::new(format!("could not build HTTP client: {cause}"))
    })
}

/// Re-attach the system proxy configuration SONE removed from the environment.
///
/// Only reached on the `Direct` route — while SONE is proxying, its own plan is
/// the whole answer and the captured configuration must stay out of it.
///
/// A captured value detection would ignore is logged and skipped rather than
/// blocking, so a malformed shell variable does not turn into a dead app. A
/// value detection would use but the HTTP client cannot build blocks the whole
/// client, both schemes included. That is an empty host, which detection would
/// fail every request through, or a host the URL parser rejects such as
/// `proxy.1`, which detection would dial. Neither can be expressed as a proxy
/// object, and skipping one would send that scheme direct.
fn restore_system_proxy(
    mut builder: reqwest::ClientBuilder,
    system: CapturedProxies,
) -> Result<reqwest::ClientBuilder, BlockReason> {
    if system.is_empty() {
        return Ok(builder);
    }
    let bypass = system
        .no_proxy
        .as_deref()
        .and_then(reqwest::NoProxy::from_string);

    // The objects arrive built: `system_proxy_from_env` parsed each captured
    // value exactly once, for the scheme it fills.
    for obj in [system.http, system.https].into_iter().flatten() {
        builder = builder.proxy(obj?.no_proxy(bypass.clone()));
    }
    Ok(builder)
}

/// Did this request fail before any answer came back?
///
/// reqwest's own kinds decide it, never the message text. `Kind::Request` —
/// what `is_request()` reports — is precisely "something went wrong while
/// sending": the proxy's own DNS lookup, the TCP connect to it, the CONNECT
/// tunnel, or a timeout before the response head arrived. `is_connect()` and a
/// pre-head `is_timeout()` are refinements of it and are named here for the
/// reader, not because they add cases.
///
/// The excluded kinds are the ones that *prove* the far side answered, and
/// they are excluded explicitly so a future reqwest that widens a flag cannot
/// quietly pull them in. A body or decode failure — including a timeout partway
/// through the body — happened after the response head arrived. A status error
/// is not here at all: reqwest hands a 401 or a 404 back as `Ok`, which is why
/// an origin refusing SONE can never be read as a proxy that is not answering.
pub(crate) fn is_transport_failure(e: &reqwest::Error) -> bool {
    if e.is_body() || e.is_decode() || e.is_status() || e.is_redirect() {
        return false;
    }
    e.is_request() || e.is_connect() || e.is_timeout()
}

/// A claimed position in the cell's write order.
///
/// A newtype rather than a bare `u64` so the ordering cannot be handed a
/// number that was never claimed — the whole value of the counter is that
/// every writer's position came from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Generation(u64);

/// How many *consecutive* unanswered requests it takes before the status flips.
///
/// One is not enough, and the asymmetry is deliberate. The recovery action this
/// state offers is "turn the proxy off", which removes containment — the one
/// thing this whole design exists to prevent — so it must not be put in front
/// of a user by a two-second wifi drop. Nothing clears the count but an
/// answered request, and `get_proxy_status` deliberately sends nothing, so a
/// single blip would otherwise leave a standing invitation to disable the proxy
/// long after the network came back.
///
/// Two is the smallest number that requires the failure to still be there when
/// the app next tries, which is the weakest form of "this is not transient"
/// that costs the user nothing.
const UNANSWERED_THRESHOLD: u32 = 2;

/// The cell's contents, read and written as one.
///
/// `unanswered` lives in here rather than beside it because it is only
/// meaningful *about* a particular client: pairing them under one lock is what
/// lets `client_at` hand out a client and the generation it belongs to with no
/// window in between, and `observe_at` discard an observation whose client the
/// cell has already replaced.
struct Cell {
    /// The generation that produced the current state.
    generation: Generation,
    state: Result<reqwest::Client, BlockReason>,
    route: Result<Route, BlockReason>,
    /// Consecutive requests through `state` that got no answer. Reset by any
    /// answered request, and by replacing `state` at all.
    unanswered: u32,
}

#[derive(Clone)]
pub struct ProxiedHttp {
    cell: Arc<RwLock<Cell>>,
    /// Dispenses a generation to each writer BEFORE it starts building, so
    /// "newest" means the newest caller rather than whichever build happened to
    /// finish last. A slow build must never resurrect the settings it replaced.
    next: Arc<AtomicU64>,
    changes: Arc<watch::Sender<u64>>,
}

impl ProxiedHttp {
    fn wrap(
        state: Result<reqwest::Client, BlockReason>,
        route: Result<Route, BlockReason>,
    ) -> Self {
        Self {
            cell: Arc::new(RwLock::new(Cell {
                generation: Generation(0),
                state,
                route,
                unanswered: 0,
            })),
            next: Arc::new(AtomicU64::new(1)),
            changes: Arc::new(watch::channel(0).0),
        }
    }

    pub fn from_plan(p: &ProxyPlan, env: &HostCaps) -> Self {
        let built = build_client(p, env);
        let route = derive_route(&built, p, env);
        Self::wrap(built, route)
    }

    /// A cell that can never hand out a client. Used where the settings do not
    /// even form a plan: the alternative — treating an unplannable proxy as
    /// `Direct` — is the silent downgrade this module exists to prevent.
    pub fn blocked(cause: impl Into<String>) -> Self {
        let cause = cause.into();
        Self::wrap(
            Err(BlockReason::new(cause.clone())),
            Err(BlockReason::new(cause)),
        )
    }

    /// The cell for a settings value. The single place that decides what an
    /// unplannable proxy means, so neither startup nor a settings save can
    /// drift back to `Direct`.
    pub fn from_settings(s: &crate::ProxySettings, env: &HostCaps) -> Self {
        match crate::proxy::plan(s, env) {
            Ok(p) => Self::from_plan(&p, env),
            Err(e) => {
                log::error!("proxy settings unusable, blocking all HTTP: {e}");
                Self::blocked(e.to_string())
            }
        }
    }

    /// Blocked plans return `Err`; there is no proxy-less fallback.
    pub fn client(&self) -> Result<reqwest::Client, BlockReason> {
        self.read().state.clone()
    }

    /// Swaps in the client for a new plan and returns this caller's own build
    /// outcome, even when a newer caller wins the store. Blocking: building a
    /// TLS connector takes milliseconds, so call it from `spawn_blocking`.
    pub fn replace(&self, p: &ProxyPlan, env: &HostCaps) -> Result<(), BlockReason> {
        self.replace_at(self.claim(), p, env)
    }

    /// `replace` with the position already claimed. See `claim`.
    pub(crate) fn replace_at(
        &self,
        generation: Generation,
        p: &ProxyPlan,
        env: &HostCaps,
    ) -> Result<(), BlockReason> {
        // Deliberately outside every lock: building takes milliseconds, and a
        // reader or a concurrent `block` must never wait on that.
        let built = build_client(p, env);
        let outcome = match &built {
            Ok(_) => Ok(()),
            Err(e) => Err(e.clone()),
        };
        let route = derive_route(&built, p, env);
        self.store(generation, built, route);
        outcome
    }

    /// Block the cell outright, for settings that do not form a plan at all.
    pub fn block(&self, cause: impl Into<String>) {
        self.block_at(self.claim(), cause);
    }

    /// `block` with the position already claimed. See `claim`.
    fn block_at(&self, generation: Generation, cause: impl Into<String>) {
        let cause = cause.into();
        self.store(
            generation,
            Err(BlockReason::new(cause.clone())),
            Err(BlockReason::new(cause)),
        );
    }

    /// Apply a settings value to the live cell. Blocking, for the same reason
    /// as `replace`.
    ///
    /// `Err` means egress is now blocked, and carries why. Both ways of
    /// failing arrive here: settings that form no plan at all, and a plan
    /// whose client cannot be built (an HTTP proxy host such as
    /// `999.999.999.999` passes `plan` and fails the HTTP client's URL parsing).
    pub fn apply(&self, s: &crate::ProxySettings, env: &HostCaps) -> Result<(), BlockReason> {
        self.apply_at(self.claim(), s, env)
    }

    /// `apply` with the position already claimed.
    ///
    /// This is what lets a caller that also writes to disk put its claim next
    /// to the write instead of next to the build — see
    /// `commands::utility::persist_then_reconfigure`, where the build happens
    /// on a blocking pool whose dispatch order is a scheduler decision.
    pub fn apply_at(
        &self,
        generation: Generation,
        s: &crate::ProxySettings,
        env: &HostCaps,
    ) -> Result<(), BlockReason> {
        match crate::proxy::plan(s, env) {
            Ok(p) => self.replace_at(generation, &p, env),
            Err(e) => {
                log::error!("proxy settings unusable, blocking all HTTP: {e}");
                let cause = e.to_string();
                self.block_at(generation, cause.clone());
                Err(BlockReason::new(cause))
            }
        }
    }

    /// The client and the generation it belongs to, read together.
    ///
    /// Callers that will report what the request did must take both from here,
    /// never a bare `client()` plus a separate generation read: the pair is
    /// what makes `observe_at` able to tell "this request used the client the
    /// cell still holds" from "this request used the one it replaced".
    pub fn client_at(&self) -> (Generation, Result<reqwest::Client, BlockReason>) {
        let c = self.read();
        (c.generation, c.state.clone())
    }

    /// Record what a request did, and hand the outcome straight back.
    ///
    /// `generation` must be the one `client_at` returned beside the client that
    /// made the request. An observation about a client the cell has since
    /// replaced is dropped, because the two failure modes it could otherwise
    /// produce are both lies: a slow failure through the *old* proxy landing
    /// after a reconfiguration would be counted against the new one, and — the
    /// worse direction — a new client's success followed by an old client's
    /// failure would leave a freshly saved, working proxy reported as
    /// unreachable under its own name.
    ///
    /// An answered request zeroes the count outright, so recovery needs one
    /// request and no restart, while raising the state needs
    /// `UNANSWERED_THRESHOLD` in a row.
    ///
    /// Nothing here changes what the caller gets. It cannot retry, cannot
    /// unwrap a block, and cannot reach the client; a request that failed
    /// through the proxy stays failed.
    pub fn observe_at<T>(
        &self,
        generation: Generation,
        outcome: Result<T, reqwest::Error>,
    ) -> Result<T, reqwest::Error> {
        let mut c = self.write();
        if c.generation == generation {
            c.unanswered = match outcome.as_ref().err() {
                Some(e) if is_transport_failure(e) => c.unanswered.saturating_add(1),
                _ => 0,
            };
        }
        drop(c);
        outcome
    }

    /// Whether enough consecutive requests got no answer to say so out loud.
    /// Meaningless on its own — only `ProxyStatus::observed` may read it, and
    /// only after it has established that a proxy is actually in the path.
    pub fn unreachable(&self) -> bool {
        self.read().unanswered >= UNANSWERED_THRESHOLD
    }

    /// Claim a position in the write order. Must happen before the build,
    /// never after — and, for a caller that also persists, next to the persist
    /// rather than next to the build.
    pub fn claim(&self) -> Generation {
        Generation(self.next.fetch_add(1, Ordering::SeqCst))
    }

    /// Read through a poisoned lock rather than around it: a panic elsewhere
    /// must not downgrade egress by substituting a fresh, unproxied client, and
    /// must not strand the cell on stale settings either.
    fn read(&self) -> std::sync::RwLockReadGuard<'_, Cell> {
        self.cell.read().unwrap_or_else(|p| p.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, Cell> {
        self.cell.write().unwrap_or_else(|p| p.into_inner())
    }

    pub fn changes(&self) -> watch::Receiver<u64> {
        self.changes.subscribe()
    }

    pub(crate) fn route(&self) -> Result<Route, BlockReason> {
        self.read().route.clone()
    }

    fn store(
        &self,
        generation: Generation,
        built: Result<reqwest::Client, BlockReason>,
        route: Result<Route, BlockReason>,
    ) {
        let mut c = self.write();
        let is_route_changed = c.route != route;
        // The whole point. Without this comparison a slow build started under
        // the OLD settings lands last and wins, so the cell disagrees with what
        // the user saved — including the enable -> disable -> enable case, where
        // the loser's client carries no proxy at all.
        if generation >= c.generation {
            // A client that has sent nothing has produced no evidence. Carrying
            // the old count across would report the previous proxy's silence
            // against the one the user just saved.
            *c = Cell {
                generation,
                state: built,
                route,
                unanswered: 0,
            };
            drop(c);
            if is_route_changed {
                self.changes.send_replace(generation.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proxy::{plan, HostCaps, ProxyPlan};
    use crate::{ProxySettings, ProxyType};

    fn enabled(host: &str, port: u16) -> ProxySettings {
        ProxySettings {
            enabled: true,
            proxy_type: ProxyType::Http,
            host: host.to_string(),
            port,
            username: None,
            password: None,
        }
    }

    // Plans fine, because every character is allowed in a host, and fails
    // the HTTP client's URL parsing, because it is no IPv4 address.
    const INVALID_IPV4_HOST: &str = "999.999.999.999";

    fn has_intercept(debug: &str, slot: &str, uri: &str) -> bool {
        debug.contains(&format!("{slot}: Intercept {{ uri: {uri}/ }}"))
    }

    fn intercepts_everything(debug: &str, uri: &str) -> bool {
        has_intercept(debug, "http", uri) && has_intercept(debug, "https", uri)
    }

    fn enabled_socks(host: &str, port: u16) -> ProxySettings {
        ProxySettings {
            proxy_type: ProxyType::Socks5,
            ..enabled(host, port)
        }
    }

    /// `Proxy::http` accepts `ftp://nope:1`, which detection drops, so the slot
    /// falls back to `ALL_PROXY` and the hidden lowercase spelling stays unused.
    #[test]
    fn the_real_parser_drops_what_detection_drops_and_falls_back_to_all_proxy() {
        let vars = [
            ("HTTP_PROXY", "ftp://nope:1"),
            ("http_proxy", "http://ok:1"),
            ("ALL_PROXY", "http://all:1"),
        ]
        .map(|(k, v)| (k.to_string(), v.to_string()));

        let e = crate::proxy::system_proxy_from_env(&vars, parse_captured_proxy);

        let caps = HostCaps::assume_all_present();
        let d = format!(
            "{:?}",
            build_client_with(&ProxyPlan::Direct, &caps, || e).unwrap()
        );
        assert!(intercepts_everything(&d, "http://all:1"), "{d}");
        assert!(!d.contains("nope") && !d.contains("ok:1"), "{d}");
    }

    /// While SONE proxies, its plan is the whole answer, so the captured
    /// environment is not even produced.
    ///
    /// Observable because the thunk is the seam: a real call flips the flag.
    #[test]
    fn a_proxied_build_never_produces_the_captured_environment() {
        let caps = HostCaps::assume_all_present();
        let asked = std::cell::Cell::new(false);
        let never = || {
            asked.set(true);
            CapturedProxies::default()
        };

        let p = plan(&enabled("127.0.0.1", 3128), &caps).unwrap();
        build_client_with(&p, &caps, never).expect("a valid plan builds");
        assert!(
            !asked.get(),
            "the captured environment was produced for a proxied plan, where it \
             is thrown away"
        );
    }

    /// And this proves the test above is not vacuous: the `Direct` arm does
    /// reach for it, so the flag is capable of being set.
    #[test]
    fn a_direct_build_does_produce_the_captured_environment() {
        let caps = HostCaps::assume_all_present();
        let asked = std::cell::Cell::new(false);
        let once = || {
            asked.set(true);
            CapturedProxies::default()
        };
        build_client_with(&ProxyPlan::Direct, &caps, once).unwrap();
        assert!(asked.get(), "the Direct route must consult the capture");
    }

    fn proxy_for(uri: &str) -> reqwest::Proxy {
        reqwest::Proxy::http(uri).expect("test proxy uri")
    }

    fn corporate() -> CapturedProxies {
        CapturedProxies {
            http: Some(Ok(proxy_for("http://corp:8080"))),
            https: Some(Ok(reqwest::Proxy::https("http://corp:8443").unwrap())),
            no_proxy: Some("intranet.example".into()),
        }
    }

    /// The inverse of the startup scrub, and the regression it exists to
    /// prevent. A corporate user launches with SONE's proxy on, so startup
    /// removed their exported `http_proxy`; they then turn SONE's proxy off.
    /// `Direct` means their system's configuration applies — but reqwest's
    /// auto-detection now reads an environment we emptied, so without the
    /// captured values this client would egress direct, past the proxy their
    /// system requires.
    #[test]
    fn turning_the_proxy_off_restores_the_system_proxy_we_removed() {
        let caps = HostCaps::assume_all_present();
        let c = build_client_with(&ProxyPlan::Direct, &caps, corporate).unwrap();
        let d = format!("{c:?}");
        assert!(has_intercept(&d, "http", "http://corp:8080"), "{d}");
        assert!(has_intercept(&d, "https", "http://corp:8443"), "{d}");
        // The bypass list travels with them, or every intranet host that was
        // meant to go direct starts going through the proxy instead.
        assert!(d.contains("intranet.example"), "{d}");
    }

    /// Nothing was scrubbed — the ordinary case, and every launch with the
    /// proxy off. reqwest must be left to read the environment itself, so the
    /// client carries no proxy of ours.
    #[test]
    fn an_unscrubbed_direct_client_carries_no_proxy_of_our_own() {
        let caps = HostCaps::assume_all_present();
        let c = build_client_with(&ProxyPlan::Direct, &caps, CapturedProxies::default).unwrap();
        // the HTTP client's own system matcher, still doing its own detection. Debug
        // prints it as a plain `Matcher` like ours, so the count is what tells
        // that nothing was added beside it.
        let d = format!("{c:?}");
        assert_eq!(d.matches("Matcher").count(), 1, "{d}");
    }

    /// While SONE proxies, its own plan is the whole answer. Letting the
    /// captured configuration through here would add a second proxy the user
    /// did not ask this app to use, and reqwest matches proxies in order.
    #[test]
    fn a_proxied_client_never_also_carries_the_captured_system_proxy() {
        let caps = HostCaps::assume_all_present();
        let p = plan(&enabled("127.0.0.1", 3128), &caps).unwrap();
        let d = format!("{:?}", build_client_with(&p, &caps, corporate).unwrap());
        assert!(intercepts_everything(&d, "http://127.0.0.1:3128"), "{d}");
        assert!(
            !d.contains("corp"),
            "SONE's plan must be the only proxy: {d}"
        );
    }

    /// A malformed shell variable must not take the app down. Auto-detection
    /// would have ignored it, so skipping it is the faithful behaviour; the
    /// usable half is still restored.
    #[test]
    fn an_unusable_captured_value_is_skipped_rather_than_blocking() {
        let caps = HostCaps::assume_all_present();
        let vars = [
            ("http_proxy", "ftp://nope:1"),
            ("https_proxy", "http://corp:8443"),
        ]
        .map(|(k, v)| (k.to_string(), v.to_string()));
        let sys = crate::proxy::system_proxy_from_env(&vars, parse_captured_proxy);
        let c = build_client_with(&ProxyPlan::Direct, &caps, || sys)
            .expect("a malformed captured value must not block egress");
        let d = format!("{c:?}");
        assert!(has_intercept(&d, "https", "http://corp:8443"), "{d}");
        assert!(!d.contains("nope"), "{d}");
    }

    #[test]
    fn direct_plan_yields_a_usable_client() {
        let caps = HostCaps::assume_all_present();
        let h = ProxiedHttp::from_plan(&ProxyPlan::Direct, &caps);
        assert!(h.client().is_ok());
    }

    #[test]
    fn valid_proxy_plan_yields_a_usable_client() {
        let caps = HostCaps::assume_all_present();
        let p = plan(&enabled("127.0.0.1", 3128), &caps).unwrap();
        assert!(ProxiedHttp::from_plan(&p, &caps).client().is_ok());
    }

    #[test]
    fn credentials_travel_beside_the_uri_not_inside_it() {
        let caps = HostCaps::assume_all_present();
        let mut s = enabled("127.0.0.1", 3128);
        s.username = Some("bob".into());
        s.password = Some("hunter2".into());
        let p = plan(&s, &caps).unwrap();

        // This is the exact string `build_client` hands to `reqwest::Proxy::all`.
        // Asserting the whole URI, not just the absence of a password, is what
        // makes this fail if credentials ever get folded into it.
        let route = p.route(Capability::Api, &caps).unwrap();
        let Route::Via { uri, creds } = route else {
            panic!("an enabled proxy must not route as NoProxy");
        };
        assert_eq!(uri, "http://127.0.0.1:3128");
        assert!(creds.is_some(), "credentials must arrive beside the uri");

        // Only `Proxy::basic_auth` reunites them with that endpoint.
        assert!(build_client(&p, &caps).is_ok());
    }

    /// The one failure `plan` cannot see, and it must surface as a block
    /// reason, never a proxy-less client.
    #[test]
    fn a_plannable_host_that_is_no_url_blocks_with_a_cause_instead_of_a_direct_client() {
        let caps = HostCaps::assume_all_present();
        let p = plan(&enabled(INVALID_IPV4_HOST, 3128), &caps).unwrap();
        let err = ProxiedHttp::from_plan(&p, &caps).client().unwrap_err();
        assert!(err.cause.contains(INVALID_IPV4_HOST), "{}", err.cause);
        assert!(
            err.cause
                .ends_with("): builder error: invalid IPv4 address"),
            "{}",
            err.cause
        );
    }

    /// the HTTP client looks a proxy host up only when a request goes out, so an
    /// unresolvable one still builds. That is fail-closed: the client
    /// intercepts every request, so it fails at the proxy rather than reaching
    /// the network directly. `.invalid` is reserved by RFC 6761 and can never
    /// resolve.
    #[test]
    fn an_unresolvable_proxy_still_yields_a_fully_proxied_client() {
        let caps = HostCaps::assume_all_present();
        for (settings, uri) in [
            (
                enabled("no-such-host.invalid", 3128),
                "http://no-such-host.invalid:3128",
            ),
            (
                enabled_socks("no-such-host.invalid", 3128),
                "socks5h://no-such-host.invalid:3128",
            ),
        ] {
            let p = plan(&settings, &caps).unwrap();
            let c = ProxiedHttp::from_plan(&p, &caps).client().unwrap();
            assert!(intercepts_everything(&format!("{c:?}"), uri), "{c:?}");
        }
    }

    // The SOCKS route really speaks SOCKS5 to the proxy. Without the HTTP client's
    // `socks` feature the same client still builds, so only the bytes on the
    // wire tell that the support is there.
    #[tokio::test]
    async fn a_socks_route_greets_the_proxy_in_socks5() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let caps = HostCaps::assume_all_present();
        let p = plan(&enabled_socks("127.0.0.1", port), &caps).unwrap();
        let client = ProxiedHttp::from_plan(&p, &caps).client().unwrap();
        let request = tokio::spawn(async move {
            let _ = client.get("http://origin.invalid/").send().await;
        });

        let (mut stream, _) = tokio::time::timeout(Duration::from_secs(5), listener.accept())
            .await
            .expect("the client never dialed the proxy")
            .unwrap();
        let mut version = [0u8; 1];
        tokio::io::AsyncReadExt::read_exact(&mut stream, &mut version)
            .await
            .unwrap();
        drop(stream);
        request.await.unwrap();

        assert_eq!(version, [5]);
    }

    /// A client that is guaranteed unproxied, whatever the developer's shell
    /// exported. `ProxiedHttp::from_plan(Direct, ..)` would consult the
    /// captured environment, and a machine with `http_proxy` set would send
    /// these loopback requests somewhere else entirely.
    fn direct_cell() -> (ProxiedHttp, reqwest::Client) {
        let c = build_client_with(
            &ProxyPlan::Direct,
            &HostCaps::assume_all_present(),
            CapturedProxies::default,
        )
        .unwrap();
        (ProxiedHttp::wrap(Ok(c.clone()), Ok(Route::NoProxy)), c)
    }

    /// One connection, one 404, then gone. Enough to prove an origin answered.
    async fn origin_that_refuses_us() -> std::net::SocketAddr {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            if let Ok((mut sock, _)) = l.accept().await {
                let _ = sock.read(&mut [0u8; 2048]).await;
                let _ = sock
                    .write_all(
                        b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
                    )
                    .await;
                let _ = sock.shutdown().await;
            }
        });
        addr
    }

    /// A port with nothing behind it, so the connect is refused rather than
    /// hanging until a timeout the test would have to wait out.
    fn nothing_is_listening_here() -> std::net::SocketAddr {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap()
        // `l` drops here; the port is closed before anyone dials it.
    }

    /// The distinction the whole attribution rests on, measured against real
    /// reqwest errors rather than asserted from its documentation.
    ///
    /// A proxy whose name never resolves and a port with nothing behind it are
    /// both "no answer came back". A 404 is an answer, and reqwest hands it
    /// back as `Ok` — which is why an origin refusing SONE can never be read
    /// as a proxy that is not there.
    #[tokio::test]
    async fn only_a_request_that_got_no_answer_counts_as_a_transport_failure() {
        let caps = HostCaps::assume_all_present();
        let p = plan(&enabled("no-such-host.invalid", 3128), &caps).unwrap();
        let proxied = ProxiedHttp::from_plan(&p, &caps).client().unwrap();
        let e = proxied
            .get("https://auth.example.com/oauth2/device_authorization")
            .send()
            .await
            .unwrap_err();
        assert!(
            is_transport_failure(&e),
            "an http proxy that does not resolve must read as a transport failure: {e}"
        );

        let (_, direct) = direct_cell();
        let e = direct
            .get(format!("http://{}/", nothing_is_listening_here()))
            .send()
            .await
            .unwrap_err();
        assert!(is_transport_failure(&e), "a refused connect too: {e}");

        let addr = origin_that_refuses_us().await;
        let resp = direct
            .get(format!("http://{addr}/"))
            .send()
            .await
            .expect("a 404 is an answer, not an error");
        assert_eq!(resp.status(), 404);
    }

    /// One unanswered request, tagged with the generation its client came from.
    async fn one_unanswered(cell: &ProxiedHttp, c: &reqwest::Client) {
        let dead = nothing_is_listening_here();
        let (generation, _) = cell.client_at();
        assert!(
            cell.observe_at(generation, c.get(format!("http://{dead}/")).send().await)
                .is_err(),
            "a closed port must not answer"
        );
    }

    /// The asymmetry, which is the whole of the safety argument: raising the
    /// state takes two unanswered requests in a row, lowering it takes one
    /// answered request.
    ///
    /// One failure is not enough because the action this state offers removes
    /// containment. A two-second wifi drop mid-login would otherwise leave a
    /// standing "turn off your proxy" bar in front of a user whose proxy is
    /// fine — nothing clears the count but a request, and reading the status
    /// deliberately sends none.
    #[tokio::test]
    async fn two_in_a_row_raise_it_and_one_answer_undoes_it() {
        let (cell, c) = direct_cell();
        assert!(
            !cell.unreachable(),
            "a cell that has sent nothing has observed nothing"
        );

        one_unanswered(&cell, &c).await;
        assert!(
            !cell.unreachable(),
            "one blip must never put a disable-the-proxy button on screen"
        );

        one_unanswered(&cell, &c).await;
        assert!(cell.unreachable(), "still failing on the next attempt");

        let addr = origin_that_refuses_us().await;
        let (generation, _) = cell.client_at();
        let resp = cell
            .observe_at(generation, c.get(format!("http://{addr}/")).send().await)
            .expect("observe must hand the outcome straight back");
        assert_eq!(resp.status(), 404, "a refusal from the origin, not silence");
        assert!(
            !cell.unreachable(),
            "one answered request is the whole of the recovery"
        );
    }

    /// Reconfiguring drops the verdict with the client it was about. Without
    /// this the proxy a user just switched to would inherit the silence of the
    /// one they switched away from, and the banner would name the new host for
    /// the old host's failure.
    #[tokio::test]
    async fn a_reconfigured_cell_starts_with_no_verdict() {
        let caps = HostCaps::assume_all_present();
        let (cell, c) = direct_cell();
        one_unanswered(&cell, &c).await;
        one_unanswered(&cell, &c).await;
        assert!(cell.unreachable());

        cell.replace(&plan(&enabled("127.0.0.1", 3128), &caps).unwrap(), &caps)
            .expect("a valid plan builds");
        assert!(!cell.unreachable());
    }

    /// The race the generation tag exists to close, in both directions.
    ///
    /// A request in flight when the user saves new settings belongs to the
    /// client it started on. Counting its failure against the replacement
    /// would report a freshly saved, working proxy as unreachable *under its
    /// own name* — and the inverse, an old client's success clearing a count
    /// the new one earned, would hide a real outage.
    #[tokio::test]
    async fn an_observation_about_a_client_the_cell_has_replaced_is_dropped() {
        let caps = HostCaps::assume_all_present();
        let (cell, c) = direct_cell();
        let stale = cell.client_at().0;

        cell.replace(&plan(&enabled("127.0.0.1", 3128), &caps).unwrap(), &caps)
            .expect("a valid plan builds");

        let dead = nothing_is_listening_here();
        for _ in 0..2 {
            let _ = cell.observe_at(stale, c.get(format!("http://{dead}/")).send().await);
        }
        assert!(
            !cell.unreachable(),
            "the replaced client's silence must not be charged to its replacement"
        );

        let live = cell.client_at().0;
        for _ in 0..2 {
            let _ = cell.observe_at(live, c.get(format!("http://{dead}/")).send().await);
        }
        assert!(
            cell.unreachable(),
            "the live client's own silence does count"
        );

        let addr = origin_that_refuses_us().await;
        let _ = cell.observe_at(stale, c.get(format!("http://{addr}/")).send().await);
        assert!(
            cell.unreachable(),
            "and a stale success must not clear a live count"
        );
    }

    #[test]
    fn replace_swaps_the_cell_without_reconstructing_consumers() {
        let caps = HostCaps::assume_all_present();
        let h = ProxiedHttp::from_plan(&ProxyPlan::Direct, &caps);
        let clone = h.clone();
        let p = plan(&enabled(INVALID_IPV4_HOST, 3128), &caps).unwrap();
        assert!(
            h.replace(&p, &caps).is_err(),
            "an unbuildable proxy must report its own build failure"
        );
        // The clone observes the new state: there is one cell, not two clients.
        assert!(clone.client().is_err());
    }

    #[test]
    fn a_poisoned_cell_neither_blocks_egress_nor_drops_the_proxy() {
        let caps = HostCaps::assume_all_present();
        let p = plan(&enabled("127.0.0.1", 3128), &caps).unwrap();
        let h = ProxiedHttp::from_plan(&p, &caps);

        // A std lock is only poisoned by a real panic, so stage one. The hook is
        // silenced across the join and restored before any assertion below, so a
        // genuine failure still prints.
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let poisoner = h.clone();
        let outcome = std::thread::spawn(move || {
            let _held = poisoner.cell.write().unwrap();
            panic!("deliberate: poisons the cell while the write lock is held");
        })
        .join();
        std::panic::set_hook(prev);

        assert!(
            outcome.is_err(),
            "the staged panic must actually have happened"
        );
        assert!(h.cell.read().is_err(), "the cell must now be poisoned");

        // Reading through the poison: an unrelated panic must not block egress,
        // and must not hand back a client that lost its proxy.
        let c = h.client().expect("a poisoned cell must not block egress");
        assert!(intercepts_everything(
            &format!("{c:?}"),
            "http://127.0.0.1:3128"
        ));

        // Writing through the poison: `replace` still lands, and a clone sees it.
        let observer = h.clone();
        let blocked = plan(&enabled(INVALID_IPV4_HOST, 3128), &caps).unwrap();
        assert!(h.replace(&blocked, &caps).is_err());
        assert!(
            observer.client().is_err(),
            "replace must land through the poison, not be dropped"
        );
    }

    #[test]
    fn an_explicitly_blocked_cell_never_hands_out_a_client() {
        // Settings that do not form a plan at all must land here, not on
        // `ProxyPlan::Direct`: "we could not understand your proxy" must never
        // resolve to "so we went around it".
        let h = ProxiedHttp::blocked("proxy host must be ASCII");
        let err = h.client().unwrap_err();
        assert_eq!(err.cause, "proxy host must be ASCII");

        // And the same for a cell that starts usable and is then blocked.
        let caps = HostCaps::assume_all_present();
        let live = ProxiedHttp::from_plan(&ProxyPlan::Direct, &caps);
        let observer = live.clone();
        assert!(live.client().is_ok());
        live.block("proxy port must not be 0");
        assert_eq!(
            observer.client().unwrap_err().cause,
            "proxy port must not be 0",
            "block must land in the shared cell, not a private copy"
        );
    }

    /// The falsifying test for the generation guard. Note the direction: the
    /// SLOW build is the one that yields a real client (~17ms to stand up a
    /// connector), and the FAST one is the blocked plan (~0.3ms, because
    /// `Proxy::all` rejects the `999.999.999.999` URL before any connector is built).
    /// So the stale winner under a broken implementation is a *usable* client
    /// built from settings the user already replaced.
    #[test]
    fn a_slow_older_replace_never_overwrites_the_newer_settings() {
        let caps = HostCaps::assume_all_present();

        for _ in 0..16 {
            let h = ProxiedHttp::from_plan(&ProxyPlan::Direct, &caps);
            let older = plan(&enabled("127.0.0.1", 3128), &caps).unwrap();
            let newer = plan(&enabled(INVALID_IPV4_HOST, 3128), &caps).unwrap();

            let before = h.next.load(Ordering::SeqCst);
            let slow = h.clone();
            let t = std::thread::spawn(move || {
                slow.replace(&older, &caps).expect("the older plan builds");
            });

            // Pin the generation order without pinning the completion order:
            // spin only until the older caller has claimed its generation. It
            // is then ~17ms from storing, while this thread is ~0.3ms from it.
            while h.next.load(Ordering::SeqCst) == before {
                std::hint::spin_loop();
            }
            assert!(h.replace(&newer, &caps).is_err());
            t.join().unwrap();

            let err = h.client().unwrap_err();
            assert!(
                err.cause.contains(INVALID_IPV4_HOST),
                "the newest settings must win even though their predecessor's \
                 build finished last; cell holds a client from the old ones"
            );
        }
    }

    /// The same rule with the race removed, so it cannot pass by luck — and in
    /// the direction that actually fails open. `next` and `store` are exactly
    /// what two interleaved `replace` calls use; only the interleaving is
    /// pinned. enable -> disable -> enable: if the `Direct` build lands last,
    /// the cell goes unproxied while the saved settings say enabled.
    #[test]
    fn the_newest_caller_wins_no_matter_which_build_finished_last() {
        let caps = HostCaps::assume_all_present();
        let h = ProxiedHttp::from_plan(&ProxyPlan::Direct, &caps);
        let proxied = plan(&enabled("127.0.0.1", 3128), &caps).unwrap();

        // Two callers claim in order; their builds complete in the opposite one.
        let disable = h.claim();
        let reenable = h.claim();
        h.store(
            reenable,
            build_client(&proxied, &caps),
            proxied.route(Capability::Api, &caps),
        );
        h.store(
            disable,
            build_client(&ProxyPlan::Direct, &caps),
            ProxyPlan::Direct.route(Capability::Api, &caps),
        );

        let c = h
            .client()
            .expect("a usable plan must still yield a usable client");
        assert!(
            intercepts_everything(&format!("{c:?}"), "http://127.0.0.1:3128"),
            "a late `Direct` build must not strip the proxy the user re-enabled: {c:?}"
        );

        // And the reverse: a late proxied build must not resurrect a proxy the
        // user has since turned off.
        let enable = h.claim();
        let disable = h.claim();
        h.store(
            disable,
            build_client(&ProxyPlan::Direct, &caps),
            ProxyPlan::Direct.route(Capability::Api, &caps),
        );
        h.store(
            enable,
            build_client(&proxied, &caps),
            proxied.route(Capability::Api, &caps),
        );
        let c = h.client().unwrap();
        assert!(
            !intercepts_everything(&format!("{c:?}"), "http://127.0.0.1:3128"),
            "a late proxied build must not outlive the settings that asked for it"
        );
    }

    /// The generation-taking entry points must honour the claim they are
    /// handed rather than taking a fresh one.
    ///
    /// This is what lets `set_proxy_settings` claim beside its write to disk
    /// instead of inside the `spawn_blocking` closure that builds the client.
    /// If `apply_at` quietly re-claimed, the cell's order would go back to
    /// being whichever build reached the blocking pool first — and a save that
    /// persisted "enabled" could leave a `Direct` client egressing.
    #[test]
    fn apply_at_honours_the_claim_it_was_given() {
        let caps = HostCaps::assume_all_present();
        let h = ProxiedHttp::from_plan(&ProxyPlan::Direct, &caps);
        let proxied = enabled("127.0.0.1", 3128);

        // Claimed in save order: the disable first, the re-enable second.
        let disable = h.claim();
        let reenable = h.claim();
        // Applied in the opposite order, as the blocking pool may well run them.
        h.apply_at(reenable, &proxied, &caps).unwrap();
        let mut off = proxied.clone();
        off.enabled = false;
        h.apply_at(disable, &off, &caps).unwrap();

        let c = h.client().expect("a usable plan yields a client");
        assert!(
            intercepts_everything(&format!("{c:?}"), "http://127.0.0.1:3128"),
            "apply_at took a fresh generation instead of the one it was given,              so the older save won the cell: {c:?}"
        );
    }

    /// A smoke test, and labelled as one so it is not mistaken for the proof.
    ///
    /// The property — `block` runs inline on the async runtime and must never
    /// wait on another writer's build — is carried by the structure:
    /// `replace` builds outside every lock, so there is nothing for `block` to
    /// queue behind. The structure is what to check in review.
    ///
    /// The timing here does not falsify a regression on its own. The `replace`
    /// it races is ~17ms against a 100ms threshold, so an implementation that
    /// did hold the lock across the build would still pass. Making it sharp
    /// needs a build that blocks for a controllable duration, which means
    /// injecting the builder; that is worth doing the day the structure
    /// changes, and until then this catches only a gross regression — a lock
    /// held across something far slower than a build.
    #[test]
    fn block_does_not_visibly_queue_behind_a_slow_replace_smoke() {
        let caps = HostCaps::assume_all_present();
        let h = ProxiedHttp::from_plan(&ProxyPlan::Direct, &caps);
        let p = plan(&enabled("127.0.0.1", 3128), &caps).unwrap();

        let before = h.next.load(Ordering::SeqCst);
        let slow = h.clone();
        let t = std::thread::spawn(move || {
            slow.replace(&p, &caps).expect("a valid plan builds");
        });
        while h.next.load(Ordering::SeqCst) == before {
            std::hint::spin_loop();
        }

        let t0 = std::time::Instant::now();
        h.block("proxy port must not be 0");
        let waited = t0.elapsed();
        t.join().unwrap();

        assert!(
            waited < std::time::Duration::from_millis(100),
            "block waited {waited:?} — it is holding, or queueing behind, the \
             build lock. Note the converse does not hold: passing this is not \
             evidence that it is not."
        );
    }

    #[test]
    fn settings_that_do_not_form_a_plan_block_the_cell_instead_of_going_direct() {
        // This is the case `AppState::new` hits on a corrupt saved proxy. A
        // `ProxyPlan::Direct` fallback here would mean every request silently
        // leaves the machine unproxied.
        let caps = HostCaps::assume_all_present();
        for bad in [
            enabled("127.0.0.1", 0),
            enabled("proxy.local:3128", 3128),
            enabled("ho st", 3128),
            enabled("[::1]", 3128),
            enabled("", 3128),
            enabled("пример.рф", 3128),
        ] {
            assert!(
                crate::proxy::plan(&bad, &caps).is_err(),
                "{bad:?} was expected to be unplannable"
            );
            let err = match ProxiedHttp::from_settings(&bad, &caps).client() {
                Err(e) => e,
                Ok(c) => panic!("{bad:?} must block, but yielded a client: {c:?}"),
            };
            assert!(!err.cause.is_empty(), "a block must carry its cause");
        }

        // The legitimate direct case must survive that strictness.
        let mut off = enabled("127.0.0.1", 3128);
        off.enabled = false;
        assert!(
            ProxiedHttp::from_settings(&off, &caps).client().is_ok(),
            "a disabled proxy is Direct, not a block"
        );
    }

    #[test]
    fn applying_unplannable_settings_blocks_a_live_cell() {
        // The `set_proxy_settings` path: a cell that is serving traffic must go
        // blocked, not fall back to direct, when the new settings do not plan.
        let caps = HostCaps::assume_all_present();
        let h = ProxiedHttp::from_plan(&ProxyPlan::Direct, &caps);
        let observer = h.clone();
        assert!(h.client().is_ok());

        let reported = h
            .apply(&enabled("127.0.0.1", 0), &caps)
            .expect_err("apply must hand the caller the reason it blocked");
        assert!(reported.cause.contains("port"), "got: {}", reported.cause);
        let err = observer
            .client()
            .expect_err("unplannable settings must block the shared cell");
        assert!(err.cause.contains("port"), "got: {}", err.cause);

        // And a subsequent good save recovers it, through the same entry point.
        h.apply(&enabled("127.0.0.1", 3128), &caps)
            .expect("a usable proxy must report success");
        let c = observer
            .client()
            .expect("a valid save must unblock the cell");
        assert!(intercepts_everything(
            &format!("{c:?}"),
            "http://127.0.0.1:3128"
        ));
    }

    #[test]
    fn apply_reports_the_failures_plan_cannot_see() {
        // `plan` says yes and the build says no. `apply` must still hand that
        // back: the save path has nothing else to report to the user, and
        // reading the cell instead would report whatever a concurrent caller
        // left there.
        let caps = HostCaps::assume_all_present();
        let h = ProxiedHttp::from_plan(&ProxyPlan::Direct, &caps);
        let s = enabled(INVALID_IPV4_HOST, 3128);
        assert!(plan(&s, &caps).is_ok(), "this must fail at build, not plan");

        let err = h
            .apply(&s, &caps)
            .expect_err("an unbuildable plan must not report success");
        assert!(err.cause.contains(INVALID_IPV4_HOST), "got: {}", err.cause);
        assert!(
            h.client().is_err(),
            "and the cell must be blocked, not direct"
        );
    }

    #[test]
    fn a_stored_plan_is_announced_and_a_stale_one_is_not() {
        let caps = HostCaps::assume_all_present();
        let h = ProxiedHttp::from_plan(&ProxyPlan::Direct, &caps);
        let mut changes = h.changes();
        let older = h.claim();
        let newer = h.claim();

        let proxied = plan(&enabled("127.0.0.1", 3128), &caps).unwrap();

        h.replace_at(newer, &proxied, &caps).unwrap();
        assert!(changes.has_changed().unwrap());
        changes.mark_unchanged();
        h.replace_at(older, &ProxyPlan::Direct, &caps).unwrap();

        assert!(!changes.has_changed().unwrap());
        assert_eq!(h.route(), proxied.route(Capability::Api, &caps));
        h.replace(&proxied, &caps).unwrap();
        assert!(!changes.has_changed().unwrap());
    }

    async fn read_proxied_request_head(
        client: reqwest::Client,
        listener: tokio::net::TcpListener,
    ) -> String {
        use tokio::io::AsyncReadExt;

        let request = tokio::spawn(async move {
            let _ = client.get("http://origin.invalid/").send().await;
        });
        let head_future = async {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") {
                let mut byte = [0u8; 1];
                if stream.read(&mut byte).await.unwrap() == 0 {
                    break;
                }
                head.push(byte[0]);
            }
            head
        };
        let head = tokio::time::timeout(Duration::from_secs(5), head_future)
            .await
            .expect("the client never sent a request to the proxy");
        request.await.unwrap();
        String::from_utf8(head).unwrap()
    }

    fn format_basic_header(login: &str) -> String {
        use base64::Engine;
        let encoded = base64::engine::general_purpose::STANDARD.encode(login);
        format!("proxy-authorization: Basic {encoded}\r\n")
    }

    #[tokio::test]
    async fn proxy_credentials_reach_the_proxy_byte_for_byte() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let caps = HostCaps::assume_all_present();
        let mut settings = enabled("127.0.0.1", port);
        settings.username = Some("b%40b".into());
        settings.password = Some("p%41ss:wörd@".into());
        let client = ProxiedHttp::from_settings(&settings, &caps)
            .client()
            .unwrap();

        let head = read_proxied_request_head(client, listener).await;

        assert!(
            head.contains(&format_basic_header("b%40b:p%41ss:wörd@")),
            "{head}"
        );
    }

    #[tokio::test]
    async fn restored_system_proxy_credentials_are_decoded_once() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let value = format!("http://us%40er:p%3Aw@127.0.0.1:{port}");
        let vars = [("HTTP_PROXY".to_string(), value)];
        let capture = crate::proxy::system_proxy_from_env(&vars, parse_captured_proxy);
        let caps = HostCaps::assume_all_present();
        let client = build_client_with(&ProxyPlan::Direct, &caps, || capture).unwrap();

        let head = read_proxied_request_head(client, listener).await;

        assert!(head.contains(&format_basic_header("us@er:p:w")), "{head}");
    }

    // The restored value travels through the HTTP client's `Url` and is parsed again
    // by hyper-util, and a value that does not survive that loses its
    // intercept without an error.
    #[test]
    fn a_restored_system_proxy_is_dialed_where_detection_dials() {
        use hyper_util::client::proxy::matcher::Matcher;

        fn find_dial_target(uri: &http::Uri) -> (String, String, u16) {
            let scheme = uri.scheme_str().unwrap().to_string();
            let default_port = if scheme == "https" { 443 } else { 80 };
            let host = uri.host().unwrap().to_ascii_lowercase();
            (scheme, host, uri.port_u16().unwrap_or(default_port))
        }

        let caps = HostCaps::assume_all_present();
        let origin: http::Uri = "http://origin.example/".parse().unwrap();
        for value in [
            "proxy.local:8080",
            "127.0.0.1:3128",
            "proxy.local",
            "HTTP://Proxy.Local:81",
            "https://proxy.local",
            "socks5://127.0.0.1",
            "socks4a://proxy.local:1",
            "http://[::1]:3128",
            "http://us%40er:p%3Aw@proxy.local:1",
            "user:secret@proxy.local:8080",
            "http://a@b:pw@proxy.local:1",
            "http://proxy.local:/x?y#z",
            "proxy.local:99999",
            "proxy.local:+80",
        ] {
            let intercept = Matcher::builder()
                .http(value.to_string())
                .build()
                .intercept(&origin)
                .expect("detection uses every value here");
            let vars = [("HTTP_PROXY".to_string(), value.to_string())];
            let capture = crate::proxy::system_proxy_from_env(&vars, parse_captured_proxy);
            let client = build_client_with(&ProxyPlan::Direct, &caps, || capture).unwrap();
            let debug = format!("{client:?}");
            let restored_uri = debug
                .split_once("http: Intercept { uri: ")
                .and_then(|(_, rest)| rest.split_once(' '))
                .map(|(uri, _)| uri.parse::<http::Uri>().unwrap());

            assert_eq!(
                restored_uri.as_ref().map(find_dial_target),
                Some(find_dial_target(intercept.uri())),
                "{value:?}: {debug}"
            );
        }
    }

    #[test]
    fn a_system_proxy_detection_uses_but_reqwest_cannot_build_blocks() {
        let vars = [("HTTP_PROXY".to_string(), "http://:8080".to_string())];
        let capture = crate::proxy::system_proxy_from_env(&vars, parse_captured_proxy);
        let caps = HostCaps::assume_all_present();

        let client = build_client_with(&ProxyPlan::Direct, &caps, || capture);

        assert!(client.is_err(), "{client:?}");
    }

    #[tokio::test]
    async fn a_refused_connection_keeps_its_cause_in_the_error_message() {
        let (_, client) = direct_cell();
        let addr = nothing_is_listening_here();

        let error = client
            .get(format!("http://{addr}/"))
            .send()
            .await
            .unwrap_err();

        let message = sone_core::SoneError::from(error).to_string();
        assert!(message.contains("Connection refused"), "{message}");
    }
}
