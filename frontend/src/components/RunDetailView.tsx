import { useEffect, useState, type ReactNode } from 'react';
import {
  ArrowClockwise,
  ArrowLeft,
  Copy,
  Play,
  Prohibit,
  Warning,
} from '@phosphor-icons/react';
import type { RunDetail } from '../types';
import { StatusBadge } from './StatusBadge';
import { Timeline } from './Timeline';
import { JsonViewer } from './JsonViewer';
import {
  cn,
  compactId,
  countdown,
  formatAbsolute,
  formatDuration,
  relativeTime,
} from '../utils/format';

const TABS = ['Input', 'Output', 'Context', 'Attributes'] as const;
type Tab = (typeof TABS)[number];

function MetaItem({
  label,
  children,
  title,
}: {
  label: string;
  children: ReactNode;
  title?: string;
}) {
  return (
    <div className="min-w-0" title={title}>
      <p className="text-[11px] font-medium tracking-wide text-subtle uppercase">{label}</p>
      <p className="sw-num mt-1 truncate font-mono text-[12.5px] text-fg">{children}</p>
    </div>
  );
}

function ActionButton({
  onClick,
  disabled,
  disabledReason,
  icon,
  children,
  variant = 'default',
}: {
  onClick: () => void;
  disabled?: boolean;
  disabledReason?: string;
  icon: ReactNode;
  children: ReactNode;
  variant?: 'default' | 'danger';
}) {
  const styles: Record<string, string> = {
    default: 'border-line bg-surface text-fg hover:border-line-strong hover:bg-raised',
    danger: 'border-rose-500/35 text-rose-700 hover:bg-rose-500/10 dark:text-rose-300',
  };
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      title={disabled ? disabledReason : undefined}
      className={cn(
        'inline-flex h-9 items-center gap-1.5 rounded-md border px-3.5 text-[13px] font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-45',
        styles[variant],
      )}
    >
      {icon}
      {children}
    </button>
  );
}

function DetailSkeleton() {
  return (
    <div className="space-y-4">
      <span className="block h-3 w-40 rounded-sm bg-raised" />
      <div className="rounded-lg border border-line bg-surface p-4">
        <span className="mb-2 block h-3 w-56 rounded-sm bg-raised" />
        <span className="block h-2.5 w-80 rounded-sm bg-raised/70" />
      </div>
      <div className="rounded-lg border border-line bg-surface p-4">
        {Array.from({ length: 4 }, (_, index) => (
          <span key={index} className="mb-2 block h-10 rounded-sm bg-raised/60" />
        ))}
      </div>
    </div>
  );
}

export function RunDetailView({
  run,
  loading,
  error,
  canMutate,
  onBack,
  onReload,
  onAddAttribute,
  onCopy,
  onAction,
  now,
}: {
  run: RunDetail | null;
  loading: boolean;
  error: string | null;
  canMutate: boolean;
  onBack: () => void;
  onReload: () => void;
  onAddAttribute: (attribute: string) => void;
  onCopy: (text: string, label: string) => void;
  onAction: (action: 'retry' | 'cancel' | 'resume', token?: string | null) => void;
  now: number;
}) {
  const [tab, setTab] = useState<Tab>('Input');

  useEffect(() => {
    setTab(run?.output != null ? 'Output' : 'Input');
  }, [run?.id]);

  const back = (
    <button
      type="button"
      onClick={onBack}
      className="inline-flex h-9 items-center gap-1.5 rounded-md px-1 text-[13px] font-medium text-muted transition-colors hover:text-fg"
    >
      <ArrowLeft size={15} weight="regular" aria-hidden="true" />
      Back to runs
    </button>
  );

  if (loading && !run) {
    return (
      <div className="space-y-4">
        {back}
        <DetailSkeleton />
      </div>
    );
  }

  if (!run) {
    return (
      <div className="space-y-4">
        {back}
        <div className="rounded-lg border border-line bg-surface px-4 py-12 text-center">
          <Warning
            size={20}
            weight="regular"
            className="mx-auto mb-2 text-rose-500"
            aria-hidden="true"
          />
          <p className="text-sm font-semibold text-rose-700 dark:text-rose-300">
            Could not load this run
          </p>
          <p className="mx-auto mt-1 max-w-md text-[13px] leading-5 text-muted">
            {error ?? 'The run may have been purged from the store.'}
          </p>
          <button
            type="button"
            onClick={onReload}
            className="mt-4 inline-flex h-9 items-center gap-1.5 rounded-md border border-line bg-surface px-2.5 text-xs font-medium text-fg transition-colors hover:border-line-strong hover:bg-raised"
          >
            <ArrowClockwise size={14} weight="regular" aria-hidden="true" />
            Retry
          </button>
        </div>
      </div>
    );
  }

  const canRetry = run.status === 'failed' && !run.purged;
  const canCancel =
    run.status === 'pending' || run.status === 'running' || run.status === 'waiting';
  const canResume = run.status === 'waiting' && run.waiting_tokens.length > 0;
  const wake = countdown(run.wake_at, now);
  const readOnlyReason =
    'Read-only mode: mutations are disabled. Enable Stepwise writes for this environment.';

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between gap-2">
        {back}
        {loading ? (
          <span className="text-xs text-subtle">Refreshing…</span>
        ) : null}
      </div>

      {error ? (
        <div className="flex items-start gap-2 rounded-md border border-line px-4 py-3 text-[11.5px] text-rose-700 dark:text-rose-300">
          <Warning size={14} weight="regular" className="mt-0.5 shrink-0" aria-hidden="true" />
          <span>{error}</span>
        </div>
      ) : null}

      <section className="rounded-lg border border-line bg-surface">
        <div className="flex flex-wrap items-start justify-between gap-4 p-4">
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2">
              <h1 className="font-mono text-[17px] leading-6 font-semibold tracking-tight text-fg">
                {run.workflow}
              </h1>
              <StatusBadge status={run.status} isOverdue={run.is_overdue} />
              {run.purged ? (
                <span
                  className="inline-flex items-center gap-1 rounded border border-line px-1.5 py-0.5 text-[11px] leading-4 font-semibold tracking-wide text-muted uppercase"
                  title="The run payload was purged; only metadata remains"
                >
                  <Prohibit size={10} weight="regular" aria-hidden="true" />
                  purged
                </span>
              ) : null}
            </div>
            <div className="mt-2 flex items-center gap-1">
              <code className="font-mono text-[12.5px] break-all text-muted">{run.id}</code>
              <button
                type="button"
                onClick={() => onCopy(run.id, 'Run ID copied')}
                className="shrink-0 rounded p-1 text-subtle transition-colors hover:text-fg"
                aria-label="Copy run ID"
                title="Copy run ID"
              >
                <Copy size={14} weight="regular" aria-hidden="true" />
              </button>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <ActionButton
              icon={<ArrowClockwise size={15} weight="regular" aria-hidden="true" />}
              disabled={!canMutate || !canRetry}
              disabledReason={
                !canMutate
                  ? readOnlyReason
                  : run.purged
                    ? 'Purged runs cannot be retried.'
                    : 'Retry is only available for failed runs.'
              }
              onClick={() => onAction('retry')}
            >
              Retry
            </ActionButton>

            <ActionButton
              variant="danger"
              icon={<Prohibit size={15} weight="regular" aria-hidden="true" />}
              disabled={!canMutate || !canCancel}
              disabledReason={
                !canMutate
                  ? readOnlyReason
                  : 'Cancel is only available for pending, running or waiting runs.'
              }
              onClick={() => onAction('cancel')}
            >
              Cancel
            </ActionButton>

            <ActionButton
              icon={<Play size={15} weight="regular" aria-hidden="true" />}
              disabled={!canMutate || !canResume}
              disabledReason={
                !canMutate
                  ? readOnlyReason
                  : 'Resume is only available for waiting runs with a pending wait token.'
              }
              onClick={() => onAction('resume', run.waiting_tokens[0] ?? null)}
            >
              Resume
            </ActionButton>
          </div>
        </div>

        <div className="grid grid-cols-2 gap-4 border-t border-line px-4 py-3 sm:grid-cols-3 lg:grid-cols-6">
          <MetaItem label="Connection / Queue" title={`${run.connection}:${run.queue}`}>
            <span className="text-muted">{run.connection}</span>
            <span className="text-subtle">:</span>
            <span>{run.queue}</span>
          </MetaItem>
          <MetaItem label="Started" title={formatAbsolute(run.created_at)}>
            {relativeTime(run.created_at, now)}
          </MetaItem>
          <MetaItem label="Finished" title={formatAbsolute(run.finished_at)}>
            {run.finished_at ? relativeTime(run.finished_at, now) : '—'}
          </MetaItem>
          <MetaItem label="Wake at" title={formatAbsolute(run.wake_at)}>
            <span className={wake.isOverdue ? 'text-orange-600 dark:text-orange-400' : ''}>
              {run.wake_at ? wake.label : '—'}
            </span>
          </MetaItem>
          <MetaItem label="Duration">{formatDuration(run.duration_ms)}</MetaItem>
          <MetaItem label="Entries">{run.entries.length}</MetaItem>
        </div>
      </section>

      {run.error ? (
        <div
          className={cn(
            'rounded-lg border px-4 py-3',
            run.status === 'cancelled' ? 'border-line' : 'border-rose-500/35',
          )}
        >
          <p
            className={cn(
              'mb-2 flex items-center gap-1.5 text-[11px] font-semibold tracking-wide uppercase',
              run.status === 'cancelled'
                ? 'text-muted'
                : 'text-rose-700 dark:text-rose-300',
            )}
          >
            <Warning size={12} weight="regular" aria-hidden="true" />
            {run.status === 'cancelled' ? 'Cancellation' : 'Run failed'}
          </p>
          <pre className="max-h-52 overflow-auto font-mono text-[13px] leading-5.5 whitespace-pre-wrap text-fg">
            {run.error}
          </pre>
        </div>
      ) : null}

      <section className="space-y-2">
        <h2 className="flex items-center gap-2 text-[11.5px] font-semibold tracking-wide text-muted uppercase">
          Durable execution timeline
          <span className="sw-num font-mono text-[11px] font-normal text-subtle normal-case">
            {run.entries.length} {run.entries.length === 1 ? 'entry' : 'entries'}
          </span>
        </h2>
        <Timeline
          entries={run.entries}
          canMutate={canMutate}
          onResume={(token) => onAction('resume', token)}
          now={now}
        />
      </section>

      <section className="overflow-hidden rounded-lg border border-line bg-surface">
        <div className="flex items-center gap-1 border-b border-line px-2">
          {TABS.map((candidate) => (
            <button
              key={candidate}
              type="button"
              onClick={() => setTab(candidate)}
              aria-pressed={tab === candidate}
              className={cn(
                'relative h-11 px-3 text-[13px] font-medium transition-colors',
                tab === candidate ? 'text-fg' : 'text-muted hover:text-fg',
              )}
            >
              {candidate}
              {candidate === 'Attributes' && Object.keys(run.attributes).length > 0 ? (
                <span className="ml-1 font-mono text-[11px] text-subtle">
                  {Object.keys(run.attributes).length}
                </span>
              ) : null}
              {tab === candidate ? (
                <span className="absolute inset-x-2 bottom-0 h-0.5 bg-accent" aria-hidden="true" />
              ) : null}
            </button>
          ))}
        </div>

        <div className="p-4">
          {tab === 'Input' ? (
            <JsonViewer value={run.input} title="Input payload" collapsible={false} />
          ) : null}
          {tab === 'Output' ? (
            <JsonViewer value={run.output} title="Output payload" collapsible={false} />
          ) : null}
          {tab === 'Context' ? (
            <JsonViewer value={run.context} title="Context" collapsible={false} />
          ) : null}
          {tab === 'Attributes' ? (
            Object.keys(run.attributes).length === 0 ? (
              <p className="px-1 py-2 text-[13px] text-subtle">
                This run has no workflow attributes.
              </p>
            ) : (
              <ul className="flex flex-wrap gap-2">
                {Object.entries(run.attributes).map(([key, value]) => (
                  <li key={key}>
                    <button
                      type="button"
                      onClick={() => onAddAttribute(`${key}=${value}`)}
                      title={`Filter runs by ${key}=${value}`}
                      className="inline-flex items-center gap-1 rounded border border-line bg-raised px-2 py-1 font-mono text-xs text-muted transition-colors hover:border-line-strong hover:text-fg"
                    >
                      <span className="text-subtle">{key}</span>
                      <span className="text-subtle">=</span>
                      <span className="text-fg">{value}</span>
                    </button>
                  </li>
                ))}
              </ul>
            )
          ) : null}
        </div>
      </section>

      <p className="sw-num pb-2 text-center font-mono text-[11.5px] text-subtle">
        run {compactId(run.id)} · created {formatAbsolute(run.created_at)}
      </p>
    </div>
  );
}
