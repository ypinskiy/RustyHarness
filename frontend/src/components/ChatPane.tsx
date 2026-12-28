import type { Block, Message } from "../lib/api";

function formatElapsed(ms: number | null | undefined): string | null {
  if (ms == null) return null;
  if (ms < 1000) return `${ms}ms`;
  return `${(ms / 1000).toFixed(1)}s`;
}

function renderBlock(block: Block): React.JSX.Element | null {
  switch (block.type) {
    case "text":
      return (
        <p className="whitespace-pre-wrap">
          {block.text}
          {formatElapsed(block.duration_ms) && (
            <span className="block text-xs text-neutral-500">{formatElapsed(block.duration_ms)}</span>
          )}
        </p>
      );
    case "thinking":
      return (
        <details className="rounded border border-neutral-300 px-3 py-1 dark:border-neutral-700">
          <summary className="cursor-pointer text-sm text-neutral-500">
            Thinking{formatElapsed(block.duration_ms) ? ` · ${formatElapsed(block.duration_ms)}` : ""}
          </summary>
          <p className="mt-2 whitespace-pre-wrap text-sm">{block.text}</p>
        </details>
      );
    case "tool_call": {
      const elapsed = formatElapsed(block.duration_ms);
      return (
        <details className="rounded border border-neutral-300 px-3 py-1 dark:border-neutral-700">
          <summary className="cursor-pointer text-sm font-mono">
            {block.tool}
            {block.tool_version ? ` (v${block.tool_version})` : ""} · {block.status}
            {elapsed ? ` · ${elapsed}` : ""}
          </summary>
          <pre className="mt-2 overflow-auto text-xs">{JSON.stringify(block.args, null, 2)}</pre>
          {block.result != null && <pre className="mt-2 overflow-auto text-xs">{block.result}</pre>}
        </details>
      );
    }
    case "tool_result":
      return (
        <p className={`text-sm ${block.is_error ? "text-red-600 dark:text-red-400" : ""}`}>
          <strong>tool result ({block.tool}):</strong> {block.content}
        </p>
      );
    case "compaction":
      return (
        <details className="rounded border border-neutral-300 px-3 py-1 dark:border-neutral-700">
          <summary className="cursor-pointer text-sm">
            Compaction — {block.compacted_turn_count} turns archived, {block.kept_turn_count} kept
          </summary>
          <p className="mt-2 whitespace-pre-wrap text-sm">{block.text}</p>
        </details>
      );
  }
}

/** Transcript pane: one section per message, blocks rendered
 * incrementally by the stream reducer. */
export default function ChatPane({ messages }: { messages: Message[] }) {
  if (messages.length === 0) {
    return (
      <div className="flex h-full items-center justify-center text-neutral-500">
        <p>Send a message to start a session.</p>
      </div>
    );
  }
  return (
    <div className="space-y-4 overflow-auto px-4 py-4" aria-label="Transcript">
      {messages.map((message) => (
        <section
          key={message.id}
          data-role={message.role}
          className={message.role === "user" ? "ml-auto max-w-[80%] rounded-lg bg-neutral-200 px-3 py-2 dark:bg-neutral-800" : ""}
        >
          <h3 className="mb-1 text-xs font-semibold uppercase text-neutral-500">
            {message.role}
            {message.steered && " · steered"}
          </h3>
          <div className="space-y-2">
            {message.blocks.map((block, index) => (
              <div key={index}>{renderBlock(block)}</div>
            ))}
          </div>
        </section>
      ))}
    </div>
  );
}
