/** Shared types. These mirror the Rust structs exactly — keep them in sync. */

export type ViewId = "files" | "timeline" | "compare";

/** Pass / fail / no-data / flaky. The only four states color may express. */
export type Status = "pass" | "fail" | "neutral" | "flaky";

export interface ProjectInfo {
  path: string;
  name: string;
  isGitRepo: boolean;
  /** Absent when the project has no commits yet. */
  currentBranch: string | null;
}

export interface AppConfig {
  projectPath: string | null;
  testCommand: string | null;
  correlationWindowMins: number;
  testTimeoutSecs: number;
  sessionLogDirOverride: string | null;
  /** Phase 8 is off by default and must stay that way. */
  contextWritebackEnabled: boolean;
}

export interface SyncStatus {
  lastSyncMs: number | null;
  editCount: number;
  indexing: boolean;
  /** Set when agent session logs could not be found — drives the banner. */
  degradedReason: string | null;
}

export interface FileEntry {
  path: string;
  editCount: number;
  lastEditMs: number;
  status: Status;
}

export interface Edit {
  id: number;
  promptId: number | null;
  sessionId: number | null;
  filePath: string;
  diff: string;
  linesAdded: number;
  linesRemoved: number;
  commitSha: string | null;
  branch: string | null;
  createdAt: number;
  /** 0..1. Null when the edit has no prompt at all. */
  correlationConfidence: number | null;
  /** From the most recent test run tied to this edit; "neutral" when none. */
  status: Status;
}

export interface Prompt {
  id: number;
  sessionId: number;
  text: string;
  createdAt: number;
  sequence: number;
}

export interface Session {
  id: number;
  agent: string;
  externalId: string | null;
  startedAt: number;
  endedAt: number | null;
  branch: string | null;
}

export interface TestRun {
  id: number;
  attemptId: number | null;
  editId: number | null;
  command: string;
  passed: number;
  failed: number;
  skipped: number;
  failedNames: string[];
  durationMs: number;
  exitCode: number;
  rawOutput: string | null;
  createdAt: number;
  /** True when the same command on the same commit gave differing results. */
  flaky: boolean;
  /** False when no parser matched and we only know the exit code. */
  countsKnown: boolean;
}

export interface Task {
  id: number;
  label: string;
  createdAt: number;
}

export interface Attempt {
  id: number;
  taskId: number | null;
  branch: string;
  sessionId: number | null;
  createdAt: number;
}

export interface AttemptDetail {
  attempt: Attempt;
  testRun: TestRun | null;
  filesTouched: number;
  linesAdded: number;
  linesRemoved: number;
  diff: string;
}

export interface EditDetail {
  edit: Edit;
  prompt: Prompt | null;
  session: Session | null;
  testRun: TestRun | null;
}
