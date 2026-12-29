import type { Message } from "./api";

export type StreamEvent =
  | { type: "text_delta"; text: string; started_at: string }
  | { type: "thinking_delta"; text: string; started_at: string }
  | {
      type: "tool_call_started";
      id: string;
      tool: string;
      args: unknown;
      tool_version: string | null;
      started_at: string;
    }
  | {
      type: "tool_call_finished";
      id: string;
      status: "pending" | "running" | "succeeded" | "failed" | "denied";
      result: string;
      is_error: boolean;
      duration_ms: number;
      finished_at: string;
    }
  | { type: "turn_done"; status: string; stats: unknown }
  | { type: "error"; message: string };

export interface StreamState {
  messages: Message[];
  running: boolean;
  lastError: string | null;
}

export function initialStreamState(messages: Message[] = []): StreamState {
  return { messages, running: false, lastError: null };
}

function ensureAssistant(messages: Message[]): Message {
  const last = messages[messages.length - 1];
  if (last && last.role === "assistant") {
    return last;
  }
  const created: Message = {
    id: `stream-${Date.now()}`,
    role: "assistant",
    created_at: new Date().toISOString(),
    steered: false,
    blocks: [],
  };
  messages.push(created);
  return created;
}

function appendDelta(
  messages: Message[],
  kind: "text" | "thinking",
  text: string,
  startedAt: string,
): void {
  const assistant = ensureAssistant(messages);
  const last = assistant.blocks[assistant.blocks.length - 1];
  if (last && last.type === kind) {
    last.text += text;
    return;
  }
  assistant.blocks.push(
    kind === "text"
      ? { type: "text", text, started_at: startedAt }
      : { type: "thinking", text, collapsed: false, started_at: startedAt },
  );
}

/** Reduce one stream event into transcript state (pure). */
export function reduceStream(state: StreamState, event: StreamEvent): StreamState {
  const messages = state.messages.map((m) => ({ ...m, blocks: [...m.blocks] }));
  switch (event.type) {
    case "text_delta":
      appendDelta(messages, "text", event.text, event.started_at);
      return { ...state, messages, running: true };
    case "thinking_delta":
      appendDelta(messages, "thinking", event.text, event.started_at);
      return { ...state, messages, running: true };
    case "tool_call_started": {
      const assistant = ensureAssistant(messages);
      assistant.blocks.push({
        type: "tool_call",
        id: event.id,
        tool: event.tool,
        tool_version: event.tool_version,
        args: event.args,
        status: "running",
        redacted: false,
        collapsed: false,
        started_at: event.started_at,
      });
      return { ...state, messages, running: true };
    }
    case "tool_call_finished": {
      for (const message of messages) {
        for (const block of message.blocks) {
          if (block.type === "tool_call" && block.id === event.id) {
            block.status = event.status;
            block.result = event.result;
            block.finished_at = event.finished_at;
            block.duration_ms = event.duration_ms;
          }
        }
      }
      return { ...state, messages, running: true };
    }
    case "turn_done":
      return { ...state, messages, running: false };
    case "error":
      return { ...state, messages, running: false, lastError: event.message };
  }
}

/** Finalize an in-progress assistant message (used on reload). */
export function isAssistantMessage(message: Message): boolean {
  return message.role === "assistant";
}
