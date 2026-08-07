use crate::state::now_ms;
use rusqlite::{params, Connection};

const DAY: i64 = 86_400_000;
const MIN: i64 = 60_000;

const FILES: [&str; 6] = [
    "app/scheduler.py",
    "app/quiz_engine.py",
    "app/streaks.py",
    "web/auth.js",
    "web/api_client.ts",
    "app/models.py",
];

/// Deterministic so repeated seeds produce the same fixture.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn pick<T: Copy>(&mut self, xs: &[T]) -> T {
        xs[(self.next() as usize) % xs.len()]
    }
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() as i64).rem_euclid(hi - lo + 1)
    }
}

fn diff_for(path: &str, added: &[&str], removed: &[&str], line: i64) -> String {
    let mut s = format!("--- a/{path}\n+++ b/{path}\n");
    s.push_str(&format!(
        "@@ -{},{} +{},{} @@\n",
        line,
        removed.len() + 2,
        line,
        added.len() + 2
    ));
    s.push_str(" \n");
    for r in removed {
        s.push_str(&format!("-{r}\n"));
    }
    for a in added {
        s.push_str(&format!("+{a}\n"));
    }
    s.push_str(" \n");
    s
}

struct EditSpec {
    file: &'static str,
    prompt: &'static str,
    removed: &'static [&'static str],
    added: &'static [&'static str],
}

const WORK: [EditSpec; 12] = [
    EditSpec {
        file: "app/scheduler.py",
        prompt: "add spaced repetition scheduling for review cards",
        removed: &["    return card.due + timedelta(days=1)"],
        added: &[
            "    ease = card.ease + (0.1 - (3 - grade) * 0.08)",
            "    interval = round(card.interval * ease)",
            "    return card.due + timedelta(days=interval)",
        ],
    },
    EditSpec {
        file: "app/scheduler.py",
        prompt: "make review dates timezone aware",
        removed: &["    cutoff = now.date()"],
        added: &[
            "    cutoff = now.astimezone(user.tz).date()",
            "    return [c for c in cards if c.due.date() <= cutoff]",
        ],
    },
    EditSpec {
        file: "app/streaks.py",
        prompt: "freeze the streak when a day is missed",
        removed: &["    user.streak += 1"],
        added: &[
            "    delta = (today - user.last_seen).days",
            "    user.streak = user.streak + 1 if delta <= 1 else 0",
        ],
    },
    EditSpec {
        file: "app/streaks.py",
        prompt: "clamp the ease multiplier so ties do not reset the counter",
        removed: &["    user.streak = user.streak * ease"],
        added: &["    user.streak = max(1, round(user.streak * ease))"],
    },
    EditSpec {
        file: "app/quiz_engine.py",
        prompt: "shuffle questions by difficulty instead of taking the first n",
        removed: &["    return pool[:n]"],
        added: &[
            "    picked = random.sample(pool, min(n, len(pool)))",
            "    return sorted(picked, key=lambda q: q.difficulty)",
        ],
    },
    EditSpec {
        file: "app/quiz_engine.py",
        prompt: "weight answers by question value",
        removed: &["    return sum(a.correct for a in answers)"],
        added: &["    return sum(a.correct * a.weight for a in answers)"],
    },
    EditSpec {
        file: "app/quiz_engine.py",
        prompt: "add progressive hints per card",
        removed: &[],
        added: &[
            "def reveal_hint(card, level):",
            "    return card.hints[min(level, len(card.hints) - 1)]",
        ],
    },
    EditSpec {
        file: "web/auth.js",
        prompt: "rotate refresh tokens on every use",
        removed: &["  const token = session.refresh;"],
        added: &[
            "  const token = rotate(session.refresh);",
            "  session.refresh = token.next;",
        ],
    },
    EditSpec {
        file: "web/auth.js",
        prompt: "move token refresh into middleware",
        removed: &["  app.use(authGuard);"],
        added: &["  app.use(refreshMiddleware);", "  app.use(authGuard);"],
    },
    EditSpec {
        file: "web/auth.js",
        prompt: "add a rate limit on the login route",
        removed: &[],
        added: &[
            "const limiter = rateLimit({ windowMs: 60_000, max: 10 });",
            "router.post('/login', limiter, loginHandler);",
        ],
    },
    EditSpec {
        file: "web/api_client.ts",
        prompt: "retry idempotent requests with backoff",
        removed: &["  return fetch(url, opts);"],
        added: &[
            "  return withRetry(() => fetch(url, opts), { tries: 3, base: 250 });",
        ],
    },
    EditSpec {
        file: "app/models.py",
        prompt: "add a hints column to the card model",
        removed: &[],
        added: &["    hints = Column(JSON, nullable=False, default=list)"],
    },
];

pub fn seed(conn: &mut Connection) -> anyhow::Result<String> {
    let tx = conn.transaction()?;
    let now = now_ms();
    let mut rng = Lcg(0x5eed_1234);

    // --- sessions -------------------------------------------------------
    let mut session_ids = Vec::new();
    let branches = ["main", "attempt/streak-clamp", "attempt/streak-delta"];
    for (i, branch) in branches.iter().enumerate() {
        let started = now - (12 - i as i64 * 3) * DAY;
        tx.execute(
            "INSERT INTO sessions (agent, external_id, started_at, ended_at, branch)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                "claude-code",
                format!("mock-session-{}", i + 1),
                started,
                started + rng.range(20, 90) * MIN,
                branch
            ],
        )?;
        session_ids.push(tx.last_insert_rowid());
    }

    // --- prompts and edits ----------------------------------------------
    let mut edit_count = 0usize;
    let mut prompt_count = 0usize;
    let mut seq_per_session = [0i64; 3];
    let mut first_edit_on: Vec<(i64, String)> = Vec::new();

    for (i, spec) in WORK.iter().enumerate() {
        let si = i % session_ids.len();
        let session_id = session_ids[si];
        seq_per_session[si] += 1;

        let created = now - (11 - (i as i64 / 2)) * DAY + rng.range(0, 300) * MIN;

        tx.execute(
            "INSERT INTO prompts (session_id, text, created_at, sequence)
             VALUES (?1, ?2, ?3, ?4)",
            params![session_id, spec.prompt, created, seq_per_session[si]],
        )?;
        let prompt_id = tx.last_insert_rowid();
        prompt_count += 1;

        // One edit directly attributable to the prompt, then some incidental
        // ones so the fixture is not unrealistically tidy.
        let branch = branches[si];
        let n_edits = rng.range(2, 4);
        for k in 0..n_edits {
            let file = if k == 0 { spec.file } else { rng.pick(&FILES) };
            let at = created + (k + 1) * rng.range(2, 14) * MIN;

            // Later edits in a burst correlate less confidently.
            let confidence: Option<f64> = Some(match k {
                0 => 0.95,
                1 => 0.7,
                _ => 0.4,
            });

            let diff = diff_for(file, spec.added, spec.removed, rng.range(10, 220));
            tx.execute(
                "INSERT INTO edits (prompt_id, session_id, file_path, diff, lines_added,
                                    lines_removed, commit_sha, branch, created_at,
                                    correlation_confidence)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    prompt_id,
                    session_id,
                    file,
                    diff,
                    spec.added.len() as i64,
                    spec.removed.len() as i64,
                    format!("{:040x}", rng.next()),
                    branch,
                    at,
                    confidence
                ],
            )?;
            if k == 0 {
                first_edit_on.push((tx.last_insert_rowid(), file.to_string()));
            }
            edit_count += 1;
        }
    }

    // A few human commits with no prompt at all — the UI must handle these
    // gracefully forever.
    for i in 0..6 {
        let file = rng.pick(&FILES);
        let at = now - rng.range(1, 20) * DAY;
        let diff = diff_for(file, &["    # tidy up", "    pass"], &[], rng.range(10, 200));
        tx.execute(
            "INSERT INTO edits (prompt_id, session_id, file_path, diff, lines_added,
                                lines_removed, commit_sha, branch, created_at,
                                correlation_confidence)
             VALUES (NULL, NULL, ?1, ?2, 2, 0, ?3, 'main', ?4, NULL)",
            params![file, diff, format!("{:040x}", rng.next()), at + i],
        )?;
        edit_count += 1;
    }

    // --- tasks and attempts ---------------------------------------------
    let task_specs = [
        ("freeze the streak when a day is missed", 0usize),
        ("weight answers by question value", 1usize),
    ];

    let mut task_ids = Vec::new();
    for (label, _) in task_specs.iter() {
        tx.execute(
            "INSERT INTO tasks (label, created_at) VALUES (?1, ?2)",
            params![label, now - 5 * DAY],
        )?;
        task_ids.push(tx.last_insert_rowid());
    }

    // Three attempts per task, with a realistic mix: one clean pass, one
    // partial failure, one flaky or unknown.
    let attempt_branches = [
        ["attempt/streak-delta", "attempt/streak-clamp", "attempt/streak-grace"],
        ["attempt/weights-a", "attempt/weights-b", "attempt/weights-c"],
    ];

    let outcomes: [(i64, i64, i64, &str, bool, bool, i64); 3] = [
        (6, 0, 0, "[]", false, true, 0),
        (4, 2, 0, "[\"test_streaks\",\"test_tz_rollover\"]", false, true, 1),
        (5, 1, 1, "[\"test_double_count\"]", true, true, 1),
    ];

    let mut run_count = 0;
    for (ti, task_id) in task_ids.iter().enumerate() {
        for (ai, branch) in attempt_branches[ti].iter().enumerate() {
            tx.execute(
                "INSERT INTO attempts (task_id, branch, session_id, created_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    task_id,
                    branch,
                    session_ids[ai % session_ids.len()],
                    now - 5 * DAY + ai as i64 * 20 * MIN
                ],
            )?;
            let attempt_id = tx.last_insert_rowid();

            // Every attempt branch needs its own edits, otherwise a compare
            // column renders empty and the fixture teaches nothing.
            let spec = &WORK[if ti == 0 { 2 } else { 5 }];
            for k in 0..rng.range(2, 4) {
                let file = if k == 0 { spec.file } else { rng.pick(&FILES) };
                let diff = diff_for(file, spec.added, spec.removed, rng.range(10, 200));
                tx.execute(
                    "INSERT INTO edits (prompt_id, session_id, file_path, diff, lines_added,
                                        lines_removed, commit_sha, branch, created_at,
                                        correlation_confidence)
                     VALUES (NULL, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0.75)",
                    params![
                        session_ids[ai % session_ids.len()],
                        file,
                        diff,
                        spec.added.len() as i64,
                        spec.removed.len() as i64,
                        format!("{:040x}", rng.next()),
                        branch,
                        now - 5 * DAY + ai as i64 * 20 * MIN + k * MIN
                    ],
                )?;
                edit_count += 1;
            }

            let (p, f, s, names, flaky, known, code) = outcomes[ai];
            tx.execute(
                "INSERT INTO test_runs (attempt_id, edit_id, command, passed, failed, skipped,
                                        failed_names, duration_ms, exit_code, raw_output,
                                        created_at, flaky, counts_known)
                 VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![
                    attempt_id,
                    if ti == 0 { "pytest -q" } else { "npm test" },
                    p,
                    f,
                    s,
                    names,
                    rng.range(1_200, 48_000),
                    code,
                    format!(
                        "collected {} items\n\n{} passed, {} failed in {:.2}s",
                        p + f + s,
                        p,
                        f,
                        rng.range(1, 40) as f64 / 10.0
                    ),
                    now - 5 * DAY + ai as i64 * 25 * MIN,
                    flaky as i64,
                    known as i64
                ],
            )?;
            run_count += 1;
        }
    }

    // A couple of per-edit runs so the timeline has pass/fail dots too.
    for (i, (edit_id, _)) in first_edit_on.iter().enumerate().take(8) {
        let failed = if i % 3 == 1 { 2 } else { 0 };
        tx.execute(
            "INSERT INTO test_runs (attempt_id, edit_id, command, passed, failed, skipped,
                                    failed_names, duration_ms, exit_code, raw_output,
                                    created_at, flaky, counts_known)
             VALUES (NULL, ?1, 'pytest -q', ?2, ?3, 0, ?4, ?5, ?6, NULL, ?7, 0, 1)",
            params![
                edit_id,
                10 - failed,
                failed,
                if failed > 0 { "[\"test_streaks\"]" } else { "[]" },
                rng.range(900, 30_000),
                (failed > 0) as i64,
                now - (10 - i as i64) * DAY
            ],
        )?;
        run_count += 1;
    }

    tx.commit()?;

    Ok(format!(
        "seeded {} sessions, {} prompts, {} edits, {} tasks, {} attempts, {} test runs",
        session_ids.len(),
        prompt_count,
        edit_count,
        task_ids.len(),
        task_ids.len() * 3,
        run_count
    ))
}

pub fn clear(conn: &Connection) -> anyhow::Result<()> {
    conn.execute_batch(
        "DELETE FROM decisions;
         DELETE FROM test_runs;
         DELETE FROM attempts;
         DELETE FROM tasks;
         DELETE FROM edits;
         DELETE FROM prompts;
         DELETE FROM sessions;",
    )?;
    Ok(())
}
