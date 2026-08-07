import { useEffect, useMemo, useState } from "react";
import { EmptyState } from "./EmptyState";
import { IconFiles } from "./Icons";
import * as api from "../lib/api";
import type { FileEntry, ProjectInfo, Status } from "../lib/types";

interface TreeNode {
  name: string;
  path: string;
  children: Map<string, TreeNode>;
  file?: FileEntry;
}

function buildTree(files: FileEntry[]): TreeNode {
  const root: TreeNode = { name: "", path: "", children: new Map() };
  for (const f of files) {
    const parts = f.path.split("/");
    let node = root;
    parts.forEach((part, i) => {
      const path = parts.slice(0, i + 1).join("/");
      let next = node.children.get(part);
      if (!next) {
        next = { name: part, path, children: new Map() };
        node.children.set(part, next);
      }
      node = next;
    });
    node.file = f;
  }
  return root;
}

/** Worst status wins, so a folder never looks healthier than its contents. */
function folderStatus(node: TreeNode): Status {
  let seen: Status = "neutral";
  const walk = (n: TreeNode) => {
    if (n.file) {
      if (n.file.status === "fail") seen = "fail";
      else if (n.file.status === "pass" && seen !== "fail") seen = "pass";
      else if (n.file.status === "flaky" && seen === "neutral") seen = "flaky";
    }
    n.children.forEach(walk);
  };
  walk(node);
  return seen;
}

function Row({
  node,
  depth,
  selectedPath,
  onSelect,
  collapsed,
  toggle,
}: {
  node: TreeNode;
  depth: number;
  selectedPath: string | null;
  onSelect: (p: string) => void;
  collapsed: Set<string>;
  toggle: (p: string) => void;
}) {
  const isDir = node.children.size > 0;
  const isOpen = !collapsed.has(node.path);
  const status = node.file ? node.file.status : folderStatus(node);

  return (
    <>
      <button
        className="tree-row"
        aria-selected={node.path === selectedPath}
        style={{ paddingLeft: `calc(var(--sp-3) + ${depth} * var(--sp-3))` }}
        onClick={() => (isDir ? toggle(node.path) : onSelect(node.path))}
        title={node.path}
      >
        <span className="dot" data-state={status} />
        <span className="name">{node.name}</span>
        {node.file && <span className="count">{node.file.editCount}</span>}
      </button>
      {isDir &&
        isOpen &&
        [...node.children.values()]
          .sort((a, b) => {
            const ad = a.children.size > 0 ? 0 : 1;
            const bd = b.children.size > 0 ? 0 : 1;
            return ad - bd || a.name.localeCompare(b.name);
          })
          .map((c) => (
            <Row
              key={c.path}
              node={c}
              depth={depth + 1}
              selectedPath={selectedPath}
              onSelect={onSelect}
              collapsed={collapsed}
              toggle={toggle}
            />
          ))}
    </>
  );
}

export function Sidebar({
  collapsed,
  project,
  selectedPath,
  onSelect,
  refreshKey,
}: {
  collapsed: boolean;
  project: ProjectInfo;
  selectedPath: string | null;
  onSelect: (path: string | null) => void;
  refreshKey: number;
}) {
  const [files, setFiles] = useState<FileEntry[]>([]);
  const [folded, setFolded] = useState<Set<string>>(new Set());

  useEffect(() => {
    let alive = true;
    api
      .getFiles()
      .then((f) => alive && setFiles(f))
      .catch(() => alive && setFiles([]));
    return () => {
      alive = false;
    };
  }, [project.path, refreshKey]);

  const tree = useMemo(() => buildTree(files), [files]);

  const toggle = (p: string) =>
    setFolded((prev) => {
      const next = new Set(prev);
      if (next.has(p)) next.delete(p);
      else next.add(p);
      return next;
    });

  return (
    <aside className="sidebar" data-collapsed={collapsed} aria-hidden={collapsed}>
      <div className="pane-head">
        <span className="mono ellipsis" title={project.path}>
          {project.name}
        </span>
        <span className="sub">{files.length || ""}</span>
      </div>
      <div className="pane-body">
        {files.length === 0 ? (
          <EmptyState
            icon={<IconFiles size={20} />}
            line1="No files indexed"
            line2="Files appear here once Anchor reads this project's git history."
          />
        ) : (
          [...tree.children.values()]
            .sort((a, b) => {
              const ad = a.children.size > 0 ? 0 : 1;
              const bd = b.children.size > 0 ? 0 : 1;
              return ad - bd || a.name.localeCompare(b.name);
            })
            .map((c) => (
              <Row
                key={c.path}
                node={c}
                depth={0}
                selectedPath={selectedPath}
                onSelect={onSelect}
                collapsed={folded}
                toggle={toggle}
              />
            ))
        )}
      </div>
    </aside>
  );
}
