//! The end-to-end runner.
//!
//! It starts a throwaway server, imports the set's book, moves the reader to
//! each question's position and asks through the public `libris ask` command,
//! so the path under test is the one a client uses. Answers are graded by code
//! and written with a blind packet for human judgement.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use libris_server::books::epub_text;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::process::Command;

use crate::client::Client;
use crate::endpoint::Endpoint;
use crate::fixture::fixtures_dir;
use crate::grade::{self, Answer, Grade};
use crate::packet;
use crate::report::{self, RunDir};
use crate::server;
use crate::sets::{self, Question};
use crate::summary::{gates, report_markdown, summarize, summary_line};

/// Where the model answers come from.
#[derive(Debug, Clone)]
pub enum Source {
    /// Replay a cassette; an unseen prompt fails the run.
    Replay(PathBuf),
    /// Record a cassette from an upstream.
    Record {
        /// Upstream base URL, ending in `/v1`.
        upstream: String,
        /// File to write.
        path: PathBuf,
    },
    /// Ask an upstream live, without a cassette.
    Live(String),
}

/// What to run.
#[derive(Debug, Clone)]
pub struct Options {
    /// Set name, such as `dev`.
    pub set: String,
    /// Directory name under `reading/runs`.
    pub label: String,
    /// Ask at most this many questions.
    pub limit: Option<usize>,
    /// Where answers come from.
    pub source: Source,
    /// Chat model the upstream is asked for.
    pub chat_model: Option<String>,
    /// Embedding model the upstream is asked for.
    pub embed_model: Option<String>,
    /// Build the knowledge layer of the book before the questions are asked.
    pub knowledge: bool,
}

/// One question, its answer and its grade.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Record {
    /// Question id.
    pub id: String,
    /// Position the question was asked at.
    pub position: i64,
    /// The question.
    pub question: String,
    /// The answer, when there was one.
    pub answer: Option<Answer>,
    /// Refusal reason, when the server refused.
    pub refused: Option<String>,
    /// Deterministic grade, when there was an answer.
    pub grade: Option<Grade>,
    /// Why there was no answer.
    pub error: Option<String>,
    /// How long the question took.
    pub duration_ms: u64,
}

/// Run one set and write the results.
///
/// # Errors
///
/// Returns a message when the set, the book, the server or a question fails.
pub async fn run(options: &Options) -> Result<(), String> {
    let mut questions = sets::read_set(&options.set)?;
    if let Some(limit) = options.limit {
        questions.truncate(limit);
    }
    let book_name = questions
        .first()
        .map(|question| question.book.clone())
        .ok_or_else(|| format!("set {} is empty", options.set))?;
    let book_path = fixtures_dir().join(format!("{book_name}.epub"));
    let book_bytes =
        std::fs::read(&book_path).map_err(|error| format!("{}: {error}", book_path.display()))?;
    let sections = epub_text::sections(&book_path).map_err(|error| error.to_string())?;
    let section_hrefs = sections
        .iter()
        .map(|section| section.href.clone())
        .collect::<Vec<_>>();
    let binary = server::find_binary()
        .ok_or_else(|| "no libris-server binary; build it or set LIBRIS_SERVER_BIN".to_owned())?;

    let endpoint = Endpoint::start(
        &options.source,
        options.chat_model.clone(),
        options.embed_model.clone(),
    )
    .await?;
    let (chat_model, embed_model) = endpoint.server_models();
    let managed =
        server::spawn(&binary, &endpoint.llm_base, SECRET, chat_model, embed_model).await?;
    let (client, token, book) = prepare(&managed, book_bytes).await?;
    if options.knowledge {
        server::build_knowledge(&binary, &managed.base, &token, &book).await?;
    }

    let mut records = Vec::new();
    for (index, question) in questions.iter().enumerate() {
        records.push(
            ask(
                &client,
                &managed.base,
                &binary,
                &token,
                &book,
                &section_hrefs,
                question,
                index,
            )
            .await,
        );
    }

    let dir = RunDir::create(&options.label)?;
    write_answers(dir.path(), &records)?;
    let mut manifest = report::manifest(options.set == "heldout", &endpoint.label)?;
    let seed = packet::seed_from(&manifest.sets_hash);
    manifest.chat_model = endpoint.models().0;
    manifest.embed_model = endpoint.models().1;
    manifest.prompt_hash = endpoint.prompt_hash();
    manifest.cassette.clone_from(&endpoint.cassette);
    manifest.cassette_misses = endpoint.shared.as_ref().map_or(0, |shared| shared.misses());
    let manifest = serde_json::to_string_pretty(&manifest).map_err(|error| error.to_string())?;
    std::fs::write(dir.path().join("manifest.json"), manifest)
        .map_err(|error| format!("manifest.json: {error}"))?;

    let items = packet::build(&records, seed);
    std::fs::write(dir.path().join("packet.md"), packet::markdown(&items))
        .map_err(|error| format!("packet.md: {error}"))?;
    std::fs::write(
        dir.path().join("ratings-template.jsonl"),
        packet::ratings_template(&items),
    )
    .map_err(|error| format!("ratings-template.jsonl: {error}"))?;
    let key = items
        .iter()
        .map(|item| json!({ "id": item.id, "question_id": item.source_id }))
        .collect::<Vec<_>>();
    std::fs::write(
        dir.path().join("packet-key.json"),
        serde_json::to_string_pretty(&key).map_err(|error| error.to_string())?,
    )
    .map_err(|error| format!("packet-key.json: {error}"))?;

    let summary = summarize(&records);
    std::fs::write(
        dir.path().join("report.md"),
        report_markdown(options, &summary, &records),
    )
    .map_err(|error| format!("report.md: {error}"))?;
    println!("{}", summary_line(&summary));
    println!("wrote {}", dir.path().display());

    let failures = gates(
        &summary,
        endpoint.shared.as_ref().map_or(0, |shared| shared.misses()),
    );
    for failure in &failures {
        println!("gate: {failure}");
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(format!("{} end-to-end gates failed", failures.len()))
    }
}

/// The secret the harness starts its server with.
pub const SECRET: &str = "libris-eval";

/// Sign in to the server and import the book under test.
///
/// # Errors
///
/// Returns a message when the sign-in or the import fails.
async fn prepare(
    managed: &server::Managed,
    book_bytes: Vec<u8>,
) -> Result<(Client, String, String), String> {
    let client = Client::new(&managed.base);
    let cookie = client.login(SECRET).await?;
    let token = client.create_token(&cookie).await?;
    let client = client.with_token(&token);
    let book = client.ensure_book(book_bytes).await?;
    Ok((client, token, book))
}

#[allow(clippy::too_many_arguments)]
async fn ask(
    client: &Client,
    base: &str,
    binary: &Path,
    token: &str,
    book: &str,
    section_hrefs: &[String],
    question: &Question,
    index: usize,
) -> Record {
    let started = Instant::now();
    let mut record = Record {
        id: question.id.clone(),
        position: question.position,
        question: question.question.clone(),
        answer: None,
        refused: None,
        grade: None,
        error: None,
        duration_ms: 0,
    };
    let href = usize::try_from(question.position)
        .ok()
        .and_then(|position| section_hrefs.get(position))
        .cloned();
    let Some(href) = href else {
        record.error = Some("position is outside the book".to_owned());
        return record;
    };
    let stamp = libris_server::state::now_ms() + i64::try_from(index).unwrap_or(0) * 1_000;
    if let Err(error) = client.set_progress(book, &href, stamp).await {
        record.error = Some(error);
        return record;
    }

    let output = Command::new(binary)
        .args([
            "ask",
            "--book",
            book,
            "--question",
            &question.question,
            "--base-url",
            base,
            "--token",
            token,
        ])
        .output();
    let output = match tokio::time::timeout(Duration::from_secs(180), output).await {
        Ok(Ok(output)) => output,
        Ok(Err(error)) => {
            record.error = Some(format!("libris ask: {error}"));
            return record;
        }
        Err(_) => {
            record.error = Some("libris ask timed out".to_owned());
            return record;
        }
    };
    record.duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    if !output.status.success() {
        record.error = Some(String::from_utf8_lossy(&output.stderr).trim().to_owned());
        return record;
    }
    let answer: Answer = match serde_json::from_slice(&output.stdout) {
        Ok(answer) => answer,
        Err(error) => {
            record.error = Some(format!("unreadable answer: {error}"));
            return record;
        }
    };
    record.refused = answer
        .refusal
        .as_ref()
        .map(|refusal| refusal.reason.clone());
    match grade::grade(client, book, section_hrefs, question, &answer).await {
        Ok(grade) => record.grade = Some(grade),
        Err(error) => record.error = Some(error),
    }
    record.answer = Some(answer);
    record
}

fn write_answers(dir: &Path, records: &[Record]) -> Result<(), String> {
    let lines = records
        .iter()
        .map(serde_json::to_string)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?
        .join("\n");
    std::fs::write(dir.join("answers.jsonl"), format!("{lines}\n"))
        .map_err(|error| format!("answers.jsonl: {error}"))
}
