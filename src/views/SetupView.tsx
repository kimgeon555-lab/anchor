import { useState } from "react";
import * as api from "../lib/api";
import type { ProjectInfo } from "../lib/types";

/**
 * First run, three steps. Any more and people abandon setup; any fewer and
 * they end up with a test command they never saw.
 */
export function SetupView({
  project,
  setup,
  onChooseProject,
  onDone,
}: {
  project: ProjectInfo;
  setup: api.SetupState;
  onChooseProject: () => void;
  onDone: () => void;
}) {
  const [step, setStep] = useState(1);
  const [cmd, setCmd] = useState(setup.detectedCommand ?? "");
  const [copied, setCopied] = useState(false);
  const [busy, setBusy] = useState(false);

  const detectionFailed = !setup.detectedCommand;

  return (
    <>
      <div className="pane-head">
        Set up Anchor
        <span className="sub">step {step} of 3</span>
      </div>
      <div className="pane-body">
        <section className="settings">
          {step === 1 && (
            <div className="setting">
              <div className="setting-label">1. Your project</div>
              <div className="setting-value mono">{project.path}</div>
              <div className="setting-help">
                Anchor reads this project's git history. It never changes your
                source files — it only writes to{" "}
                <span className="mono">.anchor/</span> inside this folder.
              </div>
              <div className="btn-row">
                <button className="btn" onClick={onChooseProject}>
                  Choose a different folder
                </button>
                <button className="btn" data-selected onClick={() => setStep(2)}>
                  Next
                </button>
              </div>
            </div>
          )}

          {step === 2 && (
            <div className="setting">
              <div className="setting-label">2. How to run your tests</div>
              {detectionFailed ? (
                <div className="setting-help">
                  Anchor could not work out how to run your tests from the files
                  in this project. Type the command you would run yourself — for
                  example <span className="mono">pytest -q</span>,{" "}
                  <span className="mono">npm test</span>, or{" "}
                  <span className="mono">cargo test</span>. Without this, Anchor
                  cannot score attempts.
                </div>
              ) : (
                <div className="setting-help">
                  Anchor found this command in your project. Change it if it is
                  wrong. Anchor will never run a command you have not seen.
                </div>
              )}
              <input
                type="text"
                value={cmd}
                placeholder="e.g. cargo test"
                onChange={(e) => setCmd(e.target.value)}
              />
              <div className="btn-row">
                <button className="btn" onClick={() => setStep(1)}>
                  Back
                </button>
                <button className="btn" data-selected onClick={() => setStep(3)}>
                  Next
                </button>
              </div>
            </div>
          )}

          {step === 3 && (
            <div className="setting">
              <div className="setting-label">3. Connect Claude Code</div>
              <div className="setting-help">
                Run this once in a terminal, then restart Claude Code.
              </div>
              <pre className="ctx-preview">{setup.addCommand}</pre>
              <div className="btn-row">
                <button
                  className="btn"
                  onClick={() => {
                    navigator.clipboard.writeText(setup.addCommand);
                    setCopied(true);
                    setTimeout(() => setCopied(false), 1500);
                  }}
                >
                  {copied ? "Copied" : "Copy command"}
                </button>
              </div>
              <div className="setting-help">
                After you run it, Claude Code can ask Anchor to run your tests
                and look up past failures. It still cannot merge, commit, or
                delete anything — you confirm every change yourself, in chat.
              </div>
              <div className="btn-row">
                <button className="btn" onClick={() => setStep(2)}>
                  Back
                </button>
                <button
                  className="btn"
                  data-selected
                  disabled={busy}
                  onClick={async () => {
                    setBusy(true);
                    try {
                      await api.completeSetup(cmd || null);
                      onDone();
                    } finally {
                      setBusy(false);
                    }
                  }}
                >
                  {busy ? "Finishing…" : "Finish setup"}
                </button>
              </div>
            </div>
          )}
        </section>
      </div>
    </>
  );
}
