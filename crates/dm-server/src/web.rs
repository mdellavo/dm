//! The frontend and the prompt library, served from inside the binary when it's built
//! with the `embed` feature, so a release is one file. Without the feature (in
//! development and tests) they're read from disk instead.

#[cfg(feature = "embed")]
mod embedded {
    use axum::http::{StatusCode, Uri, header};
    use axum::response::{IntoResponse, Response};

    #[derive(rust_embed::RustEmbed)]
    #[folder = "../../web/dist"]
    struct Web;

    #[derive(rust_embed::RustEmbed)]
    #[folder = "../../prompts"]
    struct Prompts;

    /// A file of the built frontend, or the page itself for the app's own paths, like
    /// /g/some-game. Vite's hashed assets are cached for good; the page is checked on
    /// every load, so a deploy shows up straight away.
    pub async fn serve(uri: Uri) -> Response {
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
        let cache = if name.starts_with("assets/") { "public, max-age=31536000, immutable" } else { "no-cache" };
        ([(header::CONTENT_TYPE, file.metadata.mimetype().to_string()), (header::CACHE_CONTROL, cache.to_string())], file.data).into_response()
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
