import { useState } from "react";
import type { ViewId } from "../lib/types";
import {
  IconCompare,
  IconFiles,
  IconSettings,
  IconTimeline,
} from "./Icons";

const VIEWS: { id: ViewId; label: string; icon: JSX.Element }[] = [
  { id: "files", label: "Files", icon: <IconFiles /> },
  { id: "timeline", label: "Timeline", icon: <IconTimeline /> },
  { id: "compare", label: "Compare", icon: <IconCompare /> },
];

function RailButton({
  label,
  active,
  onClick,
  children,
}: {
  label: string;
  active: boolean;
  onClick: () => void;
  children: JSX.Element;
}) {
  const [tip, setTip] = useState<{ x: number; y: number } | null>(null);

  return (
    <>
      <button
        className="rail-btn"
        aria-current={active}
        aria-label={label}
        onClick={onClick}
        onMouseEnter={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          setTip({ x: r.right + 8, y: r.top + r.height / 2 - 12 });
        }}
        onMouseLeave={() => setTip(null)}
      >
        {children}
      </button>
      {tip && (
        <div className="tooltip" style={{ left: tip.x, top: tip.y }}>
          {label}
        </div>
      )}
    </>
  );
}

export function Rail({
  view,
  onView,
  onSettings,
  settingsOpen,
}: {
  view: ViewId;
  onView: (v: ViewId) => void;
  onSettings: () => void;
  settingsOpen: boolean;
}) {
  return (
    <nav className="rail">
      {VIEWS.map((v) => (
        <RailButton
          key={v.id}
          label={v.label}
          active={view === v.id && !settingsOpen}
          onClick={() => onView(v.id)}
        >
          {v.icon}
        </RailButton>
      ))}
      <div className="rail-spacer" />
      <RailButton label="Settings" active={settingsOpen} onClick={onSettings}>
        <IconSettings />
      </RailButton>
    </nav>
  );
}
