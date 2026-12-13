import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import {
  cleanup,
  createContractTestServer,
  expectNoAxeViolations,
  loadContractSampleCatalog,
  renderWithDesignSystem,
  screen,
  userEvent,
  waitFor,
  withContractTest,
  within,
} from '@kit/testing';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest';

import { PickingWorkspace } from '../features/portal-shell/PortalShell.js';
import { createPickingApiClient, type PickingApiClient } from '../lib/api.js';

const THIS_DIR = dirname(fileURLToPath(import.meta.url));
const CONTRACTS_ROOT = resolve(THIS_DIR, '../../../../../contracts');

const catalog = loadContractSampleCatalog({ contractsRoot: CONTRACTS_ROOT });
const server = createContractTestServer({ catalog });

function renderPickingPortal(
  colorMode: 'light' | 'dark' = 'light',
  apiClient?: PickingApiClient,
) {
  const queryClient = new QueryClient({
    defaultOptions: {
      queries: {
        retry: false,
        refetchOnWindowFocus: false,
      },
    },
  });

  const rendered = renderWithDesignSystem(
    <QueryClientProvider client={queryClient}>
      <PickingWorkspace {...(apiClient ? { apiClient } : {})} />
    </QueryClientProvider>,
    {
      system: 'tactile',
      mode: colorMode,
    },
  );
  return { ...rendered, queryClient };
}

const INTERACTIVE_LABEL_IN_NAME_SELECTOR = [
  'button',
  'a[href]',
  'input:not([type="hidden"])',
  'select',
  'textarea',
  '[role="button"]',
  '[role="link"]',
  '[role="menuitem"]',
  '[role="option"]',
  '[role="tab"]',
  '[role="switch"]',
  '[role="checkbox"]',
  '[role="radio"]',
].join(', ');

function extractVisibleControlText(node: Node): string {
  if (node.nodeType === Node.TEXT_NODE) {
    return node.nodeValue ?? '';
  }
  if (node.nodeType !== Node.ELEMENT_NODE) {
    return '';
  }
  const el = node as Element;
  if (
    el.getAttribute('aria-hidden') === 'true' ||
    el.hasAttribute('hidden') ||
    el.classList.contains('sr-only')
  ) {
    return '';
  }
  let acc = '';
  for (const child of el.childNodes) {
    acc += ` ${extractVisibleControlText(child)}`;
  }
  return acc;
}

function normalizeLabelPhrase(raw: string): string {
  return raw.replace(/\s+/g, ' ').trim().toLowerCase();
}

function assertWcagLabelInName(root: ParentNode = document.body): number {
  let checkedWithVisibleText = 0;
  for (const el of root.querySelectorAll(INTERACTIVE_LABEL_IN_NAME_SELECTOR)) {
    const rawAriaLabel = el.getAttribute('aria-label');
    if (rawAriaLabel === null || rawAriaLabel.trim().length === 0) {
      continue;
    }
    const visibleText = normalizeLabelPhrase(extractVisibleControlText(el));
    if (visibleText.length === 0) {
      continue;
    }
    const normalizedAriaLabel = normalizeLabelPhrase(rawAriaLabel);
    expect(
      normalizedAriaLabel,
      `WCAG 2.5.3 label-content-name-mismatch on <${el.tagName.toLowerCase()}>: visible text "${visibleText}" must appear contiguously inside aria-label "${rawAriaLabel}"`,
    ).toContain(visibleText);
    checkedWithVisibleText += 1;
  }
  return checkedWithVisibleText;
}

describe('picking portal deterministic contract-sample & tactile light/dark accessibility floor', () => {
  beforeAll(() => {
    server.start();
  });

  afterEach(() => {
    cleanup();
  });

  afterAll(() => {
    server.stop();
  });

  it('renders unauthenticated sign-in view on GET /auth/session 401 with zero alerts and zero axe violations in tactile light and dark', async () => {
    for (const mode of ['light', 'dark'] as const) {
      cleanup();
      await withContractTest(
        server,
        `picking unauthenticated sign-in under tactile/${mode}`,
        async () => {
          server.useRefusal({
            method: 'get',
            path: '/auth/session',
            refusal: 'not-authenticated',
            sample: 'http/refusal-not-authenticated.json',
          });

          const { container } = renderPickingPortal(mode);
          expect(
            await screen.findByRole('heading', { name: 'Sign in to Warehouse Picking' }),
          ).toBeInTheDocument();
          expect(screen.queryByRole('alert')).not.toBeInTheDocument();
          expect(
            screen.getByRole('link', { name: /Sign in with Single Sign-On/i }),
          ).toHaveAttribute('href', '/auth/login?return_to=%2Fpicking');
          expect(screen.getByLabelText('Operator access token')).toBeInTheDocument();
          expect(assertWcagLabelInName(container)).toBeGreaterThan(0);

          await expectNoAxeViolations(container);
        },
      );
    }
  });

  it('enforces picker role on POST /auth/session, switches tactile light/dark themes, and signs out cleanly via DELETE /auth/session', async () => {
    await withContractTest(
      server,
      'picking session auth refusals, theme toggle, and sign-out',
      async () => {
        server.useRefusal({
          method: 'get',
          path: '/auth/session',
          refusal: 'not-authenticated',
          sample: 'http/refusal-not-authenticated.json',
        });

        const user = userEvent.setup();
        renderPickingPortal('light');
        expect(
          await screen.findByRole('heading', { name: 'Sign in to Warehouse Picking' }),
        ).toBeInTheDocument();

        // Empty token local check sends 0 HTTP requests
        await user.click(screen.getByRole('button', { name: /Sign in with operator token/i }));
        expect(await screen.findByRole('alert')).toHaveTextContent(
          /Enter a valid picker operator token before signing in/i,
        );

        // Wrong role (403 not-authorised)
        server.useRefusal({
          method: 'post',
          path: '/auth/session',
          refusal: 'not-authorised',
          sample: 'http/refusal-not-authorised.json',
        });
        const tokenField = screen.getByLabelText('Operator access token');
        await user.type(tokenField, 'carrier-jwt');
        await user.click(screen.getByRole('button', { name: /Sign in with operator token/i }));
        expect(await screen.findByRole('alert')).toHaveTextContent(/picker role/i);

        // Invalid token (401 not-authenticated)
        server.useRefusal({
          method: 'post',
          path: '/auth/session',
          refusal: 'not-authenticated',
          sample: 'http/refusal-not-authenticated.json',
        });
        await user.clear(tokenField);
        await user.type(tokenField, 'expired-jwt');
        await user.click(screen.getByRole('button', { name: /Sign in with operator token/i }));
        expect(await screen.findByRole('alert')).toHaveTextContent(/not authenticated/i);

        // Valid picker token -> loads queue
        server.useSample({
          method: 'post',
          path: '/auth/session',
          sample: 'http/bff-session-picker.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/picking-list',
          sample: 'http/shipping-picking-list-empty.json',
        });
        await user.clear(tokenField);
        await user.type(tokenField, 'valid-picker-jwt');
        await user.click(screen.getByRole('button', { name: /Sign in with operator token/i }));

        expect(await screen.findByText('picker · P-1')).toBeInTheDocument();
        expect(await screen.findByText('No shipments awaiting picking')).toBeInTheDocument();

        // Switch theme light -> dark -> light
        await user.click(screen.getByRole('button', { name: 'Switch to dark theme' }));
        expect(
          await screen.findByRole('button', { name: 'Switch to light theme' }),
        ).toBeInTheDocument();
        await user.click(screen.getByRole('button', { name: 'Switch to light theme' }));
        expect(
          await screen.findByRole('button', { name: 'Switch to dark theme' }),
        ).toBeInTheDocument();

        // Sign out hits 403 csrf-rejected once -> resyncs GET /auth/session -> Retry sign out succeeds (204)
        let sessionRefreshCalls = 0;
        server.useRefusal({
          method: 'delete',
          path: '/auth/session',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
        });
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-picker.json',
          onRequest: () => {
            sessionRefreshCalls += 1;
          },
        });
        await user.click(screen.getByRole('button', { name: 'Sign out' }));
        const logoutSyncAlert = await screen.findByRole('alert');
        expect(logoutSyncAlert).toHaveTextContent(/Session security token synchronized/i);
        expect(sessionRefreshCalls).toBe(1);

        let signOutCsrf: string | null = null;
        server.useNoContent({
          method: 'delete',
          path: '/auth/session',
          onRequest: ({ request }) => {
            signOutCsrf = request.headers.get('x-csrf-token');
          },
        });
        await user.click(within(logoutSyncAlert).getByRole('button', { name: 'Retry sign out' }));
        expect(
          await screen.findByRole('heading', { name: 'Sign in to Warehouse Picking' }),
        ).toBeInTheDocument();
        expect(signOutCsrf).toBe('csrf-picker-01');
      },
    );
  });

  it('renders UC-005 picking queue with delivery notes, +10% weight limits, WCAG 2.5.3 compliance, and zero axe violations in tactile light and dark', async () => {
    for (const mode of ['light', 'dark'] as const) {
      cleanup();
      await withContractTest(
        server,
        `UC-005 picking queue under tactile/${mode}`,
        async () => {
          server.useSample({
            method: 'get',
            path: '/auth/session',
            sample: 'http/bff-session-picker.json',
          });
          server.useSample({
            method: 'get',
            path: '/api/shipping/picking-list',
            sample: 'http/shipping-picking-list-multi.json',
          });

          const { container } = renderPickingPortal(mode);
          expect(await screen.findByText('O-1001')).toBeInTheDocument();
          expect(screen.getByText('O-1002')).toBeInTheDocument();
          expect(screen.getByText('Leave by the back gate')).toBeInTheDocument();
          expect(screen.getAllByText('0 – 550 g (+10% tolerance)').length).toBeGreaterThanOrEqual(2);
          expect(screen.getByText('0 – 2 pieces')).toBeInTheDocument();

          expect(assertWcagLabelInName(container)).toBeGreaterThanOrEqual(3);
          await expectNoAxeViolations(container);
        },
      );
    }
  });

  it('recovers UC-005 picking queue after a transient 503 shipping-unavailable outage', async () => {
    await withContractTest(server, 'UC-005 503 outage and retry recovery', async () => {
      server.useSample({
        method: 'get',
        path: '/auth/session',
        sample: 'http/bff-session-picker.json',
      });
      server.useRefusal({
        method: 'get',
        path: '/api/shipping/picking-list',
        refusal: 'shipping-unavailable',
        sample: 'http/refusal-shipping-unavailable.json',
      });

      const user = userEvent.setup();
      renderPickingPortal('light');
      const banner = await screen.findByRole('alert');
      expect(banner).toHaveTextContent(/Unable to load picking queue/i);
      expect(banner).toHaveTextContent(/shipping-unavailable/i);

      server.useSample({
        method: 'get',
        path: '/api/shipping/picking-list',
        sample: 'http/shipping-picking-list-with-note.json',
      });
      await user.click(within(banner).getByRole('button', { name: 'Retry' }));
      expect(await screen.findByText('Leave by the back gate')).toBeInTheDocument();
    });
  });

  it('passes axe on open RecordPickingDialog in tactile light and dark, restores focus on Cancel, and records UC-006 picked result', async () => {
    for (const mode of ['light', 'dark'] as const) {
      cleanup();
      await withContractTest(
        server,
        `UC-006 open dialog axe under tactile/${mode}`,
        async () => {
          server.useSample({
            method: 'get',
            path: '/auth/session',
            sample: 'http/bff-session-picker.json',
          });
          server.useSample({
            method: 'get',
            path: '/api/shipping/picking-list',
            sample: 'http/shipping-picking-list-multi.json',
          });

          const user = userEvent.setup();
          renderPickingPortal(mode);

          const openBtn = await screen.findByRole('button', {
            name: 'Record picking for O-1001',
          });
          await user.click(openBtn);

          const dialog = await screen.findByRole('dialog');
          expect(dialog).toHaveClass(
            'max-h-[calc(100vh-2rem)]',
            'overflow-y-auto',
            'overscroll-contain',
            'max-w-2xl',
          );
          expect(
            within(dialog).getByRole('heading', { name: 'Record picking result for O-1001' }),
          ).toBeInTheDocument();
          expect(within(dialog).getByText('Picked (ready for dispatch)')).toBeInTheDocument();

          expect(assertWcagLabelInName(document.body)).toBeGreaterThanOrEqual(3);
          await expectNoAxeViolations(document.body);

          await user.click(within(dialog).getByRole('button', { name: 'Cancel' }));
          await waitFor(() => {
            expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
          });
          expect(document.activeElement).toBe(openBtn);
        },
      );
    }

    cleanup();
    await withContractTest(server, 'UC-006 record picked submission', async () => {
      server.useSample({
        method: 'get',
        path: '/auth/session',
        sample: 'http/bff-session-picker.json',
      });
      server.useSample({
        method: 'get',
        path: '/api/shipping/picking-list',
        sample: 'http/shipping-picking-list-multi.json',
      });

      const user = userEvent.setup();
      renderPickingPortal('light');

      const openBtn = await screen.findByRole('button', { name: 'Record picking for O-1001' });
      await user.click(openBtn);
      const reopened = await screen.findByRole('dialog');
      const pearInput = within(reopened).getByLabelText('Picked quantity for PEAR-CONF (grams)');
      const applInput = within(reopened).getByLabelText('Picked quantity for APPL-GALA (grams)');
      await user.clear(pearInput);
      await user.type(pearInput, '540');
      await user.clear(applInput);
      await user.type(applInput, '0');

      let capturedCsrf: string | null = null;
      let capturedIdem: string | null = null;
      let capturedBody: unknown = null;
      server.useSample({
        method: 'put',
        path: '/api/shipping/shipments/O-1001/picking-result',
        sample: 'http/shipping-picking-confirmation-picked.json',
        onRequest: async ({ request }) => {
          capturedCsrf = request.headers.get('x-csrf-token');
          capturedIdem = request.headers.get('idempotency-key');
          capturedBody = await request.clone().json();
        },
      });
      server.useSample({
        method: 'get',
        path: '/api/shipping/picking-list',
        sample: 'http/shipping-picking-list-after-o1001.json',
      });

      await user.click(within(reopened).getByRole('button', { name: 'Confirm picking result' }));

      expect(await screen.findByRole('status')).toHaveTextContent(
        /Recorded picking result for O-1001 — shipment is picked/i,
      );
      expect(capturedCsrf).toBe('csrf-picker-01');
      expect(capturedIdem).toBeTruthy();
      expect(capturedBody).toEqual(
        catalog.resolveOpenApiSample('http/shipping-picking-result-request.json'),
      );
      expect(screen.queryByText('Leave by the back gate')).not.toBeInTheDocument();
      expect(screen.getByText('O-1002')).toBeInTheDocument();
    });
  });

  it('records UC-006 all-zero unfulfillable results and percent-encodes special order_number values', async () => {
    await withContractTest(
      server,
      'UC-006 all-zero unfulfillable and percent-encoded order_number',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-picker.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/picking-list',
          sample: 'http/shipping-picking-list.json',
        });

        const user = userEvent.setup();
        renderPickingPortal('light');

        await user.click(
          await screen.findByRole('button', { name: 'Record picking for O-1001' }),
        );
        const dialog = await screen.findByRole('dialog');
        await user.click(within(dialog).getByRole('button', { name: 'Set all to zero' }));
        expect(within(dialog).getByText('Unfulfillable (all lines 0)')).toBeInTheDocument();

        let capturedBody: unknown = null;
        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          sample: 'http/shipping-picking-confirmation-unfulfillable.json',
          onRequest: async ({ request }) => {
            capturedBody = await request.clone().json();
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/picking-list',
          sample: 'http/shipping-picking-list-special-order.json',
        });

        await user.click(within(dialog).getByRole('button', { name: 'Confirm picking result' }));
        expect(await screen.findByRole('status')).toHaveTextContent(/unfulfillable/i);
        expect(capturedBody).toEqual(
          catalog.resolveOpenApiSample('http/shipping-picking-result-unfulfillable-request.json'),
        );

        // Percent-encoded slash in order_number ("O-1001/B")
        await user.click(
          await screen.findByRole('button', { name: 'Record picking for O-1001/B' }),
        );
        const specialDialog = await screen.findByRole('dialog');
        let encodedUrl = '';
        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/:order_number/picking-result',
          sample: 'http/shipping-picking-confirmation-special-order.json',
          onRequest: ({ request }) => {
            encodedUrl = new URL(request.url).pathname;
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/picking-list',
          sample: 'http/shipping-picking-list-empty.json',
        });
        await user.click(
          within(specialDialog).getByRole('button', { name: 'Confirm picking result' }),
        );
        expect(await screen.findByText('No shipments awaiting picking')).toBeInTheDocument();
        expect(encodedUrl).toBe('/api/shipping/shipments/O-1001%2FB/picking-result');
      },
    );
  });

  it('blocks malformed non-integer or negative drafts locally with zero HTTP requests and preserves raw text without clamping', async () => {
    await withContractTest(server, 'UC-006 strict integer draft validation', async () => {
      server.useSample({
        method: 'get',
        path: '/auth/session',
        sample: 'http/bff-session-picker.json',
      });
      server.useSample({
        method: 'get',
        path: '/api/shipping/picking-list',
        sample: 'http/shipping-picking-list.json',
      });

      const user = userEvent.setup();
      renderPickingPortal('light');

      await user.click(await screen.findByRole('button', { name: 'Record picking for O-1001' }));
      const dialog = await screen.findByRole('dialog');
      const pearInput = within(dialog).getByLabelText(
        'Picked quantity for PEAR-CONF (grams)',
      ) as HTMLInputElement;

      for (const badDraft of ['2,5', '1.5', '1e2', '-5', 'abc', '']) {
        await user.clear(pearInput);
        if (badDraft.length > 0) {
          await user.type(pearInput, badDraft);
        }
        expect(pearInput.value).toBe(badDraft);
        await user.click(within(dialog).getByRole('button', { name: 'Confirm picking result' }));
        expect(pearInput).toHaveAttribute('aria-invalid', 'true');
        expect(within(dialog).queryByText(/HTTP 0|HTTP 422/)).not.toBeInTheDocument();
      }
    });
  });

  it('renders accumulated 422 violations, 409 cancelled/conflict/cut-off refusals with zero status notices, and preserves Idempotency-Key across 503 retries', async () => {
    await withContractTest(
      server,
      'UC-006 domain refusals and Idempotency-Key lifecycle',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-picker.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/picking-list',
          sample: 'http/shipping-picking-list.json',
        });

        const user = userEvent.setup();
        renderPickingPortal('light');

        await user.click(
          await screen.findByRole('button', { name: 'Record picking for O-1001' }),
        );
        const dialog = await screen.findByRole('dialog');
        const pearInput = within(dialog).getByLabelText('Picked quantity for PEAR-CONF (grams)');
        const oilInput = within(dialog).getByLabelText('Picked quantity for OIL-OLIV-1L (pieces)');

        // 1. Accumulated 422 picking-result-invalid
        await user.clear(pearInput);
        await user.type(pearInput, '600');
        await user.clear(oilInput);
        await user.type(oilInput, '3');

        const seenKeys: string[] = [];
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          refusal: 'picking-result-invalid',
          sample: 'http/refusal-picking-result-invalid-multi.json',
          onRequest: ({ request }) => {
            seenKeys.push(request.headers.get('idempotency-key') ?? '');
          },
        });

        await user.click(within(dialog).getByRole('button', { name: 'Confirm picking result' }));
        const alerts422 = await within(dialog).findAllByRole('alert');
        const banner422 = alerts422[0]!;
        expect(banner422).toHaveTextContent(
          /PEAR-CONF: picked weight must be between 0 g and 550 g/i,
        );
        expect(banner422).toHaveTextContent(
          /OIL-OLIV-1L: picked piece count must be between 0 and 2/i,
        );
        expect(pearInput).toHaveAttribute('aria-invalid', 'true');
        expect(oilInput).toHaveAttribute('aria-invalid', 'true');
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);

        // 2. Restore valid quantities ("Fill requested quantities") -> hits 503 shipping-unavailable
        await user.click(
          within(dialog).getByRole('button', { name: 'Fill requested quantities' }),
        );
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          refusal: 'shipping-unavailable',
          sample: 'http/refusal-shipping-unavailable.json',
          onRequest: ({ request }) => {
            seenKeys.push(request.headers.get('idempotency-key') ?? '');
          },
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm picking result' }));
        const alert503 = await within(dialog).findByRole('alert');
        expect(alert503).toHaveTextContent(/shipping-unavailable/i);
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);

        // Retry identical payload -> MUST preserve exact same Idempotency-Key!
        // Suppose shipment was cancelled meanwhile -> 409 shipment-not-awaiting-picking
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          refusal: 'shipment-not-awaiting-picking',
          sample: 'http/refusal-shipment-not-awaiting-picking.json',
          onRequest: ({ request }) => {
            seenKeys.push(request.headers.get('idempotency-key') ?? '');
          },
        });
        await user.click(within(alert503).getByRole('button', { name: 'Retry' }));
        const alert409 = await within(dialog).findByRole('alert');
        expect(alert409).toHaveTextContent(/is no longer awaiting picking/i);
        expect(alert409).toHaveTextContent(/Return any gathered produce to warehouse stock/i);
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);

        // Concurrent 409 picking-conflict also explains shipment is no longer awaiting picking
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          refusal: 'picking-conflict',
          sample: 'http/refusal-picking-conflict.json',
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm picking result' }));
        expect(await within(dialog).findByRole('alert')).toHaveTextContent(
          /is no longer awaiting picking/i,
        );
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);

        // Cancel after refusal -> zero status notices post-close AND focus returns to trigger button
        const triggerBtn = screen.getByRole('button', {
          name: 'Record picking for O-1001',
          hidden: true,
        });
        await user.click(within(dialog).getByRole('button', { name: 'Cancel' }));
        await waitFor(() => {
          expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        });
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);
        expect(document.activeElement).toBe(triggerBtn);

        expect(seenKeys).toHaveLength(3);
        expect(seenKeys[1]).not.toBe(seenKeys[0]); // settled 422 + changed payload minted fresh key
        expect(seenKeys[2]).toBe(seenKeys[1]); // 503 retry preserved identical key
      },
    );
  });

  it('recovers from mid-session 401 expiry, resynchronizes 403 csrf-rejected, and isolates stale in-flight dialog responses after Escape or background 401', async () => {
    await withContractTest(
      server,
      'picking 401 expiry, 403 csrf resync, and in-flight epoch isolation',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-picker.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/picking-list',
          sample: 'http/shipping-picking-list-multi.json',
        });

        const user = userEvent.setup();
        const { queryClient } = renderPickingPortal('light');
        await user.click(
          await screen.findByRole('button', { name: 'Record picking for O-1001' }),
        );
        const dialog = await screen.findByRole('dialog');

        // 1. 403 csrf-rejected -> GET /auth/session refreshes token -> retry succeeds with same Idempotency-Key
        const csrfAttemptKeys: string[] = [];
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
          onRequest: ({ request }) => {
            csrfAttemptKeys.push(request.headers.get('idempotency-key') ?? '');
          },
        });
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-picker.json',
        });

        await user.click(within(dialog).getByRole('button', { name: 'Confirm picking result' }));
        const syncAlert = await within(dialog).findByRole('alert');
        expect(syncAlert).toHaveTextContent(/Session security token synchronized/i);

        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          sample: 'http/shipping-picking-confirmation-picked.json',
          onRequest: ({ request }) => {
            csrfAttemptKeys.push(request.headers.get('idempotency-key') ?? '');
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/picking-list',
          sample: 'http/shipping-picking-list-after-o1001.json',
        });
        await user.click(within(syncAlert).getByRole('button', { name: 'Retry' }));
        expect(await screen.findByRole('status')).toHaveTextContent(
          /Recorded picking result for O-1001/i,
        );
        expect(csrfAttemptKeys[1]).toBe(csrfAttemptKeys[0]);

        // 2. Open O-1002 dialog; while PUT is in-flight, Escape does not close dialog, and a background
        //    queue refresh returning 401 expires session and invalidates stale in-flight settlement!
        await user.click(
          await screen.findByRole('button', { name: 'Record picking for O-1002' }),
        );
        const o1002Dialog = await screen.findByRole('dialog');

        let releasePut!: () => void;
        const putGate = new Promise<void>((r) => {
          releasePut = r;
        });
        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/picking-result',
          sample: 'http/shipping-picking-confirmation-picked.json',
          onRequest: async () => {
            await putGate;
          },
        });

        await user.click(
          within(o1002Dialog).getByRole('button', { name: 'Confirm picking result' }),
        );
        await waitFor(() => {
          expect(
            within(o1002Dialog).getByRole('button', { name: /Submitting picking result/i }),
          ).toBeDisabled();
        });

        // Escape while submitting MUST keep dialog open
        await user.keyboard('{Escape}');
        expect(screen.getByRole('dialog')).toBeInTheDocument();

        // Background queue refetch returns 401 -> transitions to Sign-in with "Session expired"
        server.useRefusal({
          method: 'get',
          path: '/api/shipping/picking-list',
          refusal: 'not-authenticated',
          sample: 'http/refusal-not-authenticated.json',
        });
        await queryClient.invalidateQueries({ queryKey: ['warehouse-picking-list'] });
        expect(
          await screen.findByRole('heading', { name: 'Sign in to Warehouse Picking' }),
        ).toBeInTheDocument();
        expect(screen.getByRole('alert')).toHaveTextContent(/Session expired/i);

        // Releasing the stale in-flight PUT must NOT inject a confirmation notice onto the sign-in screen!
        releasePut();
        await new Promise((r) => setTimeout(r, 30));
        expect(screen.queryByRole('status')).not.toBeInTheDocument();
        expect(
          screen.getByRole('heading', { name: 'Sign in to Warehouse Picking' }),
        ).toBeInTheDocument();
      },
    );

    // 3. 403 csrf-rejected where GET /auth/session returns 401 -> transitions to Sign-in "Session expired"
    cleanup();
    await withContractTest(
      server,
      'picking 403 csrf-rejected falling back to 401 session expired',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-picker.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/picking-list',
          sample: 'http/shipping-picking-list.json',
        });

        const user = userEvent.setup();
        renderPickingPortal('light');
        await user.click(
          await screen.findByRole('button', { name: 'Record picking for O-1001' }),
        );
        const dialog = await screen.findByRole('dialog');

        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
        });
        server.useRefusal({
          method: 'get',
          path: '/auth/session',
          refusal: 'not-authenticated',
          sample: 'http/refusal-not-authenticated.json',
        });

        await user.click(within(dialog).getByRole('button', { name: 'Confirm picking result' }));
        expect(
          await screen.findByRole('heading', { name: 'Sign in to Warehouse Picking' }),
        ).toBeInTheDocument();
        expect(screen.getByRole('alert')).toHaveTextContent(/Session expired/i);
      },
    );
  });
});
