import type { RunFilters, StatsDto } from '../types';
import { cn } from '../utils/format';

type BarItem = {
  key: string;
  label: string;
  count: number | null;
  active: boolean;
  dot: string;
  emphasis: 'none' | 'warn' | 'alert';
  title: string;
  onSelect: () => void;
}

/**
 * One bar, one source of truth: `/api/stats` counts fused with the status
 * filter. Clicking an item filters immediately; no separate KPI row exists.
 */
export function StatusBar({
  stats,
  filters,
  onSelect,
}: {
  stats: StatsDto | null;
  filters: RunFilters;
  onSelect: (patch: Partial<RunFilters>) => void;
}) {
  const truncated = stats?.truncated === true;
  const sampled = stats?.sampled_limit_per_status ?? 0;
  const countHint = (label: string) =>
    truncated
      ? `${label} is a floor: counts are sampled at ${sampled} runs per status.`
      : `Filter by ${label.toLowerCase()}`;

  const items: BarItem[] = [
    {
      key: 'all',
      label: 'All',
      count: stats?.total ?? null,
      active: filters.status === null && !filters.overdue,
      dot: 'bg-fg/45',
      emphasis: 'none',
      title: 'Show every run',
      onSelect: () => onSelect({ status: null, overdue: false }),
    },
    {
      key: 'running',
      label: 'Running',
      count: stats?.running ?? null,
      active: filters.status === 'running',
      dot: 'bg-sky-500',
      emphasis: 'none',
      title: countHint('Running'),
      onSelect: () => onSelect({ status: 'running', overdue: false }),
    },
    {
      key: 'waiting',
      label: 'Waiting',
      count: stats?.waiting ?? null,
      active: filters.status === 'waiting',
      dot: 'bg-zinc-400 dark:bg-zinc-600',
      emphasis: 'none',
      title: countHint('Waiting'),
      onSelect: () => onSelect({ status: 'waiting', overdue: false }),
    },
    {
      key: 'pending',
      label: 'Pending',
      count: stats?.pending ?? null,
      active: filters.status === 'pending',
      dot: 'bg-zinc-400 dark:bg-zinc-600',
      emphasis: 'none',
      title: countHint('Pending'),
      onSelect: () => onSelect({ status: 'pending', overdue: false }),
    },
    {
      key: 'overdue',
      label: 'Overdue',
      count: stats?.overdue ?? null,
      active: filters.overdue,
      dot: (stats?.overdue ?? 0) > 0 ? 'bg-orange-500' : 'bg-zinc-400 dark:bg-zinc-600',
      emphasis: (stats?.overdue ?? 0) > 0 ? 'warn' : 'none',
      title:
        filters.overdue
          ? 'Clear the overdue filter'
          : 'Runs past their wake deadline',
      onSelect: () =>
        onSelect({ overdue: !filters.overdue, status: null }),
    },
    {
      key: 'failed',
      label: 'Failed',
      count: stats?.failed ?? null,
      active: filters.status === 'failed',
      dot: (stats?.failed ?? 0) > 0 ? 'bg-rose-500' : 'bg-zinc-400 dark:bg-zinc-600',
      emphasis: (stats?.failed ?? 0) > 0 ? 'alert' : 'none',
      title: countHint('Failed'),
      onSelect: () => onSelect({ status: 'failed', overdue: false }),
    },
    {
      key: 'completed',
      label: 'Completed',
      count: stats?.completed ?? null,
      active: filters.status === 'completed',
      dot: 'bg-emerald-500/80',
      emphasis: 'none',
      title: countHint('Completed'),
      onSelect: () => onSelect({ status: 'completed', overdue: false }),
    },
    {
      key: 'cancelled',
      label: 'Cancelled',
      count: stats?.cancelled ?? null,
      active: filters.status === 'cancelled',
      dot: 'bg-zinc-400 dark:bg-zinc-600',
      emphasis: 'none',
      title: countHint('Cancelled'),
      onSelect: () => onSelect({ status: 'cancelled', overdue: false }),
    },
  ];

  return (
    <section
      className="overflow-hidden rounded-lg border border-line bg-surface"
      aria-label="Run status filters"
    >
      <div className="flex items-stretch divide-x divide-line overflow-x-auto">
        {items.map((item) => (
          <button
            key={item.key}
            type="button"
            onClick={item.onSelect}
            aria-pressed={item.active}
            title={item.title}
            className={cn(
              'relative flex h-[54px] min-w-[144px] flex-1 items-center justify-between gap-2 px-4 text-left transition-colors',
              item.active ? 'bg-raised' : 'hover:bg-raised/60',
            )}
          >
            <span className="flex min-w-0 items-center gap-2">
              <span
                className={cn('h-2 w-2 shrink-0 rounded-full', item.dot)}
                aria-hidden="true"
              />
              <span
                className={cn(
                  'truncate text-[13px] font-medium',
                  item.active
                    ? 'text-fg'
                    : item.emphasis === 'alert'
                      ? 'text-rose-600 dark:text-rose-400'
                      : item.emphasis === 'warn'
                        ? 'text-orange-600 dark:text-orange-400'
                        : 'text-muted',
                )}
              >
                {item.label}
              </span>
            </span>

            <span className="flex items-baseline gap-0.5">
              <span
                className={cn(
                  'sw-num font-mono text-[13px] font-semibold tabular-nums',
                  item.active
                    ? 'text-fg'
                    : item.emphasis === 'alert'
                      ? 'text-rose-600 dark:text-rose-400'
                      : item.emphasis === 'warn'
                        ? 'text-orange-600 dark:text-orange-400'
                        : 'text-fg',
                )}
              >
                {item.count === null ? '—' : item.count.toLocaleString()}
              </span>
              {truncated && item.count !== null ? (
                <span
                  className="font-mono text-[11px] leading-none text-subtle"
                  title={`Sampled at ${sampled} runs per status — the store may hold more.`}
                  aria-hidden="true"
                >
                  +
                </span>
              ) : null}
            </span>

            {item.active ? (
              <span
                className="absolute inset-x-0 bottom-0 h-0.5 bg-accent"
                aria-hidden="true"
              />
            ) : null}
          </button>
        ))}
      </div>
    </section>
  );
}
