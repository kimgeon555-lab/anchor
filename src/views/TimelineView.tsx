import { useCallback, useEffect, useRef, useState } from "react";
import { Diff, type DiffHandle } from "../components/Diff";
import { EmptyState } from "../components/EmptyState";
import { IconTimeline } from "../components/Icons";
import * as api from "../lib/api";
import type { Edit, EditDetail } from "../lib/types";

function fmt(ms: number) {
  return new Date(ms).toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function TimelineView({
  filePath,
  editId,
  onSelectEdit,
}: {
  filePath: string | null;
  editId: number | null;
  onSelectEdit: (id: number | null) => void;
}) {
  const [edits, setEdits] = useState<Edit[]>([]);
  const [detail, setDetail] = useState<EditDetail | null>(null);
  const [loading, setLoading] = useState(false);
  const diffRef = useRef<DiffHandle>(null);
  const stripRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!filePath) {
      setEdits([]);
      return;
    }
    let alive = true;
    setLoading(true);
    api
      .getEditsForFile(filePath)
      .then((rows) => {
        if (!alive) return;
        setEdits(rows);
        // Default to the most recent edit — the question people arrive with.
        if (rows.length && (editId == null || !rows.some((r) => r.id === editId))) {
          onSelectEdit(rows[rows.length - 1].id);
        }
      })
      .finally(() => alive && setLoading(false));
    return () => {
      alive = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [filePath]);

  useEffect(() => {
    if (editId == null) {
      setDetail(null);
      return;
    }
    let alive = true;
    api.getEditDetail(editId).then((d) => alive && setDetail(d));
    return () => {
      alive = false;
    };
  }, [editId]);

  const move = useCallback(
    (delta: number) => {
      if (!edits.length) return;
      const i = edits.findIndex((e) => e.id === editId);
      const next = Math.min(Math.max((i < 0 ? 0 : i) + delta, 0), edits.length - 1);
      onSelectEdit(edits[next].id);
      stripRef.current
        ?.querySelectorAll<HTMLElement>(".tl-dot")
        [next]?.scrollIntoView({ inline: "center", block: "nearest" });
    },
    [edits, editId, onSelectEdit]
  );

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA") return;

      if (e.altKey && e.key === "ArrowDown") {
        e.preventDefault();
        diffRef.current?.nextHunk();
      } else if (e.altKey && e.key === "ArrowUp") {
        e.preventDefault();
        diffRef.current?.prevHunk();
      } else if (e.key === "ArrowRight") {
        e.preventDefault();
        move(1);
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        move(-1);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [move]);

  if (!filePath) {
    return (
      <>
        <div className="pane-head">Timeline</div>
        <div className="pane-body">
          <EmptyState
            icon={<IconTimeline size={20} />}
            line1="No file selected"
            line2="Choose a file in the sidebar to see every edit made to it, oldest to newest."
          />
        </div>
      </>
    );
  }

  if (!loading && edits.length === 0) {
    return (
      <>
        <div className="pane-head">
          <span className="mono">{filePath}</span>
        </div>
        <div className="pane-body">
          <EmptyState
            icon={<IconTimeline size={20} />}
            line1="No edits recorded for this file yet"
            line2="Edits appear here once an agent or a commit touches it."
          />
        </div>
      </>
    );
  }

  return (
    <>
      <div className="pane-head">
        <span className="mono">{filePath}</span>
        <span className="sub">
          {edits.length} {edits.length === 1 ? "edit" : "edits"}
        </span>
      </div>

      <div className="pane-body timeline-body">
        <div className="timeline" ref={stripRef}>
          <div className="tl-line" />
          <div className="tl-dots">
            {edits.map((e) => (
              <button
                key={e.id}
                className="tl-dot"
                data-state={e.status}
                data-selected={e.id === editId || undefined}
                aria-label={`${fmt(e.createdAt)} — ${e.status}`}
                title={`${fmt(e.createdAt)}\n+${e.linesAdded} −${e.linesRemoved}`}
                onClick={() => onSelectEdit(e.id)}
              />
            ))}
          </div>
        </div>

        <div className="tl-scale">
          <span>{edits.length ? fmt(edits[0].createdAt) : ""}</span>
          <span>{edits.length ? fmt(edits[edits.length - 1].createdAt) : ""}</span>
        </div>

        {detail && (
          <div className="tl-diff">
            <Diff diff={detail.edit.diff} ref={diffRef} />
          </div>
        )}
      </div>
    </>
  );
}
