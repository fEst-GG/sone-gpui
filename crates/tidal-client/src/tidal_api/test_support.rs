use fake_tidal::FakeTidal;
use sone_core::now_secs;
use sone_net::proxy::{plan, HostCaps};
use sone_net::proxy_http::ProxiedHttp;
use sone_net::ProxySettings;

use super::{AuthTokens, BaseUrls, TidalClient};

pub(super) const USER_ID: u64 = 1;

pub(super) fn make_tokens(access_token: &str) -> AuthTokens {
    AuthTokens {
        access_token: access_token.into(),
        refresh_token: "refresh".into(),
        expires_in: 3600,
        token_type: "Bearer".into(),
        user_id: Some(USER_ID),
        issued_at_secs: Some(now_secs()),
    }
}

pub(crate) fn connect(server: &FakeTidal, access_token: &str) -> TidalClient {
    connect_to(&server.url(""), access_token)
}

pub(super) fn connect_to(origin: &str, access_token: &str) -> TidalClient {
    let caps = HostCaps::assume_all_present();
    let direct_plan = plan(&ProxySettings::default(), &caps).unwrap();
    let client = TidalClient::with_base_urls(
        ProxiedHttp::from_plan(&direct_plan, &caps),
        BaseUrls {
            auth: format!("{origin}/auth"),
            api_v1: format!("{origin}/v1"),
            api_v2: format!("{origin}/v2"),
            openapi: format!("{origin}/openapi"),
        },
    );
    client.set_credentials("client", "secret");
    client.set_tokens(Some(make_tokens(access_token)));
    client
}
