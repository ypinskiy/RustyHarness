import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SessionView, Workspace } from "../lib/api";
import AskUserPanel from "./AskUserPanel";
import Composer from "./Composer";
import DiffView from "./DiffView";
import FileTree from "./FileTree";
import GitSection from "./GitSection";
import Markdown from "./Markdown";
import Sidebar from "./Sidebar";

const workspace: Workspace = { id: "w1", path: "/a", name: "alpha", last_opened_at: "" };
const session: SessionView = { id: "s1", workspace_id: "w1", title: "First", updated_at: "", turn_count: 1 };

function sidebarProps(onDeleteSession = vi.fn()) {
  return {
    workspaces: [workspace],
    selectedWorkspaceId: "w1",
    sessions: [session],
    selectedSessionId: "s1",
    onSelectWorkspace: vi.fn(),
    onAddWorkspace: vi.fn(),
    onNewSession: vi.fn(),
    onSelectSession: vi.fn(),
    onDeleteSession,
    onRenameWorkspace: vi.fn(),
    onRenameSession: vi.fn(),
    onSearchSessions: vi.fn(),
    onImportSession: vi.fn(),
    searchQuery: "",
  };
}

beforeEach(() => {
  const values = new Map<string, string>();
  Object.defineProperty(globalThis, "localStorage", {
    configurable: true,
    value: {
      getItem: (key: string) => values.get(key) ?? null,
      setItem: (key: string, value: string) => { values.set(key, value); },
      removeItem: (key: string) => { values.delete(key); },
      clear: () => { values.clear(); },
    },
  });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
  Reflect.deleteProperty(navigator, "clipboard");
  Reflect.deleteProperty(globalThis, "localStorage");
});

describe("UI regression coverage", () => {
  it("labels freeform answers and disables them while pending", () => {
    render(<AskUserPanel prompt={{ id: "q1", question: "Continue?", kind: "freeform", options: [] }} onAnswer={vi.fn()} pending />);
    expect(screen.getByLabelText("Your answer")).toBeDisabled();
    expect(screen.getByRole("button", { name: "Answer" })).toBeDisabled();
  });

  it("requires confirmation before deleting a session", () => {
    const onDeleteSession = vi.fn();
    const confirm = vi.spyOn(window, "confirm").mockReturnValue(false);
    render(<Sidebar {...sidebarProps(onDeleteSession)} />);
    fireEvent.click(screen.getByRole("button", { name: "Delete session First" }));
    expect(onDeleteSession).not.toHaveBeenCalled();
    confirm.mockReturnValue(true);
    fireEvent.click(screen.getByRole("button", { name: "Delete session First" }));
    expect(onDeleteSession).toHaveBeenCalledWith("s1");
  });

  it("closes a diff through its explicit action", () => {
    const onClose = vi.fn();
    render(<DiffView path="a.rs" diff="+new" staged={false} onToggleStaged={vi.fn()} onClose={onClose} />);
    fireEvent.click(screen.getByRole("button", { name: "Close diff" }));
    expect(onClose).toHaveBeenCalled();
  });

  it("distinguishes Git loading and errors from an empty repository", () => {
    const { rerender } = render(<GitSection status={null} loading selectedPath={null} onSelectFile={vi.fn()} onRefresh={vi.fn()} />);
    expect(screen.getByText("Loading Git status…")).toBeInTheDocument();
    rerender(<GitSection status={null} error="permission denied" selectedPath={null} onSelectFile={vi.fn()} onRefresh={vi.fn()} />);
    expect(screen.getByRole("alert")).toHaveTextContent("Git status unavailable: permission denied");
  });

  it("does not open the file picker for an email address and debounces valid @ queries", () => {
    vi.useFakeTimers();
    const onPickFiles = vi.fn().mockResolvedValue([]);
    render(<Composer running={false} onSend={vi.fn()} onStop={vi.fn()} onEnqueue={vi.fn()} onSteer={vi.fn()} onDequeue={vi.fn()} onPickFiles={onPickFiles} onAttachFile={vi.fn()} />);
    const input = screen.getByLabelText("Message");
    fireEvent.change(input, { target: { value: "email@example.com" } });
    act(() => vi.advanceTimersByTime(200));
    expect(onPickFiles).not.toHaveBeenCalled();
    fireEvent.change(input, { target: { value: "@src" } });
    expect(onPickFiles).not.toHaveBeenCalled();
    act(() => vi.advanceTimersByTime(150));
    expect(onPickFiles).toHaveBeenCalledWith("src");
  });

  it("disables Send without a valid target", () => {
    render(<Composer running={false} sendDisabled onSend={vi.fn()} onStop={vi.fn()} onEnqueue={vi.fn()} onSteer={vi.fn()} onDequeue={vi.fn()} onPickFiles={vi.fn()} onAttachFile={vi.fn()} />);
    expect(screen.getByRole("button", { name: "Send" })).toBeDisabled();
  });

  it("shows a failure instead of false clipboard success", async () => {
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: { writeText: vi.fn().mockRejectedValue(new Error("denied")) },
    });
    render(<Markdown text={"```rust\nfn main() {}\n```"} />);
    const button = await screen.findByRole("button", { name: "Copy" });
    fireEvent.click(button);
    await waitFor(() => expect(button).toHaveTextContent("Copy failed"));
  });

  it("restores expanded directories and exposes status text", async () => {
    localStorage.setItem("rustyharness.file-tree.expanded.w1", JSON.stringify(["src"]));
    const load = vi.fn((path: string) => Promise.resolve(
      path === ""
        ? [{ name: "src", path: "src", is_dir: true }]
        : [{ name: "main.rs", path: "src/main.rs", is_dir: false }],
    ));
    render(<FileTree workspaceId="w1" load={load} edited={new Set(["src/main.rs"])} />);
    expect(await screen.findByText("main.rs")).toBeInTheDocument();
    expect(screen.getByText("Edited by agent this session")).toBeInTheDocument();
  });
});
