import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { createApi, describeError, loadBootstrap, type StepwiseApi } from './api';
import type {
  RunDetail,
  RunFilters,
  RunSummary,
  StatsDto,
  StepwiseBootstrap,
  ThemeMode,
} from './types';
import { Header } from './components/Header';
import { StatusBar } from './components/StatusBar';
import { FilterBar } from './components/FilterBar';
import { RunsTable } from './components/RunsTable';
import { RunDetailView } from './components/RunDetailView';
import {
  CancelModal,
  PruneModal,
  RecoverModal,
  ResumeModal,
  RetryModal,
} from './components/ActionModals';
import { ToastStack, useToasts } from './components/Toast';
import {
  buildFilterSearch,
  cn,
  copyText,
  hasActiveFilters,
  readFilters,
  rememberResumeValue,
  useClock,
  usePolling,
} from './utils/format';

const THEME_KEY = 'stepwise-theme';
const REFRESH_KEY = 'stepwise-refresh-ms';

type Route = { view: 'list'; search: string } | { view: 'detail'; id: string; search: string };

type ModalState =
  | { kind: 'retry' }
  | { kind: 'cancel' }
  | { kind: 'resume'; token: string | null }
  | { kind: 'recover' }
  | { kind: 'prune' }
  | null;

/** `startViewTransition` is not in every lib.dom version yet. */
type ViewTransitionDocument = Document & {
  startViewTransition?: (callback: () => void) => { finished: Promise<void> };
};

function prefersReducedMotion(): boolean {
  return window.matchMedia?.('(prefers-reduced-motion: reduce)').matches === true;
}

function initialTheme(): ThemeMode {
  try {
    const stored = window.localStorage.getItem(THEME_KEY);
    if (stored === 'dark' || stored === 'light') return stored;
  } catch {
    // localStorage unavailable
  }
  return window.matchMedia?.('(prefers-color-scheme: light)').matches ? 'light' : 'dark';
}

function initialRefresh(): number | null {
  try {
    const stored = window.localStorage.getItem(REFRESH_KEY);
    if (stored === null) return null;
    if (stored === 'off') return null;
    const parsed = Number.parseInt(stored, 10);
    return [5_000, 15_000, 30_000].includes(parsed) ? parsed : null;
  } catch {
    return null;
  }
}

function splitLocation(location: string): { pathname: string; search: string } {
  const index = location.indexOf('?');
  if (index === -1) return { pathname: location, search: '' };
  return { pathname: location.slice(0, index), search: location.slice(index + 1) };
}

export function App() {
  const [bootstrap, setBootstrap] = useState<StepwiseBootstrap | null>(null);
  const [location, setLocation] = useState(
    () => `${window.location.pathname}${window.location.search}`,
  );
  const [theme, setTheme] = useState<ThemeMode>(initialTheme);
  const [autoRefreshMs, setAutoRefreshMs] = useState<number | null>(initialRefresh);
  const [tick, setTick] = useState(0);

  const [stats, setStats] = useState<StatsDto | null>(null);
  const [runs, setRuns] = useState<RunSummary[]>([]);
  const [hasMore, setHasMore] = useState(false);
  const [workflows, setWorkflows] = useState<string[]>([]);
  const [listLoading, setListLoading] = useState(false);
  const [listError, setListError] = useState<string | null>(null);

  const [detail, setDetail] = useState<RunDetail | null>(null);
  const [detailLoading, setDetailLoading] = useState(false);
  const [detailError, setDetailError] = useState<string | null>(null);

  const [modal, setModal] = useState<ModalState>(null);
  const [actionBusy, setActionBusy] = useState(false);
  const [lastUpdated, setLastUpdated] = useState<number | null>(null);

  const toast = useToasts();
  const workflowRef = useRef<HTMLInputElement | null>(null);
  const now = useClock(1_000);

  const api: StepwiseApi | null = useMemo(
    () => (bootstrap ? createApi(bootstrap) : null),
    [bootstrap],
  );
  const basePath = bootstrap?.basePath ?? '';
  const canMutate = bootstrap !== null && !bootstrap.readOnly && bootstrap.canMutate;

  const route: Route = useMemo(() => {
    const { pathname, search } = splitLocation(location);
    const prefix = basePath === '' ? '/runs/' : `${basePath}/runs/`;
    if (pathname.startsWith(prefix)) {
      const raw = pathname.slice(prefix.length).replace(/\/+$/, '');
      const id = decodeURIComponent(raw);
      if (id !== '') return { view: 'detail', id, search };
    }
    return { view: 'list', search };
  }, [location, basePath]);

  const defaults = useMemo(
    () => ({
      defaultLimit: bootstrap?.defaultLimit ?? 25,
      maxLimit: bootstrap?.maxLimit ?? 200,
    }),
    [bootstrap],
  );

  const filters = useMemo(() => readFilters(route.search, defaults), [route.search, defaults]);
  const filtersKey = useMemo(() => buildFilterSearch(filters), [filters]);

  const listUrl = useCallback(
    (search: string) => {
      const base = basePath === '' ? '/' : basePath;
      return search !== '' ? `${base}?${search}` : base;
    },
    [basePath],
  );

  const detailUrl = useCallback(
    (id: string, search: string) => {
      const base = basePath === '' ? '' : basePath;
      const suffix = search !== '' ? `?${search}` : '';
      return `${base}/runs/${encodeURIComponent(id)}${suffix}`;
    },
    [basePath],
  );

  const navigate = useCallback((to: string, replace = false) => {
    const current = `${window.location.pathname}${window.location.search}`;
    if (to === current) {
      setLocation(to);
      return;
    }
    if (replace) window.history.replaceState(null, '', to);
    else window.history.pushState(null, '', to);
    setLocation(to);
  }, []);

  // --- bootstrap ---------------------------------------------------------
  useEffect(() => {
    let cancelled = false;
    loadBootstrap().then((resolved) => {
      if (!cancelled) setBootstrap(resolved);
    });
    return () => {
      cancelled = true;
    };
  }, []);

  // --- theme -------------------------------------------------------------
  // The class is flipped by `toggleTheme` in the same synchronous tick as the
  // state update, so this effect only covers the initial paint.
  useEffect(() => {
    document.documentElement.classList.toggle('dark', theme === 'dark');
    try {
      window.localStorage.setItem(THEME_KEY, theme);
    } catch {
      // ignore
    }
  }, [theme]);

  const toggleTheme = useCallback(() => {
    const next: ThemeMode = theme === 'dark' ? 'light' : 'dark';
    const root = document.documentElement;

    // Class + state land in one frame, with element transitions suppressed so
    // the canvas and every control swap together instead of drifting.
    const apply = () => {
      root.classList.toggle('dark', next === 'dark');
      flushSync(() => setTheme(next));
    };

    const startViewTransition = (document as ViewTransitionDocument).startViewTransition;
    if (!prefersReducedMotion() && typeof startViewTransition === 'function') {
      const transition = startViewTransition.call(document, () => {
        root.classList.add('sw-theme-switching');
        apply();
      });
      void transition.finished.finally(() => root.classList.remove('sw-theme-switching'));
      return;
    }

    root.classList.add('sw-theme-switching');
    apply();
    // Force the style flush so the class change is committed before the
    // suppression is lifted two frames later.
    void root.offsetHeight;
    window.requestAnimationFrame(() => {
      window.requestAnimationFrame(() => root.classList.remove('sw-theme-switching'));
    });
  }, [theme]);

  useEffect(() => {
    try {
      window.localStorage.setItem(REFRESH_KEY, autoRefreshMs === null ? 'off' : String(autoRefreshMs));
    } catch {
      // ignore
    }
  }, [autoRefreshMs]);

  // --- history -----------------------------------------------------------
  useEffect(() => {
    const onPop = () => setLocation(`${window.location.pathname}${window.location.search}`);
    window.addEventListener('popstate', onPop);
    return () => window.removeEventListener('popstate', onPop);
  }, []);

  // --- data --------------------------------------------------------------
  const refresh = useCallback(() => setTick((value) => value + 1), []);
  usePolling(refresh, autoRefreshMs);

  useEffect(() => {
    if (!api || !bootstrap) return;
    let cancelled = false;
    setListLoading(true);
    Promise.all([api.getStats(), api.getRuns(filters)])
      .then(([statsDto, runsDto]) => {
        if (cancelled) return;
        setStats(statsDto);
        setRuns(runsDto.runs);
        setHasMore(runsDto.has_more);
        setWorkflows(runsDto.workflows);
        setListError(null);
        setLastUpdated(Date.now());
      })
      .catch((error: unknown) => {
        if (cancelled) return;
        setListError(describeError(error, bootstrap.readOnly));
      })
      .finally(() => {
        if (!cancelled) setListLoading(false);
      });
    return () => {
      cancelled = true;
    };
    // `filtersKey` captures every filter dimension that affects the request.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api, filtersKey, tick, bootstrap]);

  useEffect(() => {
    if (!api || !bootstrap || route.view !== 'detail') return;
    const id = route.id;
    let cancelled = false;
    setDetailLoading(true);
    api
      .getRun(id)
      .then((result) => {
        if (cancelled) return;
        setDetail(result);
        setDetailError(null);
        setLastUpdated(Date.now());
      })
      .catch((error: unknown) => {
        if (cancelled) return;
        setDetailError(describeError(error, bootstrap.readOnly));
      })
      .finally(() => {
        if (!cancelled) setDetailLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [api, bootstrap, route, tick]);

  // Drop stale detail state when leaving the detail route.
  useEffect(() => {
    if (route.view === 'list') {
      setDetail(null);
      setDetailError(null);
    }
  }, [route.view]);

  // --- navigation helpers ------------------------------------------------
  const updateFilters = useCallback(
    (patch: Partial<RunFilters>) => {
      const next: RunFilters = { ...filters, ...patch };
      navigate(listUrl(buildFilterSearch(next)), true);
    },
    [filters, listUrl, navigate],
  );

  const clearFilters = useCallback(() => {
    navigate(
      listUrl(buildFilterSearch({ status: null, workflow: '', attributes: [], overdue: false, limit: defaults.defaultLimit })),
      true,
    );
  }, [defaults.defaultLimit, listUrl, navigate]);

  const addAttribute = useCallback(
    (attribute: string) => {
      if (attribute === '' || filters.attributes.includes(attribute)) {
        if (filters.attributes.includes(attribute)) {
          toast.push('info', 'Filter already active', attribute);
        }
        return;
      }
      if (route.view === 'detail') {
        const search = buildFilterSearch({ ...filters, attributes: [...filters.attributes, attribute] });
        navigate(listUrl(search));
        return;
      }
      updateFilters({ attributes: [...filters.attributes, attribute] });
    },
    [filters, listUrl, navigate, route.view, toast, updateFilters],
  );

  const openRun = useCallback(
    (id: string) => navigate(detailUrl(id, buildFilterSearch(filters))),
    [detailUrl, filters, navigate],
  );

  // Pasted run IDs jump straight to the run; they never become a workflow
  // filter that matches nothing.
  const openRunById = useCallback(
    (id: string) => {
      navigate(detailUrl(id, buildFilterSearch({ ...filters, workflow: '' })));
    },
    [detailUrl, filters, navigate],
  );

  const backToList = useCallback(() => {
    navigate(listUrl(route.search === '' ? buildFilterSearch(filters) : route.search));
  }, [filters, listUrl, navigate, route.search]);

  const goHome = useCallback(() => {
    navigate(listUrl(buildFilterSearch(filters)));
  }, [filters, listUrl, navigate]);

  const loadMore = useCallback(() => {
    const maxLimit = bootstrap?.maxLimit ?? 200;
    const step = bootstrap?.defaultLimit ?? 25;
    updateFilters({ limit: Math.min(filters.limit + step, maxLimit) });
  }, [bootstrap, filters.limit, updateFilters]);

  const handleCopy = useCallback(
    async (text: string, label: string) => {
      const ok = await copyText(text);
      if (ok) toast.push('success', label, text.length > 60 ? `${text.slice(0, 60)}…` : text);
      else toast.push('error', 'Copy failed', 'Clipboard access is unavailable in this context.');
    },
    [toast],
  );

  // --- actions -----------------------------------------------------------
  const runAction = useCallback(
    async (
      action: 'retry' | 'cancel' | 'resume',
      request: () => Promise<{ message: string | null; status: string; action: string }>,
    ) => {
      if (!bootstrap) return;
      setActionBusy(true);
      try {
        const result = await request();
        setModal(null);
        toast.push(
          'success',
          `${result.action.charAt(0).toUpperCase()}${result.action.slice(1)} accepted`,
          `${result.message ?? 'Accepted'} · status ${result.status}`,
        );
        setTick((value) => value + 1);
      } catch (error) {
        toast.push('error', `${action} failed`, describeError(error, bootstrap.readOnly));
      } finally {
        setActionBusy(false);
      }
    },
    [bootstrap, toast],
  );

  const activeRun = detail;

  const confirmRetry = useCallback(() => {
    if (!api || !activeRun) return;
    void runAction('retry', () => api.retry(activeRun.id));
  }, [activeRun, api, runAction]);

  const confirmCancel = useCallback(
    (reason: string) => {
      if (!api || !activeRun) return;
      void runAction('cancel', () => api.cancel(activeRun.id, reason));
    },
    [activeRun, api, runAction],
  );

  const confirmResume = useCallback(
    (token: string, value: unknown) => {
      if (!api || !activeRun) return;
      void runAction('resume', async () => {
        const result = await api.resume(activeRun.id, token, value);
        // Only the values the server accepted become recall candidates.
        rememberResumeValue(token, value);
        return result;
      });
    },
    [activeRun, api, runAction],
  );

  const confirmRecover = useCallback(async () => {
    if (!api || !bootstrap) return;
    setActionBusy(true);
    try {
      const result = await api.recoverOverdue();
      setModal(null);
      toast.push('success', result.message, `${result.woken} run(s) woken · ${result.action}`);
      setTick((value) => value + 1);
    } catch (error) {
      toast.push('error', 'Wake overdue failed', describeError(error, bootstrap.readOnly));
    } finally {
      setActionBusy(false);
    }
  }, [api, bootstrap, toast]);

  const confirmPrune = useCallback(
    async (hours: number) => {
      if (!api || !bootstrap) return;
      setActionBusy(true);
      try {
        const result = await api.prune(hours);
        setModal(null);
        toast.push(
          'success',
          result.deleted > 0
            ? `Deleted ${result.deleted} finished runs`
            : `No finished runs older than ${result.hours}h`,
          result.message,
        );
        setTick((value) => value + 1);
      } catch (error) {
        toast.push('error', 'Prune failed', describeError(error, bootstrap.readOnly));
      } finally {
        setActionBusy(false);
      }
    },
    [api, bootstrap, toast],
  );

  // --- keyboard ----------------------------------------------------------
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.metaKey || event.ctrlKey || event.altKey) return;
      const target = event.target as HTMLElement | null;
      const typing =
        target !== null &&
        (target.tagName === 'INPUT' ||
          target.tagName === 'TEXTAREA' ||
          target.tagName === 'SELECT' ||
          target.isContentEditable);

      if (event.key === 'Escape') {
        if (modal) {
          setModal(null);
          return;
        }
        if (route.view === 'detail') backToList();
        return;
      }

      if (typing) return;

      if (event.key === 'r' || event.key === 'R') {
        event.preventDefault();
        refresh();
      } else if (event.key === '/') {
        event.preventDefault();
        if (route.view === 'detail') backToList();
        window.setTimeout(() => workflowRef.current?.focus(), 0);
      }
    };

    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [backToList, modal, refresh, route.view]);

  if (!bootstrap) {
    return (
      <div className="flex min-h-screen items-center justify-center bg-canvas">
        <div className="flex items-center gap-2 text-[13px] text-subtle">
          <span className="h-1.5 w-1.5 rounded-full bg-subtle" aria-hidden="true" />
          Loading Stepwise console…
        </div>
      </div>
    );
  }

  const filtered = hasActiveFilters(filters, defaults.defaultLimit);

  return (
    <div className="min-h-screen bg-canvas text-fg">
      <Header
        bootstrap={bootstrap}
        theme={theme}
        onToggleTheme={toggleTheme}
        autoRefreshMs={autoRefreshMs}
        onAutoRefreshChange={setAutoRefreshMs}
        onRefresh={refresh}
        refreshing={listLoading || detailLoading}
        lastUpdated={lastUpdated}
        onHome={goHome}
      />

      <main
        className={cn(
          'w-full space-y-4 px-4 sm:px-6 lg:px-8',
          route.view === 'detail' ? 'mx-auto max-w-[1320px] py-6' : 'py-5',
        )}
      >
        {route.view === 'list' ? (
          <>
            <StatusBar stats={stats} filters={filters} onSelect={updateFilters} />
            <FilterBar
              filters={filters}
              workflows={workflows}
              defaultLimit={defaults.defaultLimit}
              maxLimit={defaults.maxLimit}
              onChange={updateFilters}
              onClear={clearFilters}
              onOpenRunId={openRunById}
              overdueCount={stats?.overdue ?? 0}
              canMutate={canMutate}
              onWakeOverdue={() => setModal({ kind: 'recover' })}
              onPrune={() => setModal({ kind: 'prune' })}
              workflowInputRef={workflowRef}
            />
            <RunsTable
              runs={runs}
              loading={listLoading}
              error={listError}
              hasMore={hasMore}
              maxLimit={defaults.maxLimit}
              onOpenRun={openRun}
              onAddAttribute={addAttribute}
              onLoadMore={loadMore}
              onReload={refresh}
              onCopy={(text, label) => void handleCopy(text, label)}
              now={now}
              filtered={filtered}
            />
            <footer className="flex flex-wrap items-center justify-center gap-4 pt-2 pb-4 text-[11.5px] text-subtle">
              <span>
                <kbd className="rounded border border-line px-1 font-mono">r</kbd>{' '}
                refresh
              </span>
              <span>
                <kbd className="rounded border border-line px-1 font-mono">/</kbd>{' '}
                search workflows
              </span>
              <span>
                <kbd className="rounded border border-line px-1 font-mono">esc</kbd> back
              </span>
              <span className="font-mono opacity-70">{bootstrap.apiBase}</span>
            </footer>
          </>
        ) : (
          <RunDetailView
            run={detail && detail.id === route.id ? detail : null}
            loading={detailLoading}
            error={detailError}
            canMutate={canMutate}
            onBack={backToList}
            onReload={refresh}
            onAddAttribute={addAttribute}
            onCopy={(text, label) => void handleCopy(text, label)}
            onAction={(action, token) =>
              setModal(
                action === 'resume'
                  ? { kind: 'resume', token: token ?? null }
                  : action === 'retry'
                    ? { kind: 'retry' }
                    : { kind: 'cancel' },
              )
            }
            now={now}
          />
        )}
      </main>

      {modal ? (
        modal.kind === 'recover' ? (
          <RecoverModal
            overdue={stats?.overdue ?? 0}
            busy={actionBusy}
            onClose={() => setModal(null)}
            onConfirm={() => void confirmRecover()}
          />
        ) : modal.kind === 'prune' ? (
          <PruneModal
            busy={actionBusy}
            onClose={() => setModal(null)}
            onConfirm={(hours) => void confirmPrune(hours)}
          />
        ) : detail ? (
          modal.kind === 'retry' ? (
            <RetryModal run={detail} busy={actionBusy} onClose={() => setModal(null)} onConfirm={confirmRetry} />
          ) : modal.kind === 'cancel' ? (
            <CancelModal run={detail} busy={actionBusy} onClose={() => setModal(null)} onConfirm={confirmCancel} />
          ) : (
            <ResumeModal
              run={detail}
              initialToken={modal.token}
              resumeTemplates={bootstrap.resumeTemplates}
              busy={actionBusy}
              onClose={() => setModal(null)}
              onConfirm={confirmResume}
            />
          )
        ) : null
      ) : null}

      <ToastStack toasts={toast.toasts} onDismiss={toast.dismiss} />
    </div>
  );
}
