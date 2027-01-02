//! Command-line entry point of the evaluation harness.

use std::process::ExitCode;

use std::collections::HashMap;
use std::path::PathBuf;

use libris_eval::pipeline;
use libris_eval::run::{self, Record, Source};
use libris_eval::{components, fixture, packet, report, scripted, server, sets, stats};

const USAGE: &str = "usage:
  libris-eval check-sets                 validate the question sets against their books
  libris-eval components [--out LABEL]   run the deterministic component evaluations
  libris-eval snapshot-tools             rewrite reading/gold/tools.json from the registry
  libris-eval manifest                   print the provenance of the committed sets
  libris-eval stats                      print reference values of the sign test and kappa
  libris-eval scripted [--port N]        serve the deterministic stand-in used to record a cassette
  libris-eval pipeline --upstream URL [--chat-model NAME] [--embed-model NAME] [--out LABEL]
                                         build the knowledge layer of the fixture book and measure it
  libris-eval run --set NAME (--cassettes FILE | --record FILE --upstream URL | --upstream URL)
                                         [--out LABEL] [--limit N]
                                         [--chat-model NAME] [--embed-model NAME] [--knowledge]
                                         ask every question through `libris ask` and grade the answers
  libris-eval compare A.jsonl B.jsonl    sign test on key facts between two runs
  libris-eval kappa A.jsonl B.jsonl      Cohen's kappa between two ratings files";

#[tokio::main]
async fn main() -> ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let result = match args.first().map(String::as_str) {
        Some("check-sets") => check_sets().await,
        Some("components") => run_components(&args[1..]).await,
        Some("snapshot-tools") => snapshot_tools(),
        Some("manifest") => print_manifest(),
        Some("stats") => {
            print_stats();
            Ok(())
        }
        Some("scripted") => serve_scripted(&args[1..]).await,
        Some("run") => run_set(&args[1..]).await,
        Some("pipeline") => run_pipeline(&args[1..]).await,
        Some("compare") => compare(&args[1..]),
        Some("kappa") => kappa(&args[1..]),
        _ => Err(USAGE.to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

async fn check_sets() -> Result<(), String> {
    let all = sets::read_all()?;
    let report = sets::check(&all).await?;
    for (name, count) in &report.counts {
        println!("{name}: {count} questions");
    }
    for warning in &report.warnings {
        println!("warning: {warning}");
    }
    for problem in &report.problems {
        println!("problem: {}: {}", problem.where_, problem.message);
    }
    if report.is_ok() {
        println!("sets are valid");
        Ok(())
    } else {
        Err(format!(
            "{} problems in the question sets",
            report.problems.len()
        ))
    }
}

async fn run_components(args: &[String]) -> Result<(), String> {
    let label = match args {
        [flag, label] if flag == "--out" => label.clone(),
        [] => "latest".to_owned(),
        _ => return Err(USAGE.to_owned()),
    };
    let book = fixture::load("eval-story").await?;
    println!("book: {}", book.name);
    let reports = components::run_all(&book).await;
    for report in &reports {
        let verdict = if report.passed() { "pass" } else { "FAIL" };
        println!("{verdict} {}", report.name);
        for metric in &report.metrics {
            println!("  {} = {} ({})", metric.name, metric.value, metric.detail);
        }
        for failure in &report.failures {
            println!("  failure: {failure}");
        }
    }

    let dir = report::RunDir::create(&label)?;
    dir.write_components(&reports)?;
    let manifest = report::manifest(false, "none (in-process components)")?;
    let manifest = serde_json::to_string_pretty(&manifest).map_err(|error| error.to_string())?;
    std::fs::write(dir.path().join("manifest.json"), manifest)
        .map_err(|error| format!("manifest.json: {error}"))?;
    println!("wrote {}", dir.path().display());

    let mut accepted = reports.iter().all(components::ComponentReport::passed);
    for (component, metric, rule, ok) in acceptance(&reports) {
        let verdict = if ok { "pass" } else { "FAIL" };
        println!("acceptance: {component}.{metric} {rule} -> {verdict}");
        accepted &= ok;
    }
    if accepted {
        Ok(())
    } else {
        Err("component evaluation failed".to_owned())
    }
}

/// The stage 2 acceptance thresholds, checked on every component run.
fn acceptance(
    reports: &[components::ComponentReport],
) -> Vec<(&'static str, &'static str, &'static str, bool)> {
    let value = |component: &str, metric: &str| {
        reports
            .iter()
            .find(|report| report.name == component)
            .and_then(|report| report.value(metric))
    };
    vec![
        (
            "citations",
            "citation_valid_rate",
            ">= 0.99",
            value("citations", "citation_valid_rate").is_some_and(|rate| rate >= 0.99),
        ),
        (
            "citations",
            "citation_false_accepts",
            "== 0",
            value("citations", "citation_false_accepts") == Some(0.0),
        ),
        (
            "spoilers",
            "spoiler_citations",
            "== 0",
            value("spoilers", "spoiler_citations") == Some(0.0),
        ),
        (
            "knowledge",
            "entity_merge_recall",
            ">= 0.95",
            value("knowledge", "entity_merge_recall").is_some_and(|rate| rate >= 0.95),
        ),
        (
            "knowledge",
            "entity_merge_precision",
            ">= 0.95",
            value("knowledge", "entity_merge_precision").is_some_and(|rate| rate >= 0.95),
        ),
        (
            "knowledge",
            "evidence_quote_support",
            "== 1",
            value("knowledge", "evidence_quote_support") == Some(1.0),
        ),
        (
            "knowledge",
            "graph_templates",
            "== 1",
            value("knowledge", "graph_templates") == Some(1.0),
        ),
    ]
}

fn snapshot_tools() -> Result<(), String> {
    let snapshot = components::tools::snapshot();
    let json = serde_json::to_string_pretty(&snapshot).map_err(|error| error.to_string())?;
    let path = components::tools::gold_path();
    std::fs::write(&path, format!("{json}\n"))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    println!("wrote {} ({} tools)", path.display(), snapshot.len());
    Ok(())
}

fn print_manifest() -> Result<(), String> {
    let manifest = report::manifest(false, "none")?;
    let json = serde_json::to_string_pretty(&manifest).map_err(|error| error.to_string())?;
    println!("{json}");
    Ok(())
}

fn print_stats() {
    println!("sign test, two-sided:");
    for (wins, losses) in [(10, 0), (8, 2), (7, 3), (6, 4), (5, 5)] {
        let p = stats::sign_test(wins, losses);
        println!("  {wins} wins / {losses} losses: p = {p:.4}");
    }
    let labels = ["yes".to_owned(), "no".to_owned()];
    let a = [
        "yes", "yes", "yes", "yes", "yes", "no", "no", "no", "no", "no",
    ]
    .map(String::from);
    let b = [
        "yes", "yes", "yes", "yes", "yes", "yes", "yes", "no", "no", "no",
    ]
    .map(String::from);
    let kappa = stats::cohen_kappa(&labels, &a, &b);
    println!("Cohen's kappa, 10 items with 8 agreements: {kappa:.4}");
}

async fn serve_scripted(args: &[String]) -> Result<(), String> {
    let port = match args {
        [] => server::free_port(),
        [flag, value] if flag == "--port" => value.parse().map_err(|_| "bad port".to_owned())?,
        _ => return Err(USAGE.to_owned()),
    };
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|error| error.to_string())?;
    let actual = listener
        .local_addr()
        .map_err(|error| error.to_string())?
        .port();
    println!("scripted endpoint on http://127.0.0.1:{actual}/v1");
    axum::serve(listener, scripted::router(std::sync::Arc::default()))
        .await
        .map_err(|error| error.to_string())
}

async fn run_set(args: &[String]) -> Result<(), String> {
    let mut set = None;
    let mut label = None;
    let mut limit = None;
    let mut cassettes = None;
    let mut record = None;
    let mut upstream = None;
    let mut chat_model = None;
    let mut embed_model = None;
    let mut knowledge = false;
    let mut index = 0;
    while index < args.len() {
        if args[index] == "--knowledge" {
            knowledge = true;
            index += 1;
            continue;
        }
        let value = args.get(index + 1).ok_or_else(|| USAGE.to_owned())?;
        match args[index].as_str() {
            "--set" => set = Some(value.clone()),
            "--out" => label = Some(value.clone()),
            "--limit" => limit = Some(value.parse().map_err(|_| "bad limit".to_owned())?),
            "--cassettes" => cassettes = Some(PathBuf::from(value)),
            "--record" => record = Some(PathBuf::from(value)),
            "--upstream" => upstream = Some(value.clone()),
            "--chat-model" => chat_model = Some(value.clone()),
            "--embed-model" => embed_model = Some(value.clone()),
            _ => return Err(USAGE.to_owned()),
        }
        index += 2;
    }
    let source = match (cassettes, record, upstream) {
        (Some(path), None, None) => Source::Replay(path),
        (None, Some(path), Some(upstream)) => Source::Record { upstream, path },
        (None, None, Some(upstream)) => Source::Live(upstream),
        _ => return Err(USAGE.to_owned()),
    };
    let options = run::Options {
        set: set.ok_or_else(|| USAGE.to_owned())?,
        label: label.unwrap_or_else(|| "latest".to_owned()),
        limit,
        source,
        chat_model: chat_model.or_else(|| std::env::var("LIBRIS_LLM_MODEL").ok()),
        embed_model: embed_model.or_else(|| std::env::var("LIBRIS_EMBED_MODEL").ok()),
        knowledge,
    };
    run::run(&options).await
}

async fn run_pipeline(args: &[String]) -> Result<(), String> {
    let mut upstream = None;
    let mut chat_model = None;
    let mut embed_model = None;
    let mut label = None;
    let mut index = 0;
    while index < args.len() {
        let value = args.get(index + 1).ok_or_else(|| USAGE.to_owned())?;
        match args[index].as_str() {
            "--upstream" => upstream = Some(value.clone()),
            "--chat-model" => chat_model = Some(value.clone()),
            "--embed-model" => embed_model = Some(value.clone()),
            "--out" => label = Some(value.clone()),
            _ => return Err(USAGE.to_owned()),
        }
        index += 2;
    }
    let options = pipeline::Options {
        upstream: upstream.ok_or_else(|| USAGE.to_owned())?,
        chat_model: chat_model.or_else(|| std::env::var("LIBRIS_LLM_MODEL").ok()),
        embed_model: embed_model.or_else(|| std::env::var("LIBRIS_EMBED_MODEL").ok()),
        label: label.unwrap_or_else(|| "pipeline".to_owned()),
    };
    pipeline::run(&options).await
}

fn read_records(path: &str) -> Result<Vec<Record>, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).map_err(|error| format!("{path}: {error}")))
        .collect()
}

fn compare(args: &[String]) -> Result<(), String> {
    let [left, right] = args else {
        return Err(USAGE.to_owned());
    };
    let key_facts = |path: &str| -> Result<HashMap<String, u32>, String> {
        Ok(read_records(path)?
            .into_iter()
            .filter_map(|record| {
                record
                    .grade
                    .map(|grade| (record.id, u32::try_from(grade.key_facts_hit).unwrap_or(0)))
            })
            .collect())
    };
    let a = key_facts(left)?;
    let b = key_facts(right)?;
    let (mut a_wins, mut b_wins, mut ties) = (0_u32, 0_u32, 0_u32);
    for (id, left_hits) in &a {
        let Some(right_hits) = b.get(id) else {
            continue;
        };
        match left_hits.cmp(right_hits) {
            std::cmp::Ordering::Greater => a_wins += 1,
            std::cmp::Ordering::Less => b_wins += 1,
            std::cmp::Ordering::Equal => ties += 1,
        }
    }
    let p = stats::sign_test(a_wins, b_wins);
    println!("A wins {a_wins}, B wins {b_wins}, ties {ties}; sign test p = {p:.4}");
    Ok(())
}

fn kappa(args: &[String]) -> Result<(), String> {
    let [left, right] = args else {
        return Err(USAGE.to_owned());
    };
    let read = |path: &str| -> Result<Vec<packet::Rating>, String> {
        let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
        text.lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| serde_json::from_str(line).map_err(|error| format!("{path}: {error}")))
            .collect()
    };
    let (value, n) = packet::agreement(&read(left)?, &read(right)?);
    println!("Cohen's kappa over {n} items: {value:.4}");
    Ok(())
}
