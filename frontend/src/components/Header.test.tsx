import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import Header from "./Header";

describe("Header", () => {
  it("lists model options by id and shows a placeholder when none is selected", () => {
    render(
      <Header
        providers={[{ id: "lmstudio", name: "LM Studio" }]}
        providerId="lmstudio"
        onProviderChange={vi.fn()}
        models={[{ id: "qwen" }, { id: "llama-3.1" }]}
        model=""
        onModelChange={vi.fn()}
        thinking="medium"
        onThinkingChange={vi.fn()}
        context={null}
      />,
    );
    expect(screen.getByRole("option", { name: "qwen" })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: "llama-3.1" })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: "(select a model)" })).toBeInTheDocument();
    expect(screen.getByLabelText("Model")).toHaveValue("");
  });
});
