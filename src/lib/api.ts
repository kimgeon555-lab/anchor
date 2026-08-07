import { invoke } from "@tauri-apps/api/core";
import type {
  AppConfig,
  Attempt,
  AttemptDetail,
  Edit,
  EditDetail,
  FileEntry,
  ProjectInfo,
  SyncStatus,

  Task,
  TestRun,
} from "./types";

/* ------------------------------------------------------------- project -- */

export const getConfig = () => invoke<AppConfig>("get_config");

export const setProjectPath = (path: string) =>
  invoke<ProjectInfo>("set_project_path", { path });

export const getProjectInfo = () => invoke<ProjectInfo | null>("get_project_info");

export const getSyncStatus = () => invoke<SyncStatus>("get_sync_status");

export const updateConfig = (patch: Partial<AppConfig>) =>
  invoke<AppConfig>("update_config", { patch });

/* ------------------------------------------------------------- queries -- */

export const getFiles = () => invoke<FileEntry[]>("get_files");

export const getEditsForFile = (path: string) =>
  invoke<Edit[]>("get_edits_for_file", { path });

export const getEditDetail = (editId: number) =>
  invoke<EditDetail>("get_edit_detail", { editId });

export const getTasks = () => invoke<Task[]>("get_tasks");

export const getAttemptsForTask = (taskId: number) =>
  invoke<Attempt[]>("get_attempts_for_task", { taskId });

export const getAttemptDetail = (attemptId: number) =>
  invoke<AttemptDetail>("get_attempt_detail", { attemptId });

export const getTestRun = (attemptId: number) =>
  invoke<TestRun | null>("get_test_run", { attemptId });

/* ---------------------------------------------------------- ingestion --- */

export const syncGitHistory = () => invoke<number>("sync_git_history");

export const discoverSessionLogs = () =>
  invoke<DiscoveryReport>("discover_session_logs");

export const ingestSessionLogs = () => invoke<number>("ingest_session_logs");

export interface DiscoveryReport {
  searchedPaths: string[];
  foundRoot: string | null;
  fileCount: number;
  format: string | null;
  sampleRecordKeys: string[];
  sampleRecord: string | null;
  notes: string[];
}

/* -------------------------------------------------------------- tests --- */

export const detectTestCommand = () => invoke<string | null>("detect_test_command");

export const runTestsForBranch = (branch: string, attemptId: number | null) =>
  invoke<number>("run_tests_for_branch", { branch, attemptId });

export const cancelTestRun = (jobId: number) =>
  invoke<void>("cancel_test_run", { jobId });

export const listTestJobs = () => invoke<TestJob[]>("list_test_jobs");

export interface TestJob {
  id: number;
  branch: string;
  attemptId: number | null;
  state: "queued" | "preparing" | "running" | "done" | "cancelled" | "error";
  message: string | null;
  startedAt: number;
  finishedAt: number | null;
  testRunId: number | null;
}

/* ------------------------------------------------------------ compare --- */

export const groupAttempts = () => invoke<number>("group_attempts");

export const setAttemptTask = (attemptId: number, taskId: number | null) =>
  invoke<void>("set_attempt_task", { attemptId, taskId });

export const mergeAttempt = (attemptId: number, note: string | null) =>
  invoke<MergeResult>("merge_attempt", { attemptId, note });

export interface MergeResult {
  ok: boolean;
  message: string;
  conflicted: boolean;
}

/* ------------------------------------------------------------- search --- */

export const searchPrompts = (q: string) => invoke<SearchHit[]>("search_prompts", { q });
export const searchDiffs = (q: string) => invoke<SearchHit[]>("search_diffs", { q });

export interface SearchHit {
  kind: "prompt" | "diff";
  id: number;
  filePath: string | null;
  snippet: string;
  createdAt: number;
}

/* ------------------------------------------------------------ context --- */

export const buildContextBlock = () => invoke<string>("build_context_block");

export const previewContextWrite = () =>
  invoke<ContextPreview>("preview_context_write");

export const applyContextWrite = (allowCreate: boolean) =>
  invoke<void>("apply_context_write", { allowCreate });

export interface ContextPreview {
  claudeMdExists: boolean;
  before: string;
  after: string;
  block: string;
}

/* ----------------------------------------------------------------- mcp --- */

export const getToolCalls = (limit?: number) =>
  invoke<ToolCall[]>("get_tool_calls", { limit: limit ?? null });

export const getMcpInfo = () => invoke<McpInfo>("get_mcp_info");

export const setAgentToolsDisabled = (disabled: boolean) =>
  invoke<void>("set_agent_tools_disabled", { disabled });

export interface ToolCall {
  id: number;
  tool: string;
  arguments: string;
  resultSummary: string | null;
  ok: boolean;
  durationMs: number;
  createdAt: number;
  client: string | null;
}

export interface McpInfo {
  connected: boolean;
  client: string | null;
  disabled: boolean;
  lastCallMs: number | null;
  addCommand: string;
  binaryPath: string;
}

/* --------------------------------------------------------------- setup --- */

export const getSetupState = () => invoke<SetupState>("get_setup_state");

export const completeSetup = (testCommand: string | null) =>
  invoke<void>("complete_setup", { testCommand });

export const newestCompleteTask = () => invoke<number | null>("newest_complete_task");

export interface SetupState {
  needed: boolean;
  detectedCommand: string | null;
  addCommand: string;
}

/* ---------------------------------------------------------------- dev --- */

export const seedMockData = () => invoke<string>("seed_mock_data");
export const clearAllData = () => invoke<void>("clear_all_data");

/** Exposed on window for the Phase 1 dev-console acceptance check. */
export function installDevBridge() {
  (window as unknown as Record<string, unknown>).anchor = {
    getConfig,
    getProjectInfo,
    getSyncStatus,
    getFiles,
    getEditsForFile,
    getEditDetail,
    getTasks,
    getAttemptsForTask,
    getAttemptDetail,
    getTestRun,
    seedMockData,
    clearAllData,
    syncGitHistory,
    discoverSessionLogs,
    ingestSessionLogs,
    detectTestCommand,
  };
}
