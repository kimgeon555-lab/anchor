import { useEffect, useMemo, useRef, useState } from "react";
import * as api from "../lib/api";
import type { FileEntry, ViewId } from "../lib/types";

const MAX_VISIBLE = 8;

interface Item {
  key: string;
  primary: string;
  secondary?: string;
  run: () => void;
}

/**
 * One palette with mode prefixes rather than several competing shortcuts:
 *   (none) files · `>` commands · `@` prompts · `#` diff contents
 */
export function CommandPalette({
  open,
  onClose,
  onSelectFile,
  onView,
  onReingest,
}: {
  open: boolean;
  onClose: () => void;
  onSelectFile: (p: string) => void;
  onView: (v: ViewId) => void;
  onReingest: () => void;
}) {
  const [q, setQ] = useState("");
  const [files, setFiles] = useState<FileEntry[]>([]);
  const [hits, setHits] = useState<api.SearchHit[]>([]);
  const [cursor, setCursor] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!open) return;
    setQ("");
    setCursor(0);
    api.getFiles().then(setFiles).catch(() => setFiles([]));
    requestAnimationFrame(() => inputRef.current?.focus());
  }, [open]);

  const mode = q.startsWith(">")
    ? "command"
    : q.startsWith("@")
      ? "prompt"
      : q.startsWith("#")
        ? "diff"
        : "file";
  const term = mode === "file" ? q : q.slice(1).trim();

  useEffect(() => {
    if (!open) return;
    if (mode !== "prompt" && mode !== "diff") {
      setHits([]);
      return;
    }
    if (term.length < 2) {
      setHits([]);
      return;
    }
    let alive = true;
    const t = setTimeout(() => {
      const fn = mode === "prompt" ? api.searchPrompts : api.searchDiffs;
      fn(term)
        .then((h) => alive && setHits(h))
        .catch(() => alive && setHits([]));
    }, 120);
    return () => {
      alive = false;
      clearTimeout(t);
    };
  }, [q, mode, term, open]);

  const items: Item[] = useMemo(() => {
    if (mode === "command") {
      const cmds: Item[] = [
        { key: "v-files", primary: "Go to files", run: () => onView("files") },
        { key: "v-timeline", primary: "Go to timeline", run: () => onView("timeline") },
        { key: "v-compare", primary: "Go to compare", run: () => onView("compare") },
        { key: "reindex", primary: "Re-index this project", run: onReingest },
      ];
      const t = term.toLowerCase();
      return cmds.filter((c) => c.primary.toLowerCase().includes(t));
    }

    if (mode === "prompt" || mode === "diff") {
      return hits.map((h) => ({
        key: `${h.kind}-${h.id}`,
        primary: h.snippet.replace(/\s+/g, " ").trim() || "(no preview)",
        secondary: h.filePath ?? new Date(h.createdAt).toLocaleDateString(),
        run: () => {
          if (h.filePath) onSelectFile(h.filePath);
        },
      }));
    }

    const t = term.toLowerCase();
    return files
      .filter((f) => f.path.toLowerCase().includes(t))
      .slice(0, 30)
      .map((f) => ({
        key: f.path,
        primary: f.path,
        secondary: `${f.editCount} edits`,
        run: () => onSelectFile(f.path),
      }));
  }, [mode, term, files, hits, onSelectFile, onView, onReingest]);

  useEffect(() => setCursor(0), [q]);

  if (!open) return null;

  const choose = (i: number) => {
    items[i]?.run();
    onClose();
  };

  return (
    <div className="palette-scrim" onMouseDown={onClose}>
      <div
        className="palette"
        onMouseDown={(e) => e.stopPropagation()}
        role="dialog"
        aria-label="Command palette"
      >
        <input
          ref={inputRef}
          value={q}
          placeholder="Search files · > commands · @ prompts · # diffs"
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Escape") onClose();
            else if (e.key === "ArrowDown") {
              e.preventDefault();
              setCursor((c) => Math.min(c + 1, items.length - 1));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              setCursor((c) => Math.max(c - 1, 0));
            } else if (e.key === "Enter") {
              e.preventDefault();
              choose(cursor);
            }
          }}
        />
        <div className="palette-list">
          {items.length === 0 ? (
            <div className="placeholder">
              {term.length < 2 && mode !== "file"
                ? "Type at least two characters."
                : "No matches."}
            </div>
          ) : (
            items.slice(0, MAX_VISIBLE).map((it, i) => (
              <button
                key={it.key}
                className="palette-row"
                aria-selected={i === cursor}
                onMouseEnter={() => setCursor(i)}
                onClick={() => choose(i)}
              >
                <span className="mono ellipsis">{it.primary}</span>
                {it.secondary && <span className="palette-meta">{it.secondary}</span>}
              </button>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
