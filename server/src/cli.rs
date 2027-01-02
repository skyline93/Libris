//! Small command-line entry points.
//!
//! `libris ask` is the public, stable interface the eval harness drives. It
//! talks to a running server over HTTP, so it exercises the same path a client
//! does and needs no access to server internals.

use std::env;

use crate::error::{AppError, Result};

const USAGE: &str = "usage: libris ask --book <id> --question <text> \
                     [--selection-text <text> [--selection-href <href>]] \
                     [--base-url <url>] [--token <bearer>]
       libris process --book <id> [--limit N] [--force] [--estimate] \
                     [--base-url <url>] [--token <bearer>]
       libris storymap --book <id> [--base-url <url>] [--token <bearer>]";

/// Run the `process` subcommand: build a book's knowledge layer.
///
/// # Errors
///
/// Returns a configuration error for bad arguments and a request error when
/// the server reports one.
pub async fn storymap(args: &[String]) -> Result<()> {
    let (book, base_url, token) = resource_args(args)?;
    post_for_report(
        &format!("{base_url}/api/ai/storymap"),
        token.as_deref(),
        &serde_json::json!({ "book_id": book }),
    )
    .await
}

/// Shared flag parsing for the subcommands that name one book.
fn resource_args(args: &[String]) -> Result<(String, String, Option<String>)> {
    let mut book = None;
    let mut base_url = env::var("LIBRIS_BASE_URL").ok();
    let mut token = env::var("LIBRIS_TOKEN").ok();
    let mut index = 0;
    while index < args.len() {
        let value = args.get(index + 1).cloned().ok_or_else(usage)?;
        match args[index].as_str() {
            "--book" => book = Some(value),
            "--base-url" => base_url = Some(value),
            "--token" => token = Some(value),
            other => {
                return Err(AppError::Config(format!(
                    "unknown argument {other}\n{USAGE}"
                )));
            }
        }
        index += 2;
    }
    let book = book.ok_or_else(usage)?;
    let base_url = base_url
        .map(|url| url.trim_end_matches('/').to_owned())
        .ok_or_else(|| AppError::Config("set --base-url or LIBRIS_BASE_URL".to_owned()))?;
    Ok((book, base_url, token))
}

async fn post_for_report(url: &str, token: Option<&str>, body: &serde_json::Value) -> Result<()> {
    let mut request = reqwest::Client::new()
        .post(url)
        .header("X-Libris-Request", "1")
        .header("X-Libris-Api", "1")
        .json(body);
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    let response = request
        .send()
        .await
        .map_err(|error| AppError::Config(format!("cannot reach the server: {error}")))?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(AppError::Config(format!(
            "the server answered {status}: {body}"
        )));
    }
    println!("{body}");
    Ok(())
}

pub async fn process(args: &[String]) -> Result<()> {
    let mut book = None;
    let mut limit = None;
    let mut force = false;
    let mut estimate = false;
    let mut base_url = env::var("LIBRIS_BASE_URL").ok();
    let mut token = env::var("LIBRIS_TOKEN").ok();

    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--force" => {
                force = true;
                index += 1;
                continue;
            }
            "--estimate" => {
                estimate = true;
                index += 1;
                continue;
            }
            _ => {}
        }
        let value = args.get(index + 1).cloned().ok_or_else(usage)?;
        match args[index].as_str() {
            "--book" => book = Some(value),
            "--limit" => {
                limit = Some(
                    value
                        .parse::<usize>()
                        .map_err(|_| AppError::Config("--limit must be a number".to_owned()))?,
                );
            }
            "--base-url" => base_url = Some(value),
            "--token" => token = Some(value),
            other => {
                return Err(AppError::Config(format!(
                    "unknown argument {other}\n{USAGE}"
                )));
            }
        }
        index += 2;
    }

    let book = book.ok_or_else(usage)?;
    let base_url = base_url
        .map(|url| url.trim_end_matches('/').to_owned())
        .ok_or_else(|| AppError::Config("set --base-url or LIBRIS_BASE_URL".to_owned()))?;
    let client = reqwest::Client::new();
    let (url, body) = if estimate {
        (format!("{base_url}/api/ai/kb/{book}/estimate"), None)
    } else {
        (
            format!("{base_url}/api/ai/process"),
            Some(serde_json::json!({ "book_id": book, "limit": limit, "force": force })),
        )
    };
    let mut request = if estimate {
        client.get(url)
    } else {
        client.post(url)
    }
    .header("X-Libris-Request", "1")
    .header("X-Libris-Api", "1");
    if let Some(body) = body {
        request = request.json(&body);
    }
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    let response = request
        .send()
        .await
        .map_err(|error| AppError::Config(format!("cannot reach {base_url}: {error}")))?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(AppError::Config(format!(
            "the server answered {status}: {body}"
        )));
    }
    println!("{body}");
    Ok(())
}

/// Run the `ask` subcommand.
///
/// # Errors
///
/// Returns a configuration error for bad arguments and a request error when
/// the server reports one.
pub async fn ask(args: &[String]) -> Result<()> {
    let mut book = None;
    let mut question = None;
    let mut base_url = env::var("LIBRIS_BASE_URL").ok();
    let mut token = env::var("LIBRIS_TOKEN").ok();
    let mut selection_text = None;
    let mut selection_href = None;

    let mut index = 0;
    while index < args.len() {
        let value = args.get(index + 1).cloned().ok_or_else(usage)?;
        match args[index].as_str() {
            "--book" => book = Some(value),
            "--question" => question = Some(value),
            "--base-url" => base_url = Some(value),
            "--token" => token = Some(value),
            "--selection-text" => selection_text = Some(value),
            "--selection-href" => selection_href = Some(value),
            other => {
                return Err(AppError::Config(format!(
                    "unknown argument {other}\n{USAGE}"
                )));
            }
        }
        index += 2;
    }

    let book = book.ok_or_else(usage)?;
    let question = question.ok_or_else(usage)?;
    let base_url = base_url
        .map(|url| url.trim_end_matches('/').to_owned())
        .ok_or_else(|| AppError::Config("set --base-url or LIBRIS_BASE_URL".to_owned()))?;

    let client = reqwest::Client::new();
    let mut request = client
        .post(format!("{base_url}/api/ai/chat"))
        .header("X-Libris-Request", "1")
        .header("X-Libris-Api", "1")
        .header("Accept", "text/event-stream")
        .json(&serde_json::json!({
            "book_id": book,
            "question": question,
            "selection": selection_text.map(|text| serde_json::json!({
                "text": text,
                "section_href": selection_href,
            })),
        }));
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    let response = request
        .send()
        .await
        .map_err(|error| AppError::Config(format!("cannot reach {base_url}: {error}")))?;
    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await.unwrap_or_default();
        return Err(AppError::Config(format!(
            "the server answered {status}: {body}"
        )));
    }
    let body = response
        .text()
        .await
        .map_err(|error| AppError::Config(format!("cannot read the answer: {error}")))?;

    if let Some(answer) = answer_from_sse(&body) {
        println!("{answer}");
        return Ok(());
    }
    if let Some(error) = error_from_sse(&body) {
        return Err(AppError::Config(error));
    }
    Err(AppError::Config(
        "the server closed the stream without an answer".to_owned(),
    ))
}

fn usage() -> AppError {
    AppError::Config(USAGE.to_owned())
}

/// Extract the payload of the `answer` event from an SSE body.
#[must_use]
pub fn answer_from_sse(body: &str) -> Option<String> {
    event_data(body, "answer")
}

/// Extract the payload of the `error` event from an SSE body.
#[must_use]
pub fn error_from_sse(body: &str) -> Option<String> {
    event_data(body, "error")
}

fn event_data(body: &str, wanted: &str) -> Option<String> {
    let mut current = String::new();
    for line in body.lines() {
        if let Some(event) = line.strip_prefix("event:") {
            event.trim().clone_into(&mut current);
        } else if let Some(data) = line.strip_prefix("data:")
            && current == wanted
        {
            return Some(data.trim_start().to_owned());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_answer_event() {
        let body = "event: status\ndata: {\"state\":\"retrieving\"}\n\n\
                    event: answer\ndata: {\"claims\":[]}\n\n";
        assert_eq!(answer_from_sse(body).as_deref(), Some("{\"claims\":[]}"));
        assert!(error_from_sse(body).is_none());
    }

    #[test]
    fn reads_the_error_event() {
        let body = "event: error\ndata: {\"code\":\"model_unavailable\"}\n\n";
        assert_eq!(
            error_from_sse(body).as_deref(),
            Some("{\"code\":\"model_unavailable\"}")
        );
        assert!(answer_from_sse(body).is_none());
    }
}
