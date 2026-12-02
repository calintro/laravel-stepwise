export type RunStatus =
  | 'pending'
  | 'running'
  | 'waiting'
  | 'completed'
  | 'failed'
  | 'cancelled';
export type EntryKind = 'step' | 'sleep' | 'wait' | 'inbox';
export type EntryStatus = 'pending' | 'completed' | 'failed';

export type RunSummary = {
  id: string;
  workflow: string;
  status: RunStatus;
  attributes: Record<string, string>;
  wake_at: string | null;
  created_at: string;
  finished_at: string | null;
  duration_ms: number | null;
  is_overdue: boolean;
}

export type EntryDto = {
  index: number;
  kind: EntryKind;
  name: string;
  token: string | null;
  status: EntryStatus;
  tries: number;
  output: unknown | null;
  error: string | null;
  wake_at: string | null;
  started_at: string;
  finished_at: string | null;
  duration_ms: number | null;
  timed_out: boolean;
}

export type RunDetail = {
  id: string;
  workflow: string;
  status: RunStatus;
  connection: string;
  queue: string;
  input: unknown;
  context: unknown;
  output: unknown | null;
  error: string | null;
  attributes: Record<string, string>;
  wake_at: string | null;
  created_at: string;
  finished_at: string | null;
  duration_ms: number | null;
  purged: boolean;
  is_overdue: boolean;
  waiting_tokens: string[];
  entries: EntryDto[];
}

/**
 * A pre-canned resume payload configured on the server. `pattern` is a wait
 * token, optionally with `*` standing for one dot-separated segment.
 */
export type ResumeTemplate = { pattern: string; value: unknown };

/** Shape of `GET {apiBase}/meta`. */
export type MetaDto = {
  base_path: string;
  api_base: string;
  environment: string;
  read_only: boolean;
  can_mutate: boolean;
  default_limit: number;
  max_limit: number;
  version: string;
  resume_templates?: ResumeTemplate[];
}

/** Shape of `GET {apiBase}/stats`. */
export type StatsDto = {
  pending: number;
  running: number;
  waiting: number;
  completed: number;
  failed: number;
  cancelled: number;
  overdue: number;
  total: number;
  truncated: boolean;
  sampled_limit_per_status: number;
}

/** Shape of `GET {apiBase}/runs`. */
export type RunsResponse = {
  runs: RunSummary[];
  limit: number;
  has_more: boolean;
  workflows: string[];
}

/** Shape of the POST action endpoints. */
export type ActionResponse = {
  ok: boolean;
  id: string;
  action: string;
  status: string;
  message: string | null;
}

/** Shape of `POST {apiBase}/overdue/recover`. */
export type RecoverResponse = {
  ok: boolean;
  action: string;
  woken: number;
  message: string;
};

/** Shape of `POST {apiBase}/prune`. */
export type PruneResponse = {
  ok: boolean;
  action: string;
  deleted: number;
  hours: number;
  before: string;
  message: string;
};

/** Shape of an error response: `{ error, code }`. */
export type ErrorResponse = {
  error: string;
  code: string;
}

/** Bootstrap config injected by the Rust HTML shell. */
export type StepwiseBootstrap = {
  /** e.g. "/workflows" */
  basePath: string;
  /** e.g. "/workflows/api" */
  apiBase: string;
  environment: string;
  readOnly: boolean;
  canMutate: boolean;
  csrfToken?: string | null;
  defaultLimit: number;
  maxLimit: number;
  version: string;
  /** Configured resume payload shortcuts; empty when the server sends none. */
  resumeTemplates: ResumeTemplate[];
}

/** Repeatable `?attribute=key=value` filter state, synced with the URL. */
export type RunFilters = {
  status: RunStatus | null;
  workflow: string;
  attributes: string[];
  overdue: boolean;
  limit: number;
}

export type ThemeMode = 'dark' | 'light';

export type ToastTone = 'success' | 'error' | 'info';

export type ToastMessage = {
  id: number;
  tone: ToastTone;
  title: string;
  detail?: string;
}

export const RUN_STATUSES: RunStatus[] = [
  'pending',
  'running',
  'waiting',
  'completed',
  'failed',
  'cancelled',
];

export const ATTRIBUTE_PLACEHOLDER = 'tenant=acme';
