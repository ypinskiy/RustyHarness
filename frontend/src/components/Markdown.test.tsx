import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import Markdown from "./Markdown";

describe("Markdown", () => {
  it("renders headings, lists, tables, and task lists", () => {
    render(<Markdown text={"# Title\n\n- [x] done\n- [ ] open\n\n| a | b |\n|---|---|\n| 1 | 2 |"} />);
    expect(screen.getByRole("heading", { name: "Title" })).toBeInTheDocument();
    expect(document.querySelector("table")).not.toBeNull();
    expect(document.querySelectorAll("input[type='checkbox']").length).toBe(2);
  });

  it("blocks script injection", () => {
    const { container } = render(
      <Markdown text={'<script>alert(1)</script>\n\n<img src=x onerror="alert(2)">'} />,
    );
    expect(container.querySelector("script")).toBeNull();
    expect(container.innerHTML).not.toContain("onerror");
  });

  it("adds a copy button to code blocks", () => {
    render(<Markdown text={"```rust\nfn main() {}\n```"} />);
    expect(screen.getByRole("button", { name: "Copy" })).toBeInTheDocument();
  });
});
