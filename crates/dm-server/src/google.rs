//! Signing in with Google, through OpenID Connect's authorization code flow, run on
//! the server so the page needs no script from Google:
//!
//! 1. `start` sends the browser to Google with a random `state` and `nonce` and a
//!    PKCE challenge, and keeps them, with where to go afterwards, in a short-lived
//!    cookie.
//! 2. Google sends the browser back to `callback` with a code. The server checks
//!    `state` against the cookie, exchanges the code (with the PKCE verifier and the
//!    client secret) for an ID token, and checks that token.
//! 3. A verified email address signs in like an email link would: to the account with
//!    that address, made if it's new.
//!
//! The ID token comes straight from Google's token endpoint over TLS, so, as OpenID
//! Connect allows (Core 3.1.3.7), its signature isn't checked; its issuer, audience,
//! expiry and nonce are.

use axum::Json;
use axum::extract::{Query, State};
use axum::http::header::{COOKIE, LOCATION, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::AppState;
use crate::auth::{normalize_email, start_session};
use crate::config::GoogleConfig;
use crate::error::{ApiError, ApiResult};
use crate::limits::{self, ClientIp};
use crate::secret;

/// Long enough to pick an account and agree; a sign-in left longer starts again.
const FLOW_TTL_SECS: i64 = 10 * 60;
const ISSUERS: [&str; 2] = ["https://accounts.google.com", "accounts.google.com"];

/// Which ways of signing in this server offers, for the sign-in page.
pub async fn methods(State(state): State<AppState>) -> Json<Value> {
    Json(json!({"email": true, "google": state.config.google.is_some()}))
}

#[derive(Deserialize)]
pub struct Start {
    next: Option<String>,
}

/// Sends the browser to Google to sign in, then back to `next` (a path on this site).
pub async fn start(State(state): State<AppState>, Query(start): Query<Start>) -> ApiResult<Response> {
    let google = state.config.google.as_ref().ok_or(ApiError::NotFound)?;
    let flow = Flow { state: secret::token(), nonce: secret::token(), verifier: secret::token(), next: start.next.filter(|next| safe_next(next)) };
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(flow.verifier.as_bytes()));
    let url = reqwest::Url::parse_with_params(
        &google.auth_url,
        [
            ("client_id", google.client_id.as_str()),
            ("redirect_uri", &redirect_uri(&state)),
            ("response_type", "code"),
            ("scope", "openid email profile"),
            ("state", &flow.state),
            ("nonce", &flow.nonce),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("prompt", "select_account"),
        ],
    )
    .map_err(anyhow::Error::from)?;
    let cookie = format!("{}={}; {}; Max-Age={FLOW_TTL_SECS}", cookie_name(&state), flow.encode(), cookie_attributes(&state));
    redirect(url.as_str(), [header_value(&cookie)?])
}

#[derive(Deserialize)]
pub struct Callback {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

/// Where Google sends the browser back to. Signs in and goes on to where sign-in
/// started, or goes to the sign-in page with what went wrong.
pub async fn callback(State(state): State<AppState>, ClientIp(ip): ClientIp, headers: HeaderMap, Query(callback): Query<Callback>) -> ApiResult<Response> {
    let google = state.config.google.as_ref().ok_or(ApiError::NotFound)?;
    // The flow's cookie is used once, whatever happens.
    let cleared = header_value(&format!("{}=; {}; Max-Age=0", cookie_name(&state), cookie_attributes(&state)))?;
    let flow = read_cookie(&headers, cookie_name(&state)).and_then(|value| Flow::decode(&value));
    let signed_in = match finish(&state, google, ip, flow.as_ref(), callback).await {
        Ok(email) => start_session(&state, &email.0, email.1.as_deref()),
        Err(problem) => Err(problem),
    };
    match signed_in {
        Ok((_, session)) => {
            let next = flow.and_then(|flow| flow.next).unwrap_or_else(|| "/".to_string());
            redirect(&next, [cleared, session])
        }
        Err(problem) => {
            let message = match problem {
                ApiError::BadRequest(message) | ApiError::TooMany(message) => message,
                other => {
                    tracing::warn!(error = ?other, "Google sign-in failed");
                    "Google sign-in didn't work. Try again, or sign in by email.".to_string()
                }
            };
            let url = reqwest::Url::parse_with_params(&format!("{}/login", state.config.public_url), [("error", message)]).map_err(anyhow::Error::from)?;
            redirect(&format!("/login?{}", url.query().unwrap_or_default()), [cleared])
        }
    }
}

/// The signed-in address and the name Google has for them, or why not.
async fn finish(state: &AppState, google: &GoogleConfig, ip: std::net::IpAddr, flow: Option<&Flow>, callback: Callback) -> ApiResult<(String, Option<String>)> {
    state.limiter.check(limits::VERIFIES_PER_IP, &ip.to_string())?;
    if callback.error.as_deref() == Some("access_denied") {
        return Err(ApiError::BadRequest("Google sign-in was cancelled.".to_string()));
    }
    let expired = || ApiError::BadRequest("That Google sign-in took too long or was started elsewhere. Try again.".to_string());
    let flow = flow.ok_or_else(expired)?;
    if callback.state.as_deref() != Some(flow.state.as_str()) {
        return Err(expired());
    }
    let code = callback.code.ok_or_else(|| ApiError::Internal(anyhow::anyhow!("Google sent no code: {:?}", callback.error)))?;
    let id_token = exchange(state, google, &code, &flow.verifier).await?;
    let claims = claims(&id_token).ok_or_else(|| ApiError::Internal(anyhow::anyhow!("Google's ID token can't be read")))?;
    check(&claims, google, &flow.nonce, crate::db::now_ms() / 1000).map_err(|problem| ApiError::Internal(anyhow::anyhow!(problem)))?;
    if claims["email_verified"] != json!(true) && claims["email_verified"] != json!("true") {
        return Err(ApiError::BadRequest("Your Google account's email address isn't verified, so it can't sign in here. Sign in by email instead.".to_string()));
    }
    let email = claims["email"].as_str().and_then(normalize_email).ok_or_else(|| ApiError::Internal(anyhow::anyhow!("Google's ID token has no email")))?;
    let name = claims["given_name"].as_str().or(claims["name"].as_str()).map(str::to_string);
    Ok((email, name))
}

/// Trades the code for an ID token at Google's token endpoint.
async fn exchange(state: &AppState, google: &GoogleConfig, code: &str, verifier: &str) -> ApiResult<String> {
    let response = reqwest::Client::new()
        .post(&google.token_url)
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("client_id", &google.client_id),
            ("client_secret", &google.client_secret),
            ("redirect_uri", &redirect_uri(state)),
            ("code_verifier", verifier),
        ])
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(anyhow::Error::from)?;
    let status = response.status();
    let body: Value = response.json().await.map_err(anyhow::Error::from)?;
    if !status.is_success() {
        return Err(ApiError::Internal(anyhow::anyhow!("Google's token endpoint answered {status}: {}", body["error"])));
    }
    body["id_token"].as_str().map(str::to_string).ok_or_else(|| ApiError::Internal(anyhow::anyhow!("Google sent no ID token")))
}

/// The claims in an ID token's payload.
fn claims(id_token: &str) -> Option<Value> {
    let payload = id_token.split('.').nth(1)?;
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok()?).ok()
}

/// Whether the token is from Google, for this app, unexpired, and for this sign-in.
fn check(claims: &Value, google: &GoogleConfig, nonce: &str, now_secs: i64) -> Result<(), String> {
    if !claims["iss"].as_str().is_some_and(|issuer| ISSUERS.contains(&issuer)) {
        return Err(format!("unexpected issuer {}", claims["iss"]));
    }
    let audience_ok = match &claims["aud"] {
        Value::String(audience) => audience == &google.client_id,
        Value::Array(audiences) => audiences.iter().any(|audience| audience.as_str() == Some(&google.client_id)),
        _ => false,
    };
    if !audience_ok {
        return Err(format!("unexpected audience {}", claims["aud"]));
    }
    if !claims["exp"].as_i64().is_some_and(|expires| expires > now_secs) {
        return Err("the ID token has expired".to_string());
    }
    if claims["nonce"].as_str() != Some(nonce) {
        return Err("the ID token's nonce doesn't match".to_string());
    }
    Ok(())
}

/// One sign-in in progress, as kept in its cookie.
#[derive(Debug, PartialEq)]
struct Flow {
    state: String,
    nonce: String,
    verifier: String,
    next: Option<String>,
}

impl Flow {
    fn encode(&self) -> String {
        let next = URL_SAFE_NO_PAD.encode(self.next.as_deref().unwrap_or_default());
        format!("{}.{}.{}.{next}", self.state, self.nonce, self.verifier)
    }

    fn decode(value: &str) -> Option<Self> {
        let mut parts = value.split('.');
        let (state, nonce, verifier, next) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
        if parts.next().is_some() || [state, nonce, verifier].iter().any(|part| part.is_empty()) {
            return None;
        }
        let next = String::from_utf8(URL_SAFE_NO_PAD.decode(next).ok()?).ok()?;
        Some(Self { state: state.to_string(), nonce: nonce.to_string(), verifier: verifier.to_string(), next: Some(next).filter(|next| safe_next(next)) })
    }
}

/// A path on this site, not a way to send someone elsewhere (`//evil.example`).
fn safe_next(next: &str) -> bool {
    next.starts_with('/') && !next.starts_with("//") && !next.starts_with("/\\") && next.len() <= 1000 && !next.chars().any(char::is_control)
}

fn redirect_uri(state: &AppState) -> String {
    format!("{}/api/auth/google/callback", state.config.public_url)
}

/// Over HTTPS the `__Host-` prefix keeps any other site under the same domain from
/// setting this cookie, and so from slipping its own sign-in into someone's browser.
fn cookie_name(state: &AppState) -> &'static str {
    if state.config.https() { "__Host-dm_google" } else { "dm_google" }
}

/// Sent back on the redirect from Google, which is a top-level GET: SameSite=Lax
/// allows that.
fn cookie_attributes(state: &AppState) -> &'static str {
    if state.config.https() { "Path=/; HttpOnly; SameSite=Lax; Secure" } else { "Path=/; HttpOnly; SameSite=Lax" }
}

fn read_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .find_map(|pair| pair.trim().strip_prefix(name)?.strip_prefix('=').map(str::to_string))
        .filter(|value| !value.is_empty())
}

fn header_value(value: &str) -> ApiResult<HeaderValue> {
    Ok(HeaderValue::from_str(value).map_err(anyhow::Error::from)?)
}

/// A 303 to `to`, setting each cookie.
fn redirect<const N: usize>(to: &str, cookies: [HeaderValue; N]) -> ApiResult<Response> {
    let mut headers = HeaderMap::new();
    headers.insert(LOCATION, header_value(to)?);
    for cookie in cookies {
        headers.append(SET_COOKIE, cookie);
    }
    Ok((StatusCode::SEE_OTHER, headers).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn google() -> GoogleConfig {
        GoogleConfig::new("client-1".to_string(), "secret".to_string())
    }

    #[test]
    fn keeps_a_sign_in_in_its_cookie() {
        let flow = Flow { state: "s".into(), nonce: "n".into(), verifier: "v".into(), next: Some("/g/a-game?invite=x.y".into()) };
        assert_eq!(Flow::decode(&flow.encode()), Some(flow));
        let nowhere = Flow { state: "s".into(), nonce: "n".into(), verifier: "v".into(), next: None };
        assert_eq!(Flow::decode(&nowhere.encode()), Some(nowhere));
        for broken in ["", "s.n.v", "s.n.v.x.y", ".n.v.", "s.n.v.!!!"] {
            assert_eq!(Flow::decode(broken), None, "{broken}");
        }
    }

    #[test]
    fn only_goes_on_to_paths_on_this_site() {
        for good in ["/", "/g/a-game", "/g/a-game?invite=abc"] {
            assert!(safe_next(good), "{good}");
        }
        for bad in ["", "https://evil.example", "//evil.example", "/\\evil.example", "g/a-game", "/a\nb"] {
            assert!(!safe_next(bad), "{bad}");
        }
    }

    #[test]
    fn checks_the_id_token() {
        let good = json!({"iss": "https://accounts.google.com", "aud": "client-1", "exp": 2000, "nonce": "n1"});
        assert_eq!(check(&good, &google(), "n1", 1000), Ok(()));
        let with = |key: &str, value: Value| {
            let mut claims = good.clone();
            claims[key] = value;
            claims
        };
        assert!(check(&with("iss", json!("https://evil.example")), &google(), "n1", 1000).is_err());
        assert!(check(&with("aud", json!("someone-else")), &google(), "n1", 1000).is_err());
        assert_eq!(check(&with("aud", json!(["other", "client-1"])), &google(), "n1", 1000), Ok(()));
        assert!(check(&good, &google(), "n1", 2000).is_err(), "expired");
        assert!(check(&good, &google(), "n2", 1000).is_err(), "another sign-in's nonce");
        assert!(check(&with("nonce", Value::Null), &google(), "n1", 1000).is_err());
    }

    #[test]
    fn reads_the_payload_of_an_id_token() {
        let payload = URL_SAFE_NO_PAD.encode(r#"{"email":"a@example.com"}"#);
        assert_eq!(claims(&format!("header.{payload}.signature")).unwrap()["email"], "a@example.com");
        assert_eq!(claims("not-a-token"), None);
    }
}
