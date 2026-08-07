import { useEffect, useState } from "react";
import * as api from "../lib/api";

function ago(ms: number) {
  const s = Math.max(0, Math.round((Date.now() - ms) / 1000));
  if (s < 60) return `${s}s ago`;
  if (s < 3600) return `${Math.round(s / 60)}m ago`;
  return new Date(ms).toLocaleTimeString(undefined, {
    hour: "2-digit",
    minute: "2-digit",
  });
}

/** Shows only the fields worth reading at a glance, not raw JSON. */
function summarizeArgs(raw: string): string {
  try {
    const o = JSON.parse(raw);
    return Object.entries(o)
      .filter(([, v]) => v !== null && v !== undefined && v !== "")
      .map(([k, v]) => `${k}: ${typeof v === "string" ? v : JSON.stringify(v)}`)
      .join(" · ");
  } catch {
    return raw;
  }
}

/**
 * The live feed of MCP calls. This is the most reassuring thing to show
 * someone who has just handed an agent a new capability, so it stays visible
 * rather than hiding behind a toggle.
 */
export function ToolCallFeed() {
  const [calls, setCalls] = useState<api.ToolCall[]>([]);
  const [open, setOpen] = useState<number | null>(null);

  useEffect(() => {
    let alive = true;
    const tick = () =>
      api
        .getToolCalls(50)
        .then((c) => alive && setCalls(c))
        .catch(() => {});
    tick();
    const t = setInterval(tick, 1500);
    return () => {
      alive = false;
      clearInterval(t);
    };
  }, []);

  if (calls.length === 0) {
    return (
      <div className="placeholder">
        No agent tool calls yet. They appear here the moment Claude Code calls
        Anchor.
      </div>
    );
  }

  return (
    <div className="feed">
      {calls.map((c) => (
        <div className="feed-row" key={c.id} data-ok={c.ok}>
          <button
            className="feed-head"
            onClick={() => setOpen(open === c.id ? null : c.id)}
          >
            <span className="dot" data-state={c.ok ? "pass" : "fail"} />
            <span className="mono feed-tool">{c.tool}</span>
            <span className="feed-when">{ago(c.createdAt)}</span>
          </button>
          <div className="feed-args mono">{summarizeArgs(c.arguments)}</div>

          {/* Passive hint, not enforcement: a tool result the agent never says
              out loud is invisible to the user. */}
          {c.tool === "anchor_run_tests" && c.ok && (
            <div className="feed-hint">Claude should report this in chat.</div>
          )}

          {open === c.id && c.resultSummary && (
            <pre className="feed-result mono">{c.resultSummary}</pre>
          )}
          {open !== c.id && (
            <div className="feed-meta">{c.durationMs} ms</div>
          )}
        </div>
      ))}
    </div>
  );
}

/** Rail-footer indicator. Derived from the serve process's heartbeat. */
export function McpIndicator({ info }: { info: api.McpInfo | null }) {
  const state = info?.disabled
    ? "off"
    : info?.connected
      ? "on"
      : "idle";
  const label = info?.disabled
    ? "Agent tools disabled"
    : info?.connected
      ? `Agent connected${info.client ? ` · ${info.client}` : ""}`
      : "No agent connected";

  return (
    <div className="mcp-dot" data-state={state} title={label} aria-label={label}>
      <span className="dot" data-state={state === "on" ? "pass" : "neutral"} />
    </div>
  );
}
