use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngExt;
use serde::Serialize;
use sha2::{Digest, Sha256};
use sone_core::percent;

pub const REDIRECT_URI: &str = "https://tidal.com/android/login/auth";
const AUTHORIZE_URL: &str = "https://login.tidal.com/authorize";

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PkceAuthParams {
    pub authorize_url: String,
    pub code_verifier: String,
    pub client_unique_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RedirectError {
    WrongAddress,
    Refusal(String),
    MissingCode,
}

pub fn build_auth_params(client_id: &str) -> PkceAuthParams {
    let mut rng = rand::rng();
    let code_verifier = URL_SAFE_NO_PAD.encode(rng.random::<[u8; 32]>());
    let client_unique_key = format!("{:016x}", rng.random::<u64>());
    PkceAuthParams {
        authorize_url: build_authorize_url(
            client_id,
            &client_unique_key,
            &derive_challenge(&code_verifier),
        ),
        code_verifier,
        client_unique_key,
    }
}

fn derive_challenge(code_verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(code_verifier))
}

fn build_authorize_url(client_id: &str, client_unique_key: &str, code_challenge: &str) -> String {
    format!(
        "{AUTHORIZE_URL}?response_type=code&redirect_uri={}&client_id={}&lang=EN&appMode=android\
         &client_unique_key={client_unique_key}&code_challenge={code_challenge}\
         &code_challenge_method=S256&restrict_signup=true",
        percent::encode(REDIRECT_URI),
        percent::encode(client_id),
    )
}

pub fn parse_redirect_code(text: &str) -> Result<String, RedirectError> {
    let text: String = text.split_whitespace().collect();
    let address = text.split('#').next().unwrap_or_default();
    let query = match address.strip_prefix(REDIRECT_URI) {
        Some("") => return Err(RedirectError::MissingCode),
        Some(rest) => rest.strip_prefix('?'),
        None => None,
    }
    .ok_or(RedirectError::WrongAddress)?;
    let params: Vec<(&str, String)> = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .filter(|(_, value)| !value.is_empty())
        .map(|(name, value)| (name, percent::decode(&value.replace('+', " "))))
        .collect();
    let find = |name: &str| {
        params
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.clone())
    };
    if let Some(error) = find("error") {
        let message = find("error_description").unwrap_or(error);
        return Err(RedirectError::Refusal(message));
    }
    if params.iter().filter(|(key, _)| *key == "code").count() > 1 {
        return Err(RedirectError::MissingCode);
    }
    find("code").ok_or(RedirectError::MissingCode)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_challenge_matches_the_example_of_rfc_7636() {
        assert_eq!(
            derive_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn the_authorize_url_lists_the_parameters_and_encodes_the_client_id() {
        assert_eq!(
            build_authorize_url("id&x=1 #/", "00ff", "chal-lenge_"),
            "https://login.tidal.com/authorize?response_type=code\
             &redirect_uri=https%3A%2F%2Ftidal.com%2Fandroid%2Flogin%2Fauth\
             &client_id=id%26x%3D1%20%23%2F&lang=EN&appMode=android&client_unique_key=00ff\
             &code_challenge=chal-lenge_&code_challenge_method=S256&restrict_signup=true"
        );
    }

    #[test]
    fn every_attempt_has_its_own_verifier_and_key_and_the_url_carries_only_the_challenge() {
        let first = build_auth_params("client");
        let second = build_auth_params("client");

        assert_ne!(first.code_verifier, second.code_verifier);
        assert_ne!(first.client_unique_key, second.client_unique_key);
        assert_eq!(first.code_verifier.len(), 43);
        assert_eq!(first.client_unique_key.len(), 16);
        assert!(!first.authorize_url.contains(&first.code_verifier));
        assert_eq!(
            first.authorize_url,
            build_authorize_url(
                "client",
                &first.client_unique_key,
                &derive_challenge(&first.code_verifier)
            )
        );
    }

    #[test]
    fn the_code_is_read_from_the_redirect_url_alone() {
        for text in [
            "https://tidal.com/android/login/auth?code=abc%2Fd",
            "  https://tidal.com/android/login/auth?code=abc%2Fd&state=na&lang=en\n",
            "https://tidal.com/android/login/\nauth?code=ab\r\nc%2Fd",
            "https://tidal.com/android/login/auth?state=na&code=abc%2Fd#_=_",
        ] {
            assert_eq!(parse_redirect_code(text), Ok("abc/d".into()), "{text}");
        }
        for text in [
            "",
            "abcdefghijklmnop",
            "tidal.com/android/login/auth?code=abc",
            "http://tidal.com/android/login/auth?code=abc",
            "https://tidal.com/android/login/authx?code=abc",
            "https://tidal.com:8443/android/login/auth?code=abc",
            "https://user@tidal.com/android/login/auth?code=abc",
            "https://tidal.com.example.org/android/login/auth?code=abc",
            "https://login.tidal.com/android/login/auth?code=abc",
            "https://tidal.com/android/login/auth/?code=abc",
            "https://tidal.com/android/login?code=abc",
            "https://login.tidal.com/authorize?redirect_uri=https://tidal.com/android/login/auth&code=abc",
        ] {
            assert_eq!(parse_redirect_code(text), Err(RedirectError::WrongAddress), "{text}");
        }
        for text in [
            "https://tidal.com/android/login/auth",
            "https://tidal.com/android/login/auth?code=",
            "https://tidal.com/android/login/auth?code=a&code=b",
            "https://tidal.com/android/login/auth?state=code#code=abc",
        ] {
            assert_eq!(
                parse_redirect_code(text),
                Err(RedirectError::MissingCode),
                "{text}"
            );
        }
    }

    #[test]
    fn an_error_in_the_redirect_url_wins_over_a_code() {
        let make_refusal = |message: &str| Err(RedirectError::Refusal(message.into()));

        assert_eq!(
            parse_redirect_code(
                "https://tidal.com/android/login/auth?error=access_denied&error_description=Not+allowed&code=abc"
            ),
            make_refusal("Not allowed")
        );
        assert_eq!(
            parse_redirect_code(
                "https://tidal.com/android/login/auth?error=access_denied&error_description="
            ),
            make_refusal("access_denied")
        );
    }
}
