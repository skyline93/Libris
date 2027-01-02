//! Command-line entry point of the evaluation harness.

use std::process::ExitCode;

use libris_eval::{components, fixture, report, sets, stats};

const USAGE: &str = "usage:
  libris-eval check-sets                 validate the question sets against their books
  libris-eval components [--out LABEL]   run the deterministic component evaluations
  libris-eval snapshot-tools             rewrite reading/gold/tools.json from the registry
  libris-eval manifest                   print the provenance of the committed sets
  libris-eval stats                      print reference values of the sign test and kappa";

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
