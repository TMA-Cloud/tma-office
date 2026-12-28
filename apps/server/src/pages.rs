//! The files under `/office/`, each with its cache rule and, for a page, its security policy.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse as _, Response};
use axum::routing::get;
use base64::Engine as _;
use sha2::Digest as _;
use tower::{ServiceBuilder, ServiceExt as _};
use tower_http::CompressionLevel;
use tower_http::compression::CompressionLayer;
use tower_http::decompression::DecompressionLayer;
use tower_http::services::ServeDir;

/// `folder` holds `office/`, so an address and its file have the same path.
pub fn router(folder: PathBuf) -> Router {
    let files = ServeDir::new(&folder).precompressed_br();
    // Browsers take brotli only over https. The rest get the same files as gzip, made while they download:
    // stored, those copies would be half the image.
    let repacked = ServiceBuilder::new()
        .layer(CompressionLayer::new().quality(CompressionLevel::Fastest))
        .map_request(ask_for_brotli)
        .layer(DecompressionLayer::new())
        .service(files.clone());
    let serve = async move |request: Request| {
        if takes_brotli(request.headers()) {
            files.oneshot(request).await.into_response()
        } else {
            repacked.oneshot(request).await.into_response()
        }
    };
    Router::new()
        .route("/health", get(async || "ok"))
        .fallback(serve)
        .layer(axum::middleware::from_fn_with_state(Arc::new(folder), describe))
}

fn takes_brotli(headers: &HeaderMap) -> bool {
    let accepted = headers.get_all(header::ACCEPT_ENCODING).iter().filter_map(|value| value.to_str().ok());
    accepted.flat_map(|value| value.split(',')).any(|coding| {
        let (name, weight) = coding.split_once(';').unwrap_or((coding, ""));
        name.trim() == "br" && !matches!(weight.trim(), "q=0" | "q=0.0" | "q=0.00" | "q=0.000")
    })
}

/// A part of a file can't be taken from its packed copy.
fn ask_for_brotli(mut request: Request) -> Request {
    let headers = request.headers_mut();
    headers.insert(header::ACCEPT_ENCODING, HeaderValue::from_static("br"));
    headers.remove(header::RANGE);
    request
}

async fn describe(State(folder): State<Arc<PathBuf>>, request: Request, next: Next) -> Response {
    let path = request.uri().path().to_owned();
    let mut response = next.run(request).await;
    // The headers of "not modified" replace those the browser has.
    let unchanged = response.status() == StatusCode::NOT_MODIFIED;
    let good = response.status().is_success() || unchanged;
    let headers = response.headers_mut();
    let cache = if good && is_hashed(&path) { "public, max-age=31536000, immutable" } else { "no-cache" };
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    if (is_page(headers) || unchanged && is_page_path(&path))
        && let Ok(policy) = HeaderValue::from_str(&policy(&folder, &path))
    {
        headers.insert(header::CONTENT_SECURITY_POLICY, policy);
    }
    response
}

fn is_page(headers: &HeaderMap) -> bool {
    headers.get(header::CONTENT_TYPE).is_some_and(|t| t.as_bytes().starts_with(b"text/html"))
}

/// "Not modified" doesn't say what kind of file it is about.
fn is_page_path(path: &str) -> bool {
    path.ends_with('/') || path.ends_with(".html")
}

/// Trunk names a file after its contents (`word-edit-<hash>_bg.wasm`), so it never changes in place.
/// The hash loses its leading zeros, so its length varies.
fn is_hashed(path: &str) -> bool {
    let stem = path.rsplit('/').next().and_then(|file| file.split('.').next()).unwrap_or_default();
    let stem = stem.strip_suffix("_bg").unwrap_or(stem);
    stem.rsplit_once('-').is_some_and(|(_, hash)| hash.len() >= 12 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// What a page may load and do: its own files, WebAssembly, and a frame with the PDF it made for the printer, which
/// in Safari has the page's own policy and so must let the page be around it. TMA Cloud passes this on as it is.
fn policy(folder: &Path, path: &str) -> String {
    let page = folder.join(path.trim_matches('/').trim_end_matches("index.html")).join("index.html");
    let scripts = inline_scripts(&std::fs::read_to_string(page).unwrap_or_default());
    format!(
        "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'{scripts}; object-src 'none'; \
         style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self'; \
         worker-src 'self' blob:; frame-src blob:; frame-ancestors 'self'; base-uri 'self'; form-action 'self'"
    )
}

/// The hash of each script written in the page itself, which the policy lets run by it.
fn inline_scripts(html: &str) -> String {
    html.split("<script")
        .skip(1)
        .filter_map(|part| part.split_once('>'))
        .filter(|(tag, _)| !tag.contains(" src="))
        .filter_map(|(_, rest)| rest.split_once("</script>"))
        .map(|(script, _)| {
            format!(" 'sha256-{}'", base64::engine::general_purpose::STANDARD.encode(sha2::Sha256::digest(script)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use http_body_util::BodyExt as _;

    use super::*;

    /// `code` in brotli, as a block that isn't compressed.
    const PACKED: &[u8] = &[0x8b, 0x01, 0x80, b'c', b'o', b'd', b'e', 0x03];

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("tma-office-{name}-{}", std::process::id()));
        let page = folder.join("office/word/edit");
        std::fs::create_dir_all(&page).unwrap();
        std::fs::write(page.join("index.html"), "<script type=\"module\">start()</script>").unwrap();
        // As in the image: only the packed files, so the raw one can't be served by mistake.
        std::fs::write(page.join("word-edit-d080015ddc9c3ec_bg.wasm.br"), PACKED).unwrap();
        folder
    }

    async fn ask(router: &Router, path: &str) -> (u16, HeaderMap, Vec<u8>) {
        ask_with(router, path, "gzip, br").await
    }

    async fn ask_with(router: &Router, path: &str, encodings: &str) -> (u16, HeaderMap, Vec<u8>) {
        let request = Request::get(path).header("accept-encoding", encodings).body(Body::empty()).unwrap();
        let response = router.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        (parts.status.as_u16(), parts.headers, body.collect().await.unwrap().to_bytes().to_vec())
    }

    #[tokio::test]
    async fn a_page_comes_with_its_policy_and_its_files_packed() {
        let folder = folder("pages");
        let router = router(folder.clone());

        let (status, headers, _) = ask(&router, "/office/word/edit/?file=1").await;
        let policy = headers["content-security-policy"].to_str().unwrap();
        assert_eq!((status, headers["cache-control"].to_str().unwrap()), (200, "no-cache"));
        assert!(policy.contains("'wasm-unsafe-eval' 'sha256-"), "{policy}");

        let again = Request::get("/office/word/edit/?file=1").header("if-modified-since", &headers["last-modified"]);
        let again = router.clone().oneshot(again.body(Body::empty()).unwrap()).await.unwrap();
        assert_eq!(again.status(), StatusCode::NOT_MODIFIED);
        assert_eq!(again.headers()["content-security-policy"], policy, "a browser drops the one it has");

        let (status, headers, body) = ask(&router, "/office/word/edit/word-edit-d080015ddc9c3ec_bg.wasm").await;
        assert_eq!((status, body.as_slice()), (200, PACKED));
        assert_eq!(headers["content-type"], "application/wasm", "a browser compiles it while it downloads");
        assert_eq!(
            (&headers["content-encoding"], &headers["cache-control"]),
            (&HeaderValue::from_static("br"), &HeaderValue::from_static("public, max-age=31536000, immutable"))
        );

        let (status, headers, _) = ask(&router, "/office/word/edit/word-edit-000000000000000_bg.wasm").await;
        assert_eq!((status, headers["cache-control"].to_str().unwrap()), (404, "no-cache"));
        assert_eq!(ask(&router, "/office/../../secret").await.0, 404);
        assert_eq!(ask(&router, "/health").await.0, 200);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[tokio::test]
    async fn a_browser_without_brotli_gets_the_same_file() {
        let folder = folder("http");
        let router = router(folder.clone());
        let file = "/office/word/edit/word-edit-d080015ddc9c3ec_bg.wasm";

        let (status, headers, body) = ask_with(&router, file, "gzip, deflate").await;
        assert_eq!((status, &headers["content-encoding"]), (200, &HeaderValue::from_static("gzip")));
        assert_eq!(headers["content-type"], "application/wasm");
        assert_eq!(body[..2], [0x1f, 0x8b], "gzip starts so");

        let (status, headers, body) = ask_with(&router, file, "br;q=0").await;
        assert_eq!((status, body.as_slice()), (200, b"code".as_slice()));
        assert!(!headers.contains_key("content-encoding"));
        assert_eq!(headers["vary"], "accept-encoding", "a cache in between must not mix them up");

        let asked = |method: &str, name: &str, value: &HeaderValue| {
            Request::builder().method(method).uri(file).header("accept-encoding", "gzip").header(name, value)
        };
        let since = headers["last-modified"].clone();
        for (method, name, value, status) in [
            ("GET", "if-modified-since", since, 304),
            ("GET", "range", HeaderValue::from_static("bytes=2-"), 200),
            ("HEAD", "accept", HeaderValue::from_static("*/*"), 200),
        ] {
            let request = asked(method, name, &value).body(Body::empty()).unwrap();
            let answer = router.clone().oneshot(request).await.unwrap();
            assert_eq!(answer.status().as_u16(), status, "{method} {name}");
            let body = answer.into_body().collect().await.unwrap().to_bytes();
            assert_eq!(body.is_empty(), status == 304 || method == "HEAD", "{method} {name}");
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
