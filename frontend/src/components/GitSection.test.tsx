import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { RepoStatus } from "../lib/api";
import DiffView from "./DiffView";
import GitSection from "./GitSection";

const status: RepoStatus = {
  branch: "main",
  ahead: 2,
  behind: 1,
  staged: [{ path: "a.rs", staged: true }],
  unstaged: [{ path: "b.rs", staged: false }],
  untracked: [{ path: "new.txt", staged: false }],
  changed_count: 3,
};

describe("GitSection", () => {
  it("shows branch, ahead/behind, and grouped files", () => {
    render(
      <GitSection status={status} selectedPath={null} onSelectFile={vi.fn()} onRefresh={vi.fn()} />,
    );
    expect(screen.getByText(/main/)).toHaveTextContent("main ↑2 ↓1");
    expect(screen.getByText("Staged")).toBeInTheDocument();
    expect(screen.getByText("Untracked")).toBeInTheDocument();
    expect(screen.getByText("new.txt")).toBeInTheDocument();
  });

  it("shows empty state for non-repo workspaces", () => {
    render(<GitSection status={null} selectedPath={null} onSelectFile={vi.fn()} onRefresh={vi.fn()} />);
    expect(screen.getByText("Not a git repository")).toBeInTheDocument();
  });

  it("selects a file", () => {
    const onSelectFile = vi.fn();
    render(<GitSection status={status} selectedPath={null} onSelectFile={onSelectFile} onRefresh={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: "a.rs" }));
    expect(onSelectFile).toHaveBeenCalledWith("a.rs", true);
    fireEvent.click(screen.getByRole("button", { name: "b.rs" }));
    expect(onSelectFile).toHaveBeenCalledWith("b.rs", false);
  });
});

describe("DiffView", () => {
  it("highlights additions and deletions", () => {
    const { container } = render(
      <DiffView path="a.rs" diff={"@@ -1 +1 @@\n-old\n+new\n context"} staged={false} onToggleStaged={vi.fn()} />,
    );
    expect(container.querySelector(".bg-danger-bg")).toHaveTextContent("-old");
    expect(container.querySelector(".bg-success-bg")).toHaveTextContent("+new");
  });

  it("toggles staged mode", () => {
    const onToggleStaged = vi.fn();
    render(<DiffView path="a.rs" diff="@@ -1 +1 @@" staged={false} onToggleStaged={onToggleStaged} />);
    fireEvent.click(screen.getByRole("button", { name: "Staged" }));
    expect(onToggleStaged).toHaveBeenCalledWith(true);
  });
});
