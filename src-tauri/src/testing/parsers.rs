/// What a parser could extract. `counts_known = false` means only the exit
/// code is trustworthy — the UI must show "unknown", never zeros.
#[derive(Debug, Clone, Default)]
pub struct Parsed {
    pub passed: i64,
    pub failed: i64,
    pub skipped: i64,
    pub failed_names: Vec<String>,
    pub counts_known: bool,
}

pub trait TestOutputParser: Send + Sync {
    fn name(&self) -> &'static str;
    /// Returns None when this parser does not recognise the output at all.
    fn parse(&self, output: &str) -> Option<Parsed>;
}

fn num_before(hay: &str, word: &str) -> Option<i64> {
    // "10 passed" -> 10. Scans tokens so wording order does not matter.
    let toks: Vec<&str> = hay.split_whitespace().collect();
    for (i, t) in toks.iter().enumerate() {
        if t.trim_end_matches(',').trim_end_matches('.') == word && i > 0 {
            if let Ok(n) = toks[i - 1].trim_end_matches(',').parse::<i64>() {
                return Some(n);
            }
        }
    }
    None
}

/* ------------------------------------------------------------- pytest --- */

pub struct Pytest;

impl TestOutputParser for Pytest {
    fn name(&self) -> &'static str {
        "pytest"
    }

    fn parse(&self, out: &str) -> Option<Parsed> {
        // The summary line looks like: "== 8 passed, 2 failed in 1.23s =="
        let summary = out
            .lines()
            .rev()
            .find(|l| l.contains(" passed") || l.contains(" failed") || l.contains(" error"))?;

        let passed = num_before(summary, "passed").unwrap_or(0);
        let failed = num_before(summary, "failed").unwrap_or(0)
            + num_before(summary, "errors").unwrap_or(0)
            + num_before(summary, "error").unwrap_or(0);
        let skipped = num_before(summary, "skipped").unwrap_or(0)
            + num_before(summary, "deselected").unwrap_or(0);

        if passed == 0 && failed == 0 && skipped == 0 {
            return None;
        }

        let mut names = Vec::new();
        for l in out.lines() {
            let l = l.trim();
            if let Some(rest) = l.strip_prefix("FAILED ") {
                names.push(rest.split_whitespace().next().unwrap_or(rest).to_string());
            } else if let Some(rest) = l.strip_prefix("ERROR ") {
                names.push(rest.split_whitespace().next().unwrap_or(rest).to_string());
            }
        }

        Some(Parsed {
            passed,
            failed,
            skipped,
            failed_names: names,
            counts_known: true,
        })
    }
}

/* --------------------------------------------------------- jest/vitest --- */

pub struct JestVitest;

impl TestOutputParser for JestVitest {
    fn name(&self) -> &'static str {
        "jest/vitest"
    }

    fn parse(&self, out: &str) -> Option<Parsed> {
        // "Tests:  1 failed, 9 passed, 10 total"
        let line = out
            .lines()
            .rev()
            .find(|l| l.trim_start().starts_with("Tests") && l.contains("passed"))?;

        let passed = num_before(line, "passed").unwrap_or(0);
        let failed = num_before(line, "failed").unwrap_or(0);
        let skipped =
            num_before(line, "skipped").unwrap_or(0) + num_before(line, "todo").unwrap_or(0);

        let mut names = Vec::new();
        for l in out.lines() {
            let t = l.trim();
            for marker in ["✕", "×", "✗"] {
                if let Some(rest) = t.strip_prefix(marker) {
                    let n = rest.trim();
                    if !n.is_empty() {
                        names.push(n.to_string());
                    }
                }
            }
            if let Some(rest) = t.strip_prefix("FAIL ") {
                names.push(rest.trim().to_string());
            }
        }
        names.dedup();

        Some(Parsed {
            passed,
            failed,
            skipped,
            failed_names: names,
            counts_known: true,
        })
    }
}

/* ---------------------------------------------------------- cargo test --- */

pub struct CargoTest;

impl TestOutputParser for CargoTest {
    fn name(&self) -> &'static str {
        "cargo test"
    }

    fn parse(&self, out: &str) -> Option<Parsed> {
        // Multiple binaries each print a result line; totals accumulate.
        let lines: Vec<&str> = out
            .lines()
            .filter(|l| l.trim_start().starts_with("test result:"))
            .collect();
        if lines.is_empty() {
            return None;
        }

        let (mut passed, mut failed, mut skipped) = (0, 0, 0);
        for l in &lines {
            passed += num_before(l, "passed;").or_else(|| num_before(l, "passed")).unwrap_or(0);
            failed += num_before(l, "failed;").or_else(|| num_before(l, "failed")).unwrap_or(0);
            skipped += num_before(l, "ignored;").or_else(|| num_before(l, "ignored")).unwrap_or(0);
        }

        let mut names = Vec::new();
        let mut in_failures = false;
        for l in out.lines() {
            let t = l.trim();
            if t == "failures:" {
                in_failures = true;
                continue;
            }
            if in_failures {
                if t.is_empty() || t.starts_with("test result:") {
                    in_failures = false;
                } else if !t.contains(' ') {
                    names.push(t.to_string());
                }
            }
        }
        names.dedup();

        Some(Parsed {
            passed,
            failed,
            skipped,
            failed_names: names,
            counts_known: true,
        })
    }
}

pub fn all() -> Vec<Box<dyn TestOutputParser>> {
    vec![Box::new(Pytest), Box::new(JestVitest), Box::new(CargoTest)]
}

/// Falls back to the exit code when nothing recognises the output. Zero means
/// pass, non-zero means fail, counts stay unknown rather than being invented.
pub fn parse_output(output: &str, exit_code: i32) -> Parsed {
    for p in all() {
        if let Some(mut r) = p.parse(output) {
            r.counts_known = true;
            return r;
        }
    }
    Parsed {
        passed: 0,
        failed: if exit_code == 0 { 0 } else { 1 },
        skipped: 0,
        failed_names: Vec::new(),
        counts_known: false,
    }
}
