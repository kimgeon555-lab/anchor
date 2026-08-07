import { useCallback, useEffect, useState } from "react";
import { EmptyState } from "../components/EmptyState";
import { IconInbox } from "../components/Icons";
import * as api from "../lib/api";
import type { AppConfig } from "../lib/types";

/**
 * The only place Anchor writes to CLAUDE.md. Shows the file as it is now
 * beside the block that would be added, so nothing is written unseen.
 */
export function ContextView({
  config,
  onConfig,
}: {
  config: AppConfig | null;
  onConfig: (c: AppConfig) => void;
}) {
  const [preview, setPreview] = useState<api.ContextPreview | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(() => {
    api
      .previewContextWrite()
      .then(setPreview)
      .catch((e) => setNote(String(e)));
  }, []);

  useEffect(load, [load]);

  const enabled = config?.contextWritebackEnabled ?? false;

  if (preview && !preview.block) {
    return (
      <>
        <div className="pane-head">Agent context</div>
        <div className="pane-body">
          <EmptyState
            icon={<IconInbox size={20} />}
            line1="Nothing to write yet"
            line2="Once an attempt fails its tests, Anchor can write a short note about it here for your agent to read."
          />
        </div>
      </>
    );
  }

  return (
    <>
      <div className="pane-head">
        Agent context
        <span className="sub">
          {preview?.claudeMdExists ? "CLAUDE.md exists" : "CLAUDE.md not created yet"}
        </span>
      </div>

      <div className="pane-body">
        <section className="settings" style={{ maxWidth: "none" }}>
          <div className="setting">
            <div className="setting-help">
              This writes a short summary of failed attempts into a marked block
              in <span className="mono">CLAUDE.md</span>, which your agent reads
              before it starts. Everything you wrote by hand stays exactly as it
              is. It is not training or memory — it is a note left in a file.
            </div>
            <label className="switch">
              <input
                type="checkbox"
                checked={enabled}
                onChange={async (e) => {
                  onConfig(
                    await api.updateConfig({ contextWritebackEnabled: e.target.checked })
                  );
                }}
              />
              Allow Anchor to write to CLAUDE.md
            </label>
          </div>

          <div className="ctx-split">
            <div className="ctx-col">
              <div className="insp-label">Now in CLAUDE.md</div>
              <pre className="ctx-preview">
                {preview?.before?.trim()
                  ? preview.before
                  : "(the file does not exist yet)"}
              </pre>
            </div>
            <div className="ctx-col">
              <div className="insp-label">Block that will be written</div>
              <pre className="ctx-preview">
                <span className="added">{preview?.block ?? "…"}</span>
              </pre>
            </div>
          </div>

          <div className="setting">
            <div className="btn-row">
              <button className="btn" onClick={load} disabled={busy}>
                Refresh
              </button>
              <button
                className="btn"
                data-selected={enabled || undefined}
                disabled={busy || !enabled || !preview?.block}
                onClick={async () => {
                  setBusy(true);
                  setNote(null);
                  try {
                    await api.applyContextWrite(!preview?.claudeMdExists);
                    setNote("Written to CLAUDE.md. Your own sections are unchanged.");
                    load();
                  } catch (e) {
                    setNote(String(e));
                  } finally {
                    setBusy(false);
                  }
                }}
              >
                {preview?.claudeMdExists
                  ? "Approve and write"
                  : "Create CLAUDE.md and write"}
              </button>
            </div>
            {!enabled && (
              <div className="setting-help">
                Turn the switch on above to enable writing.
              </div>
            )}
            {note && <div className="setting-help">{note}</div>}
          </div>
        </section>
      </div>
    </>
  );
}
