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
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from 'vitest';

import { DeliveryOutcomeDialog } from '../features/delivery-outcome/DeliveryOutcomeDialog.js';
import { DispatchShipmentDialog } from '../features/dispatch-shipment/DispatchShipmentDialog.js';
import { CarrierWorkspace } from '../features/portal-shell/PortalShell.js';
import {
  createCarrierApiClient,
  type CarrierApiClient,
  type CarrierShipmentListResponse,
} from '../lib/api.js';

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

        // Sign out hits 403 csrf-rejected once -> resyncs -> Retry sign out succeeds (204) with rotated token
        server.useRefusal({
          method: 'delete',
          path: '/auth/session',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
        });
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-carrier-rotated.json',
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
        expect(signOutCsrf).toBe('csrf-carrier-rotated-02');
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

        // L1: Selecting "Delivery failed" sends exact query parameter `stage=delivery-failed`
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-after-failed.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(screen.getByLabelText('Shipment stage'));
        await user.click(await screen.findByRole('option', { name: 'Delivery failed' }));
        await waitFor(() => {
          expect(
            new URL(observedUrls[observedUrls.length - 1] ?? 'http://localhost/').searchParams.get(
              'stage',
            ),
          ).toBe('delivery-failed');
        });

        // 2. Sort order change from Page 2 resets cursor
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-page-1.json',
        });
        await user.click(screen.getByRole('button', { name: /Clear filters/i }));
        expect(await screen.findByText('O-1004')).toBeInTheDocument();

        // L9: Unsubmitted draft text in search or date does NOT count as an active filter ("Clear filters" stays hidden)
        const searchFieldForDraft = screen.getByLabelText('Search shipments');
        await user.type(searchFieldForDraft, 'draft-only');
        expect(screen.queryByRole('button', { name: /Clear filters/i })).toBeNull();
        await user.clear(searchFieldForDraft);

        // C-M11: Submitting search "CB2" sends exact query parameter `q=CB2`
        await user.type(searchFieldForDraft, 'CB2');
        let searchCb2Url = '';
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-search-cb2.json',
          onRequest: ({ request }) => {
            searchCb2Url = request.url;
          },
        });
        await user.click(screen.getByRole('button', { name: 'Search' }));
        await waitFor(() => {
          expect(searchCb2Url).not.toBe('');
        });
        expect(new URL(searchCb2Url).searchParams.get('q')).toBe('CB2');
        expect(screen.getByRole('button', { name: /Clear filters/i })).toBeInTheDocument();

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
        await waitFor(() => {
          expect(screen.getByRole('button', { name: 'Record outcome for O-1001/B' })).toHaveFocus();
        });
        expect(document.activeElement).not.toBe(document.body);

        // Percent-encoded order_number ("O-1002/B") -> refreshed table has O-1002 in dispatched stage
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
        // M2(a): Dispatching O-1002 when refreshed list contains `Record outcome for O-1002` focuses that exact action
        await waitFor(() => {
          expect(screen.getByRole('button', { name: 'Record outcome for O-1001' })).toHaveFocus();
        });
        expect(document.activeElement).not.toBe(document.body);
      },
    );
  });

  it('blocks blank tracking or non-UTC/lowercase-z handover timestamps locally, preserves outer spaces verbatim, enforces Retry affordances on 403/409/422/503, and focuses Record outcome for O-1002 on 503 Retry recovery', async () => {
    await withContractTest(
      server,
      'UC-007 local timestamp validation, verbatim tracking spaces, domain refusals, and 503 Retry recovery',
      async () => {
        let sessionGetCalls = 0;
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-carrier.json',
          onRequest: () => {
            sessionGetCalls += 1;
          },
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
        expect(sessionGetCalls).toBe(1);
        await user.click(openBtn);
        const dialog = await screen.findByRole('dialog');
        const trkInput = within(dialog).getByLabelText('Tracking number') as HTMLInputElement;
        const tsInput = within(dialog).getByLabelText(
          'Handover timestamp (UTC)',
        ) as HTMLInputElement;

        let dispatchPutCalls = 0;
        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/dispatch',
          sample: 'http/shipping-dispatch-confirmation.json',
          onRequest: () => {
            dispatchPutCalls += 1;
          },
        });

        // 1. Blank tracking + non-UTC timestamp -> blocked locally with 0 HTTP calls, raw text preserved
        await user.clear(tsInput);
        await user.type(tsInput, '2026-03-05T08:15:00+01:00');
        await user.click(within(dialog).getByRole('button', { name: 'Confirm dispatch' }));
        expect(trkInput).toHaveAttribute('aria-invalid', 'true');
        expect(tsInput).toHaveAttribute('aria-invalid', 'true');
        expect(tsInput.value).toBe('2026-03-05T08:15:00+01:00');
        expect(within(dialog).queryByText(/HTTP 0|HTTP 422/)).not.toBeInTheDocument();
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);
        expect(dispatchPutCalls).toBe(0);

        // C-M13: Lowercase 'z' in UTC timestamp ("2026-03-05T08:15:00z") MUST be rejected locally with 0 PUT calls
        await user.type(trkInput, 'TRK-1002');
        await user.clear(tsInput);
        await user.type(tsInput, '2026-03-05T08:15:00z');
        await user.click(within(dialog).getByRole('button', { name: 'Confirm dispatch' }));
        expect(tsInput).toHaveAttribute('aria-invalid', 'true');
        expect(dispatchPutCalls).toBe(0);

        // C-M10: Outer whitespace in tracking_number (" TRK-1002 ") is sent verbatim without .trim() (BR-SHP-009)
        await user.clear(trkInput);
        await user.type(trkInput, ' TRK-1002 ');
        await user.clear(tsInput);
        await user.type(tsInput, '2026-03-05T08:15:00Z');
        let verbatimDispatchBody: unknown = null;
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/dispatch',
          refusal: 'tracking-number-malformed',
          sample: 'http/refusal-tracking-number-malformed.json',
          onRequest: async ({ request }) => {
            verbatimDispatchBody = await request.clone().json();
          },
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm dispatch' }));
        const malformedTrkBanner = await within(dialog).findByRole('alert');
        expect(verbatimDispatchBody).toMatchObject({ tracking_number: ' TRK-1002 ' });
        expect(within(malformedTrkBanner).queryByRole('button', { name: /retry/i })).toBeNull();

        // 2. Wire 409 tracking-number-taken, 422 handover-timestamp-out-of-bounds, 409 shipment-cancelled, 403 not-authorised, 409 dispatch-conflict
        await user.clear(trkInput);
        await user.type(trkInput, 'TRK-1001');

        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/dispatch',
          refusal: 'tracking-number-taken',
          sample: 'http/refusal-tracking-number-taken.json',
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm dispatch' }));
        const trkTakenAlert = await within(dialog).findByRole('alert');
        expect(trkTakenAlert).toHaveTextContent(
          /already permanently assigned to another shipment/i,
        );
        expect(within(trkTakenAlert).queryByRole('button', { name: /retry/i })).toBeNull();
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);

        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/dispatch',
          refusal: 'handover-timestamp-out-of-bounds',
          sample: 'http/refusal-handover-timestamp-out-of-bounds.json',
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm dispatch' }));
        const oobAlert = await within(dialog).findByRole('alert');
        expect(oobAlert).toHaveTextContent(
          /2026-03-04T21:00:00Z and 2026-03-05T09:00:00Z/i,
        );
        expect(within(oobAlert).queryByRole('button', { name: /retry/i })).toBeNull();
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);

        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/dispatch',
          refusal: 'shipment-cancelled',
          sample: 'http/refusal-shipment-cancelled.json',
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm dispatch' }));
        const cancelledAlert = await within(dialog).findByRole('alert');
        expect(cancelledAlert).toHaveTextContent(/parcel recovery escalation/i);
        expect(within(cancelledAlert).queryByRole('button', { name: /retry/i })).toBeNull();
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);

        // C-M8: Non-CSRF 403 (`not-authorised`) on DispatchShipmentDialog MUST NOT trigger GET /auth/session and MUST NOT expose Retry
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/dispatch',
          refusal: 'not-authorised',
          sample: 'http/refusal-not-authorised.json',
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm dispatch' }));
        const nonCsrf403Alert = await within(dialog).findByRole('alert');
        expect(nonCsrf403Alert).toHaveTextContent(/carrier role/i);
        expect(sessionGetCalls).toBe(1);
        expect(within(nonCsrf403Alert).queryByRole('button', { name: /retry/i })).toBeNull();

        // Concurrent 409 dispatch-conflict explains shipment was already dispatched and is not in picked stage
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/dispatch',
          refusal: 'dispatch-conflict',
          sample: 'http/refusal-dispatch-conflict.json',
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm dispatch' }));
        const conflictAlert = await within(dialog).findByRole('alert');
        expect(conflictAlert).toHaveTextContent(/not in picked stage/i);
        expect(within(conflictAlert).queryByRole('button', { name: /retry/i })).toBeNull();
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);

        // Cancel after refusal -> zero status notices post-close AND focus returns to openBtn
        await user.click(within(dialog).getByRole('button', { name: 'Cancel' }));
        await waitFor(() => {
          expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        });
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);
        expect(document.activeElement).toBe(openBtn);

        // C-M7 + L6 + M2(a): Reopen O-1002, hit 503 shipping-unavailable -> Retry button IS rendered and succeeds -> focus lands on `Record outcome for O-1002`!
        await user.click(openBtn);
        const retryDialog = await screen.findByRole('dialog');
        await user.type(within(retryDialog).getByLabelText('Tracking number'), 'TRK-1002');
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/dispatch',
          refusal: 'shipping-unavailable',
          sample: 'http/refusal-shipping-unavailable.json',
        });
        await user.click(within(retryDialog).getByRole('button', { name: 'Confirm dispatch' }));
        const alert503 = await within(retryDialog).findByRole('alert');
        expect(alert503).toHaveTextContent(/shipping-unavailable/i);

        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/dispatch',
          sample: 'http/shipping-dispatch-confirmation.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-after-dispatch.json',
        });
        await user.click(within(alert503).getByRole('button', { name: 'Retry' }));
        expect(await screen.findByRole('status')).toHaveTextContent(
          /Dispatched O-1002 under tracking number TRK-1002/i,
        );
        await waitFor(() => {
          expect(screen.getByRole('button', { name: 'Record outcome for O-1002' })).toHaveFocus();
        });
        expect(document.activeElement).not.toBe(document.body);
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
          'Recorded delivered outcome for O-1001.',
        );
        expect(deliveredBody).toEqual(
          catalog.resolveOpenApiSample('http/shipping-delivery-outcome-delivered-request.json'),
        );
        await waitFor(() => {
          expect(screen.getByRole('button', { name: 'Record outcome for O-1001/B' })).toHaveFocus();
        });
        expect(document.activeElement).not.toBe(document.body);

        // 2. Percent-encoded special order "O-1001/B" delivered outcome
        await user.click(
          await screen.findByRole('button', { name: 'Record outcome for O-1001/B' }),
        );
        const dialogSpecial = await screen.findByRole('dialog');
        let encodedPath = '';
        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/:order_number/delivery-outcome',
          sample: 'http/shipping-delivery-confirmation-special-order.json',
          onRequest: ({ request }) => {
            encodedPath = new URL(request.url).pathname;
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-dispatched.json',
        });
        await user.click(
          within(dialogSpecial).getByRole('button', { name: 'Confirm delivery outcome' }),
        );
        await waitFor(() => {
          expect(encodedPath).toBe('/api/shipping/shipments/O-1001%2FB/delivery-outcome');
        });
        expect(await screen.findByRole('status')).toHaveTextContent(
          'Recorded delivered outcome for O-1001/B.',
        );
        await waitFor(() => {
          expect(screen.getByRole('button', { name: 'Record outcome for O-1001' })).toHaveFocus();
        });

        // 3. L1 + C-M4: Switching to "Permanent delivery failure" starts with unselected failure reason ("Select failure reason...")
        //    and blocks submission locally until a failure reason is chosen, then records "parcel-damaged"
        await user.click(await screen.findByRole('button', { name: 'Record outcome for O-1001' }));
        const dialog2 = await screen.findByRole('dialog');
        await user.click(within(dialog2).getByLabelText('Terminal delivery outcome'));
        await user.click(await screen.findByRole('option', { name: 'Permanent delivery failure' }));

        const reasonTrigger = within(dialog2).getByLabelText('Failure reason');
        expect(reasonTrigger).toHaveTextContent('Select failure reason...');
        await user.click(
          within(dialog2).getByRole('button', { name: 'Confirm delivery outcome' }),
        );
        expect(reasonTrigger).toHaveAttribute('aria-invalid', 'true');
        expect(reasonTrigger.getAttribute('aria-describedby')).toBeTruthy();
        expect(
          within(dialog2).getByText('Select a delivery failure reason before confirming.'),
        ).toBeInTheDocument();

        await user.click(reasonTrigger);
        await user.click(await screen.findByRole('option', { name: 'Parcel damaged' }));

        let failedBody: unknown = null;
        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/delivery-outcome',
          sample: 'http/shipping-delivery-confirmation-failed.json',
          onRequest: async ({ request }) => {
            failedBody = await request.clone().json();
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-dispatched.json',
        });
        await user.click(
          within(dialog2).getByRole('button', { name: 'Confirm delivery outcome' }),
        );
        await waitFor(() => {
          expect(failedBody).toEqual(
            catalog.resolveOpenApiSample('http/shipping-delivery-outcome-failed-request.json'),
          );
        });
        expect(await screen.findByRole('status')).toHaveTextContent(
          'Recorded failed delivery for O-1001 (Parcel damaged).',
        );
        await waitFor(() => {
          expect(screen.getByRole('button', { name: 'Record outcome for O-1001' })).toHaveFocus();
        });

        // 4. C-M5 & C-M12: Record "parcel-lost" AND "recipient-absent" failure reasons matching exact golden request samples
        await user.click(await screen.findByRole('button', { name: 'Record outcome for O-1001' }));
        const dialogLost = await screen.findByRole('dialog');
        await user.click(within(dialogLost).getByLabelText('Terminal delivery outcome'));
        await user.click(await screen.findByRole('option', { name: 'Permanent delivery failure' }));
        await user.click(within(dialogLost).getByLabelText('Failure reason'));
        await user.click(await screen.findByRole('option', { name: 'Parcel lost' }));

        let lostBody: unknown = null;
        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/delivery-outcome',
          sample: 'http/shipping-delivery-confirmation-failed.json',
          onRequest: async ({ request }) => {
            lostBody = await request.clone().json();
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-dispatched.json',
        });
        await user.click(
          within(dialogLost).getByRole('button', { name: 'Confirm delivery outcome' }),
        );
        await waitFor(() => {
          expect(lostBody).toEqual(
            catalog.resolveOpenApiSample('http/shipping-delivery-outcome-lost-request.json'),
          );
        });
        expect(await screen.findByRole('status')).toHaveTextContent(
          'Recorded failed delivery for O-1001 (Parcel lost).',
        );

        await user.click(await screen.findByRole('button', { name: 'Record outcome for O-1001' }));
        const dialogAbsent = await screen.findByRole('dialog');
        await user.click(within(dialogAbsent).getByLabelText('Terminal delivery outcome'));
        await user.click(await screen.findByRole('option', { name: 'Permanent delivery failure' }));
        await user.click(within(dialogAbsent).getByLabelText('Failure reason'));
        await user.click(await screen.findByRole('option', { name: 'Recipient absent' }));

        let absentBody: unknown = null;
        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/delivery-outcome',
          sample: 'http/shipping-delivery-confirmation-failed.json',
          onRequest: async ({ request }) => {
            absentBody = await request.clone().json();
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-after-failed.json',
        });
        await user.click(
          within(dialogAbsent).getByRole('button', { name: 'Confirm delivery outcome' }),
        );
        await waitFor(() => {
          expect(absentBody).toEqual(
            catalog.resolveOpenApiSample('http/shipping-delivery-outcome-absent-request.json'),
          );
        });
        expect(await screen.findByRole('status')).toHaveTextContent(
          'Recorded failed delivery for O-1001 (Recipient absent).',
        );
        await waitFor(() => {
          expect(
            screen.getByRole('button', { name: 'Dispatch shipment for O-1002' }),
          ).toHaveFocus();
        });
        expect(document.activeElement).not.toBe(document.body);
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

        // 1. Local non-UTC or lowercase-z delivery timestamp blocked with 0 HTTP calls
        const tsInput = within(dialog).getByLabelText(
          'Delivery timestamp (UTC)',
        ) as HTMLInputElement;
        await user.clear(tsInput);
        await user.type(tsInput, '2026-03-04T11:20:00.999Z');
        await user.click(within(dialog).getByRole('button', { name: 'Confirm delivery outcome' }));
        expect(tsInput).toHaveAttribute('aria-invalid', 'true');
        expect(tsInput.value).toBe('2026-03-04T11:20:00.999Z');

        await user.clear(tsInput);
        await user.type(tsInput, '2026-03-04T11:20:00z');
        await user.click(within(dialog).getByRole('button', { name: 'Confirm delivery outcome' }));
        expect(tsInput).toHaveAttribute('aria-invalid', 'true');

        await user.clear(tsInput);
        await user.type(tsInput, '2026-03-04T11:20:00Z');

        // 2. Domain HTTP 403 `not-the-dispatching-carrier` MUST NOT trigger GET /auth/session and MUST NOT expose Retry (C-M6)!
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
        expect(within(authRefusalBanner).queryByRole('button', { name: /retry/i })).toBeNull();
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);

        // Terminal 422 and 409 on DeliveryOutcomeDialog also expose ZERO Retry buttons, whereas 503 DOES expose Retry
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/delivery-outcome',
          refusal: 'delivery-timestamp-out-of-bounds',
          sample: 'http/refusal-delivery-timestamp-out-of-bounds.json',
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm delivery outcome' }));
        const tsOobAlert = await within(dialog).findByRole('alert');
        expect(within(tsOobAlert).queryByRole('button', { name: /retry/i })).toBeNull();

        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/delivery-outcome',
          refusal: 'delivery-outcome-conflict',
          sample: 'http/refusal-delivery-outcome-conflict.json',
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm delivery outcome' }));
        const outcomeConflictAlert = await within(dialog).findByRole('alert');
        expect(within(outcomeConflictAlert).queryByRole('button', { name: /retry/i })).toBeNull();

        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/delivery-outcome',
          refusal: 'shipping-unavailable',
          sample: 'http/refusal-shipping-unavailable.json',
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm delivery outcome' }));
        const outcome503Alert = await within(dialog).findByRole('alert');
        expect(within(outcome503Alert).getByRole('button', { name: 'Retry' })).toBeInTheDocument();

        // 3. BFF HTTP 403 `csrf-rejected` DOES trigger GET /auth/session resync with rotated token -> Retry sends rotated X-CSRF-Token!
        const seenOutcomeCsrfTokens: Array<string | null> = [];
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/delivery-outcome',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
          onRequest: ({ request }) => {
            seenOutcomeCsrfTokens.push(request.headers.get('x-csrf-token'));
          },
        });
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-carrier-rotated.json',
          onRequest: () => {
            sessionGetCount += 1;
          },
        });
        await user.click(within(outcome503Alert).getByRole('button', { name: 'Retry' }));
        const csrfBanner = await within(dialog).findByRole('alert');
        expect(csrfBanner).toHaveTextContent(/Session security token synchronized/i);
        expect(sessionGetCount).toBe(2);

        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/delivery-outcome',
          sample: 'http/shipping-delivery-confirmation-delivered.json',
          onRequest: ({ request }) => {
            seenOutcomeCsrfTokens.push(request.headers.get('x-csrf-token'));
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/shipments',
          sample: 'http/shipping-carrier-shipments-empty.json',
        });
        await user.click(within(csrfBanner).getByRole('button', { name: 'Retry' }));
        expect(await screen.findByRole('status')).toHaveTextContent(
          /Recorded delivered outcome for O-1001/i,
        );
        expect(seenOutcomeCsrfTokens).toEqual(['csrf-carrier-01', 'csrf-carrier-rotated-02']);
        // M2(c): With empty table and zero active filters, focus falls back cleanly to Carrier shipments explorer landmark (never document.body)
        await waitFor(() => {
          expect(
            screen.getByRole('region', { name: 'Carrier shipments explorer' }),
          ).toHaveFocus();
        });
        expect(document.activeElement).not.toBe(document.body);
      },
    );

    // 3b. Post-mutation 503 refresh keeps focus on Carrier shipments explorer landmark (never document.body)
    cleanup();
    await withContractTest(
      server,
      'carrier post-mutation 503 refresh focus fallback',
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

        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/dispatch',
          sample: 'http/shipping-dispatch-confirmation.json',
        });
        server.useRefusal({
          method: 'get',
          path: '/api/shipping/shipments',
          refusal: 'shipping-unavailable',
          sample: 'http/refusal-shipping-unavailable.json',
        });

        await user.click(within(dialog).getByRole('button', { name: 'Confirm dispatch' }));
        expect(await screen.findByRole('alert')).toHaveTextContent(
          /Unable to load carrier shipments/i,
        );
        await waitFor(() => {
          expect(
            screen.getByRole('region', { name: 'Carrier shipments explorer' }),
          ).toHaveFocus();
        });
        expect(document.activeElement).not.toBe(document.body);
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

  it('transitions directly to Sign-in on 401 not-authenticated from PUT across both DispatchShipmentDialog and DeliveryOutcomeDialog', async () => {
    // C-M18: Direct 401 on PUT /dispatch
    await withContractTest(server, 'DispatchShipmentDialog direct PUT 401 expiry', async () => {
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
        refusal: 'not-authenticated',
        sample: 'http/refusal-not-authenticated.json',
      });
      await user.click(within(dialog).getByRole('button', { name: 'Confirm dispatch' }));
      expect(
        await screen.findByRole('heading', { name: 'Sign in to Carrier Operations' }),
      ).toBeInTheDocument();
      expect(screen.getByRole('alert')).toHaveTextContent(/Session expired/i);
    });

    // C-M18b: Direct 401 on PUT /delivery-outcome
    cleanup();
    await withContractTest(server, 'DeliveryOutcomeDialog direct PUT 401 expiry', async () => {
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
      await user.click(await screen.findByRole('button', { name: 'Record outcome for O-1001' }));
      const dialog = await screen.findByRole('dialog');
      server.useRefusal({
        method: 'put',
        path: '/api/shipping/shipments/O-1001/delivery-outcome',
        refusal: 'not-authenticated',
        sample: 'http/refusal-not-authenticated.json',
      });
      await user.click(within(dialog).getByRole('button', { name: 'Confirm delivery outcome' }));
      expect(
        await screen.findByRole('heading', { name: 'Sign in to Carrier Operations' }),
      ).toBeInTheDocument();
      expect(screen.getByRole('alert')).toHaveTextContent(/Session expired/i);
    });
  });

  it('isolates stale in-flight 200, 422, and 403 csrf-rejected responses on DispatchShipmentDialog and DeliveryOutcomeDialog while mounted and on unmount', async () => {
    await withContractTest(
      server,
      'DispatchShipmentDialog & DeliveryOutcomeDialog epoch guards while mounted and on unmount',
      async () => {
        const listSample = catalog.resolveOpenApiSample(
          'http/shipping-carrier-shipments.json',
        ) as CarrierShipmentListResponse;
        const dispatchedShp = listSample.shipments[0]!; // O-1001 (dispatched)
        const pickedShp = listSample.shipments[1]!; // O-1002 (picked)

        const api = createCarrierApiClient();
        api.setCsrfToken('csrf-carrier-01');
        const user = userEvent.setup();

        // --- A. DispatchShipmentDialog mounted prop-change & unmount epoch guards (C-M1/b/c) ---
        const onDispatchClose = vi.fn();
        const onDispatched = vi.fn();
        const onDispatchExpired = vi.fn();

        let releaseDisp200!: () => void;
        const disp200Gate = new Promise<void>((r) => {
          releaseDisp200 = r;
        });
        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/dispatch',
          sample: 'http/shipping-dispatch-confirmation.json',
          onRequest: async () => {
            await disp200Gate;
          },
        });

        const mountedDisp = renderWithDesignSystem(
          <DispatchShipmentDialog
            api={api}
            shipment={pickedShp}
            onClose={onDispatchClose}
            onDispatched={onDispatched}
            onSessionExpired={onDispatchExpired}
          />,
          { system: 'tactile', mode: 'light' },
        );

        const d1 = await screen.findByRole('dialog');
        await user.type(within(d1).getByLabelText('Tracking number'), 'TRK-1002');
        await user.click(within(d1).getByRole('button', { name: 'Confirm dispatch' }));
        await waitFor(() => {
          expect(screen.getByRole('button', { name: /Recording dispatch/i })).toBeDisabled();
        });

        // Switch shipment while staying mounted
        mountedDisp.rerender(
          <DispatchShipmentDialog
            api={api}
            shipment={dispatchedShp}
            onClose={onDispatchClose}
            onDispatched={onDispatched}
            onSessionExpired={onDispatchExpired}
          />,
        );
        releaseDisp200();
        await new Promise((r) => setTimeout(r, 25));
        expect(onDispatchClose).not.toHaveBeenCalled();
        expect(onDispatched).not.toHaveBeenCalled();

        // In-flight 422 while mounted
        let releaseDisp422!: () => void;
        const disp422Gate = new Promise<void>((r) => {
          releaseDisp422 = r;
        });
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/dispatch',
          refusal: 'tracking-number-malformed',
          sample: 'http/refusal-tracking-number-malformed.json',
          onRequest: async () => {
            await disp422Gate;
          },
        });
        const d2 = await screen.findByRole('dialog');
        await user.type(within(d2).getByLabelText('Tracking number'), 'BAD');
        await user.click(within(d2).getByRole('button', { name: 'Confirm dispatch' }));
        await waitFor(() => {
          expect(screen.getByRole('button', { name: /Recording dispatch/i })).toBeDisabled();
        });
        mountedDisp.rerender(
          <DispatchShipmentDialog
            api={api}
            shipment={pickedShp}
            onClose={onDispatchClose}
            onDispatched={onDispatched}
            onSessionExpired={onDispatchExpired}
          />,
        );
        releaseDisp422();
        await new Promise((r) => setTimeout(r, 25));
        expect(screen.queryByRole('alert')).not.toBeInTheDocument();

        // In-flight 403 csrf-rejected resync while mounted
        let releaseDispCsrf!: () => void;
        const dispCsrfGate = new Promise<void>((r) => {
          releaseDispCsrf = r;
        });
        let dispSessionCalls = 0;
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/dispatch',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
        });
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-carrier-rotated.json',
          onRequest: async () => {
            dispSessionCalls += 1;
            await dispCsrfGate;
          },
        });
        mountedDisp.rerender(
          <DispatchShipmentDialog
            api={api}
            shipment={pickedShp}
            onClose={onDispatchClose}
            onDispatched={onDispatched}
            onSessionExpired={onDispatchExpired}
            onCsrfRejected={async () => {
              await api.getBffSession();
              return 'resynced';
            }}
          />,
        );
        const d3 = await screen.findByRole('dialog');
        await user.type(within(d3).getByLabelText('Tracking number'), 'TRK-1002');
        await user.click(within(d3).getByRole('button', { name: 'Confirm dispatch' }));
        await waitFor(() => {
          expect(dispSessionCalls).toBe(1);
        });
        mountedDisp.rerender(
          <DispatchShipmentDialog
            api={api}
            shipment={dispatchedShp}
            onClose={onDispatchClose}
            onDispatched={onDispatched}
            onSessionExpired={onDispatchExpired}
          />,
        );
        releaseDispCsrf();
        await new Promise((r) => setTimeout(r, 25));
        expect(screen.queryByRole('alert')).not.toBeInTheDocument();

        // Direct unmount() on DispatchShipmentDialog with PUT in-flight
        const onDispUnmountClose = vi.fn();
        const onDispUnmountDone = vi.fn();
        let releaseDispUnmount!: () => void;
        const dispUnmountGate = new Promise<void>((r) => {
          releaseDispUnmount = r;
        });
        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/dispatch',
          sample: 'http/shipping-dispatch-confirmation.json',
          onRequest: async () => {
            await dispUnmountGate;
          },
        });
        mountedDisp.rerender(
          <DispatchShipmentDialog
            api={api}
            shipment={dispatchedShp}
            onClose={onDispUnmountClose}
            onDispatched={onDispUnmountDone}
          />,
        );
        const d4 = await screen.findByRole('dialog');
        await user.type(within(d4).getByLabelText('Tracking number'), 'TRK-1001');
        await user.click(within(d4).getByRole('button', { name: 'Confirm dispatch' }));
        await waitFor(() => {
          expect(screen.getByRole('button', { name: /Recording dispatch/i })).toBeDisabled();
        });
        mountedDisp.unmount();
        releaseDispUnmount();
        await new Promise((r) => setTimeout(r, 25));
        expect(onDispUnmountClose).not.toHaveBeenCalled();
        expect(onDispUnmountDone).not.toHaveBeenCalled();

        // --- B. DeliveryOutcomeDialog mounted prop-change & unmount epoch guards (C-M2) ---
        cleanup();
        const onOutClose = vi.fn();
        const onOutcomeRecorded = vi.fn();
        const onOutExpired = vi.fn();

        let releaseOut200!: () => void;
        const out200Gate = new Promise<void>((r) => {
          releaseOut200 = r;
        });
        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/delivery-outcome',
          sample: 'http/shipping-delivery-confirmation-delivered.json',
          onRequest: async () => {
            await out200Gate;
          },
        });

        const mountedOut = renderWithDesignSystem(
          <DeliveryOutcomeDialog
            api={api}
            shipment={dispatchedShp}
            onClose={onOutClose}
            onOutcomeRecorded={onOutcomeRecorded}
            onSessionExpired={onOutExpired}
          />,
          { system: 'tactile', mode: 'light' },
        );

        await user.click(
          within(await screen.findByRole('dialog')).getByRole('button', {
            name: 'Confirm delivery outcome',
          }),
        );
        await waitFor(() => {
          expect(screen.getByRole('button', { name: /Recording outcome/i })).toBeDisabled();
        });
        mountedOut.rerender(
          <DeliveryOutcomeDialog
            api={api}
            shipment={pickedShp}
            onClose={onOutClose}
            onOutcomeRecorded={onOutcomeRecorded}
            onSessionExpired={onOutExpired}
          />,
        );
        releaseOut200();
        await new Promise((r) => setTimeout(r, 25));
        expect(onOutClose).not.toHaveBeenCalled();
        expect(onOutcomeRecorded).not.toHaveBeenCalled();

        // In-flight 422 while mounted on DeliveryOutcomeDialog
        let releaseOut422!: () => void;
        const out422Gate = new Promise<void>((r) => {
          releaseOut422 = r;
        });
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/delivery-outcome',
          refusal: 'delivery-timestamp-out-of-bounds',
          sample: 'http/refusal-delivery-timestamp-out-of-bounds.json',
          onRequest: async () => {
            await out422Gate;
          },
        });
        await user.click(
          within(await screen.findByRole('dialog')).getByRole('button', {
            name: 'Confirm delivery outcome',
          }),
        );
        await waitFor(() => {
          expect(screen.getByRole('button', { name: /Recording outcome/i })).toBeDisabled();
        });
        mountedOut.rerender(
          <DeliveryOutcomeDialog
            api={api}
            shipment={dispatchedShp}
            onClose={onOutClose}
            onOutcomeRecorded={onOutcomeRecorded}
            onSessionExpired={onOutExpired}
          />,
        );
        releaseOut422();
        await new Promise((r) => setTimeout(r, 25));
        expect(screen.queryByRole('alert')).not.toBeInTheDocument();

        // In-flight 403 csrf-rejected resync while mounted on DeliveryOutcomeDialog
        let releaseOutCsrf!: () => void;
        const outCsrfGate = new Promise<void>((r) => {
          releaseOutCsrf = r;
        });
        let outSessionCalls = 0;
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/delivery-outcome',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
        });
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-carrier-rotated.json',
          onRequest: async () => {
            outSessionCalls += 1;
            await outCsrfGate;
          },
        });
        mountedOut.rerender(
          <DeliveryOutcomeDialog
            api={api}
            shipment={dispatchedShp}
            onClose={onOutClose}
            onOutcomeRecorded={onOutcomeRecorded}
            onSessionExpired={onOutExpired}
            onCsrfRejected={async () => {
              await api.getBffSession();
              return 'resynced';
            }}
          />,
        );
        await user.click(
          within(await screen.findByRole('dialog')).getByRole('button', {
            name: 'Confirm delivery outcome',
          }),
        );
        await waitFor(() => {
          expect(outSessionCalls).toBe(1);
        });
        mountedOut.rerender(
          <DeliveryOutcomeDialog
            api={api}
            shipment={pickedShp}
            onClose={onOutClose}
            onOutcomeRecorded={onOutcomeRecorded}
            onSessionExpired={onOutExpired}
          />,
        );
        releaseOutCsrf();
        await new Promise((r) => setTimeout(r, 25));
        expect(screen.queryByRole('alert')).not.toBeInTheDocument();

        // Direct unmount() on DeliveryOutcomeDialog with PUT in-flight
        const onOutUnmountClose = vi.fn();
        const onOutUnmountDone = vi.fn();
        let releaseOutUnmount!: () => void;
        const outUnmountGate = new Promise<void>((r) => {
          releaseOutUnmount = r;
        });
        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/delivery-outcome',
          sample: 'http/shipping-delivery-confirmation-delivered.json',
          onRequest: async () => {
            await outUnmountGate;
          },
        });
        mountedOut.rerender(
          <DeliveryOutcomeDialog
            api={api}
            shipment={pickedShp}
            onClose={onOutUnmountClose}
            onOutcomeRecorded={onOutUnmountDone}
          />,
        );
        await user.click(
          within(await screen.findByRole('dialog')).getByRole('button', {
            name: 'Confirm delivery outcome',
          }),
        );
        await waitFor(() => {
          expect(screen.getByRole('button', { name: /Recording outcome/i })).toBeDisabled();
        });
        mountedOut.unmount();
        releaseOutUnmount();
        await new Promise((r) => setTimeout(r, 25));
        expect(onOutUnmountClose).not.toHaveBeenCalled();
        expect(onOutUnmountDone).not.toHaveBeenCalled();
      },
    );
  });
});
