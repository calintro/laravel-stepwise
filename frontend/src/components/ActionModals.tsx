import { useEffect, useRef, useState, type ButtonHTMLAttributes, type ReactNode } from 'react';
import { ArrowClockwise, BellRinging, Broom, Play, Warning, X } from '@phosphor-icons/react';
import type { ResumeTemplate, RunDetail, RunSummary } from '../types';
import { cn, compactId, formatJson, parseJsonInput, resolveResumePrefill } from '../utils/format';

/** One-click primitive payloads; most `wait_for` answers are one of these. */
const QUICK_SNIPPETS: Array<{ label: string; text: string }> = [
  { label: '{}', text: '{}' },
  { label: '{"approved": true}', text: '{ "approved": true }' },
  { label: 'true', text: 'true' },
  { label: '"ok"', text: '"ok"' },
  { label: 'null', text: 'null' },
];

const PRUNE_PRESETS: Array<{ label: string; hours: number }> = [
  { label: '24h', hours: 24 },
  { label: '7d', hours: 168 },
  { label: '30d', hours: 720 },
];

const PRUNE_MIN_HOURS = 1;
const PRUNE_MAX_HOURS = 87_600;

export function ModalShell({
  title,
  subtitle,
  icon,
  tone = 'default',
  onClose,
  children,
  footer,
  widthClass = 'max-w-lg',
}: {
  title: string;
  subtitle?: ReactNode;
  icon?: ReactNode;
  tone?: 'default' | 'danger';
  onClose: () => void;
  children: ReactNode;
  footer: ReactNode;
  widthClass?: string;
}) {
  const panel = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const previouslyFocused = document.activeElement as HTMLElement | null;
    const focusTarget = panel.current?.querySelector<HTMLElement>(
      'textarea, select, input, button[data-autofocus], button',
    );
    focusTarget?.focus();
    return () => previouslyFocused?.focus?.();
  }, []);

  return (
    <div
      className="sw-fade-in fixed inset-0 z-50 flex items-start justify-center overflow-y-auto bg-black/50 p-4 pt-[12vh] backdrop-blur-sm"
      role="dialog"
      aria-modal="true"
      aria-label={title}
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        ref={panel}
        className={cn(
          'w-full overflow-hidden rounded-lg border border-line bg-surface shadow-[0_8px_24px_rgba(0,0,0,0.24)]',
          widthClass,
        )}
      >
        <div className="flex items-start gap-2 border-b border-line px-6 py-4">
          <span
            className={cn(
              'flex h-7 w-7 shrink-0 items-center justify-center rounded-md border',
              tone === 'danger'
                ? 'border-rose-500/30 text-rose-600 dark:text-rose-400'
                : 'border-line text-muted',
            )}
          >
            {icon}
          </span>
          <div className="min-w-0 flex-1">
            <h2 className="text-[15px] font-semibold text-fg">{title}</h2>
            {subtitle ? (
              <p className="mt-1 truncate font-mono text-xs text-muted">{subtitle}</p>
            ) : null}
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded p-1 text-subtle transition-colors hover:bg-raised hover:text-fg"
            aria-label="Close dialog"
          >
            <X size={16} weight="regular" aria-hidden="true" />
          </button>
        </div>

        <div className="px-6 py-4">{children}</div>

        <div className="flex items-center justify-end gap-2 border-t border-line bg-raised/40 px-6 py-4">
          {footer}
        </div>
      </div>
    </div>
  );
}

function Button({
  variant = 'ghost',
  className,
  children,
  ...rest
}: {
  variant?: 'primary' | 'danger' | 'ghost';
} & ButtonHTMLAttributes<HTMLButtonElement>) {
  const styles: Record<string, string> = {
    primary: 'border-transparent bg-fg text-canvas hover:opacity-90',
    danger: 'border-transparent bg-rose-600 text-white hover:bg-rose-500',
    ghost: 'border-line bg-surface text-fg hover:border-line-strong hover:bg-raised',
  };
  return (
    <button
      {...rest}
      className={cn(
        'inline-flex h-9 items-center gap-1.5 rounded-md border px-3.5 text-[13px] font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-50',
        styles[variant],
        className,
      )}
    >
      {children}
    </button>
  );
}

function BusyLabel({ busy, label, busyLabel }: { busy: boolean; label: string; busyLabel: string }) {
  return <>{busy ? busyLabel : label}</>;
}

export function RetryModal({
  run,
  busy,
  onClose,
  onConfirm,
}: {
  run: RunSummary | RunDetail;
  busy: boolean;
  onClose: () => void;
  onConfirm: () => void;
}) {
  return (
    <ModalShell
      title="Retry workflow run"
      subtitle={`${run.workflow} · ${compactId(run.id)}`}
      icon={<ArrowClockwise size={14} weight="regular" aria-hidden="true" />}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose} disabled={busy}>
            Cancel
          </Button>
          <Button variant="primary" onClick={onConfirm} disabled={busy} data-autofocus>
            <BusyLabel busy={busy} label="Retry run" busyLabel="Retrying…" />
          </Button>
        </>
      }
    >
      <p className="text-[13px] leading-5.5 text-muted">
        The run is re-queued from its current step. Completed steps are not replayed; the failed
        entry is attempted again with its retry counter incremented.
      </p>
      <dl className="mt-4 grid grid-cols-2 gap-2 font-mono text-xs">
        <div className="rounded-md border border-line bg-raised px-2 py-1">
          <dt className="text-[11px] tracking-wide text-subtle uppercase">Run</dt>
          <dd className="truncate text-fg" title={run.id}>
            {run.id}
          </dd>
        </div>
        <div className="rounded-md border border-line bg-raised px-2 py-1">
          <dt className="text-[11px] tracking-wide text-subtle uppercase">Status</dt>
          <dd className="text-fg">{run.status}</dd>
        </div>
      </dl>
    </ModalShell>
  );
}

export function CancelModal({
  run,
  busy,
  onClose,
  onConfirm,
}: {
  run: RunSummary | RunDetail;
  busy: boolean;
  onClose: () => void;
  onConfirm: (reason: string) => void;
}) {
  const [reason, setReason] = useState('');

  return (
    <ModalShell
      title="Cancel workflow run"
      subtitle={`${run.workflow} · ${compactId(run.id)}`}
      icon={<Warning size={14} weight="regular" aria-hidden="true" />}
      tone="danger"
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose} disabled={busy}>
            Keep running
          </Button>
          <Button variant="danger" onClick={() => onConfirm(reason)} disabled={busy}>
            <BusyLabel busy={busy} label="Cancel run" busyLabel="Cancelling…" />
          </Button>
        </>
      }
    >
      <p className="text-[13px] leading-5.5 text-muted">
        Cancelling marks the run as <span className="font-mono text-fg">cancelled</span> and stops
        further step execution. The reason is stored with the run for auditability.
      </p>
      <label className="mt-4 block">
        <span className="mb-2 block text-[11.5px] font-semibold tracking-wide text-muted uppercase">
          Reason <span className="font-normal text-subtle normal-case">(optional)</span>
        </span>
        <textarea
          value={reason}
          onChange={(event) => setReason(event.target.value)}
          rows={3}
          placeholder="e.g. superseded by a manual reconciliation"
          className="w-full resize-y rounded-md border border-line bg-canvas px-2.5 py-2 font-mono text-[13px] leading-5.5 text-fg placeholder:text-subtle focus:border-line-strong focus:outline-none"
        />
      </label>
    </ModalShell>
  );
}

export function ResumeModal({
  run,
  initialToken,
  resumeTemplates,
  busy,
  onClose,
  onConfirm,
}: {
  run: RunDetail;
  initialToken: string | null;
  resumeTemplates: ResumeTemplate[];
  busy: boolean;
  onClose: () => void;
  onConfirm: (token: string, value: unknown) => void;
}) {
  const tokens = run.waiting_tokens.length > 0 ? run.waiting_tokens : [''];
  const [token, setToken] = useState(initialToken ?? tokens[0] ?? '');
  const [draft, setDraft] = useState('{}');
  const [prefillLabel, setPrefillLabel] = useState<string | null>(null);
  const parsed = parseJsonInput(draft);

  // Opening the dialog or switching token re-derives the draft: configured
  // template first, then what was last accepted for this token shape.
  useEffect(() => {
    const prefill = resolveResumePrefill(token, resumeTemplates);
    setDraft(prefill.draft);
    setPrefillLabel(prefill.label);
  }, [token, resumeTemplates]);

  const formatDraft = () => {
    const result = parseJsonInput(draft);
    if (result.ok) setDraft(formatJson(result.value));
  };

  const canSubmit = token.trim() !== '' && parsed.ok && !busy;

  return (
    <ModalShell
      title="Resume waiting run"
      subtitle={`${run.workflow} · ${compactId(run.id)}`}
      icon={<Play size={14} weight="regular" aria-hidden="true" />}
      widthClass="max-w-xl"
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose} disabled={busy}>
            Close
          </Button>
          <Button
            variant="primary"
            disabled={!canSubmit}
            onClick={() => {
              if (parsed.ok) onConfirm(token.trim(), parsed.value);
            }}
          >
            <BusyLabel busy={busy} label="Resume run" busyLabel="Resuming…" />
          </Button>
        </>
      }
    >
      <div className="space-y-4">
        <div>
          <label className="block">
            <span className="mb-2 block text-[11.5px] font-semibold tracking-wide text-muted uppercase">
              Wait token
            </span>
            {run.waiting_tokens.length > 1 ? (
              <select
                value={token}
                onChange={(event) => setToken(event.target.value)}
                className="h-9 w-full rounded-md border border-line bg-canvas px-2.5 font-mono text-[13px] text-fg focus:border-line-strong focus:outline-none"
              >
                {run.waiting_tokens.map((candidate) => (
                  <option key={candidate} value={candidate}>
                    {candidate}
                  </option>
                ))}
              </select>
            ) : (
              <input
                value={token}
                onChange={(event) => setToken(event.target.value)}
                placeholder="wait_for token"
                className="h-9 w-full rounded-md border border-line bg-canvas px-2.5 font-mono text-[13px] text-fg placeholder:text-subtle focus:border-line-strong focus:outline-none"
              />
            )}
          </label>
          {prefillLabel ? (
            <p className="mt-2 truncate">
              <span
                className="inline-flex max-w-full items-center gap-1 rounded border border-line bg-raised px-1.5 py-0.5 font-mono text-[11px] leading-4 text-muted"
                title={prefillLabel}
              >
                {prefillLabel}
              </span>
            </p>
          ) : null}
        </div>

        <div>
          <div className="mb-2 flex items-center justify-between">
            <span className="text-[11.5px] font-semibold tracking-wide text-muted uppercase">
              Value (JSON)
            </span>
            <span className="flex items-center gap-2">
              <span
                className={cn(
                  'inline-flex items-center gap-1 rounded border px-1 text-[11px] leading-4 font-medium',
                  parsed.ok
                    ? 'border-emerald-500/30 text-emerald-700 dark:text-emerald-300'
                    : 'border-rose-500/35 text-rose-700 dark:text-rose-300',
                )}
              >
                <span
                  className={cn(
                    'h-1.5 w-1.5 rounded-full',
                    parsed.ok ? 'bg-emerald-500' : 'bg-rose-500',
                  )}
                  aria-hidden="true"
                />
                {parsed.ok ? 'valid JSON' : 'invalid JSON'}
              </span>
              <button
                type="button"
                onClick={formatDraft}
                disabled={!parsed.ok}
                className="h-7 rounded border border-line bg-surface px-2 text-[11px] font-medium text-muted transition-colors hover:border-line-strong hover:text-fg disabled:opacity-40"
              >
                Format
              </button>
            </span>
          </div>

          <div className="mb-2 flex flex-wrap items-center gap-1">
            <span className="mr-1 text-[11px] text-subtle">Quick fill</span>
            {QUICK_SNIPPETS.map((snippet) => (
              <button
                key={snippet.label}
                type="button"
                onClick={() => setDraft(snippet.text)}
                title={`Insert ${snippet.text}`}
                className="h-7 rounded border border-line bg-surface px-2 font-mono text-[11px] leading-4 text-muted transition-colors hover:border-line-strong hover:text-fg"
              >
                {snippet.label}
              </button>
            ))}
          </div>

          <textarea
            value={draft}
            onChange={(event) => setDraft(event.target.value)}
            rows={8}
            spellCheck={false}
            className={cn(
              'w-full resize-y rounded-md border bg-canvas px-2.5 py-2 font-mono text-[13px] leading-5.5 text-fg focus:outline-none',
              parsed.ok ? 'border-line focus:border-line-strong' : 'border-rose-500/50',
            )}
          />
          {parsed.ok ? (
            <p className="mt-2 text-xs text-subtle">
              The decoded value is handed to the waiting{' '}
              <span className="font-mono">wait_for</span> call.
            </p>
          ) : (
            <p className="mt-2 font-mono text-xs text-rose-600 dark:text-rose-400">
              {parsed.error}
            </p>
          )}
        </div>
      </div>
    </ModalShell>
  );
}

export function RecoverModal({
  overdue,
  busy,
  onClose,
  onConfirm,
}: {
  overdue: number;
  busy: boolean;
  onClose: () => void;
  onConfirm: () => void;
}) {
  return (
    <ModalShell
      title="Wake overdue runs"
      subtitle="workflow:recover"
      icon={<BellRinging size={14} weight="regular" aria-hidden="true" />}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose} disabled={busy}>
            Cancel
          </Button>
          <Button variant="primary" onClick={onConfirm} disabled={busy} data-autofocus>
            <BusyLabel
              busy={busy}
              label={`Wake ${overdue} ${overdue === 1 ? 'run' : 'runs'}`}
              busyLabel="Waking…"
            />
          </Button>
        </>
      }
    >
      <p className="text-[13px] leading-5.5 text-muted">
        The <span className="font-mono text-fg">workflow:recover</span> command re-enqueues every
        run whose wake deadline has already passed, so overdue waits are re-evaluated against the
        current clock instead of waiting for the next scheduler tick.
      </p>
      <p className="mt-3 text-[13px] leading-5.5 text-muted">
        <span className="font-mono text-orange-600 dark:text-orange-400">{overdue}</span>{' '}
        {overdue === 1 ? 'run is' : 'runs are'} overdue right now. Running and healthy waiting runs
        are untouched.
      </p>
    </ModalShell>
  );
}

export function PruneModal({
  busy,
  onClose,
  onConfirm,
}: {
  busy: boolean;
  onClose: () => void;
  onConfirm: (hours: number) => void;
}) {
  const [draft, setDraft] = useState('168');
  const hours = Number.parseInt(draft, 10);
  const valid =
    Number.isInteger(hours) && hours >= PRUNE_MIN_HOURS && hours <= PRUNE_MAX_HOURS;

  return (
    <ModalShell
      title="Prune finished runs"
      subtitle="workflow:prune"
      icon={<Broom size={14} weight="regular" aria-hidden="true" />}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose} disabled={busy}>
            Cancel
          </Button>
          <Button
            variant="danger"
            disabled={!valid || busy}
            onClick={() => {
              if (valid) onConfirm(hours);
            }}
            data-autofocus
          >
            <BusyLabel busy={busy} label="Prune finished runs" busyLabel="Pruning…" />
          </Button>
        </>
      }
    >
      <div className="flex flex-wrap items-center gap-2">
        {PRUNE_PRESETS.map((preset) => (
          <button
            key={preset.label}
            type="button"
            onClick={() => setDraft(String(preset.hours))}
            aria-pressed={hours === preset.hours}
            className={cn(
              'h-8 rounded-md border px-3 font-mono text-xs transition-colors',
              hours === preset.hours
                ? 'border-fg/25 bg-raised text-fg'
                : 'border-line bg-surface text-muted hover:border-line-strong hover:text-fg',
            )}
          >
            {preset.label}
          </button>
        ))}

        <label className="ml-auto flex items-center gap-2 text-xs text-muted">
          <span>Older than</span>
          <input
            type="number"
            min={PRUNE_MIN_HOURS}
            max={PRUNE_MAX_HOURS}
            step={1}
            value={draft}
            onChange={(event) => setDraft(event.target.value)}
            className={cn(
              'sw-num h-9 w-24 rounded-md border bg-canvas px-2 text-right font-mono text-[13px] text-fg focus:outline-none',
              valid ? 'border-line focus:border-line-strong' : 'border-rose-500/60',
            )}
            aria-label="Prune runs finished more than this many hours ago"
          />
          <span>hours</span>
        </label>
      </div>

      {!valid ? (
        <p className="mt-2 text-xs text-rose-600 dark:text-rose-400">
          Enter a whole number of hours between {PRUNE_MIN_HOURS} and{' '}
          {PRUNE_MAX_HOURS.toLocaleString('en-US')}.
        </p>
      ) : null}

      <p className="mt-3 text-[13px] leading-5.5 text-muted">
        Deletes completed, failed, and cancelled runs finished more than{' '}
        <span className="font-mono text-fg">{valid ? hours : '—'}h</span> ago. Running and waiting
        runs are untouched.
      </p>
    </ModalShell>
  );
}
