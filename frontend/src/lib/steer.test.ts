import { describe, expect, it } from "vitest";
import { initialSteerState, reduceSteer } from "./steer";

describe("reduceSteer", () => {
  it("sends immediately when not running", () => {
    const result = reduceSteer(initialSteerState(), {
      type: "submit",
      text: "hi",
      running: false,
    });
    expect(result.sendNow).toBe(true);
    expect(result.state.queued).toHaveLength(0);
  });

  it("queues in queue mode while running and supports cancel", () => {
    let state = initialSteerState("queue");
    const first = reduceSteer(state, { type: "submit", text: "later", running: true });
    expect(first.sendNow).toBe(false);
    expect(first.queuedText).toBe("later");
    state = first.state;
    expect(state.queued).toHaveLength(1);
    state = reduceSteer(state, { type: "cancelQueued", id: state.queued[0].id }).state;
    expect(state.queued).toHaveLength(0);
  });

  it("steer mode sends immediately even while running", () => {
    const result = reduceSteer(initialSteerState("steer"), {
      type: "submit",
      text: "now",
      running: true,
    });
    expect(result.sendNow).toBe(true);
    expect(result.state.queued).toHaveLength(0);
  });

  it("mode switch persists in state", () => {
    const state = reduceSteer(initialSteerState(), { type: "setMode", mode: "steer" }).state;
    expect(state.mode).toBe("steer");
  });
});
