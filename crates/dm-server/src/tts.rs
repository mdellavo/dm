//! The voice model for reading the story aloud (Kokoro, run in the browser by
//! kokoro-js), served from this site at `/tts/`.
//!
//! The browser would fetch it from Hugging Face and jsDelivr, which the Content
//! Security Policy keeps out. Instead each file is fetched here once, from a pinned
//! revision, checked against its SHA-256, kept in `Config::tts_dir`, and served from
//! there. Only the files listed in `FILES` are served, so this can't be used to
//! fetch anything else.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use axum::body::Body;
use axum::extract::{Path as UrlPath, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tokio::sync::Mutex;
use tower::ServiceExt;
use tower_http::services::ServeFile;

use crate::AppState;

/// The model's repository on Hugging Face, at the revision these hashes are from.
const MODEL: &str = "https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/resolve/1939ad2a8e416c0acfeecc08a694d14ef25f2231";
/// ONNX Runtime's WebAssembly, as transformers.js 3.8.1 (web/package.json) loads it.
/// Keep the two in step. (transformers.js 4 is slower on WebGPU, about two thirds of
/// the speed of speech, so 3.8.1 stays.)
const RUNTIME: &str = "https://cdn.jsdelivr.net/npm/@huggingface/transformers@3.8.1/dist";

/// One file served: where it's served (under /tts/), where it comes from, and its
/// SHA-256.
struct File {
    path: &'static str,
    from: &'static str,
    sha256: &'static str,
}

macro_rules! model {
    ($path:literal, $sha:literal) => {
        File { path: concat!("kokoro/", $path), from: $path, sha256: $sha }
    };
}
macro_rules! voice {
    ($name:literal, $sha:literal) => {
        File { path: concat!("voices/", $name, ".bin"), from: concat!("voices/", $name, ".bin"), sha256: $sha }
    };
}
macro_rules! runtime {
    ($name:literal, $sha:literal) => {
        File { path: concat!("ort/", $name), from: $name, sha256: $sha }
    };
}

/// Everything the browser needs: the model (full precision, 326 MB: half precision
/// comes out as static or silence on WebGPU), its tokenizer, the English voices the
/// app casts (`web/src/lib/voice/cast.ts`), and the runtime.
const FILES: &[File] = &[
    model!("config.json", "df34b4f930b23447cd4dc410fabfb42eb3f24e803e6c3f97d618fb359380a36f"),
    model!("tokenizer.json", "77a02c8e164413299b4b4c403b14f8e0e1c1b727db4d46a09d6327b861060a34"),
    model!("tokenizer_config.json", "be1cb066d6ef6b074b3f15e6a6dd21ac88ff3cdaedf325f0aaed686c70f75d20"),
    model!("onnx/model.onnx", "8fbea51ea711f2af382e88c833d9e288c6dc82ce5e98421ea61c058ce21a34cb"),
    voice!("af_heart", "d583ccff3cdca2f7fae535cb998ac07e9fcb90f09737b9a41fa2734ec44a8f0b"),
    voice!("af_bella", "f69d836209b78eb8c66e75e3cda491e26ea838a3674257e9d4e5703cbaf55c8b"),
    voice!("af_nicole", "cd2191ab31b914ed7b318416b0e4440fdf392ddad9106a060819aa600a64f59a"),
    voice!("af_sarah", "4409fbc125afabacc615d94db5398d847006a737b0247d6892b7a9a0007a2f0a"),
    voice!("af_kore", "9be5221b6a941c04b561959b8ff0b06e809444dcc4ab7e75a7b23606f691819e"),
    voice!("af_aoede", "4a004c33430762e2461eedb2013fad808ef4ab3121f5300f554476caf58d8361"),
    voice!("af_sky", "4435255c9744f3f31659e0d714ab7689bf65d9e77ec1cce060f083912614f0b9"),
    voice!("am_michael", "1d1f21dd8da39c30705cd4c75d039d265e9bc4a2a93ed09bc9e1b1225eb95ba1"),
    voice!("am_fenrir", "c27989f741f7ee34d273a39d8a595cc0837d35f5ced9a29b7cc162614616df43"),
    voice!("am_puck", "fcf73c989033e9233e0b98713eca600c8c74dcc1614b37009d5450ff4a2274a0"),
    voice!("am_echo", "3968b92c3c4cd1c4416dbded36c13eaa388a90d5788d02a13e4d781f5f8cf3c3"),
    voice!("am_eric", "e8b5be17edd1e3636901ce7598baafe2dc8dd8ff707a0c23bf9e461add7e2832"),
    voice!("am_liam", "52403be32fd047c6a44517cb0bcd6b134f2a18baa73e70ef41651e0eab921ade"),
    voice!("am_onyx", "da5d135b424164916d75a68ffb4c2abce3d7d5ccc82dd1ee6cf447ce286145e6"),
    voice!("am_santa", "61150cf726ab6c5ed7a99f90a304f91f5a72c00c592e89ec94e5df11c319227a"),
    voice!("bf_emma", "669fe0647f9dd04fcab92f1439a40eeb4c8b4ab1f82e4996fe3d918ce4a63b73"),
    voice!("bf_isabella", "3754352c4aaa46d17f27654ab7518d65b62ad6163a0f55a5f4330c2da2c4e94f"),
    voice!("bf_alice", "08afa6ba24da61ea5e8efa139e5aadc938d83f0a6da5a900adaf763ac1da5573"),
    voice!("bf_lily", "5e0ee32ebe64a467124976b14e69590746f1c4ce41a12b587a50c862edfea335"),
    voice!("bm_george", "c4b235a4c1f2cd3b939fed08b899ce9385638b763f7b73a59616c4fc9bd6c9bc"),
    voice!("bm_fable", "f889083196807b4adb15e9204252165f503b8d33d3982e681c52443c49d798f1"),
    voice!("bm_lewis", "b8f671cef828c30e66fdf0b0756a76bba58f6bb3398cbbf27058642acbcedb97"),
    voice!("bm_daniel", "6b3194bbceffb746733cbc22c8f593dd44e401a71d53895a2dca891bc595a1e8"),
    runtime!("ort-wasm-simd-threaded.jsep.mjs", "08fb86ec433c78bfb032c5d84a68b8e8e5a8d81268fa39e24314179a5767a5b9"),
    runtime!("ort-wasm-simd-threaded.jsep.wasm", "c46655e8a94afc45338d4cb2b840475f88e5012d524509916e505079c00bfa39"),
];

fn find(path: &str) -> Option<&'static File> {
    FILES.iter().find(|file| file.path == path)
}

impl File {
    fn url(&self) -> String {
        let base = if self.path.starts_with("ort/") { RUNTIME } else { MODEL };
        format!("{base}/{}", self.from)
    }

    /// Where it's kept: named by its hash, so a new pin never serves an old file.
    fn kept(&self, dir: &Path) -> PathBuf {
        let name = self.path.rsplit('/').next().unwrap_or(self.path);
        dir.join(format!("{}-{name}", &self.sha256[..16]))
    }

    fn content_type(&self) -> &'static str {
        match self.path.rsplit('.').next() {
            Some("json") => "application/json",
            Some("wasm") => "application/wasm",
            Some("mjs") => "text/javascript",
            _ => "application/octet-stream",
        }
    }
}

/// Fetches files as they're first asked for, one fetch per file at a time.
#[derive(Default)]
pub struct Tts {
    fetching: Mutex<HashMap<&'static str, Arc<Mutex<()>>>>,
}

impl Tts {
    /// The kept copy of a file, fetching it first if it isn't kept yet.
    async fn ensure(&self, file: &'static File, dir: &Path) -> Result<PathBuf> {
        let kept = file.kept(dir);
        if tokio::fs::try_exists(&kept).await.unwrap_or(false) {
            return Ok(kept);
        }
        let lock = Arc::clone(self.fetching.lock().await.entry(file.path).or_default());
        let _fetching = lock.lock().await;
        // Someone else may have fetched it while this waited.
        if tokio::fs::try_exists(&kept).await.unwrap_or(false) {
            return Ok(kept);
        }
        tokio::fs::create_dir_all(dir).await.with_context(|| format!("making {}", dir.display()))?;
        fetch(file, &kept).await?;
        Ok(kept)
    }
}

/// Downloads a file to a temporary name, checks its hash, then moves it into place.
async fn fetch(file: &File, to: &Path) -> Result<()> {
    let url = file.url();
    tracing::info!(%url, "fetching a voice model file");
    let mut response = reqwest::get(&url).await.with_context(|| format!("fetching {url}"))?.error_for_status()?;
    let partial = to.with_extension("partial");
    let mut out = tokio::fs::File::create(&partial).await?;
    let mut hash = Sha256::new();
    while let Some(chunk) = response.chunk().await? {
        hash.update(&chunk);
        out.write_all(&chunk).await?;
    }
    out.flush().await?;
    drop(out);
    let got = hex(&hash.finalize());
    if got != file.sha256 {
        let _ = tokio::fs::remove_file(&partial).await;
        bail!("{url} has SHA-256 {got}, not {}", file.sha256);
    }
    tokio::fs::rename(&partial, to).await?;
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// GET /tts/{path}: one of the voice model's files, cached for a year (each is
/// pinned, so it never changes).
pub async fn serve(State(state): State<AppState>, UrlPath(path): UrlPath<String>, request: Request) -> Response {
    let (Some(file), Some(dir)) = (find(&path), state.config.tts_dir.as_deref()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let kept = match state.tts.ensure(file, dir).await {
        Ok(kept) => kept,
        Err(err) => {
            tracing::warn!(path, "couldn't fetch a voice model file: {err:#}");
            return (StatusCode::BAD_GATEWAY, "The voice model couldn't be fetched. Try again later.").into_response();
        }
    };
    let mut response = match ServeFile::new_with_mime(&kept, &file.content_type().parse().expect("a valid type")).oneshot(request).await {
        Ok(response) => response.map(Body::new),
        Err(err) => return (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response(),
    };
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=31536000, immutable"));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serves_only_the_listed_files() {
        assert!(find("kokoro/onnx/model.onnx").is_some());
        assert!(find("kokoro/onnx/model_fp16.onnx").is_none());
        assert!(find("voices/bm_george.bin").is_some());
        assert!(find("ort/ort-wasm-simd-threaded.jsep.wasm").is_some());
        assert!(find("../dm.db").is_none());
        assert!(find("kokoro/onnx/model_q4.onnx").is_none());
    }

    #[test]
    fn every_file_has_a_hash_and_a_pinned_source() {
        for file in FILES {
            assert_eq!(file.sha256.len(), 64, "{}", file.path);
            assert!(file.sha256.chars().all(|c| c.is_ascii_hexdigit()), "{}", file.path);
            assert!(file.url().starts_with("https://"), "{}", file.path);
        }
        assert_eq!(find("ort/ort-wasm-simd-threaded.jsep.mjs").unwrap().url(), format!("{RUNTIME}/ort-wasm-simd-threaded.jsep.mjs"));
        assert_eq!(find("voices/af_heart.bin").unwrap().url(), format!("{MODEL}/voices/af_heart.bin"));
    }
}
