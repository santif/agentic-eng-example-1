import { useState } from 'react';

import { DesignSystemProvider } from '@kit/design-systems';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';

import { StorefrontWorkspace } from './features/portal-shell/PortalShell.js';
import { readPersistedThemeMode } from './lib/theme.js';

export function App() {
  const [initialMode] = useState(() => readPersistedThemeMode());
  const [queryClient] = useState(
    () =>
      new QueryClient({
        defaultOptions: {
          queries: {
            refetchOnWindowFocus: false,
            retry: false,
          },
        },
      }),
  );

  return (
    <QueryClientProvider client={queryClient}>
      <DesignSystemProvider system="atelier" mode={initialMode} applyToRoot>
        <StorefrontWorkspace />
      </DesignSystemProvider>
    </QueryClientProvider>
  );
}
