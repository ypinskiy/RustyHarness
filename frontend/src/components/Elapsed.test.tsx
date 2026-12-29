import { act, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import Elapsed from "./Elapsed";

describe("Elapsed", () => {
  afterEach(() => vi.useRealTimers());

  it("freezes at the persisted duration once finished", () => {
    render(<Elapsed startedAt="2026-12-28T10:00:00Z" durationMs={12_400} />);
    expect(screen.getByText("Took 12.4s")).toBeInTheDocument();
  });

  it("ticks from started_at while running and stops when duration arrives", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-12-28T10:00:05Z"));
    const { rerender } = render(
      <Elapsed startedAt="2026-12-28T10:00:00Z" liveLabel="Thinking…" />,
    );
    expect(screen.getByText("Thinking… 5.0s")).toBeInTheDocument();
    act(() => vi.advanceTimersByTime(1000));
    expect(screen.getByText("Thinking… 6.0s")).toBeInTheDocument();
    rerender(<Elapsed startedAt="2026-12-28T10:00:00Z" durationMs={7000} />);
    act(() => vi.advanceTimersByTime(10_000));
    expect(screen.getByText("Took 7.0s")).toBeInTheDocument();
  });
});
