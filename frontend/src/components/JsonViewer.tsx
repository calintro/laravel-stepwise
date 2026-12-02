import { Fragment, useMemo, useState, type ReactNode } from 'react';
import { CaretDown, Check, Copy, ShieldWarning } from '@phosphor-icons/react';
import { cn, copyText, formatJson, isRedacted } from '../utils/format';

const KEY_CLASS = 'text-muted';
const STRING_CLASS = 'text-emerald-700 dark:text-emerald-300';
const NUMBER_CLASS = 'text-amber-700 dark:text-amber-300';
const BOOLEAN_CLASS = 'text-sky-700 dark:text-sky-300';
const NULL_CLASS = 'text-subtle italic';
const PUNCT_CLASS = 'text-subtle';

function StringToken({ value }: { value: string }) {
  const redacted = isRedacted(value);
  return (
    <span className="inline-flex flex-wrap items-center gap-1">
      <span className={cn(STRING_CLASS, redacted && 'opacity-70')}>&quot;{value}&quot;</span>
      {redacted ? (
        <span
          className="inline-flex items-center gap-1 rounded border border-line bg-raised px-1 py-px text-[10px] leading-4 font-semibold tracking-wide text-muted uppercase"
          title="This value was redacted by the Stepwise redaction policy"
        >
          <ShieldWarning size={10} weight="regular" aria-hidden="true" />
          redacted
        </span>
      ) : null}
    </span>
  );
}

function renderValue(value: unknown, depth: number): ReactNode {
  const pad = (level: number) => '  '.repeat(level);

  if (value === null || value === undefined) {
    return <span className={NULL_CLASS}>null</span>;
  }
  switch (typeof value) {
    case 'string':
      return <StringToken value={value} />;
    case 'number':
    case 'bigint':
      return <span className={NUMBER_CLASS}>{String(value)}</span>;
    case 'boolean':
      return <span className={BOOLEAN_CLASS}>{String(value)}</span>;
    default:
      break;
  }

  if (Array.isArray(value)) {
    if (value.length === 0) return <span className={PUNCT_CLASS}>[]</span>;
    return (
      <>
        <span className={PUNCT_CLASS}>[</span>
        {value.map((item, index) => (
          <Fragment key={index}>
            {'\n'}
            {pad(depth + 1)}
            {renderValue(item, depth + 1)}
            {index < value.length - 1 ? <span className={PUNCT_CLASS}>,</span> : null}
          </Fragment>
        ))}
        {'\n'}
        {pad(depth)}
        <span className={PUNCT_CLASS}>]</span>
      </>
    );
  }

  if (typeof value === 'object') {
    const entries = Object.entries(value as Record<string, unknown>);
    if (entries.length === 0) return <span className={PUNCT_CLASS}>{'{}'}</span>;
    return (
      <>
        <span className={PUNCT_CLASS}>{'{'}</span>
        {entries.map(([key, item], index) => (
          <Fragment key={key}>
            {'\n'}
            {pad(depth + 1)}
            <span className={KEY_CLASS}>&quot;{key}&quot;</span>
            <span className={PUNCT_CLASS}>: </span>
            {renderValue(item, depth + 1)}
            {index < entries.length - 1 ? <span className={PUNCT_CLASS}>,</span> : null}
          </Fragment>
        ))}
        {'\n'}
        {pad(depth)}
        <span className={PUNCT_CLASS}>{'}'}</span>
      </>
    );
  }

  return <span className="text-muted">{String(value)}</span>;
}

export type JsonViewerProps = {
  value: unknown;
  title?: string;
  /** Rendered collapsed when false. */
  defaultOpen?: boolean;
  collapsible?: boolean;
  /** Extra nodes on the right of the toolbar (e.g. badges). */
  actions?: ReactNode;
  className?: string;
  maxHeightClass?: string;
  onCopied?: (ok: boolean) => void;
}

export function JsonViewer({
  value,
  title = 'JSON',
  defaultOpen = true,
  collapsible = true,
  actions,
  className,
  maxHeightClass = 'max-h-96',
  onCopied,
}: JsonViewerProps) {
  const [open, setOpen] = useState(defaultOpen);
  const [copied, setCopied] = useState(false);
  const text = useMemo(() => formatJson(value), [value]);
  const empty = text === '' || text === 'null' || text === '{}' || text === '[]' || text === '""';

  const handleCopy = async () => {
    const ok = await copyText(text);
    onCopied?.(ok);
    if (ok) {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1_400);
    }
  };

  return (
    <div className={cn('overflow-hidden rounded-md border border-line bg-canvas', className)}>
      <div className="flex h-9 items-center gap-2 border-b border-line px-4">
        {collapsible ? (
          <button
            type="button"
            onClick={() => setOpen((previous) => !previous)}
            className="inline-flex items-center gap-1.5 rounded text-[11.5px] font-semibold tracking-wide text-muted uppercase transition-colors hover:text-fg"
            aria-expanded={open}
          >
            <CaretDown
              size={12}
              weight="regular"
              className={cn('transition-transform', open ? '' : '-rotate-90')}
              aria-hidden="true"
            />
            {title}
          </button>
        ) : (
          <span className="text-[11.5px] font-semibold tracking-wide text-muted uppercase">
            {title}
          </span>
        )}
        <span className="ml-auto flex items-center gap-2">
          {actions}
          <button
            type="button"
            onClick={handleCopy}
            className="inline-flex h-7 items-center gap-1 rounded border border-line bg-surface px-2 text-[11px] font-medium text-muted transition-colors hover:border-line-strong hover:text-fg"
            title="Copy JSON"
          >
            {copied ? (
              <Check size={12} weight="regular" className="text-emerald-500" aria-hidden="true" />
            ) : (
              <Copy size={12} weight="regular" aria-hidden="true" />
            )}
            {copied ? 'Copied' : 'Copy'}
          </button>
        </span>
      </div>

      {open ? (
        empty ? (
          <p className="px-4 py-3 text-[13px] text-subtle">No payload recorded.</p>
        ) : (
          <pre
            className={cn(
              'overflow-auto px-4 py-3 font-mono text-[13px] leading-5.5 whitespace-pre text-fg',
              maxHeightClass,
            )}
          >
            <code>{renderValue(value ?? null, 0)}</code>
          </pre>
        )
      ) : null}
    </div>
  );
}
