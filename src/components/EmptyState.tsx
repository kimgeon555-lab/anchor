import type { ReactNode } from "react";

/**
 * Every view gets one of these before it gets a populated state.
 * One line naming what appears here, one line saying how to make it appear.
 */
export function EmptyState({
  icon,
  line1,
  line2,
  action,
}: {
  icon?: ReactNode;
  line1: string;
  line2: string;
  action?: ReactNode;
}) {
  return (
    <div className="empty">
      {icon}
      <div className="line-1">{line1}</div>
      <div className="line-2">{line2}</div>
      {action}
    </div>
  );
}
