//! The frontend and the prompt library, served from inside the binary when it's built
//! with the `embed` feature, so a release is one file. Without the feature (in
//! development and tests) they're read from disk instead.

#[cfg(feature = "embed")]
mod embedded {
    use axum::http::{HeaderMap, StatusCode, Uri, header};
    use axum::response::{IntoResponse, Response};

    use super::{cache_control, etag, etag_matches};

    #[derive(rust_embed::RustEmbed)]
    #[folder = "../../web/dist"]
    struct Web;

    #[derive(rust_embed::RustEmbed)]
    #[folder = "../../prompts"]
    struct Prompts;

    /// A file of the built frontend, or the page itself for the app's own paths, like
    /// /g/some-game. Each carries an ETag from its hash, so a browser that already
    /// has it gets a 304 with no body; how long it may keep it depends on the file
    /// (see `cache_control`).
    pub async fn serve(uri: Uri, request: HeaderMap) -> Response {
        let path = uri.path().trim_start_matches('/');
        let (name, file) = match Web::get(path).filter(|_| !path.is_empty()) {
            Some(file) => (path, file),
            // A missing file is a 404; a path without an extension is a page.
            None if path.rsplit('/').next().is_some_and(|last| last.contains('.')) => return StatusCode::NOT_FOUND.into_response(),
            None => match Web::get("index.html") {
                Some(file) => ("index.html", file),
                None => return StatusCode::NOT_FOUND.into_response(),
            },
        };
        let tag = etag(&file.metadata.sha256_hash());
        let caching = [(header::ETAG, tag.clone()), (header::CACHE_CONTROL, cache_control(name).to_string())];
        let asked = request.get(header::IF_NONE_MATCH).and_then(|value| value.to_str().ok());
        if asked.is_some_and(|asked| etag_matches(asked, &tag)) {
            return (StatusCode::NOT_MODIFIED, caching).into_response();
        }
        (caching, [(header::CONTENT_TYPE, file.metadata.mimetype().to_string())], file.data).into_response()
    }

    pub fn prompts() -> Vec<(String, String)> {
        Prompts::iter()
            .filter_map(|name| {
                let id = name.strip_suffix(".md")?.to_string();
                let text = String::from_utf8(Prompts::get(&name)?.data.into_owned()).ok()?;
                Some((id, text))
            })
            .collect()
    }
}

use std::path::Path;

use axum::Router;
use tower_http::services::{ServeDir, ServeFile};

use crate::AppState;

/// Serves the frontend for everything the router doesn't otherwise handle: from
/// `dir` if one is given, else from inside the binary, else from `web/dist`.
pub fn serve(router: Router<AppState>, dir: Option<&Path>) -> Router<AppState> {
    match dir {
        Some(dir) => router.fallback_service(ServeDir::new(dir).fallback(ServeFile::new(dir.join("index.html")))),
        #[cfg(feature = "embed")]
        None => router.fallback(embedded::serve),
        #[cfg(not(feature = "embed"))]
        None => serve(router, Some(Path::new("web/dist"))),
    }
}

/// The prompt library: from `dir` if one is given, else from inside the binary, else
/// from `prompts`.
pub fn prompts(dir: Option<&Path>) -> anyhow::Result<Vec<crate::prompts::Prompt>> {
    match dir {
        Some(dir) => crate::prompts::load(dir),
        #[cfg(feature = "embed")]
        None => crate::prompts::from_files(embedded::prompts()),
        #[cfg(not(feature = "embed"))]
        None => crate::prompts::load(Path::new("prompts")),
    }
}

/// How long a browser may keep a file before checking it again:
/// - Vite's bundles have their content's hash in their names, so they never change:
///   a year.
/// - Audio only changes with a deploy, and a stale tune for a day is harmless: a day.
/// - Tilesets aren't. Their list says which there are, and a manifest must match its
///   sheets, so a browser holding last deploy's copy can't offer a new tileset or
///   draws the wrong sprites. They're checked on every load like the page.
/// - Everything else, the page above all, is checked on every load (cheaply, with
///   its ETag), so a deploy shows up straight away.
#[cfg_attr(not(feature = "embed"), allow(dead_code))]
fn cache_control(path: &str) -> &'static str {
    if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else if path.starts_with("audio/") {
        "public, max-age=86400"
    } else {
        "no-cache"
    }
}

/// A strong ETag from a file's SHA-256 hash.
#[cfg_attr(not(feature = "embed"), allow(dead_code))]
fn etag(hash: &[u8]) -> String {
    let hex: String = hash.iter().take(16).map(|byte| format!("{byte:02x}")).collect();
    format!("\"{hex}\"")
}

/// Whether an `If-None-Match` header names this ETag: `*`, or one of a
/// comma-separated list, weak (`W/`) or not. A proxy that compresses the response,
/// like Caddy, may mark the tag with the encoding (`"abc-zstd"`), so that's set aside.
#[cfg_attr(not(feature = "embed"), allow(dead_code))]
fn etag_matches(if_none_match: &str, tag: &str) -> bool {
    if_none_match.split(',').map(str::trim).any(|candidate| {
        let candidate = candidate.trim_start_matches("W/");
        let plain = ["-zstd\"", "-gzip\"", "-br\""]
            .iter()
            .find_map(|suffix| candidate.strip_suffix(suffix).map(|rest| format!("{rest}\"")))
            .unwrap_or_else(|| candidate.to_string());
        candidate == "*" || plain == tag
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caches_each_kind_of_file_for_as_long_as_it_can() {
        assert_eq!(cache_control("assets/index-D4pFhOFX.js"), "public, max-age=31536000, immutable");
        assert_eq!(cache_control("tilesets/models/kaykit-Knight.glb"), "no-cache");
        assert_eq!(cache_control("tilesets/kaykit-kenney/manifest.json"), "no-cache");
        assert_eq!(cache_control("audio/music/bards-tale.mp3"), "public, max-age=86400");
        assert_eq!(cache_control("index.html"), "no-cache");
    }

    #[test]
    fn matches_etags_as_browsers_send_them() {
        let tag = etag(&[0xab; 32]);
        assert_eq!(tag, format!("\"{}\"", "ab".repeat(16)));
        assert!(etag_matches(&tag, &tag));
        assert!(etag_matches(&format!("\"other\", W/{tag}"), &tag));
        assert!(etag_matches("*", &tag));
        let compressed = format!("{}-zstd\"", tag.trim_end_matches('"'));
        assert!(etag_matches(&compressed, &tag), "as Caddy marks a compressed copy");
        assert!(etag_matches(&format!("W/{compressed}"), &tag));
        assert!(!etag_matches("\"other\"", &tag));
        assert!(!etag_matches("\"other-zstd\"", &tag));
        assert!(!etag_matches("", &tag));
    }
}

/// The embedded server itself, against the real built frontend. Needs `npm run build`
/// first, like any `embed` build: `cargo test -p dm-server --features embed`.
#[cfg(all(test, feature = "embed"))]
mod embedded_tests {
    use axum::body::to_bytes;
    use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};

    use super::embedded::serve;

    async fn get(path: &str, if_none_match: Option<&str>) -> (StatusCode, HeaderMap, usize) {
        let mut request = HeaderMap::new();
        if let Some(tag) = if_none_match {
            request.insert(header::IF_NONE_MATCH, HeaderValue::from_str(tag).unwrap());
        }
        let response = serve(path.parse::<Uri>().unwrap(), request).await;
        let (status, headers) = (response.status(), response.headers().clone());
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, headers, body.len())
    }

    #[tokio::test]
    async fn revalidates_with_etags_and_caches_by_kind() {
        for (path, cache) in [("/", "no-cache"), ("/g/some-game", "no-cache"), ("/tilesets/kaykit-kenney/manifest.json", "no-cache"), ("/audio/README.md", "public, max-age=86400")] {
            let (status, headers, length) = get(path, None).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            assert!(length > 0, "{path}");
            assert_eq!(headers[header::CACHE_CONTROL], cache, "{path}");
            let tag = headers[header::ETAG].to_str().unwrap().to_string();

            // The browser asks again with what it has: no body this time.
            let (status, again, length) = get(path, Some(&tag)).await;
            assert_eq!((status, length), (StatusCode::NOT_MODIFIED, 0), "{path}");
            assert_eq!(again[header::ETAG], tag.as_str());
            assert_eq!(again[header::CACHE_CONTROL], cache, "{path}");

            // Something else changed: the whole file again.
            assert_eq!(get(path, Some("\"stale\"")).await.0, StatusCode::OK, "{path}");
        }
        assert_eq!(get("/assets/missing.js", None).await.0, StatusCode::NOT_FOUND);
    }
}
