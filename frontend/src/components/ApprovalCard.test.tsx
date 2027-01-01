import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import ApprovalCard from "./ApprovalCard";

describe("ApprovalCard", () => {
  afterEach(() => vi.useRealTimers());

  it("shows a proposed unified diff when one is available", () => {
    render(
      <ApprovalCard
        prompt={{
          id: "approval-1",
          tool: "write",
          args: { path: "a.txt", content: "new" },
          side_effects: "Mutating",
          diff: "--- a/a.txt\n+++ b/a.txt\n-old\n+new",
        }}
        onAnswer={vi.fn()}
      />,
    );
    fireEvent.click(screen.getByLabelText("Toggle approval details"));
    expect(screen.getByText("Proposed diff")).toBeInTheDocument();
    expect(screen.getByText(/\+new/)).toBeInTheDocument();
  });

  it("resets the waiting timer for each prompt", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-01-01T00:00:00Z"));
    const prompt = (id: string) => ({
      id,
      tool: "shell",
      args: { command: "echo hello" },
      side_effects: "Mutating",
    });
    const { rerender } = render(
      <ApprovalCard prompt={prompt("approval-1")} onAnswer={vi.fn()} />,
    );
    act(() => vi.advanceTimersByTime(5000));
    rerender(<ApprovalCard prompt={prompt("approval-2")} onAnswer={vi.fn()} />);
    expect(screen.getByText("Waiting 0.0s")).toBeInTheDocument();
  });
});
