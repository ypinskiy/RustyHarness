import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import ContextMeter from "./ContextMeter";

const breakdown = { system: 10_000, history: 32_000, skills: 2_000, attachments: 0 };

describe("ContextMeter", () => {
  it("shows current/total and percent, estimated label", () => {
    render(
      <ContextMeter used={42_000} total={128_000} estimated breakdown={breakdown} />,
    );
    expect(screen.getByRole("button")).toHaveTextContent("42k / 128k (33%) (est.)");
  });

  it("turns amber at 75% and red at 90%", () => {
    const { rerender } = render(
      <ContextMeter used={96_000} total={128_000} estimated={false} breakdown={breakdown} />,
    );
    expect(screen.getByRole("button")).toHaveClass("text-warning");
    rerender(<ContextMeter used={120_000} total={128_000} estimated={false} breakdown={breakdown} />);
    expect(screen.getByRole("button")).toHaveClass("text-danger");
  });

  it("shows unavailable breakdown values instead of misleading zeros", () => {
    render(
      <ContextMeter
        used={1_000}
        total={128_000}
        estimated
        breakdown={{ system: null, history: 1_000, skills: null, attachments: null }}
      />,
    );
    fireEvent.click(screen.getByRole("button"));
    expect(screen.getAllByText("—")).toHaveLength(3);
  });

  it("opens the breakdown popover on click", () => {
    render(<ContextMeter used={1_000} total={128_000} estimated breakdown={breakdown} />);
    fireEvent.click(screen.getByRole("button"));
    expect(screen.getByRole("dialog", { name: "Context breakdown" })).toBeInTheDocument();
    expect(screen.getByText("System prompt")).toBeInTheDocument();
  });
});
