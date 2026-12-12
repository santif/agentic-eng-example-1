import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type CSSProperties,
  type ReactNode,
} from 'react';

import {
  ALL_SEMANTIC_TOKEN_KEYS,
  DESIGN_SYSTEM_PRESETS,
  resolveDesignSystemTokens,
  type ColorMode,
  type DesignSystemId,
  type DesignSystemPreset,
  type SemanticTokenKey,
  type SemanticTokenMap,
} from './tokens.js';

export type ColorModePreference = ColorMode | 'system';

export interface DesignSystemContextValue {
  readonly system: DesignSystemId;
  readonly modePreference: ColorModePreference;
  readonly resolvedMode: ColorMode;
  readonly reducedMotion: boolean;
  readonly preset: DesignSystemPreset;
  readonly tokens: SemanticTokenMap;
  readonly portalContainer: HTMLElement | null;
  readonly setSystem: (next: DesignSystemId) => void;
  readonly setModePreference: (next: ColorModePreference) => void;
}

const DesignSystemContext = createContext<DesignSystemContextValue | null>(null);

function readMediaMatch(query: string): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return false;
  }
  return Boolean(window.matchMedia(query).matches);
}

export interface DesignSystemProviderProps {
  readonly system?: DesignSystemId;
  readonly mode?: ColorModePreference;
  readonly applyToRoot?: boolean;
  readonly className?: string;
  readonly children: ReactNode;
}

/**
 * Provides active Design System, color-mode, motion-preference, and scoped portal container
 * to a subtree (and optionally `document.documentElement` with clean unmount restoration).
 */
export function DesignSystemProvider({
  system: controlledSystem = 'atelier',
  mode: controlledMode = 'light',
  applyToRoot = false,
  className,
  children,
}: DesignSystemProviderProps) {
  const [system, setSystem] = useState<DesignSystemId>(controlledSystem);
  const [modePreference, setModePreference] = useState<ColorModePreference>(controlledMode);
  const [systemDark, setSystemDark] = useState<boolean>(() =>
    readMediaMatch('(prefers-color-scheme: dark)'),
  );
  const [reducedMotion, setReducedMotion] = useState<boolean>(() =>
    readMediaMatch('(prefers-reduced-motion: reduce)'),
  );
  const [portalContainer, setPortalContainer] = useState<HTMLElement | null>(null);

  const handlePortalRef = useCallback((node: HTMLDivElement | null) => {
    setPortalContainer(node);
  }, []);

  useEffect(() => {
    setSystem(controlledSystem);
  }, [controlledSystem]);

  useEffect(() => {
    setModePreference(controlledMode);
  }, [controlledMode]);

  useEffect(() => {
    if (
      modePreference !== 'system' ||
      typeof window === 'undefined' ||
      typeof window.matchMedia !== 'function'
    ) {
      return;
    }
    const mql = window.matchMedia('(prefers-color-scheme: dark)');
    setSystemDark(Boolean(mql.matches));
    const listener = (event: MediaQueryListEvent) => {
      setSystemDark(Boolean(event.matches));
    };
    if (typeof mql.addEventListener === 'function') {
      mql.addEventListener('change', listener);
      return () => mql.removeEventListener('change', listener);
    }
    return undefined;
  }, [modePreference]);

  useEffect(() => {
    if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
      return;
    }
    const mql = window.matchMedia('(prefers-reduced-motion: reduce)');
    setReducedMotion(Boolean(mql.matches));
    const listener = (event: MediaQueryListEvent) => {
      setReducedMotion(Boolean(event.matches));
    };
    if (typeof mql.addEventListener === 'function') {
      mql.addEventListener('change', listener);
      return () => mql.removeEventListener('change', listener);
    }
    return undefined;
  }, []);

  const resolvedMode: ColorMode =
    modePreference === 'system' ? (systemDark ? 'dark' : 'light') : modePreference;

  const tokens = useMemo<SemanticTokenMap>(() => {
    const base = resolveDesignSystemTokens(system, resolvedMode);
    if (!reducedMotion) {
      return base;
    }
    return {
      ...base,
      '--ds-duration-fast': '0ms',
      '--ds-duration-normal': '0ms',
    };
  }, [system, resolvedMode, reducedMotion]);

  useEffect(() => {
    if (!applyToRoot || typeof document === 'undefined') {
      return;
    }
    const root = document.documentElement;
    const previousDs = root.getAttribute('data-ds');
    const previousMode = root.getAttribute('data-mode');
    const previousHadDark = root.classList.contains('dark');
    const previousInlineTokens = new Map<SemanticTokenKey, string>();
    for (const key of ALL_SEMANTIC_TOKEN_KEYS) {
      previousInlineTokens.set(key, root.style.getPropertyValue(key));
    }

    root.setAttribute('data-ds', system);
    root.setAttribute('data-mode', resolvedMode);
    root.classList.toggle('dark', resolvedMode === 'dark');
    for (const key of ALL_SEMANTIC_TOKEN_KEYS) {
      root.style.setProperty(key, tokens[key]);
    }

    return () => {
      if (previousDs === null) {
        root.removeAttribute('data-ds');
      } else {
        root.setAttribute('data-ds', previousDs);
      }
      if (previousMode === null) {
        root.removeAttribute('data-mode');
      } else {
        root.setAttribute('data-mode', previousMode);
      }
      root.classList.toggle('dark', previousHadDark);
      for (const [key, prevVal] of previousInlineTokens.entries()) {
        if (prevVal.length === 0) {
          root.style.removeProperty(key);
        } else {
          root.style.setProperty(key, prevVal);
        }
      }
    };
  }, [applyToRoot, system, resolvedMode, tokens]);

  const inlineVars = useMemo(() => {
    const styleRecord: Record<string, string> = {
      backgroundColor: 'var(--ds-background)',
      color: 'var(--ds-foreground)',
      fontFamily: 'var(--ds-font-sans)',
      fontSize: 'var(--ds-text-base)',
      lineHeight: 'var(--ds-line-height-base)',
    };
    for (const key of ALL_SEMANTIC_TOKEN_KEYS) {
      styleRecord[key] = tokens[key];
    }
    return styleRecord as CSSProperties;
  }, [tokens]);

  const contextValue = useMemo<DesignSystemContextValue>(
    () => ({
      system,
      modePreference,
      resolvedMode,
      reducedMotion,
      preset: DESIGN_SYSTEM_PRESETS[system],
      tokens,
      portalContainer,
      setSystem,
      setModePreference,
    }),
    [system, modePreference, resolvedMode, reducedMotion, tokens, portalContainer],
  );

  const mergedClassName = [
    'bg-background text-foreground antialiased',
    resolvedMode === 'dark' ? 'dark' : '',
    className ?? '',
  ]
    .filter(Boolean)
    .join(' ');

  return (
    <DesignSystemContext.Provider value={contextValue}>
      <div
        data-ds={system}
        data-mode={resolvedMode}
        data-testid="ds-scope"
        className={mergedClassName}
        style={inlineVars}
      >
        {children}
        <div data-ds-portal="" ref={handlePortalRef} />
      </div>
    </DesignSystemContext.Provider>
  );
}

export function useDesignSystem(): DesignSystemContextValue {
  const ctx = useContext(DesignSystemContext);
  if (!ctx) {
    return {
      system: 'atelier',
      modePreference: 'light',
      resolvedMode: 'light',
      reducedMotion: false,
      preset: DESIGN_SYSTEM_PRESETS.atelier,
      tokens: resolveDesignSystemTokens('atelier', 'light'),
      portalContainer: null,
      setSystem: () => {},
      setModePreference: () => {},
    };
  }
  return ctx;
}
