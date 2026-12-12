import { useState } from 'react';

import { DesignSystemProvider } from '@kit/design-systems';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';

import { MerchandisingWorkspace } from './features/portal-shell/PortalShell.js';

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
      <DesignSystemProvider system="ledger" mode="system" applyToRoot>
        <MerchandisingWorkspace />
      </DesignSystemProvider>
    </QueryClientProvider>
  );
}
