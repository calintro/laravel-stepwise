import { useEffect, useState, type RefObject } from 'react';
import {
  ArrowRight,
  BellRinging,
  Broom,
  MagnifyingGlass,
  Plus,
  X,
} from '@phosphor-icons/react';
import type { RunFilters } from '../types';
import { cn, hasActiveFilters, isRunId, splitAttribute } from '../utils/format';

const LIMIT_CHOICES = [25, 50, 100, 200];

export function FilterBar({
  filters,
  workflows,
  defaultLimit,
  maxLimit,
  onChange,
  onClear,
  onOpenRunId,
  overdueCount,
  canMutate,
  onWakeOverdue,
  onPrune,
  workflowInputRef,
}: {
  filters: RunFilters;
  workflows: string[];
  defaultLimit: number;
  maxLimit: number;
  onChange: (patch: Partial<RunFilters>) => void;
  onClear: () => void;
  onOpenRunId: (id: string) => void;
  overdueCount: number;
  canMutate: boolean;
  onWakeOverdue: () => void;
  onPrune: () => void;
  workflowInputRef?: RefObject<HTMLInputElement | null>;
}) {
  const [attributeDraft, setAttributeDraft] = useState('');
  const [invalid, setInvalid] = useState(false);
  // The workflow box is also a run-ID jump target, so it keeps a local draft:
  // pasted IDs must never reach the URL as a `workflow` filter.
  const [workflowDraft, setWorkflowDraft] = useState(filters.workflow);
  const active = hasActiveFilters(filters, defaultLimit);

  useEffect(() => {
    setWorkflowDraft(filters.workflow);
  }, [filters.workflow]);

  const runId = isRunId(workflowDraft) ? workflowDraft.trim() : null;

  const commitAttribute = () => {
    const parsed = splitAttribute(attributeDraft);
    if (!parsed) {
      setInvalid(true);
      window.setTimeout(() => setInvalid(false), 1_200);
      return;
    }
    const next = `${parsed.key}=${parsed.value}`;
    if (!filters.attributes.includes(next)) {
      onChange({ attributes: [...filters.attributes, next] });
    }
    setAttributeDraft('');
  };

  const limits = LIMIT_CHOICES.filter((value) => value <= maxLimit);
  if (!limits.includes(filters.limit) && filters.limit <= maxLimit) limits.push(filters.limit);
  limits.sort((a, b) => a - b);

  return (
    <section className="rounded-lg border border-line bg-surface">
      <div className="flex flex-wrap items-center gap-2 p-4">
        <div className="relative min-w-[12rem] flex-1">
          <MagnifyingGlass
            size={15}
            weight="regular"
            className="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-subtle"
            aria-hidden="true"
          />
          <input
            ref={workflowInputRef}
            value={workflowDraft}
            onChange={(event) => {
              const value = event.target.value;
              setWorkflowDraft(value);
              // A full UUID is a jump target, not a workflow filter.
              if (isRunId(value)) return;
              onChange({ workflow: value });
            }}
            onKeyDown={(event) => {
              if (event.key === 'Enter' && runId !== null) {
                event.preventDefault();
                onOpenRunId(runId);
              }
              if (event.key === 'Escape' && workflowDraft !== filters.workflow) {
                setWorkflowDraft(filters.workflow);
                event.stopPropagation();
              }
            }}
            list="stepwise-workflow-options"
            placeholder="Filter by workflow or paste Run ID…"
            spellCheck={false}
            className={cn(
              'h-9 w-full rounded-md border border-line bg-canvas pl-9 font-mono text-[13px] text-fg placeholder:font-sans placeholder:text-subtle focus:border-line-strong focus:outline-none',
              runId !== null ? 'pr-[6.5rem]' : 'pr-8',
            )}
            aria-label="Filter by workflow or run ID"
          />
          <datalist id="stepwise-workflow-options">
            {workflows.map((workflow) => (
              <option key={workflow} value={workflow} />
            ))}
          </datalist>
          {runId !== null ? (
            <button
              type="button"
              onClick={() => onOpenRunId(runId)}
              className="absolute top-1/2 right-1.5 inline-flex h-7 -translate-y-1/2 items-center gap-1 rounded border border-line bg-raised px-2 text-[11px] font-medium text-fg transition-colors hover:border-line-strong"
              title="Open this run"
            >
              Open run
              <ArrowRight size={10} weight="bold" aria-hidden="true" />
            </button>
          ) : workflowDraft !== '' ? (
            <button
              type="button"
              onClick={() => {
                setWorkflowDraft('');
                onChange({ workflow: '' });
              }}
              className="absolute top-1/2 right-2 -translate-y-1/2 rounded text-subtle transition-colors hover:text-fg"
              aria-label="Clear workflow filter"
            >
              <X size={14} weight="regular" aria-hidden="true" />
            </button>
          ) : (
            <kbd className="pointer-events-none absolute top-1/2 right-2 -translate-y-1/2 rounded border border-line px-1 font-mono text-[11px] leading-4 text-subtle">
              /
            </kbd>
          )}
        </div>

        <div className="relative min-w-[14rem] flex-1">
          <Plus
            size={15}
            weight="regular"
            className="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-subtle"
            aria-hidden="true"
          />
          <input
            value={attributeDraft}
            onChange={(event) => setAttributeDraft(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter') {
                event.preventDefault();
                commitAttribute();
              }
              if (event.key === 'Escape') {
                setAttributeDraft('');
                event.stopPropagation();
              }
              if (event.key === 'Backspace' && attributeDraft === '' && filters.attributes.length > 0) {
                onChange({ attributes: filters.attributes.slice(0, -1) });
              }
            }}
            placeholder="attribute: key=value ↵"
            spellCheck={false}
            className={cn(
              'h-9 w-full rounded-md border bg-canvas pr-2 pl-9 font-mono text-[13px] text-fg placeholder:font-sans placeholder:text-subtle focus:outline-none',
              invalid ? 'border-rose-500/60' : 'border-line focus:border-line-strong',
            )}
            aria-label="Add an attribute filter, format key=value"
          />
        </div>

        <label className="flex items-center gap-2 text-[12.5px] text-muted">
          <span className="hidden sm:inline">Rows</span>
          <select
            value={filters.limit}
            onChange={(event) => onChange({ limit: Number.parseInt(event.target.value, 10) })}
            className="h-9 rounded-md border border-line bg-surface px-2 font-mono text-[12.5px] text-fg focus:outline-none"
            title="Rows per page"
            aria-label="Rows per page"
          >
            {limits.map((value) => (
              <option key={value} value={value}>
                {value}
              </option>
            ))}
          </select>
        </label>

        {active ? (
          <button
            type="button"
            onClick={onClear}
            className="inline-flex h-9 items-center gap-1.5 rounded-md border border-line bg-surface px-2.5 text-[12.5px] font-medium text-muted transition-colors hover:border-line-strong hover:text-fg"
          >
            <X size={13} weight="regular" aria-hidden="true" />
            Clear
          </button>
        ) : null}

        {canMutate && overdueCount > 0 ? (
          <button
            type="button"
            onClick={onWakeOverdue}
            className="inline-flex h-9 items-center gap-1.5 rounded-md border border-amber-500/40 bg-amber-500/5 px-2.5 text-[12.5px] font-medium text-amber-700 transition-colors hover:border-amber-500/60 hover:bg-amber-500/10 dark:text-amber-400"
            title="Re-enqueue every overdue run (workflow:recover)"
          >
            <BellRinging size={15} weight="regular" aria-hidden="true" />
            Wake overdue ({overdueCount.toLocaleString()})
          </button>
        ) : null}

        {canMutate ? (
          <button
            type="button"
            onClick={onPrune}
            className="inline-flex h-9 items-center gap-1.5 rounded-md border border-line bg-surface px-2.5 text-[12.5px] font-medium text-muted transition-colors hover:border-line-strong hover:text-fg"
            title="Delete finished runs older than a given age (workflow:prune)"
          >
            <Broom size={15} weight="regular" aria-hidden="true" />
            Prune…
          </button>
        ) : null}
      </div>

      {filters.attributes.length > 0 ? (
        <div className="flex flex-wrap items-center gap-2 border-t border-line px-4 py-2">
          {filters.attributes.map((attribute) => (
            <span
              key={attribute}
              className="inline-flex items-center gap-1 rounded border border-line bg-raised px-2 py-0.5 font-mono text-xs text-muted"
            >
              {attribute}
              <button
                type="button"
                onClick={() =>
                  onChange({
                    attributes: filters.attributes.filter((value) => value !== attribute),
                  })
                }
                className="rounded text-subtle transition-colors hover:text-rose-500"
                aria-label={`Remove attribute filter ${attribute}`}
              >
                <X size={10} weight="regular" aria-hidden="true" />
              </button>
            </span>
          ))}
        </div>
      ) : null}
    </section>
  );
}
