import { render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import App from "./App";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  Channel: class {
    onmessage: ((event: unknown) => void) | null = null;
  },
}));

describe("App", () => {
  it("shows the browser fallback when Tauri internals are absent", async () => {
    render(<App />);
    expect(await screen.findByText(/Running in a browser/)).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "RustyHarness" })).toBeInTheDocument();
  });
});
