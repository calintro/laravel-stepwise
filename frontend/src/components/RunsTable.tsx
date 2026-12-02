import { ArrowClockwise, CaretRight, Copy, Tray, Warning } from '@phosphor-icons/react';
import type { RunSummary } from '../types';
import { StatusBadge } from './StatusBadge';
import { cn, compactId, countdown, formatDuration, relativeTime } from '../utils/format';

const COLUMNS = ['Status', 'Workflow / Run', 'Attributes', 'Wake / Schedule', 'Started', 'Duration'];

function AttributeChips({
  attributes,
  onSelect,
}: {
  attributes: Record<string, string>;
  onSelect: (attribute: string) => void;
}) {
  const entries = Object.entries(attributes);
  if (entries.length === 0) return <span className="text-xs text-subtle">—</span>;

  const visible = entries.slice(0, 2);
  const hidden = entries.slice(2);

  return (
    <span className="flex flex-wrap items-center gap-1">
      {visible.map(([key, value]) => (
        <button
          key={key}
          type="button"
          onClick={(event) => {
            event.stopPropagation();
            onSelect(`${key}=${value}`);
          }}
          title={`Filter by ${key}=${value}`}
          className="inline-flex max-w-[12rem] items-center gap-1 rounded border border-line bg-raised px-1.5 py-0.5 font-mono text-[11.5px] leading-4 text-muted transition-colors hover:border-line-strong hover:text-fg"
        >
          <span className="truncate">
            {key}=<span className="text-fg">{value}</span>
          </span>
        </button>
      ))}
      {hidden.length > 0 ? (
        <span
          className="rounded border border-line bg-raised px-1.5 py-0.5 font-mono text-[11px] leading-4 text-subtle"
          title={hidden.map(([key, value]) => `${key}=${value}`).join('\n')}
        >
          +{hidden.length}
        </span>
      ) : null}
    </span>
  );
}

function SkeletonRows({ rows }: { rows: number }) {
  return (
    <>
      {Array.from({ length: rows }, (_, index) => (
        <tr key={index} className="h-[56px] border-t border-line">
          <td className="px-4 align-middle">
            <span className="block h-1.5 w-16 rounded-full bg-raised" />
          </td>
          <td className="px-4 align-middle">
            <span className="mb-1 block h-2.5 w-28 rounded-sm bg-raised" />
            <span className="block h-2 w-20 rounded-sm bg-raised/70" />
          </td>
          <td className="px-4 align-middle">
            <span className="block h-3 w-24 rounded-sm bg-raised" />
          </td>
          <td className="px-4 align-middle">
            <span className="block h-2.5 w-16 rounded-sm bg-raised" />
          </td>
          <td className="px-4 align-middle">
            <span className="block h-2.5 w-14 rounded-sm bg-raised" />
          </td>
          <td className="px-4 align-middle">
            <span className="block h-2.5 w-10 rounded-sm bg-raised" />
          </td>
          <td className="w-8 px-1" />
        </tr>
      ))}
    </>
  );
}

export function RunsTable({
  runs,
  loading,
  error,
  hasMore,
  maxLimit,
  onOpenRun,
  onAddAttribute,
  onLoadMore,
  onReload,
  onCopy,
  now,
  filtered,
}: {
  runs: RunSummary[];
  loading: boolean;
  error: string | null;
  hasMore: boolean;
  maxLimit: number;
  onOpenRun: (id: string) => void;
  onAddAttribute: (attribute: string) => void;
  onLoadMore: () => void;
  onReload: () => void;
  onCopy: (text: string, label: string) => void;
  now: number;
  filtered: boolean;
}) {
  return (
    <section className="overflow-hidden rounded-lg border border-line bg-surface">
      {error ? (
        <div className="flex items-start gap-2 border-b border-line px-4 py-3">
          <Warning
            size={16}
            weight="regular"
            className="mt-0.5 shrink-0 text-rose-500"
            aria-hidden="true"
          />
          <div className="min-w-0 flex-1">
            <p className="text-[13.5px] font-semibold text-rose-700 dark:text-rose-400">
              Could not load runs
            </p>
            <p className="mt-1 text-[13px] leading-5 text-rose-700/85 dark:text-rose-300/85">
              {error}
            </p>
          </div>
          <button
            type="button"
            onClick={onReload}
            className="inline-flex h-9 shrink-0 items-center gap-1.5 rounded-md border border-line bg-surface px-2.5 text-xs font-medium text-fg transition-colors hover:border-line-strong hover:bg-raised"
          >
            <ArrowClockwise size={14} weight="regular" aria-hidden="true" />
            Retry
          </button>
        </div>
      ) : null}

      <div className="overflow-x-auto">
        <table className="w-full min-w-[960px] border-collapse text-left">
          <thead>
            <tr className="h-10 border-b border-line">
              {COLUMNS.map((column) => (
                <th
                  key={column}
                  scope="col"
                  className="px-4 text-[11px] font-semibold tracking-wide text-subtle uppercase"
                >
                  {column}
                </th>
              ))}
              <th scope="col" className="w-8 px-1">
                <span className="sr-only">Open</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {loading && runs.length === 0 ? <SkeletonRows rows={6} /> : null}

            {runs.map((run) => {
              const wake = countdown(run.wake_at, now);
              return (
                <tr
                  key={run.id}
                  onClick={() => onOpenRun(run.id)}
                  className="group h-[56px] cursor-pointer border-b border-line transition-colors last:border-b-0 hover:bg-raised/60"
                >
                  <td className="px-4 align-middle">
                    <StatusBadge status={run.status} isOverdue={run.is_overdue} />
                  </td>

                  <td className="px-4 align-middle">
                    <div className="flex flex-col gap-0.5">
                      <span className="truncate font-mono text-[13.5px] leading-5 font-medium text-fg">
                        {run.workflow}
                      </span>
                      <span className="flex items-center gap-1">
                        <code className="font-mono text-[11.5px] leading-4 text-subtle" title={run.id}>
                          {compactId(run.id)}
                        </code>
                        <button
                          type="button"
                          onClick={(event) => {
                            event.stopPropagation();
                            onCopy(run.id, 'Run ID copied');
                          }}
                          className="rounded p-0.5 text-subtle opacity-0 transition-opacity group-hover:opacity-100 hover:text-fg focus-visible:opacity-100"
                          aria-label={`Copy run ID ${run.id}`}
                          title="Copy full run ID"
                        >
                          <Copy size={14} weight="regular" aria-hidden="true" />
                        </button>
                      </span>
                    </div>
                  </td>

                  <td className="px-4 align-middle">
                    <AttributeChips attributes={run.attributes} onSelect={onAddAttribute} />
                  </td>

                  <td className="px-4 align-middle whitespace-nowrap">
                    {run.wake_at ? (
                      <span
                        className={cn(
                          'sw-num font-mono text-[12.5px]',
                          wake.isOverdue
                            ? 'text-orange-600 dark:text-orange-400'
                            : wake.isImminent
                              ? 'text-amber-600 dark:text-amber-400'
                              : 'text-muted',
                        )}
                        title={run.wake_at}
                      >
                        {wake.label}
                      </span>
                    ) : (
                      <span className="text-xs text-subtle">—</span>
                    )}
                  </td>

                  <td className="px-4 align-middle whitespace-nowrap">
                    <span className="sw-num font-mono text-[12.5px] text-muted" title={run.created_at}>
                      {relativeTime(run.created_at, now)}
                    </span>
                  </td>

                  <td className="px-4 align-middle whitespace-nowrap">
                    <span className="sw-num font-mono text-[12.5px] text-muted">
                      {formatDuration(run.duration_ms)}
                    </span>
                  </td>

                  <td className="px-1 align-middle">
                    <CaretRight
                      size={16}
                      weight="regular"
                      className="text-subtle opacity-0 transition-opacity group-hover:opacity-100"
                      aria-hidden="true"
                    />
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>

      {!loading && runs.length === 0 && !error ? (
        <div className="flex flex-col items-center gap-2 px-4 py-16 text-center">
          <span className="flex h-10 w-10 items-center justify-center rounded-md border border-line bg-raised text-subtle">
            <Tray size={18} weight="regular" aria-hidden="true" />
          </span>
          <p className="text-sm font-medium text-fg">
            {filtered ? 'No runs match these filters' : 'No workflow runs yet'}
          </p>
          <p className="max-w-sm text-[13px] leading-5 text-subtle">
            {filtered
              ? 'Try clearing the status, workflow or attribute filters.'
              : 'Runs appear here as soon as a workflow is dispatched from your Laravel application.'}
          </p>
        </div>
      ) : null}

      <div className="flex h-[52px] items-center justify-between gap-2 border-t border-line px-4">
        <p className="sw-num text-xs text-subtle">
          {loading && runs.length > 0 ? (
            <span>Refreshing…</span>
          ) : (
            <>
              Showing <span className="font-mono text-muted">{runs.length}</span>{' '}
              {runs.length === 1 ? 'run' : 'runs'}
            </>
          )}
        </p>
        {hasMore ? (
          <button
            type="button"
            onClick={onLoadMore}
            disabled={loading}
            className="inline-flex h-9 items-center gap-1.5 rounded-md border border-line bg-surface px-2.5 text-xs font-medium text-fg transition-colors hover:border-line-strong hover:bg-raised disabled:opacity-50"
            title={`Increase the limit up to ${maxLimit}`}
          >
            Load more
            <CaretRight size={12} weight="regular" className="rotate-90" aria-hidden="true" />
          </button>
        ) : null}
      </div>
    </section>
  );
}
