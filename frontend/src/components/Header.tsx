import { ArrowClockwise, Lock, Moon, Sun } from '@phosphor-icons/react';
import type { StepwiseBootstrap, ThemeMode } from '../types';
import { cn } from '../utils/format';

/** Offset steps: three cascading bars, no plate — reads at 16px and at 96px. */
function StepwiseMark({ className }: { className?: string }) {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      className={className}
      aria-hidden="true"
      focusable="false"
    >
      <rect x="3" y="4.5" width="11" height="3.5" rx="1.2" fill="currentColor" />
      <rect
        x="6.5"
        y="10.25"
        width="11"
        height="3.5"
        rx="1.2"
        fill="currentColor"
        fillOpacity="0.72"
      />
      <rect
        x="10"
        y="16"
        width="11"
        height="3.5"
        rx="1.2"
        fill="currentColor"
        fillOpacity="0.42"
      />
    </svg>
  );
}

const ENV_STYLES: Record<string, string> = {
  local: 'border-emerald-500/35 text-emerald-700 dark:text-emerald-400',
  development: 'border-emerald-500/35 text-emerald-700 dark:text-emerald-400',
  testing: 'border-sky-500/35 text-sky-700 dark:text-sky-400',
  staging: 'border-amber-500/40 text-amber-700 dark:text-amber-400',
  production: 'border-rose-500/40 text-rose-700 dark:text-rose-400',
};

const REFRESH_OPTIONS: Array<{ label: string; value: number | null }> = [
  { label: 'Off', value: null },
  { label: '5s', value: 5_000 },
  { label: '15s', value: 15_000 },
  { label: '30s', value: 30_000 },
];

export function Header({
  bootstrap,
  theme,
  onToggleTheme,
  autoRefreshMs,
  onAutoRefreshChange,
  onRefresh,
  refreshing,
  onHome,
}: {
  bootstrap: StepwiseBootstrap;
  theme: ThemeMode;
  onToggleTheme: () => void;
  autoRefreshMs: number | null;
  onAutoRefreshChange: (value: number | null) => void;
  onRefresh: () => void;
  refreshing: boolean;
  lastUpdated: number | null;
  onHome: () => void;
}) {
  const readOnly = bootstrap.readOnly || !bootstrap.canMutate;

  return (
    <header className="sticky top-0 z-30 border-b border-line bg-canvas/90 backdrop-blur-sm">
      <div className="flex h-[60px] w-full items-center gap-4 px-4 sm:px-6 lg:px-8">
        <button
          type="button"
          onClick={onHome}
          className="flex shrink-0 items-center gap-2 text-fg transition-opacity hover:opacity-80"
          title="Stepwise — runs overview"
        >
          <StepwiseMark className="h-[26px] w-[26px] text-fg" />
          <span className="text-base font-semibold tracking-[-0.01em]">Stepwise</span>
        </button>

        <div className="flex min-w-0 items-center gap-2">
          <span
            className={cn(
              'hidden rounded border bg-transparent px-2 py-0.5 font-mono text-[11px] leading-4 tracking-wide uppercase sm:inline',
              ENV_STYLES[bootstrap.environment] ?? 'border-line text-muted',
            )}
            title={`Environment: ${bootstrap.environment}`}
          >
            {bootstrap.environment}
          </span>

          <span
            className="hidden rounded border border-line px-2 py-0.5 font-mono text-[11px] leading-4 text-subtle md:inline"
            title="Console version"
          >
            v{bootstrap.version}
          </span>

          {readOnly ? (
            <span
              className="inline-flex items-center gap-1 rounded border border-line px-2 py-0.5 text-[11px] leading-4 font-medium text-muted"
              title="Mutations are disabled for this environment. Enable Stepwise writes to use Retry, Cancel and Resume."
            >
              <Lock size={13} weight="regular" aria-hidden="true" />
              Read-only
            </span>
          ) : null}
        </div>

        <div className="ml-auto flex shrink-0 items-center gap-2">
          <label className="relative">
            <span className="sr-only">Auto refresh interval</span>
            <select
              value={autoRefreshMs ?? 'off'}
              onChange={(event) => {
                const raw = event.target.value;
                onAutoRefreshChange(raw === 'off' ? null : Number.parseInt(raw, 10));
              }}
              className="h-9 appearance-none rounded-md border border-line bg-surface pr-6 pl-2.5 font-mono text-[12.5px] text-fg transition-colors hover:border-line-strong focus:outline-none"
              title="Auto refresh"
            >
              {REFRESH_OPTIONS.map((option) => (
                <option key={option.label} value={option.value ?? 'off'}>
                  {option.label}
                </option>
              ))}
            </select>
            <svg
              viewBox="0 0 24 24"
              className="pointer-events-none absolute top-1/2 right-2 h-3 w-3 -translate-y-1/2 text-subtle"
              fill="none"
              stroke="currentColor"
              strokeWidth={2}
              aria-hidden="true"
            >
              <path d="m6 9 6 6 6-6" strokeLinecap="round" strokeLinejoin="round" />
            </svg>
          </label>

          <button
            type="button"
            onClick={onRefresh}
            disabled={refreshing}
            className="inline-flex h-9 items-center gap-1.5 rounded-md border border-line bg-surface px-2.5 text-[12.5px] font-medium text-fg transition-colors hover:border-line-strong hover:bg-raised disabled:opacity-60"
            title="Refresh (r)"
          >
            <ArrowClockwise
              size={15}
              weight="regular"
              className={cn('text-muted', refreshing && 'animate-spin')}
              aria-hidden="true"
            />
            <span className="hidden sm:inline">Refresh</span>
            <kbd className="rounded border border-line px-1 font-mono text-[11px] leading-4 text-subtle">
              r
            </kbd>
          </button>

          <button
            type="button"
            onClick={onToggleTheme}
            className="inline-flex h-9 w-9 items-center justify-center rounded-md border border-line bg-surface text-muted transition-colors hover:border-line-strong hover:text-fg"
            title={`Switch to ${theme === 'dark' ? 'light' : 'dark'} mode`}
            aria-label={`Switch to ${theme === 'dark' ? 'light' : 'dark'} mode`}
          >
            {theme === 'dark' ? (
              <Sun size={18} weight="regular" aria-hidden="true" />
            ) : (
              <Moon size={18} weight="regular" aria-hidden="true" />
            )}
          </button>
        </div>
      </div>
    </header>
  );
}
