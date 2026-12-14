export type SimulatedColorScheme = 'light' | 'dark';

interface MediaListenerRegistry {
  colorScheme: SimulatedColorScheme;
  reducedMotion: boolean;
  lastScroll: { x: number; y: number };
  listeners: Set<{
    query: string;
    callback: (event: MediaQueryListEvent) => void;
  }>;
}

const POLYFILL_STATE_SYMBOL = Symbol.for('@kit/testing/polyfill-state');

function getPolyfillState(): MediaListenerRegistry {
  const host = globalThis as Record<symbol, MediaListenerRegistry | undefined>;
  if (!host[POLYFILL_STATE_SYMBOL]) {
    host[POLYFILL_STATE_SYMBOL] = {
      colorScheme: 'light',
      reducedMotion: false,
      lastScroll: { x: 0, y: 0 },
      listeners: new Set(),
    };
  }
  return host[POLYFILL_STATE_SYMBOL];
}

function evaluateMediaQuery(query: string, state: MediaListenerRegistry): boolean {
  const normalized = query.toLowerCase().replace(/\s+/g, ' ').trim();
  if (normalized.includes('prefers-color-scheme: dark')) {
    return state.colorScheme === 'dark';
  }
  if (normalized.includes('prefers-color-scheme: light')) {
    return state.colorScheme === 'light';
  }
  if (normalized.includes('prefers-reduced-motion: reduce')) {
    return state.reducedMotion;
  }
  if (normalized.includes('prefers-reduced-motion: no-preference')) {
    return !state.reducedMotion;
  }
  return false;
}

function notifyMediaListeners(): void {
  const state = getPolyfillState();
  for (const entry of state.listeners) {
    const matches = evaluateMediaQuery(entry.query, state);
    entry.callback({
      matches,
      media: entry.query,
    } as MediaQueryListEvent);
  }
}

export function setSimulatedColorScheme(scheme: SimulatedColorScheme): void {
  const state = getPolyfillState();
  state.colorScheme = scheme;
  notifyMediaListeners();
}

export function setSimulatedReducedMotion(reduced: boolean): void {
  const state = getPolyfillState();
  state.reducedMotion = reduced;
  notifyMediaListeners();
}

export function getLastSimulatedScroll(): Readonly<{ x: number; y: number }> {
  return { ...getPolyfillState().lastScroll };
}

class DeterministicResizeObserver implements ResizeObserver {
  private readonly callback: ResizeObserverCallback;

  public constructor(callback: ResizeObserverCallback) {
    this.callback = callback;
    void this.callback;
  }

  public observe(_target: Element, _options?: ResizeObserverOptions): void {}

  public unobserve(_target: Element): void {}

  public disconnect(): void {}
}

class DeterministicIntersectionObserver implements IntersectionObserver {
  public readonly root: Element | Document | null;
  public readonly rootMargin: string;
  public readonly thresholds: ReadonlyArray<number>;

  public constructor(
    _callback: IntersectionObserverCallback,
    options?: IntersectionObserverInit,
  ) {
    this.root = options?.root ?? null;
    this.rootMargin = options?.rootMargin ?? '0px';
    const rawThreshold = options?.threshold ?? 0;
    this.thresholds = Array.isArray(rawThreshold) ? [...rawThreshold] : [rawThreshold];
  }

  public observe(_target: Element): void {}

  public unobserve(_target: Element): void {}

  public disconnect(): void {}

  public takeRecords(): IntersectionObserverEntry[] {
    return [];
  }
}

/**
 * Installs deterministic `matchMedia`, `ResizeObserver`, `IntersectionObserver`, `scrollTo`,
 * `scrollIntoView`, pointer-capture, and canvas stubs on `jsdom` globals without `vi.stubGlobal`.
 */
export function installJsdomPolyfills(): void {
  const state = getPolyfillState();
  const g = globalThis as Record<string, unknown>;

  if (typeof g.ResizeObserver === 'undefined') {
    g.ResizeObserver = DeterministicResizeObserver;
  }
  if (typeof g.IntersectionObserver === 'undefined') {
    g.IntersectionObserver = DeterministicIntersectionObserver;
  }

  if (typeof window !== 'undefined') {
    const win = window as unknown as Record<string, unknown>;
    if (typeof win.localStorage !== 'undefined') {
      Object.defineProperty(globalThis, 'localStorage', {
        value: win.localStorage,
        configurable: true,
        writable: true,
      });
    }
    if (typeof win.ResizeObserver === 'undefined') {
      win.ResizeObserver = DeterministicResizeObserver;
    }
    if (typeof win.IntersectionObserver === 'undefined') {
      win.IntersectionObserver = DeterministicIntersectionObserver;
    }

    const matchMediaImpl = (query: string): MediaQueryList => {
      const listenerMap = new Map<
        EventListenerOrEventListenerObject,
        { query: string; callback: (event: MediaQueryListEvent) => void }
      >();

      const toCallback = (
        fn: EventListenerOrEventListenerObject | null,
      ): ((event: MediaQueryListEvent) => void) | null => {
        if (!fn) {
          return null;
        }
        if (typeof fn === 'function') {
          return fn as (event: MediaQueryListEvent) => void;
        }
        return (event: MediaQueryListEvent) => fn.handleEvent(event);
      };

      const mql: MediaQueryList = {
        get matches() {
          return evaluateMediaQuery(query, state);
        },
        media: query,
        onchange: null,
        addListener(callback) {
          const cb = toCallback(callback as EventListenerOrEventListenerObject | null);
          if (cb && callback) {
            const record = { query, callback: cb };
            listenerMap.set(callback as EventListenerOrEventListenerObject, record);
            state.listeners.add(record);
          }
        },
        removeListener(callback) {
          if (!callback) {
            return;
          }
          const existing = listenerMap.get(callback as EventListenerOrEventListenerObject);
          if (existing) {
            state.listeners.delete(existing);
            listenerMap.delete(callback as EventListenerOrEventListenerObject);
          }
        },
        addEventListener(
          type: string,
          callback: EventListenerOrEventListenerObject | null,
        ) {
          if (type !== 'change' || !callback) {
            return;
          }
          const cb = toCallback(callback);
          if (cb) {
            const record = { query, callback: cb };
            listenerMap.set(callback, record);
            state.listeners.add(record);
          }
        },
        removeEventListener(
          type: string,
          callback: EventListenerOrEventListenerObject | null,
        ) {
          if (type !== 'change' || !callback) {
            return;
          }
          const existing = listenerMap.get(callback);
          if (existing) {
            state.listeners.delete(existing);
            listenerMap.delete(callback);
          }
        },
        dispatchEvent(event) {
          if (typeof mql.onchange === 'function') {
            mql.onchange(event as MediaQueryListEvent);
          }
          return true;
        },
      };

      return mql;
    };

    window.matchMedia = matchMediaImpl;

    const scrollToImpl = (xOrOpts?: number | ScrollToOptions, y?: number): void => {
      if (typeof xOrOpts === 'number') {
        state.lastScroll = { x: xOrOpts, y: typeof y === 'number' ? y : 0 };
      } else if (xOrOpts && typeof xOrOpts === 'object') {
        state.lastScroll = {
          x: xOrOpts.left ?? state.lastScroll.x,
          y: xOrOpts.top ?? state.lastScroll.y,
        };
      } else {
        state.lastScroll = { x: 0, y: 0 };
      }
    };
    window.scrollTo = scrollToImpl as typeof window.scrollTo;
  }

  if (typeof Element !== 'undefined') {
    const proto = Element.prototype as unknown as Record<string, unknown>;
    if (typeof proto.scrollIntoView !== 'function') {
      proto.scrollIntoView = () => {};
    }
    if (typeof proto.scrollTo !== 'function') {
      proto.scrollTo = () => {};
    }
    const capturedPointers = new WeakMap<Element, Set<number>>();
    if (typeof proto.setPointerCapture !== 'function') {
      proto.setPointerCapture = function setPointerCapture(this: Element, pointerId: number) {
        let set = capturedPointers.get(this);
        if (!set) {
          set = new Set();
          capturedPointers.set(this, set);
        }
        set.add(pointerId);
      };
    }
    if (typeof proto.releasePointerCapture !== 'function') {
      proto.releasePointerCapture = function releasePointerCapture(
        this: Element,
        pointerId: number,
      ) {
        capturedPointers.get(this)?.delete(pointerId);
      };
    }
    if (typeof proto.hasPointerCapture !== 'function') {
      proto.hasPointerCapture = function hasPointerCapture(this: Element, pointerId: number) {
        return capturedPointers.get(this)?.has(pointerId) ?? false;
      };
    }
  }

  if (typeof HTMLCanvasElement !== 'undefined') {
    HTMLCanvasElement.prototype.getContext = (() => null) as typeof HTMLCanvasElement.prototype.getContext;
  }
}
