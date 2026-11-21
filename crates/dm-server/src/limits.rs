//! Rate limits, by client IP and by user, kept in memory: a restart forgets them,
//! which is fine for limits measured in minutes and hours. Limits that must hold
//! across restarts, like spend, live in the database instead.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;

use crate::AppState;
use crate::error::ApiError;

const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(60 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// A limit: at most `count` in each `per`.
#[derive(Debug, Clone, Copy)]
pub struct Limit {
    pub name: &'static str,
    pub count: u32,
    pub per: Duration,
    pub message: &'static str,
}

/// Any change to anything (POST, PATCH), from one IP.
pub const WRITES_PER_IP: Limit = Limit { name: "writes", count: 300, per: MINUTE, message: "That's a lot of requests at once. Wait a minute and try again." };
/// Asking for sign-in emails from one IP, across addresses.
pub const LOGINS_PER_IP: Limit = Limit { name: "logins", count: 20, per: HOUR, message: "That's a lot of sign-in emails from here. Try again in an hour." };
/// Trying sign-in links and codes from one IP, so codes can't be guessed across addresses.
pub const VERIFIES_PER_IP: Limit =
    Limit { name: "verifies", count: 30, per: Duration::from_secs(15 * 60), message: "Too many sign-in attempts from here. Wait a few minutes and try again." };
pub const GAMES_PER_USER: Limit = Limit { name: "games", count: 10, per: DAY, message: "You've made a lot of games today. Try again tomorrow." };
pub const JOIN_REQUESTS_PER_USER: Limit =
    Limit { name: "join-requests", count: 20, per: DAY, message: "You've asked to join a lot of games today. Try again tomorrow." };
pub const EMAIL_INVITES_PER_USER: Limit =
    Limit { name: "email-invites", count: 30, per: DAY, message: "You've sent a lot of email invites today. Try again tomorrow." };
pub const PUSH_DEVICES_PER_USER: Limit =
    Limit { name: "push-devices", count: 30, per: DAY, message: "That's a lot of devices turned on for notifications today. Try again tomorrow." };
pub const INVITE_LINKS_PER_USER: Limit = Limit { name: "invite-links", count: 50, per: DAY, message: "You've made a lot of invite links today. Try again tomorrow." };

/// Which limit, and whose count: a user ID or an IP.
type Key = (&'static str, String);
/// When the window started, and how many so far.
type Window = (Instant, u32);

/// Fixed windows per limit and key: simple, and close enough for keeping abuse down.
#[derive(Default)]
pub struct RateLimiter {
    windows: Mutex<HashMap<Key, Window>>,
    /// How many times each limit has refused someone since the server started.
    refused: Mutex<HashMap<&'static str, u64>>,
}

/// Past this many windows, expired ones are swept out.
const SWEEP_AT: usize = 10_000;

impl RateLimiter {
    /// Counts one more against `limit` for `key`, or refuses with a 429 if that would
    /// go over.
    pub fn check(&self, limit: Limit, key: &str) -> Result<(), ApiError> {
        let now = Instant::now();
        let mut windows = self.windows.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if windows.len() >= SWEEP_AT {
            // No limit's window is longer than a day.
            windows.retain(|_, (started, _)| now.duration_since(*started) < DAY);
        }
        let window = windows.entry((limit.name, key.to_string())).or_insert((now, 0));
        if now.duration_since(window.0) >= limit.per {
            *window = (now, 0);
        }
        if window.1 >= limit.count {
            drop(windows);
            *self.refused.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).entry(limit.name).or_default() += 1;
            return Err(ApiError::TooMany(limit.message.to_string()));
        }
        window.1 += 1;
        Ok(())
    }
}

impl RateLimiter {
    /// How many times each limit has refused someone since the server started, most
    /// first.
    pub fn refusals(&self) -> Vec<(&'static str, u64)> {
        let mut refused: Vec<_> = self.refused.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).iter().map(|(name, count)| (*name, *count)).collect();
        refused.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        refused
    }
}

/// Who's asking, by IP. Behind a proxy on the same machine (Caddy, in production) and
/// with `DM_TRUST_PROXY` set, that's the last address in `X-Forwarded-For`, which the
/// proxy added; anything before it came from the client and can't be trusted.
/// Otherwise it's the connection's own address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientIp(pub IpAddr);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|ConnectInfo(address)| address.ip());
        Ok(ClientIp(client_ip(peer, parts.headers.get("x-forwarded-for").and_then(|value| value.to_str().ok()), state.config.trust_proxy)))
    }
}

pub fn client_ip(peer: Option<IpAddr>, forwarded_for: Option<&str>, trust_proxy: bool) -> IpAddr {
    let peer = peer.unwrap_or(IpAddr::from([0, 0, 0, 0]));
    if trust_proxy
        && peer.is_loopback()
        && let Some(forwarded) = forwarded_for.and_then(|list| list.rsplit(',').next()).and_then(|last| last.trim().parse().ok())
    {
        return forwarded;
    }
    peer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_within_a_window() {
        let limiter = RateLimiter::default();
        let limit = Limit { name: "test", count: 2, per: Duration::from_millis(50), message: "slow down" };
        assert!(limiter.check(limit, "a").is_ok());
        assert!(limiter.check(limit, "a").is_ok());
        assert!(limiter.check(limit, "a").is_err());
        assert!(limiter.check(limit, "b").is_ok(), "each key counts on its own");
        std::thread::sleep(Duration::from_millis(60));
        assert!(limiter.check(limit, "a").is_ok(), "a new window");
    }

    #[test]
    fn trusts_forwarded_for_only_from_a_local_proxy() {
        let local = Some("127.0.0.1".parse().unwrap());
        let remote = Some("203.0.113.9".parse().unwrap());
        let ip = |text: &str| -> IpAddr { text.parse().unwrap() };
        // Caddy appends the real client last; anything before it is the client's claim.
        assert_eq!(client_ip(local, Some("6.6.6.6, 198.51.100.7"), true), ip("198.51.100.7"));
        assert_eq!(client_ip(local, Some("198.51.100.7"), false), ip("127.0.0.1"), "not trusted unless configured");
        assert_eq!(client_ip(remote, Some("198.51.100.7"), true), ip("203.0.113.9"), "only from a local proxy");
        assert_eq!(client_ip(local, Some("nonsense"), true), ip("127.0.0.1"));
        assert_eq!(client_ip(local, None, true), ip("127.0.0.1"));
    }
}
