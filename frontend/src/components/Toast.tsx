import { useCallback, useEffect, useRef, useState } from 'react';
import type { Icon } from '@phosphor-icons/react';
import { CheckCircle, Info, X, XCircle } from '@phosphor-icons/react';
import type { ToastMessage, ToastTone } from '../types';
import { cn } from '../utils/format';

export type ToastApi = {
  toasts: ToastMessage[];
  push: (tone: ToastTone, title: string, detail?: string) => void;
  dismiss: (id: number) => void;
}

const TOAST_TTL = 4_500;

export function useToasts(): ToastApi {
  const [toasts, setToasts] = useState<ToastMessage[]>([]);
  const nextId = useRef(1);
  const timers = useRef(new Map<number, number>());

  const dismiss = useCallback((id: number) => {
    setToasts((current) => current.filter((toast) => toast.id !== id));
    const timer = timers.current.get(id);
    if (timer !== undefined) {
      window.clearTimeout(timer);
      timers.current.delete(id);
    }
  }, []);

  const push = useCallback(
    (tone: ToastTone, title: string, detail?: string) => {
      const id = nextId.current++;
      setToasts((current) => {
        const next = [...current, { id, tone, title, ...(detail ? { detail } : {}) }];
        return next.slice(-4);
      });
      const timer = window.setTimeout(() => dismiss(id), TOAST_TTL);
      timers.current.set(id, timer);
    },
    [dismiss],
  );

  useEffect(
    () => () => {
      for (const timer of timers.current.values()) window.clearTimeout(timer);
      timers.current.clear();
    },
    [],
  );

  return { toasts, push, dismiss };
}

const TONE_STYLES: Record<ToastTone, { icon: Icon; iconClass: string }> = {
  success: { icon: CheckCircle, iconClass: 'text-emerald-500' },
  error: { icon: XCircle, iconClass: 'text-rose-500' },
  info: { icon: Info, iconClass: 'text-sky-500' },
};

export function ToastStack({
  toasts,
  onDismiss,
}: {
  toasts: ToastMessage[];
  onDismiss: (id: number) => void;
}) {
  if (toasts.length === 0) return null;

  return (
    <div
      className="pointer-events-none fixed right-4 bottom-4 z-50 flex w-[min(24rem,calc(100vw-2rem))] flex-col gap-2"
      role="status"
      aria-live="polite"
    >
      {toasts.map((toast) => {
        const style = TONE_STYLES[toast.tone] ?? TONE_STYLES.info;
        const ToneIcon = style.icon;
        return (
          <div
            key={toast.id}
            className="sw-toast-in pointer-events-auto flex items-start gap-2 rounded-md border border-line bg-surface px-4 py-2 shadow-[0_4px_12px_rgba(0,0,0,0.18)]"
          >
            <ToneIcon
              size={18}
              weight="regular"
              className={cn('mt-px shrink-0', style.iconClass)}
              aria-hidden="true"
            />
            <div className="min-w-0 flex-1">
              <p className="text-[13px] font-medium text-fg">{toast.title}</p>
              {toast.detail ? (
                <p className="mt-1 font-mono text-xs break-words text-muted">{toast.detail}</p>
              ) : null}
            </div>
            <button
              type="button"
              onClick={() => onDismiss(toast.id)}
              className="rounded text-subtle transition-colors hover:text-fg"
              aria-label="Dismiss notification"
            >
              <X size={14} weight="regular" aria-hidden="true" />
            </button>
          </div>
        );
      })}
    </div>
  );
}
