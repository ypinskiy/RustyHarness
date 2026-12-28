/** Queue vs Steer behaviour for messages sent while a run is
 * active (PLAN §3.33). Pure state machine; the App performs
 * the corresponding backend invokes. */

export type SteerMode = "queue" | "steer";

export interface QueuedMessage {
  id: number;
  text: string;
}

export interface SteerState {
  mode: SteerMode;
  queued: QueuedMessage[];
  nextId: number;
}

export function initialSteerState(mode: SteerMode = "queue"): SteerState {
  return { mode, queued: [], nextId: 1 };
}

export type SteerAction =
  | { type: "submit"; text: string; running: boolean }
  | { type: "cancelQueued"; id: number }
  | { type: "setMode"; mode: SteerMode }
  | { type: "clearQueued" };

export interface SteerResult {
  state: SteerState;
  /** Send immediately (not running, or steer mode). */
  sendNow: boolean;
  /** Enqueue locally (queue mode while running). */
  queuedText?: string;
}

/** Apply an action; returns the next state and what to do. */
export function reduceSteer(state: SteerState, action: SteerAction): SteerResult {
  switch (action.type) {
    case "setMode":
      return { state: { ...state, mode: action.mode }, sendNow: false };
    case "cancelQueued":
      return {
        state: { ...state, queued: state.queued.filter((q) => q.id !== action.id) },
        sendNow: false,
      };
    case "clearQueued":
      return { state: { ...state, queued: [] }, sendNow: false };
    case "submit":
      if (!action.running) {
        return { state, sendNow: true };
      }
      if (state.mode === "steer") {
        return { state, sendNow: true };
      }
      return {
        state: {
          ...state,
          queued: [...state.queued, { id: state.nextId, text: action.text }],
          nextId: state.nextId + 1,
        },
        sendNow: false,
        queuedText: action.text,
      };
  }
}
