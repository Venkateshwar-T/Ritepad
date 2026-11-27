//! HTTP client integration and asset loading helpers for remote Markdown images.

pub mod images;

pub use images::remote_image;

use std::sync::Arc;
use std::time::Duration;

use futures::AsyncReadExt;
use futures::FutureExt;
use futures::channel::oneshot;
use gpui::App;
use gpui::http_client::{self, AsyncBody, HttpClient};
use reqwest::header::{ACCEPT, ACCEPT_LANGUAGE, HeaderMap, HeaderValue, USER_AGENT};

const DEFAULT_IMAGE_ACCEPT: &str =
    "image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8";
const DEFAULT_ACCEPT_LANGUAGE: &str = "en-US,en;q=0.9";

/// Installs the reqwest-backed HTTP client on GPUI's `App` for remote image fetching.
pub fn install_http_client(cx: &mut App) {
    match ReqwestTransportHttpClient::new(
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Ritepad/0.1",
    ) {
        Ok(client) => cx.set_http_client(Arc::new(client)),
        Err(error) => eprintln!("failed to install HTTP client for remote images: {error}"),
    }
}

struct ReqwestTransportHttpClient {
    client: reqwest::blocking::Client,
    user_agent: HeaderValue,
}

impl ReqwestTransportHttpClient {
    fn new(user_agent: &str) -> anyhow::Result<Self> {
        let mut default_headers = HeaderMap::new();
        default_headers.insert(USER_AGENT, HeaderValue::from_str(user_agent)?);
        default_headers.insert(ACCEPT, HeaderValue::from_static(DEFAULT_IMAGE_ACCEPT));
        default_headers.insert(
            ACCEPT_LANGUAGE,
            HeaderValue::from_static(DEFAULT_ACCEPT_LANGUAGE),
        );

        let client = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::limited(10))
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(30))
            .user_agent(user_agent)
            .default_headers(default_headers)
            .build()?;

        Ok(Self {
            client,
            user_agent: HeaderValue::from_str(user_agent)?,
        })
    }
}

impl HttpClient for ReqwestTransportHttpClient {
    fn user_agent(&self) -> Option<&HeaderValue> {
        Some(&self.user_agent)
    }

    fn send(
        &self,
        request: http_client::Request<AsyncBody>,
    ) -> futures::future::BoxFuture<'static, anyhow::Result<http_client::Response<AsyncBody>>> {
        let client = self.client.clone();
        let (tx, rx) = oneshot::channel();
        std::thread::spawn(move || {
            let res = (|| -> anyhow::Result<http_client::Response<AsyncBody>> {
                let (parts, mut body) = request.into_parts();
                let method = reqwest::Method::from_bytes(parts.method.as_str().as_bytes())?;
                let url = parts.uri.to_string();
                let mut body_bytes = Vec::new();
                futures::executor::block_on(body.read_to_end(&mut body_bytes))?;

                let mut builder = client.request(method, url).headers(parts.headers);
                if let Some(timeout) = parts.extensions.get::<http_client::RequestTimeout>() {
                    builder = builder.timeout(timeout.0);
                }
                if !body_bytes.is_empty() {
                    builder = builder.body(body_bytes);
                }
                let response = builder.send()?;
                let status = response.status();
                let version = response.version();
                let headers = response.headers().clone();
                let bytes = response.bytes()?;
                let mut response_builder = http_client::Response::builder()
                    .status(status)
                    .version(version);
                for (name, value) in &headers {
                    response_builder = response_builder.header(name, value);
                }
                Ok(response_builder.body(AsyncBody::from(bytes))?)
            })();
            let _ = tx.send(res);
        });

        async move {
            rx.await
                .map_err(|_| anyhow::anyhow!("image HTTP worker dropped before responding"))?
        }
        .boxed()
    }

    fn proxy(&self) -> Option<&http_client::Url> {
        None
    }
}
