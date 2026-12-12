import {
  createContext,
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
  type SemanticTokenMap,
} from './tokens.js';

export type ColorModePreference = ColorMode | 'system';

export interface DesignSystemContextValue {
  readonly system: DesignSystemId;
  readonly modePreference: ColorModePreference;
  readonly resolvedMode: ColorMode;
  readonly preset: DesignSystemPreset;
  readonly tokens: SemanticTokenMap;
  readonly setSystem: (next: DesignSystemId) => void;
  readonly setModePreference: (next: ColorModePreference) => void;
}

const DesignSystemContext = createContext<DesignSystemContextValue | null>(null);

function readSystemPrefersDark(): boolean {
  if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') {
    return false;
  }
  return Boolean(window.matchMedia('(prefers-color-scheme: dark)').matches);
}

export interface DesignSystemProviderProps {
  readonly system?: DesignSystemId;
  readonly mode?: ColorModePreference;
  readonly applyToRoot?: boolean;
  readonly className?: string;
  readonly children: ReactNode;
}

/**
 * Provides active Design System and color-mode tokens to a subtree (and optionally `document.documentElement`).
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
  const [systemDark, setSystemDark] = useState<boolean>(() => readSystemPrefersDark());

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

  const resolvedMode: ColorMode =
    modePreference === 'system' ? (systemDark ? 'dark' : 'light') : modePreference;

  const tokens = useMemo(
    () => resolveDesignSystemTokens(system, resolvedMode),
    [system, resolvedMode],
  );

  useEffect(() => {
    if (!applyToRoot || typeof document === 'undefined') {
      return;
    }
    const root = document.documentElement;
    root.setAttribute('data-ds', system);
    root.setAttribute('data-mode', resolvedMode);
    root.classList.toggle('dark', resolvedMode === 'dark');
    for (const key of ALL_SEMANTIC_TOKEN_KEYS) {
      root.style.setProperty(key, tokens[key]);
    }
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
      preset: DESIGN_SYSTEM_PRESETS[system],
      tokens,
      setSystem,
      setModePreference,
    }),
    [system, modePreference, resolvedMode, tokens],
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
      preset: DESIGN_SYSTEM_PRESETS.atelier,
      tokens: resolveDesignSystemTokens('atelier', 'light'),
      setSystem: () => {},
      setModePreference: () => {},
    };
  }
  return ctx;
}
