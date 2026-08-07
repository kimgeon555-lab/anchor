import { useEffect, useState } from "react";
import * as api from "../lib/api";
import { ToolCallFeed } from "./ToolCallFeed";
import type { EditDetail, ProjectInfo, Status, SyncStatus, TestRun } from "../lib/types";
import type { Selection } from "../App";

function fmtTime(ms: number | null): string {
  if (!ms) return "never";
  return new Date(ms).toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function verdictOf(run: TestRun | null): { state: Status; text: string } {
  if (!run) return { state: "neutral", text: "no test data" };
  if (run.flaky) return { state: "flaky", text: "flaky — results differ between runs" };
  if (!run.countsKnown) {
    return {
      state: run.exitCode === 0 ? "pass" : "fail",
      // Never render unknown counts as zeros.
      text: run.exitCode === 0 ? "passed (counts unknown)" : "failed (counts unknown)",
    };
  }
  const total = run.passed + run.failed;
  if (run.failed === 0) return { state: "pass", text: `${run.passed}/${total} passed` };
  const names = run.failedNames.slice(0, 2).join(", ");
  return {
    state: "fail",
    text: `${run.passed}/${total} passed${names ? ` · ${names}` : ""}`,
  };
}

function confidenceLabel(c: number | null): string | null {
  if (c == null) return null;
  if (c >= 0.99) return "attributed from a recorded tool call";
  if (c >= 0.7) return `likely — same file, ${Math.round(c * 100)}% confidence`;
  return `uncertain — timestamp only, ${Math.round(c * 100)}% confidence`;
}

export function Inspector({
  selection,
  project,
}: {
  selection: Selection;
  project: ProjectInfo;
}) {
  const [sync, setSync] = useState<SyncStatus | null>(null);
  const [detail, setDetail] = useState<EditDetail | null>(null);
  const [tab, setTab] = useState<"detail" | "agent">("detail");

  useEffect(() => {
    let alive = true;
    const tick = async () => {
      try {
        const s = await api.getSyncStatus();
        if (alive) setSync(s);
      } catch {
        /* advisory only — a failure here must not break the pane */
      }
    };
    tick();
    const t = setInterval(tick, 2000);
    return () => {
      alive = false;
      clearInterval(t);
    };
  }, [project.path]);

  useEffect(() => {
    if (selection.editId == null) {
      setDetail(null);
      return;
    }
    let alive = true;
    api
      .getEditDetail(selection.editId)
      .then((d) => alive && setDetail(d))
      .catch(() => alive && setDetail(null));
    return () => {
      alive = false;
    };
  }, [selection.editId]);

  const verdict = verdictOf(detail?.testRun ?? null);
  const confidence = confidenceLabel(detail?.edit.correlationConfidence ?? null);

  return (
    <aside className="inspector">
      <div className="pane-head">
        <button
          className="tab"
          data-selected={tab === "detail" || undefined}
          onClick={() => setTab("detail")}
        >
          Inspector
        </button>
        <button
          className="tab"
          data-selected={tab === "agent" || undefined}
          onClick={() => setTab("agent")}
        >
          Agent
        </button>
      </div>

      {tab === "agent" && (
        <div className="pane-body">
          <ToolCallFeed />
        </div>
      )}

      <div className="pane-body" hidden={tab !== "detail"}>
        {!detail ? (
          <div className="placeholder">
            {selection.filePath
              ? "Select an edit on the timeline to see what caused it."
              : "Nothing selected."}
          </div>
        ) : (
          <>
            <div className="insp-section">
              <div className="insp-label">Prompt</div>
              {detail.prompt ? (
                <>
                  <div className="insp-prompt">{detail.prompt.text}</div>
                  {confidence && <div className="confidence">{confidence}</div>}
                </>
              ) : (
                // Human commits will never have a prompt. That is not an error.
                <div className="insp-prompt" style={{ color: "var(--text-3)" }}>
                  No prompt recorded
                </div>
              )}
            </div>

            <div className="insp-section">
              <div className="insp-label">Tests</div>
              <div className="verdict" data-state={verdict.state}>
                <span className="dot" data-state={verdict.state} />
                {verdict.text}
              </div>
            </div>

            <div className="insp-section">
              <div className="insp-label">Agent</div>
              <div className="insp-value">
                {detail.session?.agent ?? "not an agent edit"}
              </div>
            </div>

            <div className="insp-section">
              <div className="insp-label">File</div>
              <div className="insp-value mono">{detail.edit.filePath}</div>
            </div>

            <div className="insp-section">
              <div className="insp-label">Changed</div>
              <div className="insp-value mono">
                +{detail.edit.linesAdded} −{detail.edit.linesRemoved}
              </div>
            </div>

            <div className="insp-section">
              <div className="insp-label">When</div>
              <div className="insp-value mono">{fmtTime(detail.edit.createdAt)}</div>
            </div>

            {detail.edit.commitSha && (
              <div className="insp-section">
                <div className="insp-label">Commit</div>
                <div className="insp-value mono">
                  {detail.edit.commitSha.slice(0, 10)}
                  {detail.edit.branch ? ` · ${detail.edit.branch}` : ""}
                </div>
              </div>
            )}
          </>
        )}
      </div>

      <div className="pane-foot">
        <div>
          {sync?.indexing ? "Indexing…" : `Last sync ${fmtTime(sync?.lastSyncMs ?? null)}`}
        </div>
        <div>{sync ? `${sync.editCount} edits indexed` : "—"}</div>
      </div>
    </aside>
  );
}
