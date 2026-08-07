import { useEffect, useState } from "react";
import * as api from "../lib/api";
import type { AppConfig, ProjectInfo } from "../lib/types";

export function SettingsView({
  config,
  project,
  onConfig,
  onChooseProject,
  onReingest,
  onRefresh,
  onOpenContext,
}: {
  config: AppConfig | null;
  project: ProjectInfo;
  onConfig: (c: AppConfig) => void;
  onChooseProject: () => void;
  onReingest: () => void;
  onRefresh: () => void;
  onOpenContext: () => void;
}) {
  const [logDir, setLogDir] = useState(config?.sessionLogDirOverride ?? "");
  const [busy, setBusy] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [preview, setPreview] = useState<api.ContextPreview | null>(null);
  const [cmd, setCmd] = useState(config?.testCommand ?? "");
  const [detected, setDetected] = useState<string | null>(null);

  const [mcp, setMcp] = useState<api.McpInfo | null>(null);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    api.detectTestCommand().then(setDetected).catch(() => setDetected(null));
    api.getMcpInfo().then(setMcp).catch(() => setMcp(null));
  }, [project.path]);

  const save = async (patch: Partial<AppConfig>) => {
    const next = await api.updateConfig(patch);
    onConfig(next);
  };

  const run = async (label: string, fn: () => Promise<string | void>) => {
    setBusy(label);
    setNote(null);
    try {
      const msg = await fn();
      setNote(typeof msg === "string" ? msg : `${label} finished`);
      onRefresh();
    } catch (e) {
      setNote(String(e));
    } finally {
      setBusy(null);
    }
  };

  return (
    <>
      <div className="pane-head">Settings</div>
      <div className="pane-body">
        <section className="settings">
          <div className="setting">
            <div className="setting-label">Project</div>
            <div className="setting-value mono">{project.path}</div>
            <div className="setting-help">
              Anchor reads one project at a time. It never writes to your source
              files — only to <span className="mono">.anchor/</span> inside this
              folder.
            </div>
            <button className="btn" onClick={onChooseProject}>
              Change folder
            </button>
          </div>

          <div className="setting">
            <div className="setting-label">Repository</div>
            <div className="setting-value">
              {project.isGitRepo
                ? `Git repository on ${project.currentBranch ?? "an unborn branch"}`
                : "Not a git repository"}
            </div>
            <div className="setting-help">
              {project.isGitRepo
                ? "Git history is the base layer of edit data."
                : "Without git, Anchor can only record edits it observes live."}
            </div>
          </div>

          <div className="setting">
            <div className="setting-label">Agent session logs</div>
            <div className="setting-help">
              Anchor looks for Claude Code transcripts automatically. If they
              live somewhere unusual, point at the directory here.
            </div>
            <input
              type="text"
              value={logDir}
              placeholder="leave empty to search automatically"
              onChange={(e) => setLogDir(e.target.value)}
              onBlur={() => save({ sessionLogDirOverride: logDir || null })}
            />
            <button
              className="btn"
              disabled={busy !== null}
              onClick={() =>
                run("Re-index", async () => {
                  await save({ sessionLogDirOverride: logDir || null });
                  onReingest();
                })
              }
            >
              {busy === "Re-index" ? "Re-indexing…" : "Re-index this project"}
            </button>
          </div>

          <div className="setting">
            <div className="setting-label">Claude Code connection</div>
            <div className="setting-help">
              Anchor exposes its tools over MCP. Claude Code starts the server
              itself, so run this once in a terminal — you do not need to keep
              this app open for the tools to work.
            </div>
            <pre className="ctx-preview">{mcp?.addCommand ?? "…"}</pre>
            <div className="btn-row">
              <button
                className="btn"
                onClick={() => {
                  if (mcp) {
                    navigator.clipboard.writeText(mcp.addCommand);
                    setCopied(true);
                    setTimeout(() => setCopied(false), 1500);
                  }
                }}
              >
                {copied ? "Copied" : "Copy command"}
              </button>
            </div>
            <div className="setting-value">
              {mcp?.disabled
                ? "Agent tools are disabled."
                : mcp?.connected
                  ? `Connected${mcp.client ? ` · ${mcp.client}` : ""}`
                  : "No agent connected."}
            </div>
            <label className="switch">
              <input
                type="checkbox"
                checked={mcp?.disabled ?? false}
                onChange={async (e) => {
                  await api.setAgentToolsDisabled(e.target.checked);
                  setMcp(await api.getMcpInfo());
                }}
              />
              Disconnect agent tools (kill switch)
            </label>
            <div className="setting-help">
              Refuses every tool call immediately, including one already in
              flight. Nothing an agent sends can turn this back on.
            </div>
          </div>

          <div className="setting">
            <div className="setting-label">Test command</div>
            <div className="setting-help">
              Run against a throwaway git worktree, never your working tree.
              Anchor never runs a command you have not seen — if this is empty
              or wrong, nothing runs.
              {detected && !config?.testCommand && (
                <>
                  {" "}
                  Detected <span className="mono">{detected}</span> from this
                  project.
                </>
              )}
            </div>
            <input
              type="text"
              value={cmd}
              placeholder={detected ?? "e.g. pytest -q"}
              onChange={(e) => setCmd(e.target.value)}
              onBlur={() => save({ testCommand: cmd || null })}
            />
            <div className="setting-help">
              Dependencies are not installed for you. A worktree without them
              will fail for environmental reasons, and the raw output is kept so
              you can tell that apart from a real failure.
            </div>
          </div>

          <div className="setting">
            <div className="setting-label">Correlation window</div>
            <div className="setting-help">
              How far back Anchor will look for the prompt behind an edit when
              it has no recorded tool call to go on. Currently{" "}
              {config?.correlationWindowMins ?? 10} minutes.
            </div>
          </div>

          <div className="setting">
            <div className="setting-label">Agent context</div>
            <div className="btn-row">
              <button className="btn" data-selected onClick={onOpenContext}>
                Open context view
              </button>
            </div>
            <div className="setting-help">
              Writes a summary of past failed attempts into a delimited block in
              this project's <span className="mono">CLAUDE.md</span>, which the
              agent reads. It does not train or change the model, and it does not
              guarantee better output — it only puts the history in front of the
              agent. Everything you wrote by hand is preserved. Nothing is written
              until you approve the diff, and nothing is ever written
              automatically.
            </div>
            <label className="switch">
              <input
                type="checkbox"
                checked={config?.contextWritebackEnabled ?? false}
                onChange={(e) => save({ contextWritebackEnabled: e.target.checked })}
              />
              Allow Anchor to write to CLAUDE.md
            </label>
            <div className="setting-help">
              Summaries are generated locally from a template. No network calls.
            </div>
            <div className="btn-row">
              <button
                className="btn"
                disabled={busy !== null}
                onClick={() =>
                  run("Preview", async () => {
                    const p = await api.previewContextWrite();
                    setPreview(p);
                    return p.block
                      ? p.claudeMdExists
                        ? "Review the block below, then apply."
                        : "CLAUDE.md does not exist yet — applying will create it."
                      : "Nothing to write: no failed attempts recorded yet.";
                  })
                }
              >
                Preview context
              </button>
              <button
                className="btn"
                disabled={
                  busy !== null ||
                  !preview?.block ||
                  !(config?.contextWritebackEnabled ?? false)
                }
                onClick={() =>
                  run("Apply", async () => {
                    await api.applyContextWrite(!preview?.claudeMdExists);
                    setPreview(null);
                    return "Written to CLAUDE.md.";
                  })
                }
              >
                Apply to CLAUDE.md
              </button>
            </div>
            {preview?.block && (
              <pre className="ctx-preview">
                <span className="added">{preview.block}</span>
              </pre>
            )}
          </div>

          <div className="setting">
            <div className="setting-label">Developer</div>
            <div className="setting-help">
              Fills the database with a realistic fixture so the views have
              something to render. Clearing removes every recorded row for this
              project — it does not touch your code.
            </div>
            <div className="btn-row">
              <button
                className="btn"
                disabled={busy !== null}
                onClick={() => run("Seed", api.seedMockData)}
              >
                {busy === "Seed" ? "Seeding…" : "Seed mock data"}
              </button>
              <button
                className="btn"
                disabled={busy !== null}
                onClick={() => run("Clear", api.clearAllData)}
              >
                Clear all data
              </button>
              <button
                className="btn"
                disabled={busy !== null}
                onClick={() =>
                  run("Discover", async () =>
                    JSON.stringify(await api.discoverSessionLogs(), null, 1)
                  )
                }
              >
                Run log discovery
              </button>
            </div>
            {note && <pre className="note mono">{note}</pre>}
          </div>
        </section>
      </div>
    </>
  );
}
