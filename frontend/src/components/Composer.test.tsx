import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import Composer from "./Composer";

function setup(running = false) {
  const props = {
    running,
    onSend: vi.fn(),
    onStop: vi.fn(),
    onEnqueue: vi.fn(),
    onSteer: vi.fn(),
    onDequeue: vi.fn(),
    onPickFiles: vi.fn().mockResolvedValue(["src/main.rs"]),
    onAttachFile: vi.fn(),
    onContextChange: vi.fn(),
  };
  render(<Composer {...props} />);
  return props;
}

describe("Composer", () => {
  it("sends on Enter, newline on Shift+Enter", () => {
    const props = setup();
    const textarea = screen.getByLabelText("Message");
    fireEvent.change(textarea, { target: { value: "hello" } });
    fireEvent.keyDown(textarea, { key: "Enter", shiftKey: true });
    expect(props.onSend).not.toHaveBeenCalled();
    fireEvent.keyDown(textarea, { key: "Enter" });
    expect(props.onSend).toHaveBeenCalledWith("hello", []);
  });

  it("reports the current draft for context usage", () => {
    const props = setup();
    fireEvent.change(screen.getByLabelText("Message"), { target: { value: "draft" } });
    expect(props.onContextChange).toHaveBeenLastCalledWith("draft", []);
  });

  it("shows Stop while running and queues in queue mode", () => {
    const props = setup(true);
    expect(screen.getByRole("button", { name: "Stop" })).toBeInTheDocument();
    const textarea = screen.getByLabelText("Message");
    fireEvent.change(textarea, { target: { value: "later" } });
    fireEvent.keyDown(textarea, { key: "Enter" });
    expect(props.onEnqueue).toHaveBeenCalledWith("later", []);
    expect(screen.getByLabelText("Queued messages")).toHaveTextContent("queued: later");
  });

  it("steer mode sends immediately while running", () => {
    const props = setup(true);
    fireEvent.click(screen.getByRole("button", { name: "Steer" }));
    const textarea = screen.getByLabelText("Message");
    fireEvent.change(textarea, { target: { value: "steer now" } });
    fireEvent.keyDown(textarea, { key: "Enter" });
    expect(props.onSteer).toHaveBeenCalledWith("steer now", []);
  });

  it("applies a steer default loaded after mount", () => {
    const props = {
      running: true,
      onSend: vi.fn(),
      onStop: vi.fn(),
      onEnqueue: vi.fn(),
      onSteer: vi.fn(),
      onDequeue: vi.fn(),
      onPickFiles: vi.fn().mockResolvedValue([]),
      onAttachFile: vi.fn(),
    };
    const { rerender } = render(<Composer {...props} />);
    rerender(<Composer {...props} defaultSteerMode="steer" />);
    fireEvent.change(screen.getByLabelText("Message"), { target: { value: "redirect" } });
    fireEvent.keyDown(screen.getByLabelText("Message"), { key: "Enter" });
    expect(props.onSteer).toHaveBeenCalledWith("redirect", []);
  });
});
