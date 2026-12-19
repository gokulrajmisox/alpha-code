/**
 * Plain-English labels for internal execution events and tool calls.
 * Never fabricates progress percentages or hides underlying error messages.
 */
const EVENT_LABELS: Record<string, string> = {
  "execution.created": "Request created",
  "execution.queued": "Waiting to start",
  "execution.initializing": "Preparing workspace and model",
  "execution.started": "Started working on your request",
  "execution.running": "Working on your request",
  "execution.thinking": "Planning next step",
  "execution.tool.requested": "Requested a tool action",
  "execution.tool.started": "Running a tool",
  "execution.tool.completed": "Finished tool action",
  "execution.tool.failed": "Tool action failed",
  "execution.text.delta": "Writing response",
  "execution.finalizing": "Wrapping up answer",
  "execution.completed": "Finished",
  "execution.failed": "Stopped due to an error",
  "execution.cancelled": "Cancelled by you",
  "execution.timed_out": "Stopped because time limit was reached",
  "execution.budget_exceeded": "Stopped because token or step limit was reached",
  "execution.agent.started": "Helper agent started",
  "execution.agent.completed": "Helper agent finished",
  "execution.agent.failed": "Helper agent stopped with an error",
};

const TOOL_LABELS: Record<string, string> = {
  read_file: "Read file",
  write_file: "Updated file",
  edit_file: "Edited file",
  list_dir: "Listed folder contents",
  list_files: "Browsed files",
  search_files: "Searched code",
  run_command: "Ran command",
  git_status: "Checked Git status",
  git_diff: "Reviewed code changes",
  run_tests: "Ran checks",
};

export function humanizeEventType(eventType: string): string {
  return EVENT_LABELS[eventType] ?? eventType.replaceAll(".", " ").replaceAll("_", " ");
}

export function humanizeToolName(toolName: string): string {
  return TOOL_LABELS[toolName] ?? toolName.replaceAll("_", " ");
}
