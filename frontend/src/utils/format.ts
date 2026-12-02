import { useCallback, useEffect, useRef, useState } from 'react';
import type { ResumeTemplate, RunFilters } from '../types';

const SECOND = 1_000;
const MINUTE = 60 * SECOND;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

type ClassValue = string | false | null | undefined;

export function cn(...values: ClassValue[]): string {
  return values.filter(Boolean).join(' ');
}

/** Collapsed UUID: `0194b7c2…c3f1`, stable in width thanks to tabular digits. */
export function compactId(id: string, head = 8, tail = 4): string {
  if (id.length <= head + tail + 1) return id;
  return `${id.slice(0, head)}…${id.slice(-tail)}`;
}

export function formatDuration(ms: number | null | undefined): string {
  if (ms === null || ms === undefined || Number.isNaN(ms)) return '—';
  if (ms < 1) return '<1ms';
  if (ms < SECOND) return `${Math.round(ms)}ms`;
  if (ms < MINUTE) {
    const value = ms / SECOND;
    return `${value < 10 ? value.toFixed(2) : value.toFixed(1)}s`;
  }
  if (ms < HOUR) return `${Math.floor(ms / MINUTE)}m ${Math.round((ms % MINUTE) / SECOND)}s`;
  if (ms < DAY) return `${Math.floor(ms / HOUR)}h ${Math.round((ms % HOUR) / MINUTE)}m`;
  return `${Math.floor(ms / DAY)}d ${Math.round((ms % DAY) / HOUR)}h`;
}

/** Exact, sortable timestamp: `2025-02-11 14:03:07 UTC`. */
export function formatAbsolute(iso: string | null | undefined): string {
  if (!iso) return '—';
  const time = Date.parse(iso);
  if (Number.isNaN(time)) return iso;
  const date = new Date(time);
  const pad = (value: number) => String(value).padStart(2, '0');
  return (
    `${date.getUTCFullYear()}-${pad(date.getUTCMonth() + 1)}-${pad(date.getUTCDate())} ` +
    `${pad(date.getUTCHours())}:${pad(date.getUTCMinutes())}:${pad(date.getUTCSeconds())} UTC`
  );
}

/** Compact relative time: `3m ago`, `in 2h`, `just now`. */
export function relativeTime(iso: string | null | undefined, now: number = Date.now()): string {
  if (!iso) return '—';
  const time = Date.parse(iso);
  if (Number.isNaN(time)) return '—';
  const delta = time - now;
  const abs = Math.abs(delta);
  if (abs < 5 * SECOND) return 'just now';

  let core: string;
  if (abs < MINUTE) core = `${Math.floor(abs / SECOND)}s`;
  else if (abs < HOUR) core = `${Math.floor(abs / MINUTE)}m`;
  else if (abs < DAY) core = `${Math.floor(abs / HOUR)}h`;
  else core = `${Math.floor(abs / DAY)}d`;

  return delta < 0 ? `${core} ago` : `in ${core}`;
}

export type Countdown = {
  label: string;
  isOverdue: boolean;
  isImminent: boolean;
};

/** Wake-at countdown, flipping to an overdue duration once the moment passes. */
export function countdown(iso: string | null | undefined, now: number = Date.now()): Countdown {
  if (!iso) return { label: '—', isOverdue: false, isImminent: false };
  const time = Date.parse(iso);
  if (Number.isNaN(time)) return { label: '—', isOverdue: false, isImminent: false };
  const delta = time - now;

  if (delta <= 0) {
    return { label: `${formatDuration(-delta)} overdue`, isOverdue: true, isImminent: false };
  }
  return {
    label: relativeTime(iso, now),
    isOverdue: false,
    isImminent: delta < 5 * MINUTE,
  };
}

export async function copyText(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard && window.isSecureContext) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // fall through to the legacy path
  }
  try {
    const area = document.createElement('textarea');
    area.value = text;
    area.setAttribute('readonly', '');
    area.style.position = 'fixed';
    area.style.opacity = '0';
    document.body.appendChild(area);
    area.select();
    const ok = document.execCommand('copy');
    document.body.removeChild(area);
    return ok;
  } catch {
    return false;
  }
}

export function formatJson(value: unknown, indent = 2): string {
  if (value === undefined) return '';
  try {
    return JSON.stringify(value, null, indent) ?? 'null';
  } catch {
    return String(value);
  }
}

export type JsonParseResult =
  | { ok: true; value: unknown }
  | { ok: false; error: string };

export function parseJsonInput(text: string): JsonParseResult {
  const trimmed = text.trim();
  if (trimmed === '') return { ok: true, value: null };
  try {
    return { ok: true, value: JSON.parse(trimmed) as unknown };
  } catch (error) {
    return { ok: false, error: error instanceof Error ? error.message : 'Invalid JSON' };
  }
}

/** Does this string carry a redaction marker from the backend? */
export function isRedacted(value: string): boolean {
  return value.includes('[REDACTED]');
}

const RUN_ID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

/** True for a canonical UUID run identifier (case insensitive). */
export function isRunId(value: string): boolean {
  return RUN_ID_RE.test(value.trim());
}

/**
 * Segment-aware token matcher. `*` stands for exactly one dot-separated
 * segment, so `expenses.*.decision` matches `expenses.78.decision` but not
 * `expenses.78.final.decision`.
 */
export function matchTokenPattern(pattern: string, token: string): boolean {
  const needle = pattern.trim();
  if (needle === '' || token === '') return false;
  if (needle === token) return true;
  if (!needle.includes('*')) return false;
  const source = needle.replace(/[.+?^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '[^.]+');
  try {
    return new RegExp(`^${source}$`).test(token);
  } catch {
    return false;
  }
}

/** `expenses.78.decision` -> `expenses.*.decision`, so history recalls by shape. */
export function normalizeTokenPattern(token: string): string {
  return token
    .trim()
    .split('.')
    .map((segment) => (/^\d+$/.test(segment) ? '*' : segment))
    .join('.');
}

const RESUME_HISTORY_KEY = 'stepwise-resume-history';
const RESUME_HISTORY_MAX = 20;

export type ResumeHistoryEntry = { pattern: string; value: unknown };

export function loadResumeHistory(): ResumeHistoryEntry[] {
  try {
    const raw = window.localStorage.getItem(RESUME_HISTORY_KEY);
    if (raw === null) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    const entries: ResumeHistoryEntry[] = [];
    for (const item of parsed) {
      if (item === null || typeof item !== 'object') continue;
      const candidate = item as { pattern?: unknown; value?: unknown };
      if (typeof candidate.pattern !== 'string' || candidate.pattern === '') continue;
      entries.push({ pattern: candidate.pattern, value: candidate.value });
    }
    return entries;
  } catch {
    return [];
  }
}

function saveResumeHistory(entries: ResumeHistoryEntry[]): void {
  try {
    window.localStorage.setItem(RESUME_HISTORY_KEY, JSON.stringify(entries));
  } catch {
    // storage full or unavailable — recall is a convenience, not a guarantee
  }
}

/** Remember the newest accepted payload for this token shape (max 20). */
export function rememberResumeValue(token: string, value: unknown): void {
  const pattern = normalizeTokenPattern(token);
  if (pattern === '') return;
  const entries = loadResumeHistory().filter((entry) => entry.pattern !== pattern);
  entries.unshift({ pattern, value });
  saveResumeHistory(entries.slice(0, RESUME_HISTORY_MAX));
}

/** Exact shape first, then any history entry whose shape covers this token. */
export function recallResumeValue(token: string): ResumeHistoryEntry | null {
  const pattern = normalizeTokenPattern(token);
  if (pattern === '') return null;
  const entries = loadResumeHistory();
  const exact = entries.find((entry) => entry.pattern === pattern);
  if (exact) return exact;
  return entries.find((entry) => matchTokenPattern(entry.pattern, pattern)) ?? null;
}

export type ResumePrefill = {
  draft: string;
  label: string | null;
};

/**
 * Draft for a freshly opened resume dialog: configured template, then local
 * history, then an empty object.
 */
export function resolveResumePrefill(
  token: string,
  templates: ResumeTemplate[],
): ResumePrefill {
  const trimmed = token.trim();

  const exact = templates.find((template) => template.pattern === trimmed);
  if (exact) {
    return { draft: formatJson(exact.value), label: `Template matched: ${exact.pattern}` };
  }
  const wildcard = templates.find((template) =>
    matchTokenPattern(template.pattern, trimmed),
  );
  if (wildcard) {
    return { draft: formatJson(wildcard.value), label: `Template matched: ${wildcard.pattern}` };
  }

  const recalled = recallResumeValue(trimmed);
  if (recalled) {
    return { draft: formatJson(recalled.value), label: 'Last sent for this token' };
  }

  return { draft: '{}', label: null };
}

/** `key=value` attribute filter helper. */
export function splitAttribute(raw: string): { key: string; value: string } | null {
  const index = raw.indexOf('=');
  if (index <= 0) return null;
  const key = raw.slice(0, index).trim();
  const value = raw.slice(index + 1).trim();
  if (key === '') return null;
  return { key, value };
}

export function toAttributeFilter(key: string, value: string): string {
  return `${key}=${value}`;
}

export function filterKeyOf(attribute: string): string {
  const parsed = splitAttribute(attribute);
  return parsed ? parsed.key : attribute;
}

export function parseLimit(
  raw: string | null,
  fallback: number,
  maxLimit: number,
): number {
  if (raw === null) return fallback;
  const parsed = Number.parseInt(raw, 10);
  if (!Number.isFinite(parsed) || parsed <= 0) return fallback;
  return Math.min(parsed, maxLimit);
}

export function buildFilterSearch(filters: RunFilters): string {
  const params = new URLSearchParams();
  if (filters.status) params.set('status', filters.status);
  if (filters.workflow.trim() !== '') params.set('workflow', filters.workflow.trim());
  for (const attribute of filters.attributes) params.append('attribute', attribute);
  if (filters.overdue) params.set('overdue', 'true');
  params.set('limit', String(filters.limit));
  return params.toString();
}

export function hasActiveFilters(filters: RunFilters, defaultLimit: number): boolean {
  return (
    filters.status !== null ||
    filters.workflow.trim() !== '' ||
    filters.attributes.length > 0 ||
    filters.overdue ||
    filters.limit !== defaultLimit
  );
}

export function readFilters(
  search: string,
  defaults: { defaultLimit: number; maxLimit: number },
): RunFilters {
  const params = new URLSearchParams(search);
  const status = params.get('status');
  return {
    status:
      status === 'pending' ||
      status === 'running' ||
      status === 'waiting' ||
      status === 'completed' ||
      status === 'failed' ||
      status === 'cancelled'
        ? status
        : null,
    workflow: params.get('workflow') ?? '',
    attributes: params.getAll('attribute').filter((value) => value.includes('=')),
    overdue: params.get('overdue') === 'true' || params.get('overdue') === '1',
    limit: parseLimit(params.get('limit'), defaults.defaultLimit, defaults.maxLimit),
  };
}

/** Ticking clock for relative timestamps and countdowns. */
export function useClock(intervalMs = 1_000): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    let handle = 0;
    let stopped = false;
    const tick = () => {
      if (stopped) return;
      setNow(Date.now());
      handle = window.setTimeout(tick, intervalMs);
    };
    handle = window.setTimeout(tick, intervalMs);
    return () => {
      stopped = true;
      window.clearTimeout(handle);
    };
  }, [intervalMs]);
  return now;
}

/** Repeat `callback`, pausing while the tab is hidden. */
export function usePolling(callback: () => void, everyMs: number | null): void {
  const ref = useRef(callback);
  useEffect(() => {
    ref.current = callback;
  }, [callback]);

  useEffect(() => {
    if (everyMs === null || everyMs <= 0) return;
    let handle = 0;
    let stopped = false;
    const tick = () => {
      if (stopped) return;
      if (document.visibilityState === 'visible') ref.current();
      handle = window.setTimeout(tick, everyMs);
    };
    handle = window.setTimeout(tick, everyMs);
    return () => {
      stopped = true;
      window.clearTimeout(handle);
    };
  }, [everyMs]);
}

/** Clipboard write with a single "Copied" confirmation. */
export function useCopy(onDone?: (ok: boolean, label: string) => void) {
  return useCallback(
    async (text: string, label = 'Copied') => {
      const ok = await copyText(text);
      onDone?.(ok, label);
      return ok;
    },
    [onDone],
  );
}
