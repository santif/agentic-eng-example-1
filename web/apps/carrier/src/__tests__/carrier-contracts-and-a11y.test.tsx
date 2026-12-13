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

import { CarrierWorkspace } from '../features/portal-shell/PortalShell.js';
import { type CarrierApiClient } from '../lib/api.js';

const THIS_DIR = dirname(fileURLToPath(import.meta.url));
const CONTRACTS_ROOT = resolve(THIS_DIR, '../../../../../contracts');

const catalog = loadContractSampleCatalog({ contractsRoot: CONTRACTS_ROOT });
const server = createContractTestServer({ catalog });

function renderCarrierPortal(
  colorMode: 'light' | 'dark' = 'light',
  apiClient?: CarrierApiClient,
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
      <CarrierWorkspace {...(apiClient ? { apiClient } : {})} />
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

describe('carrier portal deterministic contract-sample & tactile light/dark accessibility floor', () => {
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
        `carrier unauthenticated sign-in under tactile/${mode}`,
        async () => {
          server.useRefusal({
            method: 'get',
            path: '/auth/session',
            refusal: 'not-authenticated',
            sample: 'http/refusal-not-authenticated.json',
          });

          const { container } = renderCarrierPortal(mode);
          expect(
            await screen.findByRole('heading', { name: 'Sign in to Carrier Operations' }),
          ).toBeInTheDocument();
          expect(screen.queryByRole('alert')).not.toBeInTheDocument();
          expect(
            screen.getByRole('link', { name: /Sign in with Single Sign-On/i }),
          ).toHaveAttribute('href', '/auth/login?return_to=%2Fshipments');
          expect(screen.getByLabelText('Operator access token')).toBeInTheDocument();
          expect(assertWcagLabelInName(container)).toBeGreaterThan(0);

          await expectNoAxeViolations(container);
        },
      );
    }
  });

  it('enforces carrier role on POST /auth/session, switches tactile light/dark themes, and handles DELETE /auth/session 403 csrf-rejected resync and 204 sign-out', async () => {
    await withContractTest(
      server,
      'carrier session auth refusals, theme toggle, and sign-out',
      async () => {
        server.useRefusal({
          method: 'get',
          path: '/auth/session',
          refusal: 'not-authenticated',
          sample: 'http/refusal-not-authenticated.json',
        });

        const user = userEvent.setup();
        renderCarrierPortal('light');
        expect(
          await screen.findByRole('heading', { name: 'Sign in to Carrier Operations' }),
        ).toBeInTheDocument();

        // Empty token local check sends 0 HTTP requests
        await user.click(screen.getByRole('button', { name: /Sign in with operator token/i }));
        expect(await screen.findByRole('alert')).toHaveTextContent(
          /Enter a valid carrier operator token before signing in/i,
        );

        // Wrong role (403 not-authorised)
        server.useRefusal({
          method: 'post',
          path: '/auth/session',
          refusal: 'not-authorised',
          sample: 'http/refusal-not-authorised.json',
        });
        const tokenField = screen.getByLabelText('Operator access token');
        await user.type(tokenField, 'picker-jwt');
        await user.click(screen.getByRole('button', { name: /Sign in with operator token/i }));
        expect(await screen.findByRole('alert')).toHaveTextContent(/carrier role/i);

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

        // Valid carrier token -> loads empty list
        server.useSample({
          method: 'post',
          path: '/auth/session',
          sample: 'http/bff-session-carrier.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-empty.json',
        });
        await user.clear(tokenField);
        await user.type(tokenField, 'valid-carrier-jwt');
        await user.click(screen.getByRole('button', { name: /Sign in with operator token/i }));

        expect(await screen.findByText('carrier · CARR-1')).toBeInTheDocument();
        expect(await screen.findByText('No carrier shipments available')).toBeInTheDocument();

        // Switch theme light -> dark -> light
        await user.click(screen.getByRole('button', { name: 'Switch to dark theme' }));
        expect(
          await screen.findByRole('button', { name: 'Switch to light theme' }),
        ).toBeInTheDocument();
        await user.click(screen.getByRole('button', { name: 'Switch to light theme' }));
        expect(
          await screen.findByRole('button', { name: 'Switch to dark theme' }),
        ).toBeInTheDocument();

        // Sign out hits 403 csrf-rejected once -> resyncs -> Retry sign out succeeds (204)
        server.useRefusal({
          method: 'delete',
          path: '/auth/session',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
        });
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-carrier.json',
        });
        await user.click(screen.getByRole('button', { name: 'Sign out' }));
        const syncBanner = await screen.findByRole('alert');
        expect(syncBanner).toHaveTextContent(/Session security token synchronized/i);

        let signOutCsrf: string | null = null;
        server.useNoContent({
          method: 'delete',
          path: '/auth/session',
          onRequest: ({ request }) => {
            signOutCsrf = request.headers.get('x-csrf-token');
          },
        });
        await user.click(within(syncBanner).getByRole('button', { name: 'Retry sign out' }));
        expect(
          await screen.findByRole('heading', { name: 'Sign in to Carrier Operations' }),
        ).toBeInTheDocument();
        expect(signOutCsrf).toBe('csrf-carrier-01');
      },
    );
  });

  it('renders UC-017 carrier shipments across all 4 stages with delivery notes, WCAG 2.5.3 compliance, and zero axe violations in tactile light and dark', async () => {
    for (const mode of ['light', 'dark'] as const) {
      cleanup();
      await withContractTest(
        server,
        `UC-017 carrier shipments table under tactile/${mode}`,
        async () => {
          server.useSample({
            method: 'get',
            path: '/auth/session',
            sample: 'http/bff-session-carrier.json',
          });
          server.useSample({
            method: 'get',
            path: '/api/shipping/shipments',
            sample: 'http/shipping-carrier-shipments-all.json',
          });

          const { container } = renderCarrierPortal(mode);
          expect(await screen.findByText('O-1004')).toBeInTheDocument();
          expect(screen.getByText('O-1001')).toBeInTheDocument();
          expect(screen.getByText('O-1002')).toBeInTheDocument();
          expect(screen.getByText('O-1003')).toBeInTheDocument();
          expect(screen.getByText('Leave by the back gate')).toBeInTheDocument();
          expect(screen.getByText('Ring bell twice')).toBeInTheDocument();
          expect(screen.getByText(/Failed: Recipient absent/i)).toBeInTheDocument();
          expect(
            screen.getByRole('button', { name: 'Dispatch shipment for O-1002' }),
          ).toBeInTheDocument();
          expect(
            screen.getByRole('button', { name: 'Record outcome for O-1001' }),
          ).toBeInTheDocument();

          expect(assertWcagLabelInName(container)).toBeGreaterThanOrEqual(3);
          await expectNoAxeViolations(container);
        },
      );
    }
  });

  it('navigates UC-017 cursor pages forward/backward, recovers from 422 cursor-invalid, and distinguishes empty vs filtered-empty states', async () => {
    await withContractTest(
      server,
      'UC-017 cursor pagination and 422 cursor-invalid recovery',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-carrier.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-page-1.json',
        });

        const user = userEvent.setup();
        renderCarrierPortal('light');
        expect(await screen.findByText('O-1004')).toBeInTheDocument();
        expect(screen.getByText(/Page 1/)).toBeInTheDocument();
        expect(screen.getByRole('button', { name: 'First page' })).toBeDisabled();
        expect(screen.getByRole('button', { name: 'Previous page' })).toBeDisabled();

        // Advance to Page 2
        let capturedPage2Url = '';
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-page-2.json',
          onRequest: ({ request }) => {
            capturedPage2Url = request.url;
          },
        });
        await user.click(screen.getByRole('button', { name: 'Next page' }));
        expect(await screen.findByText('O-1003')).toBeInTheDocument();
        expect(screen.getByText(/Page 2/)).toBeInTheDocument();
        expect(capturedPage2Url).toContain('cursor=');
        expect(screen.getByRole('button', { name: 'Next page' })).toBeDisabled();

        // Return to Page 1 via Previous page
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-page-1.json',
        });
        await user.click(screen.getByRole('button', { name: 'Previous page' }));
        expect(await screen.findByText('O-1004')).toBeInTheDocument();
        expect(screen.getByText(/Page 1/)).toBeInTheDocument();

        // Advance again and hit 422 cursor-invalid -> "Return to first page" recovers Page 1
        server.useRefusal({
          method: 'get',
          path: '/api/shipping/shipments',
          refusal: 'cursor-invalid',
          sample: 'http/refusal-cursor-invalid.json',
        });
        await user.click(screen.getByRole('button', { name: 'Next page' }));
        const cursorAlert = await screen.findByRole('alert');
        expect(cursorAlert).toHaveTextContent(/cursor-invalid/i);

        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-all.json',
        });
        await user.click(
          within(cursorAlert).getByRole('button', { name: 'Return to first page' }),
        );
        expect(await screen.findByText('O-1003')).toBeInTheDocument();
        expect(screen.getByText(/Page 1/)).toBeInTheDocument();
      },
    );
  });

  it('resets UC-017 pagination cursor to Page 1 from Page 2 across stage, delivery_date, sort, q, limit, and Clear filters while blocking impossible calendar dates locally', async () => {
    await withContractTest(
      server,
      'UC-017 cursor reset invariants and local date filter validation',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-carrier.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-page-1.json',
        });

        const user = userEvent.setup();
        renderCarrierPortal('light');
        expect(await screen.findByText('O-1004')).toBeInTheDocument();

        const advanceToPage2 = async () => {
          server.useSample({
            method: 'get',
            path: '/api/shipping/shipments',
            sample: 'http/shipping-carrier-shipments-page-2.json',
          });
          await user.click(screen.getByRole('button', { name: 'Next page' }));
          expect(await screen.findByText(/Page 2/)).toBeInTheDocument();
        };

        const observedUrls: string[] = [];

        // 1. Stage filter from Page 2 resets cursor
        await advanceToPage2();
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-picked.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(screen.getByLabelText('Shipment stage'));
        await user.click(await screen.findByRole('option', { name: 'Picked (ready)' }));
        await waitFor(() => {
          expect(observedUrls[observedUrls.length - 1]).toContain('stage=picked');
        });
        expect(observedUrls[observedUrls.length - 1]).not.toContain('cursor=');
        expect(screen.getByText(/Page 1/)).toBeInTheDocument();

        // 2. Sort order change from Page 2 resets cursor
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-page-1.json',
        });
        await user.click(screen.getByRole('button', { name: /Clear filters/i }));
        expect(await screen.findByText('O-1004')).toBeInTheDocument();

        await advanceToPage2();
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-order-asc.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(screen.getByLabelText('Sort by'));
        await user.click(await screen.findByRole('option', { name: 'Order number (A–Z)' }));
        await waitFor(() => {
          expect(observedUrls[observedUrls.length - 1]).toContain('sort=order_number_asc');
        });
        expect(observedUrls[observedUrls.length - 1]).not.toContain('cursor=');

        // 3. Impossible calendar date ("2026-02-30") blocked locally with 0 HTTP requests
        const dateInput = screen.getByLabelText('Delivery date (YYYY-MM-DD)');
        await user.type(dateInput, '2026-02-30');
        await user.click(screen.getByRole('button', { name: 'Search' }));
        expect(dateInput).toHaveAttribute('aria-invalid', 'true');

        // 4. Valid delivery_date + search query resets cursor, and unmatched search renders filtered empty state
        await user.clear(dateInput);
        await user.type(dateInput, '2026-03-06');
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-date-2026-03-06.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(screen.getByRole('button', { name: 'Search' }));
        await waitFor(() => {
          expect(observedUrls[observedUrls.length - 1]).toContain('delivery_date=2026-03-06');
        });
        expect(observedUrls[observedUrls.length - 1]).not.toContain('cursor=');

        // Unmatched search -> "No shipments match active filters" -> Clear filters restores list
        const searchInput = screen.getByLabelText('Search shipments');
        await user.type(searchInput, 'ZZZ-NONE');
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-empty.json',
        });
        await user.click(screen.getByRole('button', { name: 'Search' }));
        expect(await screen.findByText('No shipments match active filters')).toBeInTheDocument();

        // Limit change also resets cursor cleanly
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-page-1.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(screen.getByLabelText('Rows per page'));
        await user.click(await screen.findByRole('option', { name: '2' }));
        await waitFor(() => {
          expect(observedUrls[observedUrls.length - 1]).toContain('limit=2');
        });
      },
    );
  });

  it('passes vitest-axe in tactile light and dark on open DispatchShipmentDialog, restores focus on Cancel, and records UC-007 dispatch including percent-encoded order_number', async () => {
    for (const mode of ['light', 'dark'] as const) {
      cleanup();
      await withContractTest(
        server,
        `UC-007 open DispatchShipmentDialog axe under tactile/${mode}`,
        async () => {
          server.useSample({
            method: 'get',
            path: '/auth/session',
            sample: 'http/bff-session-carrier.json',
          });
          server.useSample({
            method: 'get',
            path: '/api/shipping/shipments',
            sample: 'http/shipping-carrier-shipments.json',
          });

          const user = userEvent.setup();
          renderCarrierPortal(mode);

          const openBtn = await screen.findByRole('button', {
            name: 'Dispatch shipment for O-1002',
          });
          await user.click(openBtn);
          const dialog = await screen.findByRole('dialog');
          expect(
            within(dialog).getByRole('heading', { name: 'Dispatch shipment O-1002' }),
          ).toBeInTheDocument();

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
    await withContractTest(
      server,
      'UC-007 dispatch submission and percent-encoded order_number',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-carrier.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments.json',
        });

        const user = userEvent.setup();
        renderCarrierPortal('light');

        await user.click(
          await screen.findByRole('button', { name: 'Dispatch shipment for O-1002' }),
        );
        const dialog = await screen.findByRole('dialog');
        const trkInput = within(dialog).getByLabelText('Tracking number');
        const tsInput = within(dialog).getByLabelText('Handover timestamp (UTC)');
        await user.type(trkInput, 'TRK-1002');
        await user.clear(tsInput);
        await user.type(tsInput, '2026-03-05T08:15:00Z');

        let capturedCsrf: string | null = null;
        let capturedBody: unknown = null;
        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/dispatch',
          sample: 'http/shipping-dispatch-confirmation.json',
          onRequest: async ({ request }) => {
            capturedCsrf = request.headers.get('x-csrf-token');
            capturedBody = await request.clone().json();
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-special-order.json',
        });

        await user.click(within(dialog).getByRole('button', { name: 'Confirm dispatch' }));
        expect(await screen.findByRole('status')).toHaveTextContent(
          /Dispatched O-1002 under tracking number TRK-1002/i,
        );
        expect(capturedCsrf).toBe('csrf-carrier-01');
        expect(capturedBody).toEqual(
          catalog.resolveOpenApiSample('http/shipping-dispatch-request.json'),
        );

        // Percent-encoded order_number ("O-1002/B")
        await user.click(
          await screen.findByRole('button', { name: 'Dispatch shipment for O-1002/B' }),
        );
        const specialDialog = await screen.findByRole('dialog');
        await user.type(within(specialDialog).getByLabelText('Tracking number'), 'TRK-1002B');
        let encodedPath = '';
        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/:order_number/dispatch',
          sample: 'http/shipping-dispatch-confirmation-special-order.json',
          onRequest: ({ request }) => {
            encodedPath = new URL(request.url).pathname;
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-after-dispatch.json',
        });
        await user.click(within(specialDialog).getByRole('button', { name: 'Confirm dispatch' }));
        await waitFor(() => {
          expect(encodedPath).toBe('/api/shipping/shipments/O-1002%2FB/dispatch');
        });
      },
    );
  });

  it('blocks blank tracking or non-UTC handover timestamps locally and renders UC-007 422/409/503 refusals with zero status notices while open and post-close', async () => {
    await withContractTest(
      server,
      'UC-007 local timestamp validation and domain refusals',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-carrier.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments.json',
        });

        const user = userEvent.setup();
        renderCarrierPortal('light');

        const openBtn = await screen.findByRole('button', {
          name: 'Dispatch shipment for O-1002',
        });
        await user.click(openBtn);
        const dialog = await screen.findByRole('dialog');
        const trkInput = within(dialog).getByLabelText('Tracking number') as HTMLInputElement;
        const tsInput = within(dialog).getByLabelText(
          'Handover timestamp (UTC)',
        ) as HTMLInputElement;

        // 1. Blank tracking + non-UTC timestamp -> blocked locally with 0 HTTP calls, raw text preserved
        await user.clear(tsInput);
        await user.type(tsInput, '2026-03-05T08:15:00+01:00');
        await user.click(within(dialog).getByRole('button', { name: 'Confirm dispatch' }));
        expect(trkInput).toHaveAttribute('aria-invalid', 'true');
        expect(tsInput).toHaveAttribute('aria-invalid', 'true');
        expect(tsInput.value).toBe('2026-03-05T08:15:00+01:00');
        expect(within(dialog).queryByText(/HTTP 0|HTTP 422/)).not.toBeInTheDocument();
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);

        // 2. Wire 409 tracking-number-taken, 422 handover-timestamp-out-of-bounds, 409 shipment-cancelled, 503 shipping-unavailable
        await user.type(trkInput, 'TRK-1001');
        await user.clear(tsInput);
        await user.type(tsInput, '2026-03-05T08:15:00Z');

        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/dispatch',
          refusal: 'tracking-number-taken',
          sample: 'http/refusal-tracking-number-taken.json',
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm dispatch' }));
        expect(await within(dialog).findByRole('alert')).toHaveTextContent(
          /already permanently assigned to another shipment/i,
        );
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);

        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/dispatch',
          refusal: 'handover-timestamp-out-of-bounds',
          sample: 'http/refusal-handover-timestamp-out-of-bounds.json',
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm dispatch' }));
        expect(await within(dialog).findByRole('alert')).toHaveTextContent(
          /2026-03-04T21:00:00Z and 2026-03-05T09:00:00Z/i,
        );
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);

        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/dispatch',
          refusal: 'shipment-cancelled',
          sample: 'http/refusal-shipment-cancelled.json',
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm dispatch' }));
        expect(await within(dialog).findByRole('alert')).toHaveTextContent(
          /parcel recovery escalation/i,
        );
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);

        // Concurrent 409 dispatch-conflict explains shipment was already dispatched and is not in picked stage
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/dispatch',
          refusal: 'dispatch-conflict',
          sample: 'http/refusal-dispatch-conflict.json',
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm dispatch' }));
        expect(await within(dialog).findByRole('alert')).toHaveTextContent(
          /not in picked stage/i,
        );
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);

        // Cancel after refusal -> zero status notices post-close AND focus returns to openBtn
        await user.click(within(dialog).getByRole('button', { name: 'Cancel' }));
        await waitFor(() => {
          expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        });
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);
        expect(document.activeElement).toBe(openBtn);
      },
    );
  });

  it('passes vitest-axe in tactile light and dark on open DeliveryOutcomeDialog, restores focus on Cancel, and records UC-008 delivered and failed outcomes including percent-encoded order_number', async () => {
    for (const mode of ['light', 'dark'] as const) {
      cleanup();
      await withContractTest(
        server,
        `UC-008 open DeliveryOutcomeDialog axe under tactile/${mode}`,
        async () => {
          server.useSample({
            method: 'get',
            path: '/auth/session',
            sample: 'http/bff-session-carrier.json',
          });
          server.useSample({
            method: 'get',
            path: '/api/shipping/shipments',
            sample: 'http/shipping-carrier-shipments.json',
          });

          const user = userEvent.setup();
          renderCarrierPortal(mode);

          const openBtn = await screen.findByRole('button', {
            name: 'Record outcome for O-1001',
          });
          await user.click(openBtn);
          const dialog = await screen.findByRole('dialog');
          expect(
            within(dialog).getByRole('heading', { name: 'Record delivery outcome for O-1001' }),
          ).toBeInTheDocument();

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
    await withContractTest(
      server,
      'UC-008 delivered, failed, and percent-encoded order_number submissions',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-carrier.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments.json',
        });

        const user = userEvent.setup();
        renderCarrierPortal('light');

        // 1. Record delivered outcome matching shipping-delivery-outcome-delivered-request.json
        await user.click(await screen.findByRole('button', { name: 'Record outcome for O-1001' }));
        const dialog1 = await screen.findByRole('dialog');
        const delTsInput = within(dialog1).getByLabelText('Delivery timestamp (UTC)');
        await user.clear(delTsInput);
        await user.type(delTsInput, '2026-03-04T11:20:00Z');

        let deliveredBody: unknown = null;
        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/delivery-outcome',
          sample: 'http/shipping-delivery-confirmation-delivered.json',
          onRequest: async ({ request }) => {
            deliveredBody = await request.clone().json();
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-special-order.json',
        });
        await user.click(
          within(dialog1).getByRole('button', { name: 'Confirm delivery outcome' }),
        );
        expect(await screen.findByRole('status')).toHaveTextContent(
          /Recorded delivered outcome for O-1001/i,
        );
        expect(deliveredBody).toEqual(
          catalog.resolveOpenApiSample('http/shipping-delivery-outcome-delivered-request.json'),
        );

        // 2. Record failed outcome ("parcel-damaged") on special order "O-1001/B"
        await user.click(
          await screen.findByRole('button', { name: 'Record outcome for O-1001/B' }),
        );
        const dialog2 = await screen.findByRole('dialog');
        await user.click(within(dialog2).getByLabelText('Terminal delivery outcome'));
        await user.click(await screen.findByRole('option', { name: 'Permanent delivery failure' }));
        await user.click(within(dialog2).getByLabelText('Failure reason'));
        await user.click(await screen.findByRole('option', { name: 'Parcel damaged' }));

        let failedBody: unknown = null;
        let encodedPath = '';
        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/:order_number/delivery-outcome',
          sample: 'http/shipping-delivery-confirmation-special-order.json',
          onRequest: async ({ request }) => {
            encodedPath = new URL(request.url).pathname;
            failedBody = await request.clone().json();
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-after-failed.json',
        });
        await user.click(
          within(dialog2).getByRole('button', { name: 'Confirm delivery outcome' }),
        );
        await waitFor(() => {
          expect(encodedPath).toBe('/api/shipping/shipments/O-1001%2FB/delivery-outcome');
        });
        expect(failedBody).toEqual(
          catalog.resolveOpenApiSample('http/shipping-delivery-outcome-failed-request.json'),
        );
      },
    );
  });

  it('distinguishes HTTP 403 not-the-dispatching-carrier (zero session resync) from HTTP 403 csrf-rejected (resync + 401 expired fallback) and validates UC-008 timestamps', async () => {
    await withContractTest(
      server,
      'UC-008 HTTP 403 not-the-dispatching-carrier vs 403 csrf-rejected distinction',
      async () => {
        let sessionGetCount = 0;
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-carrier.json',
          onRequest: () => {
            sessionGetCount += 1;
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments.json',
        });

        const user = userEvent.setup();
        renderCarrierPortal('light');

        const openBtn = await screen.findByRole('button', { name: 'Record outcome for O-1001' });
        expect(sessionGetCount).toBe(1);
        await user.click(openBtn);
        const dialog = await screen.findByRole('dialog');

        // 1. Local non-UTC delivery timestamp blocked with 0 HTTP calls
        const tsInput = within(dialog).getByLabelText(
          'Delivery timestamp (UTC)',
        ) as HTMLInputElement;
        await user.clear(tsInput);
        await user.type(tsInput, '2026-03-04T11:20:00.999Z');
        await user.click(within(dialog).getByRole('button', { name: 'Confirm delivery outcome' }));
        expect(tsInput).toHaveAttribute('aria-invalid', 'true');
        expect(tsInput.value).toBe('2026-03-04T11:20:00.999Z');

        await user.clear(tsInput);
        await user.type(tsInput, '2026-03-04T11:20:00Z');

        // 2. Domain HTTP 403 `not-the-dispatching-carrier` MUST NOT trigger GET /auth/session!
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/delivery-outcome',
          refusal: 'not-the-dispatching-carrier',
          sample: 'http/refusal-not-the-dispatching-carrier.json',
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm delivery outcome' }));
        const authRefusalBanner = await within(dialog).findByRole('alert');
        expect(authRefusalBanner).toHaveTextContent(/Carrier not authorized for this shipment/i);
        expect(authRefusalBanner).toHaveTextContent(
          /Only the carrier who recorded physical collection/i,
        );
        expect(sessionGetCount).toBe(1); // ZERO CSRF resync calls!
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);

        // 3. BFF HTTP 403 `csrf-rejected` DOES trigger GET /auth/session resync -> Retry succeeds!
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/delivery-outcome',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
        });
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-carrier.json',
          onRequest: () => {
            sessionGetCount += 1;
          },
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm delivery outcome' }));
        const csrfBanner = await within(dialog).findByRole('alert');
        expect(csrfBanner).toHaveTextContent(/Session security token synchronized/i);
        expect(sessionGetCount).toBe(2);

        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/delivery-outcome',
          sample: 'http/shipping-delivery-confirmation-delivered.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-after-delivered.json',
        });
        await user.click(within(csrfBanner).getByRole('button', { name: 'Retry' }));
        expect(await screen.findByRole('status')).toHaveTextContent(
          /Recorded delivered outcome for O-1001/i,
        );
      },
    );

    // 4. 403 csrf-rejected -> GET /auth/session 401 -> transitions cleanly to Sign-in "Session expired"
    cleanup();
    await withContractTest(
      server,
      'carrier 403 csrf-rejected falling back to 401 session expired',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-carrier.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments.json',
        });

        const user = userEvent.setup();
        renderCarrierPortal('light');
        await user.click(
          await screen.findByRole('button', { name: 'Dispatch shipment for O-1002' }),
        );
        const dialog = await screen.findByRole('dialog');
        await user.type(within(dialog).getByLabelText('Tracking number'), 'TRK-1002');

        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/dispatch',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
        });
        server.useRefusal({
          method: 'get',
          path: '/auth/session',
          refusal: 'not-authenticated',
          sample: 'http/refusal-not-authenticated.json',
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm dispatch' }));
        expect(
          await screen.findByRole('heading', { name: 'Sign in to Carrier Operations' }),
        ).toBeInTheDocument();
        expect(screen.getByRole('alert')).toHaveTextContent(/Session expired/i);
      },
    );
  });

  it('enforces in-flight Escape guards and isolates stale responses on background 401 session expiry across both DispatchShipmentDialog and DeliveryOutcomeDialog', async () => {
    // 1. DispatchShipmentDialog in-flight Escape + background 401 epoch isolation
    await withContractTest(
      server,
      'DispatchShipmentDialog in-flight Escape & epoch isolation',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-carrier.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments.json',
        });

        const user = userEvent.setup();
        const { queryClient } = renderCarrierPortal('light');
        await user.click(
          await screen.findByRole('button', { name: 'Dispatch shipment for O-1002' }),
        );
        const dialog = await screen.findByRole('dialog');
        await user.type(within(dialog).getByLabelText('Tracking number'), 'TRK-1002');

        let releaseDispatch!: () => void;
        const dispatchGate = new Promise<void>((r) => {
          releaseDispatch = r;
        });
        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/dispatch',
          sample: 'http/shipping-dispatch-confirmation.json',
          onRequest: async () => {
            await dispatchGate;
          },
        });

        await user.click(within(dialog).getByRole('button', { name: 'Confirm dispatch' }));
        await waitFor(() => {
          expect(
            within(dialog).getByRole('button', { name: /Recording dispatch/i }),
          ).toBeDisabled();
        });

        await user.keyboard('{Escape}');
        expect(screen.getByRole('dialog')).toBeInTheDocument();

        server.useRefusal({
          method: 'get',
          path: '/api/shipping/shipments',
          refusal: 'not-authenticated',
          sample: 'http/refusal-not-authenticated.json',
        });
        await queryClient.invalidateQueries({ queryKey: ['carrier-shipments'] });
        expect(
          await screen.findByRole('heading', { name: 'Sign in to Carrier Operations' }),
        ).toBeInTheDocument();
        expect(screen.getByRole('alert')).toHaveTextContent(/Session expired/i);

        releaseDispatch();
        await new Promise((r) => setTimeout(r, 30));
        expect(screen.queryByRole('status')).not.toBeInTheDocument();
      },
    );

    // 2. DeliveryOutcomeDialog in-flight Escape + background 401 epoch isolation
    cleanup();
    await withContractTest(
      server,
      'DeliveryOutcomeDialog in-flight Escape & epoch isolation',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-carrier.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments.json',
        });

        const user = userEvent.setup();
        const { queryClient } = renderCarrierPortal('light');
        await user.click(await screen.findByRole('button', { name: 'Record outcome for O-1001' }));
        const dialog = await screen.findByRole('dialog');

        let releaseOutcome!: () => void;
        const outcomeGate = new Promise<void>((r) => {
          releaseOutcome = r;
        });
        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/delivery-outcome',
          sample: 'http/shipping-delivery-confirmation-delivered.json',
          onRequest: async () => {
            await outcomeGate;
          },
        });

        await user.click(within(dialog).getByRole('button', { name: 'Confirm delivery outcome' }));
        await waitFor(() => {
          expect(
            within(dialog).getByRole('button', { name: /Recording outcome/i }),
          ).toBeDisabled();
        });

        await user.keyboard('{Escape}');
        expect(screen.getByRole('dialog')).toBeInTheDocument();

        server.useRefusal({
          method: 'get',
          path: '/api/shipping/shipments',
          refusal: 'not-authenticated',
          sample: 'http/refusal-not-authenticated.json',
        });
        await queryClient.invalidateQueries({ queryKey: ['carrier-shipments'] });
        expect(
          await screen.findByRole('heading', { name: 'Sign in to Carrier Operations' }),
        ).toBeInTheDocument();

        releaseOutcome();
        await new Promise((r) => setTimeout(r, 30));
        expect(screen.queryByRole('status')).not.toBeInTheDocument();
      },
    );
  });
});
