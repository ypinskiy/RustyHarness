import type { Message } from "./api";

export type StreamEvent =
  | { type: "user_message"; message: Message }
  | {
      type: "text_delta";
      message_id?: string;
      text: string;
      started_at: string;
    }
  | {
      type: "thinking_delta";
      message_id?: string;
      text: string;
      started_at: string;
    }
  | {
      type: "tool_call_started";
      message_id?: string;
      id: string;
      tool: string;
      args: unknown;
      tool_version: string | null;
      started_at: string;
    }
  | {
      type: "tool_call_finished";
      message_id?: string;
      id: string;
      status: "pending" | "running" | "succeeded" | "failed" | "denied";
      result: string;
      is_error: boolean;
      redacted?: boolean;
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

function ensureAssistant(messages: Message[], messageId?: string): Message {
  if (messageId) {
    const existing = messages.find(
      (message) => message.id === messageId && message.role === "assistant",
    );
    if (existing) return existing;
  } else {
    const last = messages[messages.length - 1];
    if (last?.role === "assistant") return last;
  }
  const created: Message = {
    id: messageId ?? `stream-${Date.now()}-${messages.length}`,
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
  messageId?: string,
): void {
  const assistant = ensureAssistant(messages, messageId);
  const lastIndex = assistant.blocks.length - 1;
  const last = assistant.blocks[lastIndex];
  if (last && last.type === kind) {
    assistant.blocks[lastIndex] = { ...last, text: last.text + text };
    return;
  }
  assistant.blocks.push(
    kind === "text"
      ? { type: "text", text, started_at: startedAt }
      : { type: "thinking", text, collapsed: false, started_at: startedAt },
  );
}

/** Reduce one stream event into transcript state without mutating the
 * previous state or its nested block objects. */
export function reduceStream(state: StreamState, event: StreamEvent): StreamState {
  const messages = state.messages.map((message) => ({
    ...message,
    blocks: message.blocks.map((block) => ({ ...block })),
  }));
  switch (event.type) {
    case "user_message":
      if (!messages.some((message) => message.id === event.message.id)) {
        messages.push(event.message);
      }
      return { ...state, messages, running: true };
    case "text_delta":
      appendDelta(messages, "text", event.text, event.started_at, event.message_id);
      return { ...state, messages, running: true };
    case "thinking_delta":
      appendDelta(messages, "thinking", event.text, event.started_at, event.message_id);
      return { ...state, messages, running: true };
    case "tool_call_started": {
      const assistant = ensureAssistant(messages, event.message_id);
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
      const targets = event.message_id
        ? messages.filter((message) => message.id === event.message_id)
        : messages;
      for (const message of targets) {
        for (const block of message.blocks) {
          if (block.type === "tool_call" && block.id === event.id) {
            block.status = event.status;
            block.result = event.result;
            block.redacted = event.redacted ?? block.redacted;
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
