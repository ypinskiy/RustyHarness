/** Shared elapsed-time formatting (PLAN §3.15): under a
 * second as `0.8s`, seconds with one decimal up to 60s,
 * then `1m 23s` (no decimals). */

export function formatElapsed(ms: number): string {
  if (ms < 1000) {
    return `${(ms / 1000).toFixed(1)}s`;
  }
  if (ms < 60_000) {
    return `${(ms / 1000).toFixed(1)}s`;
  }
  const minutes = Math.floor(ms / 60_000);
  const seconds = Math.floor((ms % 60_000) / 1000);
  return `${minutes}m ${seconds}s`;
}
