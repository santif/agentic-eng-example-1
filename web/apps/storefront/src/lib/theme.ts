import type { ColorModePreference } from '@kit/design-systems';

export const STOREFRONT_THEME_STORAGE_KEY = 'the-shop.storefront.theme-mode';
export const STOREFRONT_THEME_COOKIE_NAME = 'storefront_theme';

export function readPersistedThemeMode(): ColorModePreference {
  if (typeof window !== 'undefined') {
    try {
      const storage = window.localStorage;
      if (storage && typeof storage.getItem === 'function') {
        const raw = storage.getItem(STOREFRONT_THEME_STORAGE_KEY);
        if (raw === 'light' || raw === 'dark') {
          return raw;
        }
      }
    } catch {
      // Ignore restricted Web Storage environments
    }
  }

  if (typeof document !== 'undefined' && typeof document.cookie === 'string') {
    for (const part of document.cookie.split(';')) {
      const [rawName, ...rest] = part.trim().split('=');
      if (rawName === STOREFRONT_THEME_COOKIE_NAME) {
        const val = rest.join('=').trim();
        if (val === 'light' || val === 'dark') {
          return val;
        }
      }
    }
  }

  return 'system';
}

export function writePersistedThemeMode(mode: 'light' | 'dark'): void {
  if (typeof window !== 'undefined') {
    try {
      const storage = window.localStorage;
      if (storage && typeof storage.setItem === 'function') {
        storage.setItem(STOREFRONT_THEME_STORAGE_KEY, mode);
      }
    } catch {
      // Ignore restricted Web Storage environments
    }
  }

  if (typeof document !== 'undefined') {
    document.cookie = `${STOREFRONT_THEME_COOKIE_NAME}=${mode}; Path=/; SameSite=Lax`;
  }
}

export function clearPersistedThemeMode(): void {
  if (typeof window !== 'undefined') {
    try {
      const storage = window.localStorage;
      if (storage && typeof storage.removeItem === 'function') {
        storage.removeItem(STOREFRONT_THEME_STORAGE_KEY);
      }
    } catch {
      // Ignore restricted Web Storage environments
    }
  }

  if (typeof document !== 'undefined') {
    document.cookie = `${STOREFRONT_THEME_COOKIE_NAME}=; Path=/; Max-Age=0; SameSite=Lax`;
  }
}
