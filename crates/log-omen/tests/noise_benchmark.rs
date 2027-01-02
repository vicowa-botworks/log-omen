//! The M2 exit-criterion benchmark (issue #3): on the noise corpus under
//! `tests/fixtures/noise-corpus.log`, >=90% of noise lines must be suppressed
//! and zero error-and-above lines may be lost — D-0006 holds end to end.
//! Both numbers are asserted here, not argued.
//!
//! Two seams, because the ticket asks for both halves:
//!
//! - per-line verdicts at the filter engine (`FilterEngine::evaluate` over
//!   `builtin_rules()`), which is where the suppression rate is measured;
//! - the runtime path (`scheduler::poll_once` with the corpus as the source
//!   file), which proves the same zero-loss property through the loop the
//!   daemon actually runs: floor -> rules -> dedup -> detector.
//!
//! Ground truth is mechanical: the parser's severity is the classification.
//! Every signal line in the corpus parses at or above `Severity::Err` (via a
//! kern.log `<N>` priority prefix or an embedded severity word); every noise
//! line parses below it. The corpus families are the ones the ticket names:
//! ssh reconnect churn, cron chatter, systemd unit noise, and a duplicated
//! message family that only the dedup window can collapse.

use std::path::{Path, PathBuf};

use log_omen::config::{FilterConfig, SourceConfig, SourceKind};
use log_omen::filter::Verdict;
use log_omen::model::{LogLine, Severity};
use log_omen::scheduler::{self, StubDetector};
use log_omen::source::parse_syslog_line;
use log_omen::state::State;

/// The ticket's exit criterion, as a number.
const MIN_NOISE_SUPPRESSION: f64 = 0.90;

fn corpus_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/noise-corpus.log")
}

/// The corpus, one entry per non-empty line, in file order.
fn corpus_lines() -> Vec<String> {
    let text = std::fs::read_to_string(corpus_path()).expect("noise corpus fixture");
    text.lines()
        .map(str::trim_end)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

fn parse(raw: &str) -> LogLine {
    parse_syslog_line("noise-corpus", raw)
}

/// Ground truth: error-and-above is signal, everything below is noise.
fn is_signal(line: &LogLine) -> bool {
    line.severity
        .is_some_and(|sev| sev >= Severity::NOISE_FLOOR)
}

fn benchmark_source() -> SourceConfig {
    SourceConfig {
        name: "noise-corpus".into(),
        kind: SourceKind::File,
        path: None,
        ..Default::default()
    }
}

#[test]
fn noise_corpus_suppresses_ninety_percent_losing_no_error_line() {
    let mut engine = scheduler::engine_for(&benchmark_source(), &FilterConfig::default());

    let mut noise_total = 0usize;
    let mut noise_survived = 0usize;
    let mut signals = 0usize;
    let mut lost: Vec<(String, Verdict)> = Vec::new();

    for raw in corpus_lines() {
        let line = parse(&raw);
        let verdict = engine.evaluate(&line);
        if is_signal(&line) {
            signals += 1;
            if verdict != Verdict::Keep {
                lost.push((raw, verdict));
            }
        } else {
            noise_total += 1;
            if verdict == Verdict::Keep {
                noise_survived += 1;
            }
        }
    }

    assert!(
        signals >= 5,
        "corpus degenerated: only {signals} signal lines"
    );
    assert!(
        lost.is_empty(),
        "D-0006 violated end to end: {} error-and-above line(s) did not survive the pipeline: {lost:?}",
        lost.len()
    );

    let rate = 1.0 - noise_survived as f64 / noise_total as f64;
    assert!(
        rate >= MIN_NOISE_SUPPRESSION,
        "noise suppression {:.1}% is below the {:.0}% exit criterion ({noise_survived} of {noise_total} noise lines survived)",
        rate * 100.0,
        MIN_NOISE_SUPPRESSION * 100.0
    );

    eprintln!(
        "noise-corpus benchmark: {} signal lines, 0 lost; {} noise lines, {} survived ({:.1}% suppressed)",
        signals,
        noise_total,
        noise_survived,
        rate * 100.0
    );
}

#[tokio::test]
async fn runtime_path_loses_no_error_line_end_to_end() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("noise-corpus.log");
    std::fs::copy(corpus_path(), &dest).unwrap();

    let state = State::open(None).unwrap();
    let cfg = SourceConfig {
        name: "noise-corpus".into(),
        kind: SourceKind::File,
        path: Some(dest),
        ..Default::default()
    };
    let mut engine = scheduler::engine_for(&cfg, &FilterConfig::default());
    let mut det = StubDetector::default();

    let report = scheduler::poll_once(&cfg, &state, &mut engine, &mut det)
        .await
        .expect("poll over the corpus");

    let raw_lines = corpus_lines();
    assert_eq!(report.lines_read, raw_lines.len());
    assert!(report.checkpointed);

    // Every error-and-above line reached the detection stage: the runtime
    // path lost nothing at or above the noise floor (D-0006 end to end).
    let reached: Vec<&str> = det
        .batches
        .iter()
        .flat_map(|(_, lines)| lines.iter())
        .map(|l| l.raw.as_str())
        .collect();
    let mut signals = 0usize;
    for raw in &raw_lines {
        if is_signal(&parse(raw)) {
            signals += 1;
            assert!(
                reached.contains(&raw.as_str()),
                "error line never reached the detection stage: {raw}"
            );
        }
    }
    assert!(
        signals >= 5,
        "corpus degenerated: only {signals} signal lines"
    );

    // The report's counts are a complete accounting of the read batch.
    assert_eq!(
        report.below_floor + report.suppressed + report.deduped + report.kept,
        report.lines_read
    );

    eprintln!("runtime path over the corpus: {report:?}");
}
