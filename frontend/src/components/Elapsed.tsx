import { useEffect, useState } from "react";
import { formatElapsed } from "../lib/time";

/** Elapsed time under an action (PLAN §3.15). Ticks every
 * ~200 ms from `startedAt` while `durationMs` is absent;
 * freezes at the persisted duration once finished. */
export default function Elapsed({
  startedAt,
  durationMs,
  liveLabel,
}: {
  startedAt?: string | null;
  durationMs?: number | null;
  liveLabel?: string;
}) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (durationMs != null || !startedAt) return;
    setNow(Date.now());
    const interval = setInterval(() => setNow(Date.now()), 200);
    return () => clearInterval(interval);
  }, [durationMs, startedAt]);

  if (durationMs != null) {
    return <span className="block text-xs text-muted">Took {formatElapsed(durationMs)}</span>;
  }
  if (!startedAt) return null;
  const elapsed = Math.max(0, now - Date.parse(startedAt));
  return (
    <span className="block text-xs text-muted">
      {liveLabel ? `${liveLabel} ${formatElapsed(elapsed)}` : formatElapsed(elapsed)}
    </span>
  );
}
