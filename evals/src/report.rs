//! Writing a component run to disk.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::components::ComponentReport;

/// Where the results of one run are written.
#[derive(Debug)]
pub struct RunDir {
    path: PathBuf,
}

impl RunDir {
    /// Create `reading/runs/<label>` under the crate.
    ///
    /// # Errors
    ///
    /// Returns a message when the directory cannot be created.
    pub fn create(label: &str) -> Result<Self, String> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("reading/runs")
            .join(label);
        std::fs::create_dir_all(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(Self { path })
    }

    /// The directory.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Write the component results as JSON and Markdown.
    ///
    /// # Errors
    ///
    /// Returns a message when a file cannot be written.
    pub fn write_components(&self, reports: &[ComponentReport]) -> Result<(), String> {
        let json = serde_json::to_string_pretty(reports).map_err(|error| error.to_string())?;
        std::fs::write(self.path.join("components.json"), json)
            .map_err(|error| format!("components.json: {error}"))?;
        std::fs::write(self.path.join("report.md"), markdown(reports))
            .map_err(|error| format!("report.md: {error}"))?;
        Ok(())
    }
}

/// Provenance of a run, recorded so a report can be reproduced.
#[derive(Debug, Serialize)]
pub struct Manifest {
    /// Git commit the harness and server were built from.
    pub commit: String,
    /// Whether the working tree had uncommitted changes.
    pub dirty: bool,
    /// Question set files and their hashes.
    pub sets: Vec<(String, String)>,
    /// Hash over every set hash.
    pub sets_hash: String,
    /// Whether the run used the heldout set.
    pub heldout: bool,
    /// Where answers came from; never a key.
    pub endpoint: String,
    /// Chat model, when one was used.
    pub chat_model: Option<String>,
    /// Embedding model, when one was used.
    pub embed_model: Option<String>,
    /// Hash over the prompts that were replayed or sent.
    pub prompt_hash: Option<String>,
    /// Knowledge-base version; zero until the knowledge layer exists.
    pub kb_version: i64,
    /// Whether the run built the knowledge layer before asking.
    pub knowledge: bool,
    /// Cassette file, when answers were replayed or recorded.
    pub cassette: Option<String>,
    /// Prompts or texts that were not in the cassette.
    pub cassette_misses: usize,
}

/// Build the manifest for the committed sets.
///
/// # Errors
///
/// Returns a message when a set file cannot be read.
pub fn manifest(heldout: bool, endpoint: &str) -> Result<Manifest, String> {
    let mut sets = Vec::new();
    for (name, _) in crate::sets::TARGETS {
        let path = crate::sets::sets_dir().join(format!("{name}.jsonl"));
        let bytes = std::fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        sets.push((format!("{name}.jsonl"), hex(&Sha256::digest(&bytes))));
    }
    let mut all = Sha256::new();
    for (_, hash) in &sets {
        all.update(hash.as_bytes());
    }
    let (commit, dirty) = git_state();
    Ok(Manifest {
        commit,
        dirty,
        sets,
        sets_hash: hex(&all.finalize()),
        heldout,
        endpoint: endpoint.to_owned(),
        chat_model: None,
        embed_model: None,
        prompt_hash: None,
        kb_version: 0,
        knowledge: false,
        cassette: None,
        cassette_misses: 0,
    })
}

fn git_state() -> (String, bool) {
    let output = std::process::Command::new("git")
        .args(["status", "--porcelain", "--", "."])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output();
    let dirty = output.is_ok_and(|output| !output.stdout.is_empty());
    let commit = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map_or_else(|| "unknown".to_owned(), |text| text.trim().to_owned());
    (commit, dirty)
}

/// Lowercase hex of a digest.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

fn markdown(reports: &[ComponentReport]) -> String {
    let mut out = String::from("# Component evaluation\n\n");
    for report in reports {
        let verdict = if report.passed() { "pass" } else { "FAIL" };
        let _ = writeln!(out, "## {} — {verdict}\n", report.name);
        if !report.metrics.is_empty() {
            out.push_str("| Metric | Value | Meaning |\n| --- | --- | --- |\n");
            for metric in &report.metrics {
                let _ = writeln!(
                    out,
                    "| {} | {} | {} |",
                    metric.name, metric.value, metric.detail
                );
            }
            out.push('\n');
        }
        for failure in &report.failures {
            let _ = writeln!(out, "- failure: {failure}");
        }
        if !report.failures.is_empty() {
            out.push('\n');
        }
    }
    out
}
