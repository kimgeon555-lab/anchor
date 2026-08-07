import { useEffect, useImperativeHandle, useMemo, useRef, forwardRef } from "react";
import { diffWordsWithSpace } from "diff";

type LineKind = "ctx" | "add" | "del" | "meta";

interface DiffLine {
  kind: LineKind;
  text: string;
  /** Word-level segments, present only where a del/add pair could be aligned. */
  parts?: { text: string; changed: boolean }[];
}

interface Hunk {
  header: string;
  lines: DiffLine[];
}

function parse(diff: string): Hunk[] {
  const hunks: Hunk[] = [];
  let current: Hunk | null = null;

  for (const raw of diff.split("\n")) {
    if (raw.startsWith("@@")) {
      current = { header: raw, lines: [] };
      hunks.push(current);
      continue;
    }
    // Git metadata carries nothing the inspector does not already show.
    if (
      raw.startsWith("--- ") ||
      raw.startsWith("+++ ") ||
      raw.startsWith("diff --git") ||
      raw.startsWith("index ") ||
      raw.startsWith("new file mode") ||
      raw.startsWith("deleted file mode") ||
      raw.startsWith("similarity index") ||
      raw.startsWith("rename from") ||
      raw.startsWith("rename to")
    ) {
      continue;
    }
    if (!current) {
      if (raw.trim() === "") continue;
      current = { header: "", lines: [] };
      hunks.push(current);
    }

    if (raw.startsWith("+")) current.lines.push({ kind: "add", text: raw.slice(1) });
    else if (raw.startsWith("-")) current.lines.push({ kind: "del", text: raw.slice(1) });
    else if (raw.startsWith("\\")) current.lines.push({ kind: "meta", text: raw });
    else current.lines.push({ kind: "ctx", text: raw.replace(/^ /, "") });
  }

  return hunks.map(withWordDiff);
}

/**
 * Aligns each run of removed lines with the added lines that replaced it and
 * marks the words that actually differ. Only runs of equal length are paired —
 * guessing an alignment across mismatched runs produces noise, not signal.
 */
function withWordDiff(hunk: Hunk): Hunk {
  const lines = hunk.lines;
  let i = 0;

  while (i < lines.length) {
    if (lines[i].kind !== "del") {
      i++;
      continue;
    }
    let d = i;
    while (d < lines.length && lines[d].kind === "del") d++;
    let a = d;
    while (a < lines.length && lines[a].kind === "add") a++;

    const dels = lines.slice(i, d);
    const adds = lines.slice(d, a);

    if (dels.length > 0 && dels.length === adds.length) {
      for (let k = 0; k < dels.length; k++) {
        const parts = diffWordsWithSpace(dels[k].text, adds[k].text);
        dels[k].parts = parts
          .filter((p) => !p.added)
          .map((p) => ({ text: p.value, changed: !!p.removed }));
        adds[k].parts = parts
          .filter((p) => !p.removed)
          .map((p) => ({ text: p.value, changed: !!p.added }));
      }
    }
    i = a > i ? a : i + 1;
  }

  return hunk;
}

export interface DiffHandle {
  nextHunk: () => void;
  prevHunk: () => void;
}

export const Diff = forwardRef<DiffHandle, { diff: string; className?: string }>(
  function Diff({ diff, className }, ref) {
    const hunks = useMemo(() => parse(diff), [diff]);
    const scrollRef = useRef<HTMLDivElement>(null);
    const hunkRefs = useRef<(HTMLDivElement | null)[]>([]);
    const cursor = useRef(0);

    useEffect(() => {
      cursor.current = 0;
    }, [diff]);

    const jump = (delta: number) => {
      if (hunks.length === 0) return;
      cursor.current = Math.min(
        Math.max(cursor.current + delta, 0),
        hunks.length - 1
      );
      hunkRefs.current[cursor.current]?.scrollIntoView({
        block: "start",
        behavior: "smooth",
      });
    };

    useImperativeHandle(ref, () => ({
      nextHunk: () => jump(1),
      prevHunk: () => jump(-1),
    }));

    if (!diff.trim()) {
      return <div className="placeholder">No diff recorded for this edit.</div>;
    }

    return (
      <div className={`diff mono ${className ?? ""}`} ref={scrollRef}>
        {hunks.map((h, hi) => (
          <div
            className="hunk"
            key={hi}
            ref={(el) => {
              hunkRefs.current[hi] = el;
            }}
          >
            {h.header && <div className="hunk-head">{h.header}</div>}
            {h.lines.map((l, li) => (
              <div className="diff-line" data-kind={l.kind} key={li}>
                <span className="gutter">
                  {l.kind === "add" ? "+" : l.kind === "del" ? "-" : " "}
                </span>
                <span className="code">
                  {l.parts
                    ? l.parts.map((p, pi) => (
                        <span key={pi} data-changed={p.changed || undefined}>
                          {p.text}
                        </span>
                      ))
                    : l.text}
                </span>
              </div>
            ))}
          </div>
        ))}
      </div>
    );
  }
);
