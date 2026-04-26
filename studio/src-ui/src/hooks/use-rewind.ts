/**
 * useRewind -- Rewind action hook for the Helios agent surface.
 *
 * Provides:
 * - `rewindTo(checkpointId, mode)`: Calls IPC, prunes agent-store checkpoints,
 *   and (for conversation/both modes) truncates message-store to checkpoint snapshot.
 * - `getLatestCheckpoint()`: Returns the most recent checkpoint or null.
 *
 * Threat model (T-10-22): Validates checkpointId exists in agent-store before
 * calling IPC to prevent stale/invalid rewind attempts.
 *
 * @module
 */
import { useAgentStore } from "../stores/agent-store";
import { useMessageStore } from "../stores/message-store";

/** Rewind mode controlling what is restored. */
export type RewindMode = "conversation" | "artifacts" | "both" | "summarize";

/**
 * Mount rewind action logic. Call once per RewindMenu instance.
 */
export function useRewind() {
  /**
   * Rewind to the specified checkpoint in the given mode.
   *
   * T-10-22 mitigation: validates checkpointId against agent-store before
   * calling IPC. If checkpoint is not found, returns early without side effects.
   *
   * @param checkpointId  UUID of the checkpoint to rewind to.
   * @param mode  What to restore: conversation, artifacts, both, or summarize.
   */
  const rewindTo = async (checkpointId: string, mode: RewindMode): Promise<void> => {
    // T-10-22: validate checkpointId exists before calling IPC
    const checkpoint = useAgentStore.getState().checkpoints.find(
      (c) => c.id === checkpointId,
    );
    if (!checkpoint) {
      return;
    }

    const { commands } = await import("../ipc/bindings");
    await commands.rewindToCheckpoint(checkpointId, mode);

    // Prune agent-store checkpoints to this point (removes later checkpoints)
    useAgentStore.getState().rewindTo(checkpointId);

    // For conversation and both modes, truncate message-store to checkpoint
    if (mode === "conversation" || mode === "both") {
      useMessageStore.getState().truncateAfter(checkpoint.messageIds);
    }
  };

  /**
   * Get the most recent checkpoint, or null if no checkpoints exist.
   */
  const getLatestCheckpoint = () => {
    const checkpoints = useAgentStore.getState().checkpoints;
    return checkpoints.length > 0 ? checkpoints[checkpoints.length - 1]! : null;
  };

  return { rewindTo, getLatestCheckpoint };
}
