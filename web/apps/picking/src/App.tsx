import { useState } from 'react';

import { DesignSystemProvider } from '@kit/design-systems';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';

import { PickingWorkspace } from './features/portal-shell/PortalShell.js';

export function App() {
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
      <DesignSystemProvider system="tactile" mode="system" applyToRoot>
        <PickingWorkspace />
      </DesignSystemProvider>
    </QueryClientProvider>
  );
}
