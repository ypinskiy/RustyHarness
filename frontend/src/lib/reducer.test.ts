import { describe, expect, it } from "vitest";
import { initialStreamState, reduceStream } from "./reducer";

const START = "2026-12-28T10:00:00Z";

describe("reduceStream", () => {
  it("accumulates text and thinking deltas into blocks", () => {
    let state = initialStreamState();
    state = reduceStream(state, { type: "thinking_delta", text: "hmm", started_at: START });
    state = reduceStream(state, { type: "thinking_delta", text: " more", started_at: START });
    state = reduceStream(state, { type: "text_delta", text: "Hello ", started_at: START });
    state = reduceStream(state, { type: "text_delta", text: "world", started_at: START });
    expect(state.running).toBe(true);
    const blocks = state.messages[0].blocks;
    expect(blocks).toHaveLength(2);
    expect(blocks[0]).toMatchObject({ type: "thinking", text: "hmm more" });
    expect(blocks[1]).toMatchObject({ type: "text", text: "Hello world", started_at: START });
  });

  it("opens and finishes a tool call with duration", () => {
    let state = initialStreamState();
    state = reduceStream(state, {
      type: "tool_call_started",
      id: "c1",
      tool: "read",
      args: { path: "a.txt" },
      tool_version: "1.0.0",
      started_at: START,
    });
    state = reduceStream(state, {
      type: "tool_call_finished",
      id: "c1",
      status: "succeeded",
      result: "contents",
      is_error: false,
      duration_ms: 42,
      finished_at: "2026-12-28T10:00:01Z",
    });
    const block = state.messages[0].blocks[0];
    expect(block).toMatchObject({
      type: "tool_call",
      status: "succeeded",
      result: "contents",
      duration_ms: 42,
      tool_version: "1.0.0",
    });
  });

  it("turn_done stops running; errors record lastError", () => {
    let state = reduceStream(initialStreamState(), {
      type: "text_delta",
      text: "x",
      started_at: START,
    });
    state = reduceStream(state, { type: "turn_done", status: "Completed", stats: null });
    expect(state.running).toBe(false);
    state = reduceStream(state, { type: "error", message: "boom" });
    expect(state.lastError).toBe("boom");
  });
});
