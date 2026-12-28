/** Payload returned by the Rust `health_check` Tauri command. */
export interface HealthCheck {
  ok: boolean;
  version: string;
  global_dir: string | null;
}

/** Human-readable one-liner for a health-check result. */
export function describeHealth(health: HealthCheck): string {
  const dir = health.global_dir ? ` · data: ${health.global_dir}` : "";
  return `Backend ${health.ok ? "ok" : "unhealthy"} · v${health.version}${dir}`;
}
