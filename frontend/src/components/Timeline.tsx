import { useState } from 'react';
import type { Icon } from '@phosphor-icons/react';
import {
  ArrowElbowDownRight,
  CaretDown,
  Moon,
  Stack,
  Timer,
  Tray,
  Warning,
} from '@phosphor-icons/react';
import type { EntryDto, EntryKind } from '../types';
import { EntryStatusPill, KindPill, NeutralPill } from './StatusBadge';
import { JsonViewer } from './JsonViewer';
import { cn, countdown, formatAbsolute, formatDuration, relativeTime } from '../utils/format';

const KIND_ICONS: Record<EntryKind, Icon> = {
  step: Stack,
  sleep: Moon,
  wait: Timer,
  inbox: Tray,
};

function EntryCard({
  entry,
  canMutate,
  onResume,
  now,
}: {
  entry: EntryDto;
  canMutate: boolean;
  onResume: (token: string) => void;
  now: number;
}) {
  const [open, setOpen] = useState(entry.status === 'failed');
  const KindIcon = KIND_ICONS[entry.kind] ?? Stack;
  const wake = countdown(entry.wake_at, now);
  const canQuickResume =
    canMutate &&
    entry.status === 'pending' &&
    (entry.kind === 'wait' || entry.kind === 'inbox') &&
    entry.token !== null &&
    entry.token !== '';
  const hasBody = entry.output !== null || entry.error !== null;

  return (
    <li className="relative pl-11">
      <span
        className={cn(
          'absolute top-2 left-0 z-10 flex h-7 w-7 items-center justify-center rounded-full border bg-surface font-mono text-[11px] font-semibold',
          entry.status === 'failed'
            ? 'border-rose-500/50 text-rose-600 dark:text-rose-300'
            : entry.status === 'pending'
              ? 'border-amber-500/45 text-amber-700 dark:text-amber-300'
              : 'border-line text-muted',
        )}
      >
        {entry.index}
      </span>
      <span className="absolute top-9 bottom-0 left-3.5 w-px bg-line" aria-hidden="true" />

      <div
        className={cn(
          'mb-4 overflow-hidden rounded-md border bg-surface transition-colors',
          entry.status === 'failed' ? 'border-rose-500/35' : 'border-line',
          entry.timed_out && 'border-orange-500/40',
        )}
      >
        <div className="flex flex-wrap items-center gap-x-2 gap-y-2 px-4 py-2">
          <span className="flex h-7 w-7 shrink-0 items-center justify-center rounded border border-line bg-raised text-muted">
            <KindIcon size={15} weight="regular" aria-hidden="true" />
          </span>

          <span className="font-mono text-[13.5px] font-medium text-fg">{entry.name}</span>
          <KindPill kind={entry.kind} />
          <EntryStatusPill status={entry.status} />

          {entry.tries > 1 ? (
            <span
              className="inline-flex items-center rounded border border-line bg-raised px-1.5 py-0.5 font-mono text-[11px] leading-4 text-amber-700 dark:text-amber-300"
              title={`This entry has been attempted ${entry.tries} times`}
            >
              tries {entry.tries}
            </span>
          ) : null}

          {entry.timed_out ? (
            <span className="inline-flex items-center gap-1 rounded border border-orange-500/45 px-1.5 py-0.5 text-[11px] leading-4 font-semibold tracking-wide text-orange-700 uppercase dark:text-orange-300">
              <Warning size={10} weight="regular" aria-hidden="true" />
              timed out
            </span>
          ) : null}

          {entry.status === 'pending' && entry.wake_at ? (
            <span
              className={cn(
                'sw-num font-mono text-xs',
                wake.isOverdue ? 'text-orange-600 dark:text-orange-400' : 'text-muted',
              )}
              title={`wake_at ${formatAbsolute(entry.wake_at)}`}
            >
              wakes {wake.label}
            </span>
          ) : null}

          <span className="ml-auto flex items-center gap-2">
            {entry.token ? (
              <NeutralPill title={`wait token: ${entry.token}`} className="hidden sm:inline-flex">
                token {entry.token.length > 14 ? `${entry.token.slice(0, 14)}…` : entry.token}
              </NeutralPill>
            ) : null}

            <span className="sw-num font-mono text-xs text-subtle">
              {formatDuration(entry.duration_ms)}
            </span>

            {canQuickResume ? (
              <button
                type="button"
                onClick={() => onResume(entry.token ?? '')}
                className="inline-flex h-7 items-center gap-1 rounded border border-line bg-surface px-2 text-[11.5px] font-medium text-fg transition-colors hover:border-line-strong hover:bg-raised"
                title="Resume this waiting run with this token"
              >
                <ArrowElbowDownRight size={12} weight="regular" aria-hidden="true" />
                Resume token →
              </button>
            ) : null}

            {hasBody ? (
              <button
                type="button"
                onClick={() => setOpen((previous) => !previous)}
                className="inline-flex h-7 items-center gap-1 rounded border border-line bg-surface px-2 text-[11.5px] font-medium text-muted transition-colors hover:border-line-strong hover:text-fg"
                aria-expanded={open}
              >
                {entry.error !== null ? 'Details' : 'Output'}
                <CaretDown
                  size={10}
                  weight="regular"
                  className={cn('transition-transform', open ? '' : '-rotate-90')}
                  aria-hidden="true"
                />
              </button>
            ) : (
              <span className="text-[11.5px] text-subtle">no output</span>
            )}
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-x-3 gap-y-1 border-t border-line px-4 py-1.5 font-mono text-[11.5px] text-subtle">
          <span title={entry.started_at}>started {relativeTime(entry.started_at, now)}</span>
          <span aria-hidden="true">→</span>
          <span title={entry.finished_at ?? 'running'}>
            {entry.finished_at ? `finished ${relativeTime(entry.finished_at, now)}` : 'in flight'}
          </span>
          {entry.status === 'pending' && entry.wake_at ? (
            <span>wake {formatAbsolute(entry.wake_at)}</span>
          ) : null}
        </div>

        {open && hasBody ? (
          <div className="space-y-2 border-t border-line px-4 py-3">
            {entry.error !== null ? (
              <div className="rounded-md border border-rose-500/30 bg-rose-500/5 px-4 py-3">
                <p className="mb-2 flex items-center gap-1.5 text-[11px] font-semibold tracking-wide text-rose-700 uppercase dark:text-rose-300">
                  <Warning size={12} weight="regular" aria-hidden="true" />
                  error
                </p>
                <pre className="max-h-56 overflow-auto font-mono text-[12.5px] leading-5 whitespace-pre-wrap text-rose-800 dark:text-rose-200">
                  {entry.error}
                </pre>
              </div>
            ) : null}
            {entry.output !== null ? (
              <JsonViewer value={entry.output} title="Output" maxHeightClass="max-h-56" />
            ) : null}
          </div>
        ) : null}
      </div>
    </li>
  );
}

export function Timeline({
  entries,
  canMutate,
  onResume,
  now,
}: {
  entries: EntryDto[];
  canMutate: boolean;
  onResume: (token: string) => void;
  now: number;
}) {
  if (entries.length === 0) {
    return (
      <div className="rounded-lg border border-line bg-surface px-4 py-12 text-center">
        <p className="text-sm font-medium text-fg">No entries recorded</p>
        <p className="mt-1 text-[13px] text-subtle">
          The run has not executed a step, sleep, wait or inbox entry yet.
        </p>
      </div>
    );
  }

  const ordered = [...entries].sort((a, b) => a.index - b.index);

  return (
    <div>
      <ol className="relative">
        {ordered.map((entry) => (
          <EntryCard
            key={`${entry.index}-${entry.name}`}
            entry={entry}
            canMutate={canMutate}
            onResume={onResume}
            now={now}
          />
        ))}
        <li className="relative flex items-center pl-11">
          <span
            className="absolute left-[9px] h-2.5 w-2.5 rounded-full border border-line bg-surface"
            aria-hidden="true"
          />
          <span className="text-[11.5px] tracking-wide text-subtle uppercase">
            {ordered.length} {ordered.length === 1 ? 'entry' : 'entries'} · execution order
          </span>
        </li>
      </ol>
      {!canMutate ? (
        <p className="mt-2 pl-11 text-[11.5px] text-subtle">
          Read-only mode — Resume actions are disabled.
        </p>
      ) : null}
    </div>
  );
}
