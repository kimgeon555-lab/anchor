import { useCallback, useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { Rail } from "./components/Rail";
import { Sidebar } from "./components/Sidebar";
import { Inspector } from "./components/Inspector";
import { CommandPalette } from "./components/CommandPalette";
import { EmptyState } from "./components/EmptyState";
import { IconClose, IconFolder } from "./components/Icons";
import { FilesView } from "./views/FilesView";
import { TimelineView } from "./views/TimelineView";
import { CompareView } from "./views/CompareView";
import { SettingsView } from "./views/SettingsView";
import { SetupView } from "./views/SetupView";
import { ContextView } from "./views/ContextView";
import * as api from "./lib/api";
import type { AppConfig, ProjectInfo, ViewId } from "./lib/types";

export interface Selection {
  filePath: string | null;
  editId: number | null;
  taskId: number | null;
}

const NO_SELECTION: Selection = { filePath: null, editId: null, taskId: null };

export default function App() {
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [project, setProject] = useState<ProjectInfo | null>(null);
  const [booted, setBooted] = useState(false);
  const [opening, setOpening] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [view, setView] = useState<ViewId>("timeline");
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [collapsed, setCollapsed] = useState(false);
  const [selection, setSelection] = useState<Selection>(NO_SELECTION);
  const [refreshKey, setRefreshKey] = useState(0);
  const [degraded, setDegraded] = useState<string | null>(null);
  const [bannerHidden, setBannerHidden] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [setup, setSetup] = useState<api.SetupState | null>(null);
  const [showContext, setShowContext] = useState(false);
  const seenTask = useRef<number | null>(null);

  /** Git first, then session logs — correlation needs the edits to exist. */
  const runIngest = useCallback(async () => {
    try {
      await api.syncGitHistory();
    } catch (e) {
      // A non-git folder is a supported case, not a failure to report loudly.
      console.warn("git sync skipped:", e);
    }
    try {
      await api.ingestSessionLogs();
    } catch (e) {
      console.warn("session ingest skipped:", e);
    }
    const s = await api.getSyncStatus().catch(() => null);
    setDegraded(s?.degradedReason ?? null);
    setRefreshKey((k) => k + 1);
  }, []);

  useEffect(() => {
    (async () => {
      try {
        const c = await api.getConfig();
        setConfig(c);
        if (c.projectPath) {
          const p = await api.getProjectInfo();
          setProject(p);
          if (p) {
            setSetup(await api.getSetupState().catch(() => null));
            void runIngest();
          }
        }
      } catch (e) {
        setError(String(e));
      } finally {
        setBooted(true);
      }
    })();
  }, [runIngest]);

  const chooseProject = useCallback(async () => {
    setOpening(true);
    setError(null);
    try {
      const picked = await open({
        directory: true,
        multiple: false,
        title: "Open project folder",
      });
      if (typeof picked === "string") {
        const info = await api.setProjectPath(picked);
        setProject(info);
        setConfig(await api.getConfig());
        setSetup(await api.getSetupState().catch(() => null));
        setSelection(NO_SELECTION);
        setBannerHidden(false);
        void runIngest();
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setOpening(false);
    }
  }, [runIngest]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = e.metaKey || e.ctrlKey;
      if (mod && e.key.toLowerCase() === "b") {
        e.preventDefault();
        setCollapsed((c) => !c);
      } else if (mod && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPaletteOpen((p) => !p);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  // When every lane of a split test has a result, bring Compare forward once.
  useEffect(() => {
    if (!project) return;
    const t = setInterval(async () => {
      try {
        const id = await api.newestCompleteTask();
        if (id != null && seenTask.current !== id) {
          seenTask.current = id;
          setSelection((s) => ({ ...s, taskId: id }));
          setView("compare");
          setSettingsOpen(false);
          setShowContext(false);
        }
      } catch {
        /* advisory only */
      }
    }, 4000);
    return () => clearInterval(t);
  }, [project]);

  if (!booted) return null;

  if (!project) {
    return (
      <div className="shell">
        <div className="canvas">
          <EmptyState
            icon={<IconFolder size={20} />}
            line1="No project open"
            line2="Anchor reads one project at a time. Choose a folder to begin — it is read only, and nothing leaves this machine."
            action={
              <div className="empty-action">
                <button className="btn" onClick={chooseProject} disabled={opening}>
                  {opening ? "Opening…" : "Open project folder"}
                </button>
                {error && <div className="line-2 error-line">{error}</div>}
              </div>
            }
          />
        </div>
      </div>
    );
  }

  const selectFile = (path: string | null) => {
    setSelection({ filePath: path, editId: null, taskId: null });
    if (path) setView("timeline");
  };

  return (
    <div className="shell">
      <Rail
        view={view}
        onView={(v) => {
          setView(v);
          setSettingsOpen(false);
        }}
        settingsOpen={settingsOpen}
        onSettings={() => setSettingsOpen((s) => !s)}
      />

      <Sidebar
        collapsed={collapsed}
        project={project}
        selectedPath={selection.filePath}
        onSelect={selectFile}
        refreshKey={refreshKey}
      />

      <div className="canvas">
        {degraded && !bannerHidden && (
          <div className="banner">
            <span className="grow">{degraded}</span>
            <button
              onClick={() => {
                setSettingsOpen(true);
              }}
            >
              Point at a directory
            </button>
            <button aria-label="Dismiss" onClick={() => setBannerHidden(true)}>
              <IconClose size={12} />
            </button>
          </div>
        )}

        {setup?.needed ? (
          <SetupView
            project={project}
            setup={setup}
            onChooseProject={chooseProject}
            onDone={async () => {
              setSetup(await api.getSetupState().catch(() => null));
              setConfig(await api.getConfig());
            }}
          />
        ) : showContext ? (
          <ContextView config={config} onConfig={setConfig} />
        ) : settingsOpen ? (
          <SettingsView
            config={config}
            project={project}
            onConfig={setConfig}
            onChooseProject={chooseProject}
            onReingest={runIngest}
            onRefresh={() => setRefreshKey((k) => k + 1)}
            onOpenContext={() => {
              setShowContext(true);
              setSettingsOpen(false);
            }}
          />
        ) : view === "files" ? (
          <FilesView onSelect={selectFile} refreshKey={refreshKey} />
        ) : view === "timeline" ? (
          <TimelineView
            filePath={selection.filePath}
            editId={selection.editId}
            onSelectEdit={(id) => setSelection((s) => ({ ...s, editId: id }))}
          />
        ) : (
          <CompareView
            taskId={selection.taskId}
            onSelectTask={(id) => setSelection((s) => ({ ...s, taskId: id }))}
          />
        )}
      </div>

      <Inspector selection={selection} project={project} />

      <CommandPalette
        open={paletteOpen}
        onClose={() => setPaletteOpen(false)}
        onSelectFile={selectFile}
        onView={(v) => {
          setView(v);
          setSettingsOpen(false);
        }}
        onReingest={runIngest}
      />
    </div>
  );
}
