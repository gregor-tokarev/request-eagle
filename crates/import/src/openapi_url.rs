use std::time::Duration;

use reqwest::redirect::Policy;
use url::Url;

use crate::{CollectionImport, ImportError, document::document, openapi};

const MAX_DOCUMENT_BYTES: usize = 16 * 1024 * 1024;
const TOO_LARGE: &str = "The OpenAPI document exceeds 16 MiB. Download it and import the file.";

/// Fetches a single OpenAPI document without using the current request's
/// credentials, environment or cookies. Redirects affect relative server URLs.
pub async fn fetch_openapi(source: &str) -> Result<CollectionImport, String> {
    let url = Url::parse(source)
        .ok()
        .filter(is_http_url)
        .ok_or("Enter an HTTP or HTTPS URL without a username or password.")?;
    // Reqwest needs its Tokio runtime. Callers may be on GPUI's executor.
    let (bytes, url) = reqwest_client::runtime()
        .spawn(download(url))
        .await
        .map_err(|_| "Could not download the OpenAPI document. Try again.")??;

    let text = std::str::from_utf8(&bytes).map_err(
        |_| "The server did not return a UTF-8 document. Use an OpenAPI JSON or YAML link.",
    )?;
    let document = document(text).map_err(
        |_| "The response is not valid JSON or YAML. Use a link to the OpenAPI document.",
    )?;
    if document.get("openapi").is_none() && document.get("swagger").is_none() {
        return Err(
            "The response is not an OpenAPI document. Use an OpenAPI 3 or Swagger 2.0 link.".into(),
        );
    }

    let import = openapi::convert(&document, Some(&url)).map_err(|error| match error {
        ImportError::UnsupportedOpenApi(_) => {
            "The OpenAPI version is unsupported. Use OpenAPI 3 or Swagger 2.0.".to_owned()
        }
        error => error.to_string(),
    })?;
    if import.collection.items.is_empty() && import.skipped.is_empty() {
        return Err("The OpenAPI document has no importable operations under paths.".into());
    }
    Ok(import)
}

fn is_http_url(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && url.password().is_none()
}

async fn download(url: Url) -> Result<(Vec<u8>, Url), String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .referer(false)
        .redirect_policy(Policy::custom(|redirect| {
            if redirect.previous().len() >= 10 || !is_http_url(redirect.url()) {
                redirect.error("invalid OpenAPI document redirect")
            } else {
                redirect.follow()
            }
        }))
        .build()
        .map_err(
            |_| "Could not start the HTTP client. Download the document and import the file.",
        )?;
    let mut response = client.get(url).send().await.map_err(|error| {
        if error.is_timeout() {
            "The OpenAPI download timed out. Try again or import the file."
        } else if error.is_redirect() {
            "The URL redirected too many times or to an unsupported address. Try the direct link."
        } else {
            "Could not reach the OpenAPI URL. Check the address and your connection."
        }
    })?;
    if !response.status().is_success() {
        return Err(format!(
            "The server returned HTTP {}. Check the URL and whether the document is accessible.",
            response.status().as_u16()
        ));
    }
    if response
        .content_length()
        .is_some_and(|size| size > MAX_DOCUMENT_BYTES as u64)
    {
        return Err(TOO_LARGE.into());
    }

    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(
        |_| "The OpenAPI download was interrupted. Try the URL again or import the file.",
    )? {
        if bytes.len() + chunk.len() > MAX_DOCUMENT_BYTES {
            return Err(TOO_LARGE.into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok((bytes, response.url().clone()))
}
