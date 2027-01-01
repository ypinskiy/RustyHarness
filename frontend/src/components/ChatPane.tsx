import { useEffect, useMemo, useState } from "react";
import type { Block, Message, TurnRecord } from "../lib/api";
import { formatElapsed } from "../lib/time";
import Elapsed from "./Elapsed";
import Markdown from "./Markdown";

function toolSummary(block: Extract<Block, { type: "tool_call" }>): string {
  const args = block.args as Record<string, unknown> | null;
  if (!args || typeof args !== "object") return "";
  const str = (key: string): string | undefined =>
    typeof args[key] === "string" ? (args[key] as string) : undefined;
  if (str("path")) return str("path") as string;
  if (str("command")) return `${str("command") as string}`;
  if (str("pattern")) return `pattern ${str("pattern") as string}`;
  if (str("name")) return str("name") as string;
  return "";
}

function statusIcon(status: string): string {
  switch (status) {
    case "succeeded":
      return "✓";
    case "failed":
      return "✗";
    case "denied":
      return "⊘";
    default:
      return "…";
  }
}

function ThinkingCard({ block, defaultExpanded }: { block: Extract<Block, { type: "thinking" }>; defaultExpanded?: boolean }) {
  const streaming = block.duration_ms == null;
  const [open, setOpen] = useState(!streaming ? (defaultExpanded ?? !block.collapsed) : true);
  const [userChoice, setUserChoice] = useState<boolean | null>(null);
  useEffect(() => {
    if (!streaming && userChoice === null) setOpen(defaultExpanded ?? !block.collapsed);
  }, [streaming, block.collapsed, userChoice, defaultExpanded]);
  return (
    <details
      open={open}
      onToggle={(e) => {
        setUserChoice((e.target as HTMLDetailsElement).open);
        setOpen((e.target as HTMLDetailsElement).open);
      }}
      className="rounded border border-dashed border-line bg-surface-1 px-3 py-1"
    >
      <summary aria-label="Toggle thinking section" className="cursor-pointer text-sm italic text-muted">
        {streaming ? "Thinking…" : "Thinking"}
        <Elapsed startedAt={block.started_at} durationMs={block.duration_ms} liveLabel="Thinking…" />
      </summary>
      <div className="mt-2 text-sm">
        <Markdown text={block.text} />
      </div>
    </details>
  );
}

function ToolCard({
  block,
  builtin,
}: {
  block: Extract<Block, { type: "tool_call" }>;
  builtin?: boolean | null;
}) {
  const done = block.duration_ms != null;
  const [open, setOpen] = useState(false);
  const [userChoice, setUserChoice] = useState<boolean | null>(null);
  useEffect(() => {
    if (done && userChoice === null) setOpen(false);
  }, [done, userChoice]);
  const summary = toolSummary(block);
  return (
    <details
      open={open}
      onToggle={(e) => {
        setUserChoice((e.target as HTMLDetailsElement).open);
        setOpen((e.target as HTMLDetailsElement).open);
      }}
      className={`rounded border px-3 py-1 ${
        block.redacted
          ? "border-danger bg-danger-bg"
          : "border-line"
      }`}
    >
      <summary aria-label={`Toggle tool call ${block.tool}`} className="cursor-pointer font-mono text-sm">
        {statusIcon(block.status)} {block.tool}
        {summary ? ` ${summary}` : ""}
        {block.tool_version ? ` · v${block.tool_version}` : ""}
        {builtin === true && (
          <span className="ml-2 rounded bg-surface-3 px-1 text-xs">built-in</span>
        )}
        {builtin === false && (
          <span className="ml-2 rounded bg-surface-3 px-1 text-xs">custom</span>
        )}
        {block.redacted && (
          <span className="ml-2 rounded bg-danger px-1 text-xs text-on-accent">
            Possible secret detected — redacted
          </span>
        )}
      </summary>
      <pre className="mt-2 overflow-auto text-xs">{JSON.stringify(block.args, null, 2)}</pre>
      {block.result != null && <pre className="mt-2 overflow-auto text-xs">{block.result}</pre>}
      <Elapsed startedAt={block.started_at} durationMs={block.duration_ms} />
    </details>
  );
}

function renderBlock(
  block: Block,
  provenance: Record<string, boolean | null>,
): React.JSX.Element | null {
  switch (block.type) {
    case "text":
      return (
        <div>
          <Markdown text={block.text} />
          <Elapsed startedAt={block.started_at} durationMs={block.duration_ms} />
        </div>
      );
    case "thinking":
      return <ThinkingCard block={block} />;
    case "tool_call":
      return <ToolCard block={block} builtin={provenance[block.tool]} />;
    case "tool_result":
      return (
        <p
          className={`rounded border px-3 py-1 text-sm ${
            block.redacted
              ? "border-danger bg-danger-bg"
              : block.is_error
                ? "border-danger text-danger"
                : "border-line"
          }`}
        >
          <strong>tool result ({block.tool}):</strong> {block.content}
          {block.redacted && (
            <span className="ml-2 rounded bg-danger px-1 text-xs text-on-accent">
              Possible secret detected — redacted
            </span>
          )}
        </p>
      );
    case "compaction":
      return (
        <details className="rounded border border-line px-3 py-1">
          <summary aria-label="Toggle compaction summary" className="cursor-pointer text-sm">
            Compaction — {block.compacted_turn_count} turns archived, {block.kept_turn_count} kept
            {block.duration_ms != null && ` · ${formatElapsed(block.duration_ms)}`}
          </summary>
          <p className="mt-1 text-xs text-muted">
            {block.tokens_before} → {block.tokens_after} tokens (est.) · model {block.model}
          </p>
          <p className="mt-2 whitespace-pre-wrap text-sm">{block.text}</p>
          <Elapsed startedAt={block.started_at} durationMs={block.duration_ms} />
        </details>
      );
  }
}

function TurnFooter({ turn }: { turn: TurnRecord }) {
  return (
    <p className="text-xs text-muted">
      ↑ {(turn.prompt_tokens / 1000).toFixed(1)}k · ↓ {(turn.completion_tokens / 1000).toFixed(1)}k ·{" "}
      {(turn.total_tokens / 1000).toFixed(1)}k total{turn.estimated ? " (est.)" : ""} · {turn.model} · Took{" "}
      {formatElapsed(turn.active_ms)}
      {turn.mutations > 0 && turn.verification_enabled !== false &&
        (turn.verified ? (
          <span className="ml-2 rounded bg-success-bg px-1 text-success">verified</span>
        ) : (
          <span className="ml-2 rounded bg-warning-bg px-1 text-warning">
            Tests not confirmed
          </span>
        ))}
    </p>
  );
}

/** Transcript pane. Turn footers (§3.24) render after each
 * user-message group, matched to `session.turns` by order. */
export default function ChatPane({
  messages,
  turns = [],
  provenance = {},
  onFork,
  thinkingCardDefault = "expanded",
}: {
  messages: Message[];
  turns?: TurnRecord[];
  provenance?: Record<string, boolean | null>;
  onFork?: (messageId: string) => void;
  thinkingCardDefault?: string;
}) {
  const visibleMessages = useMemo(() => messages.filter((message) => !message.internal), [messages]);
  if (visibleMessages.length === 0) {
    return (
      <div role="status" className="flex h-full items-center justify-center text-muted">
        <p>Send a message to start a session.</p>
      </div>
    );
  }
  const turnIndexAt = (index: number): number => {
    let count = 0;
    for (let i = 0; i <= index; i += 1) {
      if (visibleMessages[i].role === "user") count += 1;
    }
    return count;
  };
  return (
    <div
      className="space-y-4 overflow-auto px-4 py-4"
      aria-label="Transcript"
      role="log"
      aria-live="polite"
      aria-relevant="additions text"
    >
      {visibleMessages.map((message, index) => {
        const isLastOfTurn =
          index === visibleMessages.length - 1 || visibleMessages[index + 1].role === "user";
        const turn = isLastOfTurn ? turns[turnIndexAt(index) - 1] : undefined;
        return (
          <div key={message.id} className="space-y-2">
            <section
              data-role={message.role}
              {...(message.role === "system" && {
                "aria-label": "Diagnostics",
                className: "rounded border border-danger bg-danger-bg px-3 py-2",
              })}
              className={
                message.role === "user"
                  ? "ml-auto max-w-[80%] rounded-lg bg-surface-3 px-3 py-2"
                  : ""
              }
            >
              <h3 className="mb-1 flex items-center text-xs font-semibold uppercase text-muted">
                {message.role}
                {message.steered && " · steered"}
                {message.role === "user" && onFork && (
                  <button
                    type="button"
                    aria-label={`Fork session at this message`}
                    onClick={() => onFork(message.id)}
                    className="ml-auto rounded border border-line px-1 py-0.5 text-[10px] normal-case"
                  >
                    Fork
                  </button>
                )}
              </h3>
              <div className="space-y-2">
                {message.blocks.map((block, blockIndex) => (
                  <div key={blockIndex}>
                    {block.type === "thinking" ? (
                      <ThinkingCard block={block} defaultExpanded={thinkingCardDefault === "expanded"} />
                    ) : (
                      renderBlock(block, provenance)
                    )}
                  </div>
                ))}
              </div>
            </section>
            {turn && <TurnFooter turn={turn} />}
          </div>
        );
      })}
    </div>
  );
}
