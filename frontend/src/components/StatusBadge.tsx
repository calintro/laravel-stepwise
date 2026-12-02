import type { ReactNode } from 'react';
import type { EntryStatus, RunStatus } from '../types';
import { cn } from '../utils/format';

type PillTone = {
  label: string;
  text: string;
  dot: string;
}

const RUN_TONES: Record<RunStatus, PillTone> = {
  pending: {
    label: 'Pending',
    text: 'text-zinc-600 dark:text-zinc-300',
    dot: 'bg-zinc-400 dark:bg-zinc-500',
  },
  running: {
    label: 'Running',
    text: 'text-sky-700 dark:text-sky-300',
    dot: 'bg-sky-500',
  },
  waiting: {
    label: 'Waiting',
    text: 'text-amber-700 dark:text-amber-300',
    dot: 'bg-amber-500',
  },
  completed: {
    label: 'Completed',
    text: 'text-emerald-700 dark:text-emerald-300',
    dot: 'bg-emerald-500',
  },
  failed: {
    label: 'Failed',
    text: 'text-rose-700 dark:text-rose-300',
    dot: 'bg-rose-500',
  },
  cancelled: {
    label: 'Cancelled',
    text: 'text-zinc-500 dark:text-zinc-400',
    dot: 'bg-zinc-400 dark:bg-zinc-600',
  },
};

const ENTRY_TONES: Record<EntryStatus, PillTone> = {
  pending: {
    label: 'Pending',
    text: 'text-amber-700 dark:text-amber-300',
    dot: 'bg-amber-500',
  },
  completed: {
    label: 'Completed',
    text: 'text-emerald-700 dark:text-emerald-300',
    dot: 'bg-emerald-500',
  },
  failed: {
    label: 'Failed',
    text: 'text-rose-700 dark:text-rose-300',
    dot: 'bg-rose-500',
  },
};

function Pill({ tone, className }: { tone: PillTone; className?: string }) {
  return (
    <span
      className={cn(
        'inline-flex items-center gap-1.5 text-[12.5px] leading-4 font-medium whitespace-nowrap',
        tone.text,
        className,
      )}
    >
      <span className={cn('h-2 w-2 shrink-0 rounded-full', tone.dot)} aria-hidden="true" />
      {tone.label}
    </span>
  );
}

export function StatusBadge({
  status,
  isOverdue,
  className,
}: {
  status: RunStatus;
  isOverdue?: boolean;
  className?: string;
}) {
  const tone = RUN_TONES[status] ?? RUN_TONES.pending;
  return (
    <span className={cn('inline-flex flex-wrap items-center gap-2', className)}>
      <Pill tone={tone} />
      {isOverdue ? <OverdueBadge /> : null}
    </span>
  );
}

export function OverdueBadge({ className }: { className?: string }) {
  return (
    <span
      className={cn(
        'inline-flex items-center gap-1 rounded border border-orange-500/35 px-1.5 py-0.5 text-[11px] leading-4 font-semibold tracking-wide text-orange-700 uppercase dark:text-orange-300',
        className,
      )}
      title="This run is past its wake-at deadline"
    >
      overdue
    </span>
  );
}

export function EntryStatusPill({ status }: { status: EntryStatus }) {
  const tone = ENTRY_TONES[status] ?? ENTRY_TONES.pending;
  return <Pill tone={tone} />;
}

export function NeutralPill({
  children,
  className,
  title,
}: {
  children: ReactNode;
  className?: string;
  title?: string;
}) {
  return (
    <span
      title={title}
      className={cn(
        'inline-flex items-center gap-1 rounded border border-line bg-raised px-1.5 py-0.5 font-mono text-[11px] leading-4 text-muted',
        className,
      )}
    >
      {children}
    </span>
  );
}

const KIND_TONES: Record<string, string> = {
  step: 'text-muted border-line bg-raised',
  sleep: 'text-muted border-line bg-raised',
  wait: 'text-amber-700 border-amber-500/35 bg-amber-500/10 dark:text-amber-300',
  inbox: 'text-muted border-line bg-raised',
};

export function KindPill({ kind }: { kind: string }) {
  return (
    <span
      className={cn(
        'inline-flex items-center rounded border px-1.5 py-0.5 font-mono text-[11px] leading-4 tracking-wide uppercase',
        KIND_TONES[kind] ?? 'border-line bg-raised text-muted',
      )}
    >
      {kind}
    </span>
  );
}
