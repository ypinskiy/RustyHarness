import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import ApprovalCard from "./ApprovalCard";

describe("ApprovalCard", () => {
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
});
