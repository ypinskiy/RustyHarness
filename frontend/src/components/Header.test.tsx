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

  it("disables undo while a run is active", () => {
    render(
      <Header
        providers={[]}
        providerId=""
        onProviderChange={vi.fn()}
        models={[]}
        model=""
        onModelChange={vi.fn()}
        thinking="medium"
        onThinkingChange={vi.fn()}
        context={null}
        onUndo={vi.fn()}
        undoDisabled
      />,
    );
    expect(screen.getByRole("button", { name: "Undo last turn" })).toBeDisabled();
  });

  it("shows capabilities for the selected model", () => {
    render(
      <Header
        providers={[{ id: "openai", name: "OpenAI" }]}
        providerId="openai"
        onProviderChange={vi.fn()}
        models={[{
          id: "gpt-4o",
          context_window: 128000,
          capabilities: { supports_tools: true, supports_reasoning: true, supports_vision: true },
        }]}
        model="gpt-4o"
        onModelChange={vi.fn()}
        thinking="medium"
        onThinkingChange={vi.fn()}
        context={null}
      />,
    );
    expect(screen.getByLabelText("Model capabilities")).toHaveTextContent("128000 ctx");
    expect(screen.getByLabelText("Model capabilities")).toHaveTextContent("tools");
    expect(screen.getByLabelText("Model capabilities")).toHaveTextContent("reasoning");
    expect(screen.getByLabelText("Model capabilities")).toHaveTextContent("vision");
  });
});
