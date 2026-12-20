import type {
  ActionResponse,
  ErrorResponse,
  MetaDto,
  PruneResponse,
  RecoverResponse,
  ResumeTemplate,
  RunDetail,
  RunFilters,
  RunsResponse,
  StatsDto,
  StepwiseBootstrap,
} from './types';

export const FALLBACK_BASE_PATH = '/workflows';
export const FALLBACK_API_BASE = `${FALLBACK_BASE_PATH}/api`;

/** The Rust HTML shell assigns this before the bundle executes. */
type StepwiseWindow = { __STEPWISE__?: Partial<StepwiseBootstrap> | null };

function injectedConfig(): Partial<StepwiseBootstrap> | null {
  if (typeof window === 'undefined') return null;
  return (window as unknown as StepwiseWindow).__STEPWISE__ ?? null;
}

function positiveInt(value: unknown, fallback: number): number {
  return typeof value === 'number' && Number.isFinite(value) && value > 0
    ? Math.floor(value)
    : fallback;
}

/** Defensive parse: templates are optional, and a bad entry must not break boot. */
function readResumeTemplates(value: unknown): ResumeTemplate[] {
  if (!Array.isArray(value)) return [];
  const templates: ResumeTemplate[] = [];
  for (const entry of value) {
    if (entry === null || typeof entry !== 'object') continue;
    const candidate = entry as { pattern?: unknown; value?: unknown };
    if (typeof candidate.pattern !== 'string' || candidate.pattern.trim() === '') continue;
    templates.push({ pattern: candidate.pattern.trim(), value: candidate.value });
  }
  return templates;
}

/**
 * Bootstrap handed to us synchronously by the Rust HTML shell. When the shell
 * did not inject anything (Vite dev server, tests) we fall back to the
 * documented defaults and let `loadBootstrap` fill the gaps from `/meta`.
 */
export function readInjectedBootstrap(): StepwiseBootstrap {
  const injected = injectedConfig();
  const basePath = typeof injected?.basePath === 'string' && injected.basePath !== ''
    ? injected.basePath
    : FALLBACK_BASE_PATH;
  const apiBase = typeof injected?.apiBase === 'string' && injected.apiBase !== ''
    ? injected.apiBase
    : (basePath === FALLBACK_BASE_PATH ? FALLBACK_API_BASE : `${basePath}/api`);
  const readOnly = injected?.readOnly === true;
  const canMutate = typeof injected?.canMutate === 'boolean' ? injected.canMutate : !readOnly;

  return {
    basePath: basePath.replace(/\/$/, '') || '',
    apiBase: apiBase.replace(/\/$/, '') || '',
    environment: injected?.environment ?? 'local',
    readOnly,
    canMutate: readOnly ? false : canMutate,
    csrfToken: injected?.csrfToken ?? null,
    defaultLimit: positiveInt(injected?.defaultLimit, 25),
    maxLimit: positiveInt(injected?.maxLimit, 200),
    version: injected?.version ?? 'dev',
    resumeTemplates: readResumeTemplates(injected?.resumeTemplates),
  };
}

function mergeMeta(base: StepwiseBootstrap, meta: MetaDto): StepwiseBootstrap {
  return {
    ...base,
    basePath: meta.base_path ?? base.basePath,
    apiBase: meta.api_base ?? base.apiBase,
    environment: meta.environment ?? base.environment,
    readOnly: meta.read_only ?? base.readOnly,
    canMutate: meta.read_only ? false : (meta.can_mutate ?? base.canMutate),
    defaultLimit: positiveInt(meta.default_limit, base.defaultLimit),
    maxLimit: positiveInt(meta.max_limit, base.maxLimit),
    version: meta.version ?? base.version,
    resumeTemplates:
      meta.resume_templates === undefined
        ? base.resumeTemplates
        : readResumeTemplates(meta.resume_templates),
  };
}

/** Resolve the bootstrap: injected config wins, otherwise ask `/meta`. */
export async function loadBootstrap(): Promise<StepwiseBootstrap> {
  const injected = readInjectedBootstrap();
  if (injectedConfig()) return injected;

  try {
    const meta = await rawRequest<MetaDto>(injected, 'GET', '/meta');
    return mergeMeta(injected, meta);
  } catch {
    return injected;
  }
}

const CSRF_TOKEN_MISMATCH = 'csrf_token_mismatch';

export class ApiError extends Error {
  readonly status: number;
  readonly code: string;

  constructor(message: string, status: number, code: string) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.code = code;
  }
}

function readCookie(name: string): string | null {
  if (typeof document === 'undefined') return null;
  const match = document.cookie.match(new RegExp(`(?:^|;\\s*)${name}=([^;]*)`));
  if (!match || match[1] === undefined) return null;
  try {
    return decodeURIComponent(match[1]);
  } catch {
    return match[1];
  }
}

function metaCsrfToken(): string | null {
  if (typeof document === 'undefined') return null;
  const tag = document.querySelector('meta[name="csrf-token"]');
  const content = tag?.getAttribute('content');
  return content && content !== '' ? content : null;
}

function authHeaders(bootstrap: StepwiseBootstrap): Record<string, string> {
  const headers: Record<string, string> = {};
  const csrf = bootstrap.csrfToken ?? metaCsrfToken();
  if (csrf) headers['X-CSRF-TOKEN'] = csrf;
  const xsrf = readCookie('XSRF-TOKEN');
  if (xsrf) headers['X-XSRF-TOKEN'] = xsrf;
  return headers;
}

async function rawRequest<T>(
  bootstrap: StepwiseBootstrap,
  method: 'GET' | 'POST',
  path: string,
  body?: unknown,
): Promise<T> {
  const headers: Record<string, string> = {
    Accept: 'application/json',
    ...authHeaders(bootstrap),
  };
  const init: RequestInit = {
    method,
    headers,
    credentials: 'same-origin',
  };
  if (method === 'POST') {
    headers['Content-Type'] = 'application/json';
    init.body = JSON.stringify(body ?? {});
  }

  let response: Response;
  try {
    response = await fetch(`${bootstrap.apiBase}${path}`, init);
  } catch (cause) {
    const detail = cause instanceof Error ? cause.message : 'Network request failed';
    throw new ApiError(detail, 0, 'network_error');
  }

  if (!response.ok) {
    let message = response.statusText || `HTTP ${response.status}`;
    let code = `http_${response.status}`;
    try {
      const payload = (await response.json()) as Partial<ErrorResponse>;
      if (typeof payload.error === 'string') message = payload.error;
      if (typeof payload.code === 'string') code = payload.code;
    } catch {
      // non-JSON error body -> keep status text
    }
    // Laravel answers a missing or stale CSRF token with a 403 and this header.
    if (response.headers.get('X-CSRF-Error') === 'token-mismatch') code = CSRF_TOKEN_MISMATCH;
    throw new ApiError(message, response.status, code);
  }

  if (response.status === 204) return undefined as T;
  return (await response.json()) as T;
}

export function runsQuery(filters: RunFilters): string {
  const params = new URLSearchParams();
  if (filters.status) params.set('status', filters.status);
  const workflow = filters.workflow.trim();
  if (workflow !== '') params.set('workflow', workflow);
  for (const attribute of filters.attributes) params.append('attribute', attribute);
  if (filters.overdue) params.set('overdue', 'true');
  params.set('limit', String(filters.limit));
  return params.toString();
}

export function createApi(bootstrap: StepwiseBootstrap) {
  return {
    getStats: () => rawRequest<StatsDto>(bootstrap, 'GET', '/stats'),

    getRuns: (filters: RunFilters) =>
      rawRequest<RunsResponse>(bootstrap, 'GET', `/runs?${runsQuery(filters)}`),

    getRun: (id: string) =>
      rawRequest<RunDetail>(bootstrap, 'GET', `/runs/${encodeURIComponent(id)}`),

    retry: (id: string) =>
      rawRequest<ActionResponse>(bootstrap, 'POST', `/runs/${encodeURIComponent(id)}/retry`, {}),

    cancel: (id: string, reason?: string) =>
      rawRequest<ActionResponse>(bootstrap, 'POST', `/runs/${encodeURIComponent(id)}/cancel`, {
        ...(reason && reason.trim() !== '' ? { reason: reason.trim() } : {}),
      }),

    resume: (id: string, token: string, value: unknown) =>
      rawRequest<ActionResponse>(bootstrap, 'POST', `/runs/${encodeURIComponent(id)}/resume`, {
        token,
        value,
      }),

    recoverOverdue: () =>
      rawRequest<RecoverResponse>(bootstrap, 'POST', '/overdue/recover', {}),

    prune: (hours: number) =>
      rawRequest<PruneResponse>(bootstrap, 'POST', '/prune', { hours }),
  };
}

export type StepwiseApi = ReturnType<typeof createApi>;

export const ENVIRONMENT_LABELS: Record<string, string> = {
  local: 'local',
  development: 'local',
  staging: 'staging',
  production: 'production',
  testing: 'testing',
};

export function describeError(error: unknown, readOnly: boolean): string {
  if (error instanceof ApiError) {
    if (error.code === CSRF_TOKEN_MISMATCH) {
      return 'CSRF token mismatch — your session token expired. Reload the page and retry the action.';
    }
    switch (error.status) {
      case 0:
        return 'Network error — could not reach the console API. Check that the host application is running and that the Stepwise route is registered.';
      case 401:
        return 'Unauthorized — your session has expired. Reload the page or sign in again.';
      case 403:
        return readOnly
          ? 'Forbidden — Stepwise is running in read-only mode, so this action is disabled.'
          : 'Forbidden — Stepwise is disabled or unauthorized in this environment. Enable it in your Stepwise config (it is denied in production by default).';
      case 404:
        return 'Not found — the run may have been purged or the console route is not registered.';
      case 422:
        return `Validation failed — ${error.message}`;
      default:
        return `${error.message} (HTTP ${error.status})`;
    }
  }
  if (error instanceof Error) return error.message;
  return 'Unknown error';
}
