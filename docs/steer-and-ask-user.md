# Steer & ask-user

## Ask-user

The agent can call the built-in `ask_user` tool with a freeform
prompt or multiple-choice options. The run **pauses** and a panel
appears; your answer comes back as the tool result. Idle time
while waiting is excluded from the turn's active elapsed time.

## Steer mid-run

The composer toggle (default **Queue**, persisted in Settings →
General) controls messages sent while a run is active:

- **Queue** — messages become cancellable chips above the composer
  and are sent in order after the current turn finishes.
- **Steer** — the message is injected at the next safe point in the
  loop (between tool batches or before the next model request,
  never mid-stream) and appears in the transcript marked
  "steered", redirecting the agent without losing work.

Stop the current run with the Stop button; queued messages remain.
