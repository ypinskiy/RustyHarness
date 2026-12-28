import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import Sidebar from "./Sidebar";

describe("Sidebar", () => {
  it("selects workspaces and sessions, marks the active one", () => {
    const onSelectWorkspace = vi.fn();
    const onSelectSession = vi.fn();
    render(
      <Sidebar
        workspaces={[
          { id: "w1", path: "/a", name: "alpha", last_opened_at: "" },
          { id: "w2", path: "/b", name: "beta", last_opened_at: "" },
        ]}
        selectedWorkspaceId="w1"
        sessions={[{ id: "s1", workspace_id: "w1", title: "First", updated_at: "", turn_count: 1 }]}
        selectedSessionId="s1"
        onSelectWorkspace={onSelectWorkspace}
        onAddWorkspace={vi.fn()}
        onNewSession={vi.fn()}
        onSelectSession={onSelectSession}
        onDeleteSession={vi.fn()}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "beta" }));
    expect(onSelectWorkspace).toHaveBeenCalledWith("w2");
    fireEvent.click(screen.getByRole("button", { name: "First" }));
    expect(onSelectSession).toHaveBeenCalledWith("s1");
    expect(screen.getByRole("button", { name: "alpha" })).toHaveAttribute("aria-current", "true");
  });
});
