import { useEffect, useState } from "react";
import { EmptyState } from "../components/EmptyState";
import { IconFiles } from "../components/Icons";
import * as api from "../lib/api";
import type { FileEntry } from "../lib/types";

function fmt(ms: number) {
  return new Date(ms).toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function FilesView({
  onSelect,
  refreshKey,
}: {
  onSelect: (p: string | null) => void;
  refreshKey: number;
}) {
  const [files, setFiles] = useState<FileEntry[]>([]);
  const [loaded, setLoaded] = useState(false);

  useEffect(() => {
    let alive = true;
    api
      .getFiles()
      .then((f) => alive && setFiles(f))
      .catch(() => alive && setFiles([]))
      .finally(() => alive && setLoaded(true));
    return () => {
      alive = false;
    };
  }, [refreshKey]);

  if (loaded && files.length === 0) {
    return (
      <>
        <div className="pane-head">Files</div>
        <div className="pane-body">
          <EmptyState
            icon={<IconFiles size={20} />}
            line1="No files indexed yet"
            line2="Files appear here once Anchor reads this project's git history, or an agent edits one."
          />
        </div>
      </>
    );
  }

  return (
    <>
      <div className="pane-head">
        Files
        <span className="sub">{files.length}</span>
      </div>
      <div className="pane-body">
        <table className="table">
          <thead>
            <tr>
              <th className="col-dot" />
              <th>Path</th>
              <th className="num">Edits</th>
              <th>Last edit</th>
            </tr>
          </thead>
          <tbody>
            {files.map((f) => (
              <tr key={f.path} onClick={() => onSelect(f.path)} tabIndex={0}>
                <td className="col-dot">
                  <span className="dot" data-state={f.status} />
                </td>
                <td className="mono">{f.path}</td>
                <td className="num">{f.editCount}</td>
                <td className="meta">{fmt(f.lastEditMs)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </>
  );
}
