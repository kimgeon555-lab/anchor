import { useCallback, useEffect, useRef, useState } from "react";
import { Diff } from "../components/Diff";
import { EmptyState } from "../components/EmptyState";
import { IconCompare } from "../components/Icons";
import * as api from "../lib/api";
import type { AttemptDetail, Status, Task, TestRun } from "../lib/types";

const MAX_COLUMNS = 3;

function verdict(run: TestRun | null): { state: Status; text: string } {
  if (!run) return { state: "neutral", text: "unknown" };
  if (run.flaky) return { state: "flaky", text: "flaky" };
  if (!run.countsKnown) {
    return {
      state: run.exitCode === 0 ? "pass" : "fail",
      text: run.exitCode === 0 ? "passed · counts unknown" : "failed · counts unknown",
    };
  }
  const total = run.passed + run.failed;
  if (run.failed === 0) return { state: "pass", text: `${run.passed}/${total}` };
  const first = run.failedNames[0];
  return {
    state: "fail",
    text: `${run.passed}/${total}${first ? ` · ${first}` : ""}`,
  };
}

export function CompareView({
  taskId,
  onSelectTask,
}: {
  taskId: number | null;
  onSelectTask: (id: number | null) => void;
}) {
  const [tasks, setTasks] = useState<Task[]>([]);
  const [details, setDetails] = useState<AttemptDetail[]>([]);
  const [visible, setVisible] = useState<number[]>([]);
  const [syncScroll, setSyncScroll] = useState(true);
  const [jobs, setJobs] = useState<api.TestJob[]>([]);
  const [note, setNote] = useState<string | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [reload, setReload] = useState(0);
  const [showOutput, setShowOutput] = useState<number | null>(null);

  const colRefs = useRef<(HTMLDivElement | null)[]>([]);
  const syncing = useRef(false);

  const loadTasks = useCallback(async () => {
    try {
      await api.groupAttempts();
    } catch {
      /* grouping is best-effort; existing tasks still render */
    }
    const t = await api.getTasks().catch(() => []);
    setTasks(t);
    setLoaded(true);
    if (t.length && taskId == null) onSelectTask(t[0].id);
  }, [taskId, onSelectTask]);

  useEffect(() => {
    void loadTasks();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (taskId == null) {
      setDetails([]);
      return;
    }
    let alive = true;
    (async () => {
      const attempts = await api.getAttemptsForTask(taskId).catch(() => []);
      const ds = await Promise.all(
        attempts.map((a) => api.getAttemptDetail(a.id).catch(() => null))
      );
      if (!alive) return;
      const clean = ds.filter((d): d is AttemptDetail => d !== null);
      setDetails(clean);
      setVisible(clean.slice(0, MAX_COLUMNS).map((d) => d.attempt.id));
    })();
    return () => {
      alive = false;
    };
  }, [taskId, reload]);

  // Poll only while something is actually in flight, and refetch the columns
  // when a run finishes — otherwise the verdict stays stale on screen.
  useEffect(() => {
    const active = jobs.some((j) =>
      ["queued", "preparing", "running"].includes(j.state)
    );
    if (!active) return;
    const t = setInterval(async () => {
      try {
        const next = await api.listTestJobs();
        const stillActive = next.some((j) =>
          ["queued", "preparing", "running"].includes(j.state)
        );
        setJobs(next);
        if (!stillActive) setReload((r) => r + 1);
      } catch {
        /* the job list is advisory; keep the last known state */
      }
    }, 700);
    return () => clearInterval(t);
  }, [jobs]);

  const runTests = async (branch: string, attemptId: number) => {
    setNote(null);
    try {
      await api.runTestsForBranch(branch, attemptId);
      setJobs(await api.listTestJobs());
    } catch (e) {
      setNote(String(e));
    }
  };

  const onScroll = (i: number) => (e: React.UIEvent<HTMLDivElement>) => {
    if (!syncScroll || syncing.current) return;
    syncing.current = true;
    const top = e.currentTarget.scrollTop;
    colRefs.current.forEach((el, j) => {
      if (el && j !== i) el.scrollTop = top;
    });
    requestAnimationFrame(() => {
      syncing.current = false;
    });
  };

  const shown = details.filter((d) => visible.includes(d.attempt.id));

  if (loaded && tasks.length === 0) {
    return (
      <>
        <div className="pane-head">Compare</div>
        <div className="pane-body">
          <EmptyState
            icon={<IconCompare size={20} />}
            line1="No multi-attempt tasks yet"
            line2="Run an agent on the same task across two branches to compare them here."
          />
        </div>
      </>
    );
  }

  return (
    <>
      <div className="pane-head">
        <span>Compare</span>
        {tasks.length > 0 && (
          <select
            className="select"
            value={taskId ?? ""}
            onChange={(e) => onSelectTask(Number(e.target.value))}
          >
            {tasks.map((t) => (
              <option key={t.id} value={t.id}>
                {t.label}
              </option>
            ))}
          </select>
        )}
        <span className="sub">
          <label className="inline-toggle">
            <input
              type="checkbox"
              checked={syncScroll}
              onChange={(e) => setSyncScroll(e.target.checked)}
            />
            sync scroll
          </label>
        </span>
      </div>

      {details.length > MAX_COLUMNS && (
        <div className="banner">
          <span className="grow">
            {details.length} attempts — showing {shown.length}. More than three
            columns stops being readable.
          </span>
          {details.map((d) => (
            <button
              key={d.attempt.id}
              data-selected={visible.includes(d.attempt.id) || undefined}
              onClick={() =>
                setVisible((v) =>
                  v.includes(d.attempt.id)
                    ? v.filter((x) => x !== d.attempt.id)
                    : v.length >= MAX_COLUMNS
                      ? [...v.slice(1), d.attempt.id]
                      : [...v, d.attempt.id]
                )
              }
            >
              {d.attempt.branch}
            </button>
          ))}
        </div>
      )}

      {note && <div className="banner"><span className="grow">{note}</span></div>}

      <div className="pane-body compare-grid">
        {shown.map((d, i) => {
          const v = verdict(d.testRun);
          const job = jobs.find((j) => j.attemptId === d.attempt.id);
          const busy =
            job && ["queued", "preparing", "running"].includes(job.state);

          return (
            <div className="col" key={d.attempt.id}>
              <div className="col-head">
                <div className="col-title">
                  <span className="mono ellipsis">{d.attempt.branch}</span>
                  <span className="verdict" data-state={v.state}>
                    {v.text}
                  </span>
                </div>
                <div className="col-summary">
                  {d.filesTouched} {d.filesTouched === 1 ? "file" : "files"} · +
                  {d.linesAdded} −{d.linesRemoved}
                </div>
                <div className="col-actions">
                  {busy ? (
                    <>
                      <span className="meta">{job!.state}…</span>
                      <button
                        className="btn"
                        onClick={() => api.cancelTestRun(job!.id)}
                      >
                        Cancel
                      </button>
                    </>
                  ) : (
                    <button
                      className="btn"
                      onClick={() => runTests(d.attempt.branch, d.attempt.id)}
                    >
                      Run tests
                    </button>
                  )}
                  {/* Hover-only: three permanent buttons compete for attention. */}
                  <button
                    className="btn use-this"
                    onClick={async () => {
                      const r = await api.mergeAttempt(d.attempt.id, null);
                      setNote(r.message);
                    }}
                  >
                    Use this
                  </button>
                  {d.testRun?.rawOutput && (
                    <button
                      className="btn"
                      onClick={() =>
                        setShowOutput(showOutput === d.attempt.id ? null : d.attempt.id)
                      }
                    >
                      {showOutput === d.attempt.id ? "Hide output" : "Output"}
                    </button>
                  )}
                </div>
                {job?.message && <div className="col-msg">{job.message}</div>}
                {/* Worktree runs fail for environmental reasons far more often
                    than for real ones; the raw output is how you tell. */}
                {showOutput === d.attempt.id && d.testRun?.rawOutput && (
                  <pre className="raw-output mono">{d.testRun.rawOutput}</pre>
                )}
              </div>

              <div
                className="col-body"
                ref={(el) => {
                  colRefs.current[i] = el;
                }}
                onScroll={onScroll(i)}
              >
                <Diff diff={d.diff} />
              </div>
            </div>
          );
        })}
      </div>
    </>
  );
}
