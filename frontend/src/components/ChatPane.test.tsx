import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { Message, TurnRecord } from "../lib/api";
import ChatPane from "./ChatPane";

function fixture(): Message[] {
  return [
    {
      id: "m1",
      role: "user",
      created_at: "2026-12-28T10:00:00Z",
      steered: false,
      blocks: [{ type: "text", text: "Read the file" }],
    },
    {
      id: "m2",
      role: "assistant",
      created_at: "2026-12-28T10:00:01Z",
      steered: false,
      blocks: [
        {
          type: "thinking",
          text: "Let me think",
          collapsed: true,
          started_at: "2026-12-28T10:00:01Z",
          finished_at: "2026-12-28T10:00:02Z",
          duration_ms: 1000,
        },
        {
          type: "tool_call",
          id: "c1",
          tool: "read",
          tool_version: "1.0.0",
          args: { path: "src/main.rs" },
          status: "succeeded",
          redacted: false,
          result: "fn main() {}",
          collapsed: false,
          started_at: "2026-12-28T10:00:02Z",
          finished_at: "2026-12-28T10:00:02Z",
          duration_ms: 42,
        },
        { type: "text", text: "**Done.**" },
      ],
    },
  ];
}

const turn: TurnRecord = {
  turn: 1,
  model: "qwen",
  prompt_tokens: 18_200,
  completion_tokens: 1_400,
  total_tokens: 19_600,
  estimated: false,
  active_ms: 42_000,
  idle_ms: 0,
  tool_calls: 1,
  mutations: 0,
  verified: true,
  started_at: "2026-12-28T10:00:00Z",
};

describe("ChatPane", () => {
  it("renders markdown, a collapsed tool card with provenance, and a turn footer", () => {
    render(<ChatPane messages={fixture()} turns={[turn]} provenance={{ read: true }} />);
    expect(screen.getByText("Done.")).toBeInTheDocument();
    expect(screen.getByText(/read src\/main\.rs/)).toBeInTheDocument();
    expect(screen.getByText("built-in")).toBeInTheDocument();
    expect(screen.getByText(/↑ 18\.2k · ↓ 1\.4k/)).toBeInTheDocument();
    expect(screen.getByText(/Took 42\.0s/)).toBeInTheDocument();
  });

  it("expands a tool card to show args and result", () => {
    render(<ChatPane messages={fixture()} provenance={{ read: false }} />);
    const summary = screen.getByText(/read src\/main\.rs/);
    fireEvent.click(summary);
    expect(screen.getByText("custom")).toBeInTheDocument();
    expect(screen.getByText(/"path": "src\/main\.rs"/)).toBeInTheDocument();
    expect(screen.getByText("fn main() {}")).toBeInTheDocument();
  });

  it("hides internal verification messages and disabled-gate badges", () => {
    const messages = fixture();
    messages.splice(1, 0, {
      id: "internal-verification",
      role: "user",
      created_at: "2026-12-28T10:00:01Z",
      steered: false,
      internal: true,
      blocks: [{ type: "text", text: "internal verification instruction" }],
    });
    render(
      <ChatPane
        messages={messages}
        turns={[{ ...turn, mutations: 1, verified: false, verification_enabled: false }]}
      />,
    );
    expect(screen.queryByText("internal verification instruction")).not.toBeInTheDocument();
    expect(screen.queryByText("Tests not confirmed")).not.toBeInTheDocument();
    expect(screen.getByText(/↑ 18\.2k · ↓ 1\.4k/)).toBeInTheDocument();
  });

  it("shows a red border and redaction badge for flagged results", () => {
    const messages = fixture();
    const call = messages[1].blocks[1];
    if (call.type === "tool_call") call.redacted = true;
    render(<ChatPane messages={messages} />);
    expect(screen.getByText("Possible secret detected — redacted")).toBeInTheDocument();
  });
});
