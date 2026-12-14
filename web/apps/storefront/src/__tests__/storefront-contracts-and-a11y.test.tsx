import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { DesignSystemProvider } from '@kit/design-systems';
import {
  act,
  cleanup,
  createContractTestServer,
  expectNoAxeViolations,
  loadContractSampleCatalog,
  render,
  renderWithDesignSystem,
  screen,
  userEvent,
  waitFor,
  withContractTest,
  within,
} from '@kit/testing';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from 'vitest';

import { App } from '../App.js';
import { CancelOrderDialog } from '../features/cancel-order/CancelOrderDialog.js';
import { PayOrderDialog } from '../features/pay-order/PayOrderDialog.js';
import {
  PlaceOrderPanel,
  type CsrfResyncOutcome,
} from '../features/place-order/PlaceOrderPanel.js';
import {
  StorefrontWorkspace,
  type StorefrontWorkspaceProps,
} from '../features/portal-shell/PortalShell.js';
import { RequestRefundDialog } from '../features/request-refund/RequestRefundDialog.js';
import {
  createStorefrontApiClient,
  type OrderViewResponse,
} from '../lib/api.js';
import type { BasketLineItem } from '../lib/pricing.js';
import { clearPersistedThemeMode } from '../lib/theme.js';

const THIS_DIR = dirname(fileURLToPath(import.meta.url));
const CONTRACTS_ROOT = resolve(THIS_DIR, '../../../../../contracts');

const catalog = loadContractSampleCatalog({ contractsRoot: CONTRACTS_ROOT });
const server = createContractTestServer({ catalog });

function renderStorefrontPortal(
  colorMode: 'light' | 'dark' = 'light',
  workspaceProps: StorefrontWorkspaceProps = {},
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
      <StorefrontWorkspace
        defaultDeliveryDate="2026-03-04"
        paymentPendingMaxAutoRetries={0}
        paymentPendingRetryDelayMs={0}
        orderSyncMaxPolls={1}
        orderSyncPollDelayMs={0}
        {...workspaceProps}
      />
    </QueryClientProvider>,
    {
      system: 'atelier',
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

function assertWcagLabelInName(root: HTMLElement): void {
  const elements = root.querySelectorAll(INTERACTIVE_LABEL_IN_NAME_SELECTOR);
  for (const el of elements) {
    const ariaLabel = el.getAttribute('aria-label');
    if (!ariaLabel) {
      continue;
    }
    const visibleText = extractVisibleControlText(el).replace(/\s+/g, ' ').trim();
    if (!visibleText) {
      continue;
    }
    expect(ariaLabel.toLowerCase()).toContain(visibleText.toLowerCase());
  }
}

const SAMPLE_BASKET: ReadonlyArray<BasketLineItem> = [
  {
    productCode: 'PEAR-CONF',
    productName: 'Conference pears',
    sellingMethod: 'weighed',
    agreedPriceCents: 201,
    quantity: 500,
  },
  {
    productCode: 'APPL-GALA',
    productName: 'Gala apples',
    sellingMethod: 'weighed',
    agreedPriceCents: 201,
    quantity: 500,
  },
  {
    productCode: 'OIL-OLIV-1L',
    productName: 'Olive oil, 1 litre',
    sellingMethod: 'unit',
    agreedPriceCents: 890,
    quantity: 2,
  },
];

describe('storefront portal deterministic contract-sample, atelier light/dark a11y, and anti-mutant floor', () => {
  beforeAll(() => {
    server.start();
  });

  afterEach(() => {
    cleanup();
    clearPersistedThemeMode();
    if (typeof window !== 'undefined' && window.location.pathname !== '/') {
      window.history.pushState({}, '', '/');
    }
    server.reset();
  });

  afterAll(() => {
    server.stop();
  });

  it('renders unauthenticated sign-in view on GET /auth/session 401 with zero alerts and zero axe violations in atelier light and dark', async () => {
    for (const mode of ['light', 'dark'] as const) {
      cleanup();
      await withContractTest(
        server,
        `storefront unauthenticated sign-in a11y (${mode})`,
        async () => {
          server.useRefusal({
            method: 'get',
            path: '/auth/session',
            refusal: 'not-authenticated',
            sample: 'http/refusal-not-authenticated.json',
          });

          const { container } = renderStorefrontPortal(mode);
          expect(
            await screen.findByRole('heading', { name: 'Sign in to The Shop' }),
          ).toBeInTheDocument();
          expect(screen.queryByRole('alert')).not.toBeInTheDocument();
          expect(screen.getByRole('link', { name: /Sign in with Single Sign-On/i })).toHaveAttribute(
            'href',
            '/auth/login?return_to=%2F',
          );

          assertWcagLabelInName(container);
          await expectNoAxeViolations(container);
        },
      );
    }
  });

  it('enforces customer role on POST /auth/session, persists atelier dark/light theme across App remount, navigates sections, and handles DELETE /auth/session CSRF resync and 204 sign-out', async () => {
    await withContractTest(
      server,
      'storefront auth role boundary, theme persistence, navigation, and sign-out',
      async () => {
        server.useRefusal({
          method: 'get',
          path: '/auth/session',
          refusal: 'not-authenticated',
          sample: 'http/refusal-not-authenticated.json',
        });

        const user = userEvent.setup();
        render(<App />);

        expect(
          await screen.findByRole('heading', { name: 'Sign in to The Shop' }),
        ).toBeInTheDocument();

        // Blank token rejected locally with zero POSTs
        await user.click(screen.getByRole('button', { name: /Sign in with customer token/i }));
        expect(await screen.findByRole('alert')).toHaveTextContent(/Customer credential required/i);

        // Non-customer role (merchandiser) refused with clear customer role message
        server.useSample({
          method: 'post',
          path: '/auth/session',
          sample: 'http/bff-session-merchandiser.json',
        });
        const tokenInput = screen.getByLabelText('Customer access token');
        await user.type(tokenInput, 'merchandiser-jwt');
        await user.click(screen.getByRole('button', { name: /Sign in with customer token/i }));
        expect(await screen.findByRole('alert')).toHaveTextContent(/Customer role required/i);

        // Invalid token refused with 401
        server.useRefusal({
          method: 'post',
          path: '/auth/session',
          refusal: 'not-authenticated',
          sample: 'http/refusal-not-authenticated.json',
        });
        await user.clear(tokenInput);
        await user.type(tokenInput, 'expired-jwt');
        await user.click(screen.getByRole('button', { name: /Sign in with customer token/i }));
        expect(await screen.findByRole('alert')).toHaveTextContent(/Sign-in refused/i);

        // Valid customer sign-in
        server.useSample({
          method: 'post',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/catalogue',
          sample: 'http/ordering-offered-catalogue.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-all.json',
        });

        await user.clear(tokenInput);
        await user.type(tokenInput, 'valid-customer-jwt');
        await user.click(screen.getByRole('button', { name: /Sign in with customer token/i }));

        expect(await screen.findByText('Conference pears')).toBeInTheDocument();
        expect(screen.getByLabelText('Authenticated principal')).toHaveTextContent(
          'customer · CUST-1 (ada@example.com)',
        );

        // Navigate to My Orders and back to Catalogue & Basket
        await user.click(screen.getByRole('link', { name: 'My Orders' }));
        expect(await screen.findByText('O-1003')).toBeInTheDocument();
        expect(window.location.pathname).toBe('/orders');

        await user.click(screen.getByRole('link', { name: /Catalogue & Basket/i }));
        expect(await screen.findByText('Conference pears')).toBeInTheDocument();
        expect(window.location.pathname).toBe('/');

        // Switch theme to dark and verify persistence across simulated page reload (App unmount + remount)
        await user.click(screen.getByRole('button', { name: 'Switch to dark theme' }));
        expect(document.documentElement.getAttribute('data-mode')).toBe('dark');
        expect(document.documentElement.getAttribute('data-ds')).toBe('atelier');

        cleanup();
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        render(<App />);
        expect(await screen.findByText('Conference pears')).toBeInTheDocument();
        expect(document.documentElement.getAttribute('data-mode')).toBe('dark');
        expect(screen.getByRole('button', { name: 'Switch to light theme' })).toBeInTheDocument();

        // DELETE /auth/session 403 csrf-rejected resync -> Retry sign out 204
        const deleteCsrfHeaders: Array<string | null> = [];
        server.useRefusal({
          method: 'delete',
          path: '/auth/session',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
          onRequest: ({ request }) => {
            deleteCsrfHeaders.push(request.headers.get('x-csrf-token'));
          },
        });
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer-rotated.json',
        });

        await user.click(screen.getByRole('button', { name: 'Sign out' }));
        const syncBanner = await screen.findByRole('alert');
        expect(syncBanner).toHaveTextContent(/Session security token synchronized/i);

        server.useNoContent({
          method: 'delete',
          path: '/auth/session',
          onRequest: ({ request }) => {
            deleteCsrfHeaders.push(request.headers.get('x-csrf-token'));
          },
        });
        await user.click(within(syncBanner).getByRole('button', { name: 'Retry sign out' }));
        expect(
          await screen.findByRole('heading', { name: 'Sign in to The Shop' }),
        ).toBeInTheDocument();
        expect(deleteCsrfHeaders).toEqual(['csrf-customer-01', 'csrf-customer-rotated-02']);
      },
    );
  });

  it('renders UC-014 catalogue in atelier light and dark with zero axe violations, verifies query params, cursor pagination, cursor-invalid recovery, and unsubmitted draft filter hygiene', async () => {
    for (const mode of ['light', 'dark'] as const) {
      cleanup();
      await withContractTest(server, `UC-014 catalogue atelier a11y (${mode})`, async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/catalogue',
          sample: 'http/ordering-offered-catalogue.json',
        });

        const { container } = renderStorefrontPortal(mode);
        expect(await screen.findByText('Conference pears')).toBeInTheDocument();
        expect(screen.getAllByText('€2.01 / kg')).toHaveLength(2);
        expect(screen.getByText('€8.90 / piece')).toBeInTheDocument();

        assertWcagLabelInName(container);
        await expectNoAxeViolations(container);
      });
    }

    cleanup();
    await withContractTest(
      server,
      'UC-014 catalogue query params, cursor pagination, and filter resets',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        const observedUrls: string[] = [];
        server.useSample({
          method: 'get',
          path: '/api/ordering/catalogue',
          sample: 'http/ordering-offered-catalogue-page-1.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });

        const user = userEvent.setup();
        renderStorefrontPortal('light');
        expect(await screen.findByText('Conference pears')).toBeInTheDocument();

        // Unsubmitted draft does NOT count as active filter
        const searchBox = screen.getByLabelText('Search catalogue');
        await user.type(searchBox, 'draft-only');
        expect(screen.queryByRole('button', { name: /Clear filters/i })).toBeNull();
        await user.clear(searchBox);

        // Advance to Page 2 via cursor
        server.useSample({
          method: 'get',
          path: '/api/ordering/catalogue',
          sample: 'http/ordering-offered-catalogue-page-2.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(screen.getByRole('button', { name: 'Next page' }));
        expect(await screen.findByText('Olive oil, 1 litre')).toBeInTheDocument();
        expect(screen.getByText(/Page 2/)).toBeInTheDocument();
        expect(
          new URL(observedUrls[observedUrls.length - 1]!).searchParams.get('cursor'),
        ).toBeTruthy();

        // Changing selling_method from Page 2 resets cursor to Page 1 and sends selling_method=weighed
        server.useSample({
          method: 'get',
          path: '/api/ordering/catalogue',
          sample: 'http/ordering-offered-catalogue-weighed.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(screen.getByLabelText('Selling method'));
        await user.click(await screen.findByRole('option', { name: 'Weighed (grams)' }));
        await waitFor(() => {
          const last = new URL(observedUrls[observedUrls.length - 1]!);
          expect(last.searchParams.get('selling_method')).toBe('weighed');
          expect(last.searchParams.get('cursor')).toBeNull();
        });
        expect(screen.getByText(/Page 1/)).toBeInTheDocument();

        // Sort price_asc, price_desc, code_asc + search q=pear + limit=2
        server.useSample({
          method: 'get',
          path: '/api/ordering/catalogue',
          sample: 'http/ordering-offered-catalogue-price-asc.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(screen.getByLabelText('Sort catalogue'));
        await user.click(await screen.findByRole('option', { name: 'Price (low to high)' }));
        await waitFor(() => {
          expect(new URL(observedUrls[observedUrls.length - 1]!).searchParams.get('sort')).toBe(
            'price_asc',
          );
        });

        server.useSample({
          method: 'get',
          path: '/api/ordering/catalogue',
          sample: 'http/ordering-offered-catalogue-search-pear.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.type(searchBox, 'pear');
        await user.click(screen.getByRole('button', { name: 'Search' }));
        await waitFor(() => {
          expect(new URL(observedUrls[observedUrls.length - 1]!).searchParams.get('q')).toBe(
            'pear',
          );
        });

        // Clear filters restores default query and empty catalogue shows non-filtered empty state
        server.useSample({
          method: 'get',
          path: '/api/ordering/catalogue',
          sample: 'http/ordering-offered-catalogue-empty.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(screen.getByRole('button', { name: /Clear filters/i }));
        expect(await screen.findByText('No products are currently on offer')).toBeInTheDocument();

        // 422 cursor-invalid on Page 2 recovers to Page 1 on Retry
        server.useSample({
          method: 'get',
          path: '/api/ordering/catalogue',
          sample: 'http/ordering-offered-catalogue-page-1.json',
        });
        await user.click(screen.getByRole('button', { name: 'Refresh catalogue' }));
        expect(await screen.findByText('Conference pears')).toBeInTheDocument();

        server.useRefusal({
          method: 'get',
          path: '/api/ordering/catalogue',
          refusal: 'cursor-invalid',
          sample: 'http/refusal-cursor-invalid.json',
        });
        await user.click(screen.getByRole('button', { name: 'Next page' }));
        const curAlert = await screen.findByRole('alert');
        server.useSample({
          method: 'get',
          path: '/api/ordering/catalogue',
          sample: 'http/ordering-offered-catalogue-page-1.json',
        });
        await user.click(within(curAlert).getByRole('button', { name: 'Retry' }));
        expect(await screen.findByText('Conference pears')).toBeInTheDocument();
        expect(screen.getByText(/Page 1/)).toBeInTheDocument();
      },
    );
  });

  it('enforces UC-001 basket line combination, strict integer drafts, verbatim delivery_note, 422/503 Retry & Idempotency-Key rules, and post-placement focus + 503 landmark fallback', async () => {
    await withContractTest(
      server,
      'UC-001 basket, strict validation, verbatim delivery_note, and placement focus',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/catalogue',
          sample: 'http/ordering-offered-catalogue.json',
        });

        const user = userEvent.setup();
        renderStorefrontPortal('light');
        expect(await screen.findByText('Conference pears')).toBeInTheDocument();

        // Add PEAR-CONF (500 g), APPL-GALA (500 g), and OIL-OLIV-1L twice (1 + 1 = 2 pieces combined!)
        await user.click(
          screen.getByRole('button', { name: 'Add to basket: Conference pears (PEAR-CONF)' }),
        );
        await user.click(
          screen.getByRole('button', { name: 'Add to basket: Gala apples (APPL-GALA)' }),
        );
        await user.click(
          screen.getByRole('button', { name: 'Add to basket: Olive oil, 1 litre (OIL-OLIV-1L)' }),
        );
        await user.click(
          screen.getByRole('button', { name: 'Add to basket: Olive oil, 1 litre (OIL-OLIV-1L)' }),
        );

        const checkoutRegion = screen.getByRole('region', {
          name: 'Shopping basket and checkout',
        });
        expect(within(checkoutRegion).getAllByRole('listitem')).toHaveLength(3);
        expect(within(checkoutRegion).getByText('€19.81')).toBeInTheDocument();
        expect(within(checkoutRegion).getByText('€4.90')).toBeInTheDocument();
        expect(within(checkoutRegion).getByText('€24.71')).toBeInTheDocument();
        expect(within(checkoutRegion).getByText('€24.91')).toBeInTheDocument();

        // Strict integer validation on basket quantity: rejects '500.', '2.0', '2.5', '-1' with zero HTTP POSTs
        let postCount = 0;
        server.useSample({
          method: 'post',
          path: '/api/ordering/orders',
          status: 201,
          sample: 'http/ordering-placed-order-response.json',
          onRequest: () => {
            postCount += 1;
          },
        });

        const pearQtyInput = within(checkoutRegion).getByLabelText(
          'Basket quantity for PEAR-CONF (grams)',
        ) as HTMLInputElement;
        for (const badDraft of ['500.', '2.0', '2.5', '-1', 'abc', '']) {
          await user.clear(pearQtyInput);
          if (badDraft.length > 0) {
            await user.type(pearQtyInput, badDraft);
          }
          expect(pearQtyInput.value).toBe(badDraft);
          await user.click(within(checkoutRegion).getByRole('button', { name: 'Place order' }));
          expect(pearQtyInput).toHaveAttribute('aria-invalid', 'true');
          expect(within(checkoutRegion).getByText(/using digits only/i)).toBeInTheDocument();
        }
        expect(postCount).toBe(0);

        // Restore 500 g and check impossible calendar date blocked locally
        await user.clear(pearQtyInput);
        await user.type(pearQtyInput, '500');
        const dateInput = within(checkoutRegion).getByLabelText('Scheduled delivery date');
        await user.clear(dateInput);
        await user.type(dateInput, '2026-02-30');
        await user.click(within(checkoutRegion).getByRole('button', { name: 'Place order' }));
        expect(dateInput).toHaveAttribute('aria-invalid', 'true');
        expect(postCount).toBe(0);

        await user.clear(dateInput);
        await user.type(dateInput, '2026-03-04');
        await user.type(within(checkoutRegion).getByLabelText('Recipient full name'), 'Ada Lovelace');
        await user.type(within(checkoutRegion).getByLabelText('Street and number'), '12 High St');
        await user.type(within(checkoutRegion).getByLabelText('City'), 'London');
        await user.type(within(checkoutRegion).getByLabelText('Postcode'), 'SW1A 1AA');

        // Verbatim delivery_note without .trim() + 422 refusal (zero Retry + rotates Idempotency-Key)
        const noteInput = within(checkoutRegion).getByLabelText(
          'Delivery note (optional)',
        ) as HTMLTextAreaElement;
        await user.type(noteInput, '  Leave by the back gate  ');

        const seenBodies: Array<Record<string, unknown>> = [];
        const seenKeys: Array<string | null> = [];
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/orders',
          refusal: 'order-request-invalid',
          sample: 'http/refusal-order-request-invalid-delivery-note.json',
          onRequest: async ({ request }) => {
            seenKeys.push(request.headers.get('idempotency-key'));
            seenBodies.push((await request.clone().json()) as Record<string, unknown>);
          },
        });

        await user.click(within(checkoutRegion).getByRole('button', { name: 'Place order' }));
        const noteAlerts = await within(checkoutRegion).findAllByRole('alert');
        const noteAlert = noteAlerts[0]!;
        expect(within(noteAlert).queryByRole('button', { name: 'Retry' })).toBeNull();
        expect(noteInput).toHaveAttribute('aria-invalid', 'true');
        expect(noteInput.value).toBe('  Leave by the back gate  ');
        expect(seenBodies[0]?.delivery_note).toBe('  Leave by the back gate  ');

        // Clear delivery_note -> omitted from JSON body; 422 below-minimum-order-value has zero Retry and rotates key
        await user.clear(noteInput);
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/orders',
          refusal: 'below-minimum-order-value',
          sample: 'http/refusal-below-minimum-order-value.json',
          onRequest: async ({ request }) => {
            seenKeys.push(request.headers.get('idempotency-key'));
            seenBodies.push((await request.clone().json()) as Record<string, unknown>);
          },
        });
        await user.click(within(checkoutRegion).getByRole('button', { name: 'Place order' }));
        const minAlert = await within(checkoutRegion).findByRole('alert');
        expect(minAlert).toHaveTextContent(/€1\.01.*€15\.00/);
        expect(within(minAlert).queryByRole('button', { name: 'Retry' })).toBeNull();
        expect('delivery_note' in (seenBodies[1] ?? {})).toBe(false);
        expect(seenKeys[1]).not.toBe(seenKeys[0]);

        // 503 ordering-unavailable offers Retry and preserves Idempotency-Key across Retry -> 201 PlacedOrder
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/orders',
          refusal: 'ordering-unavailable',
          sample: 'http/refusal-ordering-unavailable.json',
          onRequest: ({ request }) => {
            seenKeys.push(request.headers.get('idempotency-key'));
          },
        });
        await user.click(within(checkoutRegion).getByRole('button', { name: 'Place order' }));
        const outageAlert = await within(checkoutRegion).findByRole('alert');
        expect(seenKeys[2]).not.toBe(seenKeys[1]);

        server.useSample({
          method: 'post',
          path: '/api/ordering/orders',
          status: 201,
          sample: 'http/ordering-placed-order-response.json',
          assertRequestSample: 'http/ordering-place-order-request.json',
          onRequest: ({ request }) => {
            seenKeys.push(request.headers.get('idempotency-key'));
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-o1001-awaiting.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders/O-1001',
          sample: 'http/ordering-order-view-o1001-awaiting-payment.json',
        });

        await user.click(within(outageAlert).getByRole('button', { name: 'Retry' }));
        expect(seenKeys[3]).toBe(seenKeys[2]);
        expect(await screen.findByRole('status')).toHaveTextContent(/Placed order O-1001/i);

        await waitFor(() => {
          expect(
            screen.getByRole('button', { name: 'Authorize payment for O-1001' }),
          ).toHaveFocus();
        });
        expect(document.activeElement).not.toBe(document.body);
      },
    );

    // Post-placement 503 refresh keeps focus on Customer orders explorer landmark (never document.body)
    cleanup();
    window.history.pushState({}, '', '/');
    await withContractTest(
      server,
      'UC-001 post-placement 503 refresh focus fallback',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/catalogue',
          sample: 'http/ordering-offered-catalogue.json',
        });

        const user = userEvent.setup();
        renderStorefrontPortal('light');
        expect(await screen.findByText('Conference pears')).toBeInTheDocument();

        const oilQty = screen.getByLabelText(
          'Quantity for Olive oil, 1 litre (pieces)',
        ) as HTMLInputElement;
        await user.clear(oilQty);
        await user.type(oilQty, '5');
        await user.click(
          screen.getByRole('button', { name: 'Add to basket: Olive oil, 1 litre (OIL-OLIV-1L)' }),
        );
        expect(screen.getByText('€0.00 (Free delivery)')).toBeInTheDocument();

        const checkoutRegion = screen.getByRole('region', {
          name: 'Shopping basket and checkout',
        });
        const dateInput = within(checkoutRegion).getByLabelText('Scheduled delivery date');
        await user.clear(dateInput);
        await user.type(dateInput, '2026-03-06');
        await user.type(within(checkoutRegion).getByLabelText('Recipient full name'), 'Ada Lovelace');
        await user.type(within(checkoutRegion).getByLabelText('Street and number'), '12 High St');
        await user.type(within(checkoutRegion).getByLabelText('City'), 'London');
        await user.type(within(checkoutRegion).getByLabelText('Postcode'), 'SW1A 1AA');

        server.useSample({
          method: 'post',
          path: '/api/ordering/orders',
          status: 201,
          sample: 'http/ordering-placed-order-free-delivery-response.json',
          assertRequestSample: 'http/ordering-place-order-free-delivery-request.json',
        });
        server.useRefusal({
          method: 'get',
          path: '/api/ordering/orders',
          refusal: 'ordering-unavailable',
          sample: 'http/refusal-ordering-unavailable.json',
        });
        server.useRefusal({
          method: 'get',
          path: '/api/ordering/orders/O-1005',
          refusal: 'ordering-unavailable',
          sample: 'http/refusal-ordering-unavailable.json',
        });

        await user.click(within(checkoutRegion).getByRole('button', { name: 'Place order' }));
        expect(await screen.findByText(/Unable to load customer orders/i)).toBeInTheDocument();
        await waitFor(() => {
          expect(
            screen.getByRole('region', { name: 'Customer orders explorer' }),
          ).toHaveFocus();
        });
        expect(document.activeElement).not.toBe(document.body);
      },
    );
  });

  it('verifies UC-002 PayOrderDialog atelier light/dark axe, Cancel focus restore, 404 payment-pending auto + manual retry, 202 processing, 201 declined key rotation, 409 refusals, order-sync polling, percent-encoded order_number, and 503 focus fallback', async () => {
    for (const mode of ['light', 'dark'] as const) {
      cleanup();
      await withContractTest(server, `UC-002 PayOrderDialog a11y (${mode})`, async () => {
        window.history.pushState({}, '', '/orders');
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-all.json',
        });

        const user = userEvent.setup();
        const { container } = renderStorefrontPortal(mode);
        const payTrigger = await screen.findByRole('button', {
          name: 'Authorize payment for O-1003',
        });
        await user.click(payTrigger);
        const dialog = await screen.findByRole('dialog');

        assertWcagLabelInName(container);
        assertWcagLabelInName(dialog);
        await expectNoAxeViolations(document.body);

        // Blank payment_method blocked locally -> Cancel restores focus to trigger
        await user.click(
          within(dialog).getByRole('button', { name: 'Confirm payment authorization' }),
        );
        expect(within(dialog).getByLabelText('Payment method')).toHaveAttribute(
          'aria-invalid',
          'true',
        );
        await user.click(within(dialog).getByRole('button', { name: 'Cancel' }));
        await waitFor(() => {
          expect(payTrigger).toHaveFocus();
        });
      });
    }

    // Lifecycle: 404 payment-pending (manual Retry) -> 202 processing (Retry) -> 201 declined (rotates key, zero Retry) -> 409 (zero Retry, rotates key) -> 503 (Retry) -> 201 authorized + order-sync poll
    cleanup();
    await withContractTest(
      server,
      'UC-002 payment-pending, 202 processing, declined, 409, 503, and order-sync polling',
      async () => {
        window.history.pushState({}, '', '/orders');
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-all.json',
        });

        const user = userEvent.setup();
        renderStorefrontPortal('light', {
          paymentPendingMaxAutoRetries: 0,
          paymentPendingRetryDelayMs: 0,
          orderSyncMaxPolls: 3,
          orderSyncPollDelayMs: 0,
        });

        await user.click(
          await screen.findByRole('button', { name: 'Authorize payment for O-1003' }),
        );
        const dialog = await screen.findByRole('dialog');
        const methodInput = within(dialog).getByLabelText('Payment method');
        await user.type(methodInput, 'card-declined-0002');

        const payKeys: Array<string | null> = [];

        // 1. 404 payment-pending -> Retry button present, preserves key
        server.useRefusal({
          method: 'post',
          path: '/api/billing/payments/O-1003/attempts',
          refusal: 'payment-pending',
          sample: 'http/refusal-payment-pending.json',
          onRequest: ({ request }) => {
            payKeys.push(request.headers.get('idempotency-key'));
          },
        });
        await user.click(
          within(dialog).getByRole('button', { name: 'Confirm payment authorization' }),
        );
        const pendingAlert = await within(dialog).findByRole('alert');
        expect(pendingAlert).toHaveTextContent(/initializing/i);

        // 2. Retry -> 202 processing -> Retry button present, preserves SAME key
        server.useSample({
          method: 'post',
          path: '/api/billing/payments/O-1003/attempts',
          status: 202,
          sample: 'http/billing-attempt-processing.json',
          onRequest: ({ request }) => {
            payKeys.push(request.headers.get('idempotency-key'));
          },
        });
        await user.click(within(pendingAlert).getByRole('button', { name: 'Retry' }));
        const procAlert = await within(dialog).findByRole('alert');
        expect(procAlert).toHaveTextContent(/still processing/i);
        expect(methodInput).toBeDisabled();
        expect(payKeys[1]).toBe(payKeys[0]);

        // 3. Retry -> 201 declined -> shows decline_reason, ZERO Retry button, re-enables input, rotates key!
        server.useSample({
          method: 'post',
          path: '/api/billing/payments/O-1003/attempts',
          status: 201,
          sample: 'http/billing-attempt-declined.json',
          assertRequestSample: 'http/billing-attempt-decline-request.json',
          onRequest: ({ request }) => {
            payKeys.push(request.headers.get('idempotency-key'));
          },
        });
        await user.click(within(procAlert).getByRole('button', { name: 'Retry' }));
        const declinedAlert = await within(dialog).findByRole('alert');
        expect(declinedAlert).toHaveTextContent(/insufficient funds/i);
        expect(methodInput).not.toBeDisabled();
        expect(within(declinedAlert).queryByRole('button', { name: 'Retry' })).toBeNull();
        expect(payKeys[2]).toBe(payKeys[0]);

        // 4. Submit with card-visa-4242 -> 409 earlier-attempt-awaiting-reply, 409 order-cut-off-reached, and 409 payment-closed-to-attempts (ZERO Retry, rotates key, harmonized "Payment authorization is closed")
        await user.clear(methodInput);
        await user.type(methodInput, 'card-visa-4242');
        server.useRefusal({
          method: 'post',
          path: '/api/billing/payments/O-1003/attempts',
          refusal: 'earlier-attempt-awaiting-reply',
          sample: 'http/refusal-earlier-attempt-awaiting-reply.json',
          onRequest: ({ request }) => {
            payKeys.push(request.headers.get('idempotency-key'));
          },
        });
        await user.click(
          within(dialog).getByRole('button', { name: 'Confirm payment authorization' }),
        );
        const conflictAlert = await within(dialog).findByRole('alert');
        expect(within(conflictAlert).queryByRole('button', { name: 'Retry' })).toBeNull();
        expect(payKeys[3]).not.toBe(payKeys[2]);

        for (const closedRefusal of [
          {
            refusal: 'order-cut-off-reached',
            sample: 'http/refusal-order-cut-off-reached.json',
          },
          {
            refusal: 'payment-closed-to-attempts',
            sample: 'http/refusal-payment-closed-to-attempts.json',
          },
        ] as const) {
          server.useRefusal({
            method: 'post',
            path: '/api/billing/payments/O-1003/attempts',
            refusal: closedRefusal.refusal,
            sample: closedRefusal.sample,
          });
          await user.click(
            within(dialog).getByRole('button', { name: 'Confirm payment authorization' }),
          );
          const closedAlert = await within(dialog).findByRole('alert');
          expect(closedAlert).toHaveTextContent(/Payment authorization is closed/i);
          expect(within(closedAlert).queryByRole('button', { name: 'Retry' })).toBeNull();
        }

        // 5. Submit again -> 503 billing-unavailable (Retry present, preserves new key)
        server.useRefusal({
          method: 'post',
          path: '/api/billing/payments/O-1003/attempts',
          refusal: 'billing-unavailable',
          sample: 'http/refusal-billing-unavailable.json',
          onRequest: ({ request }) => {
            payKeys.push(request.headers.get('idempotency-key'));
          },
        });
        await user.click(
          within(dialog).getByRole('button', { name: 'Confirm payment authorization' }),
        );
        const bil503Alert = await within(dialog).findByRole('alert');
        expect(payKeys[4]).not.toBe(payKeys[3]);

        // 6. Retry -> 201 authorized + bounded order-sync polling (poll 1 awaiting -> poll 2 confirmed!)
        let syncPolls = 0;
        server.useSample({
          method: 'post',
          path: '/api/billing/payments/O-1003/attempts',
          status: 201,
          sample: 'http/billing-attempt-authorized-o1003.json',
          assertRequestSample: 'http/billing-attempt-request.json',
          onRequest: ({ request }) => {
            payKeys.push(request.headers.get('idempotency-key'));
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders/O-1003',
          sample: 'http/ordering-order-view-o1003-awaiting-payment.json',
          onRequest: () => {
            syncPolls += 1;
            if (syncPolls >= 1) {
              server.useSample({
                method: 'get',
                path: '/api/ordering/orders/O-1003',
                sample: 'http/ordering-order-view-o1003-confirmed.json',
                onRequest: () => {
                  syncPolls += 1;
                },
              });
            }
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-after-payment.json',
        });

        await user.click(within(bil503Alert).getByRole('button', { name: 'Retry' }));
        expect(payKeys[5]).toBe(payKeys[4]);
        expect(await screen.findByRole('status')).toHaveTextContent(/Authorized €22\.70/i);
        expect(syncPolls).toBe(2);

        await waitFor(() => {
          expect(screen.getByRole('button', { name: 'Cancel order O-1003' })).toHaveFocus();
        });
        expect(document.activeElement).not.toBe(document.body);
      },
    );

    // Automatic 404 payment-pending retry + percent-encoded slash "O-1001/B" + 503 refresh landmark focus
    cleanup();
    await withContractTest(
      server,
      'UC-002 automatic payment-pending retry, percent-encoded order_number, and 503 focus fallback',
      async () => {
        window.history.pushState({}, '', '/orders');
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-special-order.json',
        });

        const user = userEvent.setup();
        renderStorefrontPortal('light', {
          paymentPendingMaxAutoRetries: 2,
          paymentPendingRetryDelayMs: 0,
          orderSyncMaxPolls: 0,
        });

        await user.click(
          await screen.findByRole('button', { name: 'Authorize payment for O-1001/B' }),
        );
        const dialog = await screen.findByRole('dialog');
        await user.type(within(dialog).getByLabelText('Payment method'), 'card-visa-4242');

        const autoRetryKeys: Array<string | null> = [];
        const encodedPaths: string[] = [];
        let attempts = 0;
        server.useRefusal({
          method: 'post',
          path: '/api/billing/payments/:order_number/attempts',
          refusal: 'payment-pending',
          sample: 'http/refusal-payment-pending.json',
          onRequest: ({ request }) => {
            attempts += 1;
            encodedPaths.push(new URL(request.url).pathname);
            autoRetryKeys.push(request.headers.get('idempotency-key'));
            if (attempts >= 1) {
              server.useSample({
                method: 'post',
                path: '/api/billing/payments/:order_number/attempts',
                status: 201,
                sample: 'http/billing-attempt-authorized-special-order.json',
                onRequest: ({ request: req2 }) => {
                  attempts += 1;
                  encodedPaths.push(new URL(req2.url).pathname);
                  autoRetryKeys.push(req2.headers.get('idempotency-key'));
                },
              });
            }
          },
        });
        server.useRefusal({
          method: 'get',
          path: '/api/ordering/orders',
          refusal: 'ordering-unavailable',
          sample: 'http/refusal-ordering-unavailable.json',
        });

        await user.click(
          within(dialog).getByRole('button', { name: 'Confirm payment authorization' }),
        );
        expect(await screen.findByText(/Unable to load customer orders/i)).toBeInTheDocument();
        expect(attempts).toBe(2);
        expect(encodedPaths).toEqual([
          '/api/billing/payments/O-1001%2FB/attempts',
          '/api/billing/payments/O-1001%2FB/attempts',
        ]);
        expect(autoRetryKeys[0]).toBeTruthy();
        expect(autoRetryKeys[1]).toBe(autoRetryKeys[0]);

        await waitFor(() => {
          expect(
            screen.getByRole('region', { name: 'Customer orders explorer' }),
          ).toHaveFocus();
        });
        expect(document.activeElement).not.toBe(document.body);
      },
    );
  });

  it('verifies UC-016 & UC-010 OrderTracking atelier light/dark axe, query params, cursor pagination, delivered & undelivered detail views, and 404 order-not-found privacy boundary', async () => {
    for (const mode of ['light', 'dark'] as const) {
      cleanup();
      await withContractTest(server, `UC-016 & UC-010 OrderTracking a11y (${mode})`, async () => {
        window.history.pushState({}, '', '/orders/O-1001');
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-all.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders/O-1001',
          sample: 'http/ordering-order-view-with-note.json',
        });

        const { container } = renderStorefrontPortal(mode);
        expect(await screen.findByText('Leave by the back gate')).toBeInTheDocument();
        expect(screen.getByText(/TRACK-22/)).toBeInTheDocument();
        expect(screen.getByText(/REF-1/)).toBeInTheDocument();
        expect(screen.getByText(/Earlier decline: insufficient funds/)).toBeInTheDocument();

        assertWcagLabelInName(container);
        await expectNoAxeViolations(container);
      });
    }

    cleanup();
    await withContractTest(
      server,
      'UC-016 query params, pagination reset, undelivered detail, and UC-010 404 order-not-found',
      async () => {
        window.history.pushState({}, '', '/orders');
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        const observedUrls: string[] = [];
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-page-1.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });

        const user = userEvent.setup();
        renderStorefrontPortal('light');
        expect(await screen.findByText('O-1003')).toBeInTheDocument();

        // Unsubmitted draft does NOT show Clear filters
        const searchOrders = screen.getByLabelText('Search orders');
        await user.type(searchOrders, 'draft-only');
        expect(screen.queryByRole('button', { name: /Clear filters/i })).toBeNull();
        await user.clear(searchOrders);

        // Advance to Page 2
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-page-2.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(screen.getByRole('button', { name: 'Next page' }));
        expect(await screen.findByText('O-1001')).toBeInTheDocument();
        expect(screen.getByText(/Page 2/)).toBeInTheDocument();

        // Filter stage=delivered from Page 2 resets cursor to Page 1
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-delivered.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(screen.getByLabelText('Order stage'));
        await user.click(await screen.findByRole('option', { name: 'Delivered' }));
        await waitFor(() => {
          const last = new URL(observedUrls[observedUrls.length - 1]!);
          expect(last.searchParams.get('stage')).toBe('delivered');
          expect(last.searchParams.get('cursor')).toBeNull();
        });

        // Sort delivery_date_asc + search q=1001
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-delivery-asc.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(screen.getByLabelText('Sort orders'));
        await user.click(await screen.findByRole('option', { name: 'Delivery date (earliest)' }));
        await waitFor(() => {
          expect(new URL(observedUrls[observedUrls.length - 1]!).searchParams.get('sort')).toBe(
            'delivery_date_asc',
          );
        });

        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-search-1001.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.type(searchOrders, '1001');
        await user.click(screen.getByRole('button', { name: 'Search orders' }));
        await waitFor(() => {
          expect(new URL(observedUrls[observedUrls.length - 1]!).searchParams.get('q')).toBe(
            '1001',
          );
        });

        // Direct lookup for undelivered order O-1004 (shows Parcel lost in transit + Automatic failed-delivery refund)
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders/O-1004',
          sample: 'http/ordering-order-view-undelivered.json',
        });
        const lookupInput = screen.getByLabelText('Track order number');
        await user.type(lookupInput, 'O-1004');
        await user.click(screen.getByRole('button', { name: 'Lookup order' }));
        expect(await screen.findByText(/Parcel lost in transit/i)).toBeInTheDocument();
        expect(screen.getByText(/Automatic failed-delivery refund/i)).toBeInTheDocument();

        // Direct lookup for foreign/unknown O-9999 -> 404 order-not-found with ZERO Retry button
        server.useRefusal({
          method: 'get',
          path: '/api/ordering/orders/O-9999',
          refusal: 'order-not-found',
          sample: 'http/refusal-order-not-found.json',
        });
        await user.clear(lookupInput);
        await user.type(lookupInput, 'O-9999');
        await user.click(screen.getByRole('button', { name: 'Lookup order' }));
        const notFoundAlert = await screen.findByRole('alert');
        expect(notFoundAlert).toHaveTextContent(/Order not found/i);
        expect(within(notFoundAlert).queryByRole('button', { name: 'Retry' })).toBeNull();
      },
    );
  });

  it('verifies UC-003 CancelOrderDialog atelier light/dark axe, Keep order focus restore, 409 refusals, 503 Retry key preservation, €0.00 cancellation focus, and 503 refresh landmark fallback', async () => {
    for (const mode of ['light', 'dark'] as const) {
      cleanup();
      await withContractTest(server, `UC-003 CancelOrderDialog a11y (${mode})`, async () => {
        window.history.pushState({}, '', '/orders');
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-all.json',
        });

        const user = userEvent.setup();
        const { container } = renderStorefrontPortal(mode);
        const cancelTrigger = await screen.findByRole('button', { name: 'Cancel order O-1002' });
        await user.click(cancelTrigger);
        const dialog = await screen.findByRole('dialog');

        assertWcagLabelInName(container);
        assertWcagLabelInName(dialog);
        await expectNoAxeViolations(document.body);

        await user.click(within(dialog).getByRole('button', { name: 'Keep order' }));
        await waitFor(() => {
          expect(cancelTrigger).toHaveFocus();
        });
      });
    }

    cleanup();
    await withContractTest(
      server,
      'UC-003 409 refusals, 503 Retry key preservation, and 200 cancellation focus',
      async () => {
        window.history.pushState({}, '', '/orders');
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-all.json',
        });

        const user = userEvent.setup();
        renderStorefrontPortal('light');
        await user.click(await screen.findByRole('button', { name: 'Cancel order O-1002' }));
        const dialog = await screen.findByRole('dialog');

        const cancelKeys: Array<string | null> = [];
        // 409 order-cut-off-reached -> zero Retry, rotates key
        server.useRefusal({
          method: 'put',
          path: '/api/ordering/orders/O-1002/cancellation',
          refusal: 'order-cut-off-reached',
          sample: 'http/refusal-order-cut-off-reached.json',
          onRequest: ({ request }) => {
            cancelKeys.push(request.headers.get('idempotency-key'));
          },
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm cancellation' }));
        const cutOffAlert = await within(dialog).findByRole('alert');
        expect(cutOffAlert).toHaveTextContent(/2026-03-03T20:00:00Z/);
        expect(within(cutOffAlert).queryByRole('button', { name: 'Retry' })).toBeNull();

        // 409 order-stage-too-late -> zero Retry, rotates key
        server.useRefusal({
          method: 'put',
          path: '/api/ordering/orders/O-1002/cancellation',
          refusal: 'order-stage-too-late',
          sample: 'http/refusal-order-stage-too-late.json',
          onRequest: ({ request }) => {
            cancelKeys.push(request.headers.get('idempotency-key'));
          },
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm cancellation' }));
        const stageAlert = await within(dialog).findByRole('alert');
        expect(within(stageAlert).queryByRole('button', { name: 'Retry' })).toBeNull();
        expect(cancelKeys[1]).not.toBe(cancelKeys[0]);

        // 503 ordering-unavailable -> Retry preserves key -> 200 cancellation
        server.useRefusal({
          method: 'put',
          path: '/api/ordering/orders/O-1002/cancellation',
          refusal: 'ordering-unavailable',
          sample: 'http/refusal-ordering-unavailable.json',
          onRequest: ({ request }) => {
            cancelKeys.push(request.headers.get('idempotency-key'));
          },
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm cancellation' }));
        const cancel503 = await within(dialog).findByRole('alert');
        expect(cancelKeys[2]).not.toBe(cancelKeys[1]);

        server.useSample({
          method: 'put',
          path: '/api/ordering/orders/O-1002/cancellation',
          sample: 'http/ordering-cancellation-response.json',
          onRequest: ({ request }) => {
            cancelKeys.push(request.headers.get('idempotency-key'));
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-after-cancel.json',
        });

        await user.click(within(cancel503).getByRole('button', { name: 'Retry' }));
        expect(cancelKeys[3]).toBe(cancelKeys[2]);
        expect(await screen.findByRole('status')).toHaveTextContent(
          'Cancelled order O-1002 (Customer request, €0.00 charged).',
        );

        await waitFor(() => {
          expect(screen.getByRole('button', { name: 'View details for O-1002' })).toHaveFocus();
        });
        expect(document.activeElement).not.toBe(document.body);
      },
    );

    // Post-cancellation 503 refresh focus fallback + percent-encoded O-1001/B
    cleanup();
    await withContractTest(
      server,
      'UC-003 post-cancellation 503 refresh focus fallback',
      async () => {
        window.history.pushState({}, '', '/orders');
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-special-order.json',
        });

        const user = userEvent.setup();
        renderStorefrontPortal('light');
        await user.click(await screen.findByRole('button', { name: 'Cancel order O-1001/B' }));
        const dialog = await screen.findByRole('dialog');

        let cancelPath = '';
        server.useSample({
          method: 'put',
          path: '/api/ordering/orders/:order_number/cancellation',
          sample: 'http/ordering-cancellation-special-order.json',
          onRequest: ({ request }) => {
            cancelPath = new URL(request.url).pathname;
          },
        });
        server.useRefusal({
          method: 'get',
          path: '/api/ordering/orders',
          refusal: 'ordering-unavailable',
          sample: 'http/refusal-ordering-unavailable.json',
        });

        await user.click(within(dialog).getByRole('button', { name: 'Confirm cancellation' }));
        expect(await screen.findByText(/Unable to load customer orders/i)).toBeInTheDocument();
        expect(cancelPath).toBe('/api/ordering/orders/O-1001%2FB/cancellation');
        await waitFor(() => {
          expect(
            screen.getByRole('region', { name: 'Customer orders explorer' }),
          ).toHaveFocus();
        });
        expect(document.activeElement).not.toBe(document.body);
      },
    );
  });

  it('verifies UC-009 RequestRefundDialog atelier light/dark axe, unselected initial reason + SelectTrigger aria-invalid/aria-describedby, Cancel focus restore, 409 refusals, 503 Retry, 201 refund focus, and 503 refresh landmark fallback', async () => {
    for (const mode of ['light', 'dark'] as const) {
      cleanup();
      await withContractTest(server, `UC-009 RequestRefundDialog a11y (${mode})`, async () => {
        window.history.pushState({}, '', '/orders/O-1001');
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-all.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders/O-1001',
          sample: 'http/ordering-order-view-delivered.json',
        });

        const user = userEvent.setup();
        const { container } = renderStorefrontPortal(mode);
        const refundTrigger = await screen.findByRole('button', {
          name: 'Request line refund for O-1001',
        });
        await user.click(refundTrigger);
        const dialog = await screen.findByRole('dialog');

        // Verify no refund reason is preselected by default (placeholder visible)
        const reasonTrigger = within(dialog).getByLabelText('Refund reason');
        expect(reasonTrigger).toHaveTextContent('Select refund reason...');

        assertWcagLabelInName(container);
        assertWcagLabelInName(dialog);
        await expectNoAxeViolations(document.body);

        // Submit without selecting a reason -> blocks locally with aria-invalid + aria-describedby on SelectTrigger
        await user.click(within(dialog).getByRole('button', { name: 'Submit refund request' }));
        expect(reasonTrigger).toHaveAttribute('aria-invalid', 'true');
        expect(reasonTrigger.getAttribute('aria-describedby')).toBeTruthy();
        expect(
          within(dialog).getByText(/Select a refund reason before submitting/i),
        ).toBeInTheDocument();

        await user.click(within(dialog).getByRole('button', { name: 'Cancel' }));
        await waitFor(() => {
          expect(refundTrigger).toHaveFocus();
        });
      });
    }

    cleanup();
    await withContractTest(
      server,
      'UC-009 409 outside-refund-window/line-already-refunded, 503 Retry, and 201 refund focus',
      async () => {
        window.history.pushState({}, '', '/orders/O-1001');
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-all.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders/O-1001',
          sample: 'http/ordering-order-view-delivered.json',
        });

        const user = userEvent.setup();
        renderStorefrontPortal('light');
        await user.click(
          await screen.findByRole('button', { name: 'Request line refund for O-1001' }),
        );
        const dialog = await screen.findByRole('dialog');

        await user.click(within(dialog).getByLabelText('Refund reason'));
        await user.click(await screen.findByRole('option', { name: 'Poor quality' }));

        const refundKeys: Array<string | null> = [];
        let poorQualityBody: unknown = null;
        // 409 outside-refund-window -> displays from..to window, ZERO Retry, rotates key
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/orders/O-1001/line-refunds',
          refusal: 'outside-refund-window',
          sample: 'http/refusal-outside-refund-window.json',
          onRequest: async ({ request }) => {
            refundKeys.push(request.headers.get('idempotency-key'));
            poorQualityBody = await request.clone().json();
          },
        });
        await user.click(within(dialog).getByRole('button', { name: 'Submit refund request' }));
        const windowAlert = await within(dialog).findByRole('alert');
        expect(poorQualityBody).toEqual(
          catalog.resolveOpenApiSample('http/ordering-line-refund-poor-quality-request.json'),
        );
        expect(windowAlert).toHaveTextContent(/2026-03-04T11:20:00Z.*2026-03-06T11:20:00Z/);
        expect(within(windowAlert).queryByRole('button', { name: 'Retry' })).toBeNull();

        // 409 line-already-refunded -> ZERO Retry, rotates key
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/orders/O-1001/line-refunds',
          refusal: 'line-already-refunded',
          sample: 'http/refusal-line-already-refunded.json',
          onRequest: ({ request }) => {
            refundKeys.push(request.headers.get('idempotency-key'));
          },
        });
        await user.click(within(dialog).getByRole('button', { name: 'Submit refund request' }));
        const dupAlert = await within(dialog).findByRole('alert');
        expect(within(dupAlert).queryByRole('button', { name: 'Retry' })).toBeNull();
        expect(refundKeys[1]).not.toBe(refundKeys[0]);

        // Switch reason to Damaged item -> 503 ordering-unavailable -> Retry preserves key -> 201 REF-2
        await user.click(within(dialog).getByLabelText('Refund reason'));
        await user.click(await screen.findByRole('option', { name: 'Damaged item' }));

        server.useRefusal({
          method: 'post',
          path: '/api/ordering/orders/O-1001/line-refunds',
          refusal: 'ordering-unavailable',
          sample: 'http/refusal-ordering-unavailable.json',
          onRequest: ({ request }) => {
            refundKeys.push(request.headers.get('idempotency-key'));
          },
        });
        await user.click(within(dialog).getByRole('button', { name: 'Submit refund request' }));
        const ref503 = await within(dialog).findByRole('alert');
        expect(refundKeys[2]).not.toBe(refundKeys[1]);

        server.useSample({
          method: 'post',
          path: '/api/ordering/orders/O-1001/line-refunds',
          status: 201,
          sample: 'http/ordering-line-refund-response.json',
          assertRequestSample: 'http/ordering-line-refund-damaged-request.json',
          onRequest: ({ request }) => {
            refundKeys.push(request.headers.get('idempotency-key'));
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-all.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders/O-1001',
          sample: 'http/ordering-order-view-after-line-refund.json',
        });

        await user.click(within(ref503).getByRole('button', { name: 'Retry' }));
        expect(refundKeys[3]).toBe(refundKeys[2]);
        expect(await screen.findByRole('status')).toHaveTextContent(/Granted line refund REF-2/i);
        expect(await screen.findByText(/REF-2 · €17\.80/)).toBeInTheDocument();

        await waitFor(() => {
          expect(
            screen.getByRole('button', { name: 'Request line refund for O-1001' }),
          ).toHaveFocus();
        });
        expect(document.activeElement).not.toBe(document.body);
      },
    );

    // Post-refund 503 refresh focus fallback + percent-encoded O-1002/B
    cleanup();
    await withContractTest(
      server,
      'UC-009 post-refund 503 refresh focus fallback',
      async () => {
        window.history.pushState({}, '', '/orders/O-1002%2FB');
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-special-order.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders/:order_number',
          sample: 'http/ordering-order-view-special-order.json',
        });

        const user = userEvent.setup();
        renderStorefrontPortal('light');
        await user.click(
          await screen.findByRole('button', { name: 'Request line refund for O-1002/B' }),
        );
        const dialog = await screen.findByRole('dialog');

        await user.click(within(dialog).getByLabelText('Refund reason'));
        await user.click(await screen.findByRole('option', { name: 'Wrong product' }));

        let refundPath = '';
        server.useSample({
          method: 'post',
          path: '/api/ordering/orders/:order_number/line-refunds',
          status: 201,
          sample: 'http/ordering-line-refund-response.json',
          assertRequestSample: 'http/ordering-line-refund-wrong-product-request.json',
          onRequest: ({ request }) => {
            refundPath = new URL(request.url).pathname;
          },
        });
        server.useRefusal({
          method: 'get',
          path: '/api/ordering/orders',
          refusal: 'ordering-unavailable',
          sample: 'http/refusal-ordering-unavailable.json',
        });
        server.useRefusal({
          method: 'get',
          path: '/api/ordering/orders/:order_number',
          refusal: 'ordering-unavailable',
          sample: 'http/refusal-ordering-unavailable.json',
        });

        await user.click(within(dialog).getByRole('button', { name: 'Submit refund request' }));
        expect(await screen.findByText(/Unable to load customer orders/i)).toBeInTheDocument();
        expect(refundPath).toBe('/api/ordering/orders/O-1002%2FB/line-refunds');
        await waitFor(() => {
          expect(
            screen.getByRole('region', { name: 'Customer orders explorer' }),
          ).toHaveFocus();
        });
        expect(document.activeElement).not.toBe(document.body);
      },
    );
  });

  it('enforces 401 transition to sign-in, rotated CSRF resync vs non-CSRF 403 (zero /auth/session call), and in-flight Escape guard across PlaceOrder, PayOrder, CancelOrder, and RequestRefund', async () => {
    // 1. PlaceOrder: 403 not-authorised (zero /auth/session call, zero Retry) -> 403 csrf-rejected resync -> 401 sign-in
    await withContractTest(
      server,
      'PlaceOrder 403 not-authorised vs csrf-rejected resync and 401 expiry',
      async () => {
        let sessionGetCalls = 0;
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
          onRequest: () => {
            sessionGetCalls += 1;
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/catalogue',
          sample: 'http/ordering-offered-catalogue.json',
        });

        const user = userEvent.setup();
        renderStorefrontPortal('light');
        expect(await screen.findByText('Conference pears')).toBeInTheDocument();
        expect(sessionGetCalls).toBe(1);

        await user.click(
          screen.getByRole('button', { name: 'Add to basket: Olive oil, 1 litre (OIL-OLIV-1L)' }),
        );
        await user.click(
          screen.getByRole('button', { name: 'Add to basket: Olive oil, 1 litre (OIL-OLIV-1L)' }),
        );

        const checkoutRegion = screen.getByRole('region', {
          name: 'Shopping basket and checkout',
        });
        await user.type(within(checkoutRegion).getByLabelText('Recipient full name'), 'Ada Lovelace');
        await user.type(within(checkoutRegion).getByLabelText('Street and number'), '12 High St');
        await user.type(within(checkoutRegion).getByLabelText('City'), 'London');
        await user.type(within(checkoutRegion).getByLabelText('Postcode'), 'SW1A 1AA');

        // Non-CSRF 403 not-authorised: ZERO extra GET /auth/session, ZERO Retry button
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/orders',
          refusal: 'not-authorised',
          sample: 'http/refusal-not-authorised.json',
        });
        await user.click(within(checkoutRegion).getByRole('button', { name: 'Place order' }));
        const roleAlert = await within(checkoutRegion).findByRole('alert');
        expect(sessionGetCalls).toBe(1);
        expect(within(roleAlert).queryByRole('button', { name: 'Retry' })).toBeNull();

        // 403 csrf-rejected: calls GET /auth/session and updates X-CSRF-Token on Retry
        const seenCsrfHeaders: Array<string | null> = [];
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/orders',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
          onRequest: ({ request }) => {
            seenCsrfHeaders.push(request.headers.get('x-csrf-token'));
          },
        });
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer-rotated.json',
          onRequest: () => {
            sessionGetCalls += 1;
          },
        });
        await user.click(within(checkoutRegion).getByRole('button', { name: 'Place order' }));
        const csrfAlert = await within(checkoutRegion).findByRole('alert');
        expect(sessionGetCalls).toBe(2);

        // Retry hits 401 not-authenticated -> transitions cleanly to Sign-in "Session expired"
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/orders',
          refusal: 'not-authenticated',
          sample: 'http/refusal-not-authenticated.json',
          onRequest: ({ request }) => {
            seenCsrfHeaders.push(request.headers.get('x-csrf-token'));
          },
        });
        await user.click(within(csrfAlert).getByRole('button', { name: 'Retry' }));
        expect(
          await screen.findByRole('heading', { name: 'Sign in to The Shop' }),
        ).toBeInTheDocument();
        expect(screen.getByRole('alert')).toHaveTextContent(/Session expired/i);
        expect(seenCsrfHeaders).toEqual(['csrf-customer-01', 'csrf-customer-rotated-02']);
      },
    );

    // 2. PayOrder, CancelOrder, and RequestRefund: 401 transition, rotated CSRF resync, non-CSRF 403, and in-flight Escape guard
    cleanup();
    await withContractTest(
      server,
      'PayOrder, CancelOrder, and RequestRefund 401, rotated CSRF, non-CSRF 403, and Escape guard',
      async () => {
        window.history.pushState({}, '', '/orders/O-1001');
        let sessionGets = 0;
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
          onRequest: () => {
            sessionGets += 1;
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-all.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders/O-1001',
          sample: 'http/ordering-order-view-delivered.json',
        });

        const user = userEvent.setup();
        renderStorefrontPortal('light');
        expect(await screen.findByText('Order O-1001')).toBeInTheDocument();

        // RequestRefund: in-flight Escape blocked + rotated CSRF resync -> 403 not-authorised (zero session fetch) -> 401 sign-in
        await user.click(
          screen.getByRole('button', { name: 'Request line refund for O-1001' }),
        );
        const refundDialog = await screen.findByRole('dialog');
        await user.click(within(refundDialog).getByLabelText('Refund reason'));
        await user.click(await screen.findByRole('option', { name: 'Damaged item' }));

        let releaseInFlight!: () => void;
        const inFlightGate = new Promise<void>((r) => {
          releaseInFlight = r;
        });
        const refundCsrf: Array<string | null> = [];
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/orders/O-1001/line-refunds',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
          onRequest: async ({ request }) => {
            refundCsrf.push(request.headers.get('x-csrf-token'));
            await inFlightGate;
          },
        });
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer-rotated.json',
          onRequest: () => {
            sessionGets += 1;
          },
        });

        await user.click(
          within(refundDialog).getByRole('button', { name: 'Submit refund request' }),
        );
        await waitFor(() => {
          expect(
            within(refundDialog).getByRole('button', { name: /Submitting refund/i }),
          ).toBeDisabled();
        });
        // Escape while submitting must NOT close the dialog
        await user.keyboard('{Escape}');
        expect(screen.getByRole('dialog')).toBeInTheDocument();

        releaseInFlight();
        const csrfBanner = await within(refundDialog).findByRole('alert');
        expect(sessionGets).toBe(2);

        // Non-CSRF 403 does not call /auth/session
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/orders/O-1001/line-refunds',
          refusal: 'not-authorised',
          sample: 'http/refusal-not-authorised.json',
          onRequest: ({ request }) => {
            refundCsrf.push(request.headers.get('x-csrf-token'));
          },
        });
        await user.click(within(csrfBanner).getByRole('button', { name: 'Retry' }));
        const nonCsrfAlert = await within(refundDialog).findByRole('alert');
        expect(sessionGets).toBe(2);
        expect(within(nonCsrfAlert).queryByRole('button', { name: 'Retry' })).toBeNull();
        expect(refundCsrf).toEqual(['csrf-customer-01', 'csrf-customer-rotated-02']);

        // 401 on RequestRefund transitions to sign-in
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/orders/O-1001/line-refunds',
          refusal: 'not-authenticated',
          sample: 'http/refusal-not-authenticated.json',
        });
        await user.click(
          within(refundDialog).getByRole('button', { name: 'Submit refund request' }),
        );
        expect(
          await screen.findByRole('heading', { name: 'Sign in to The Shop' }),
        ).toBeInTheDocument();
      },
    );

    // 3. PayOrder & CancelOrder direct 401 on POST/PUT -> Sign-in
    for (const which of ['pay', 'cancel'] as const) {
      cleanup();
      await withContractTest(server, `${which} mutation 401 -> Sign-in`, async () => {
        window.history.pushState({}, '', '/orders');
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-all.json',
        });

        const user = userEvent.setup();
        renderStorefrontPortal('light');

        if (which === 'pay') {
          await user.click(
            await screen.findByRole('button', { name: 'Authorize payment for O-1003' }),
          );
          const dlg = await screen.findByRole('dialog');
          await user.type(within(dlg).getByLabelText('Payment method'), 'card-visa-4242');
          server.useRefusal({
            method: 'post',
            path: '/api/billing/payments/O-1003/attempts',
            refusal: 'not-authenticated',
            sample: 'http/refusal-not-authenticated.json',
          });
          await user.click(
            within(dlg).getByRole('button', { name: 'Confirm payment authorization' }),
          );
        } else {
          await user.click(await screen.findByRole('button', { name: 'Cancel order O-1002' }));
          const dlg = await screen.findByRole('dialog');
          server.useRefusal({
            method: 'put',
            path: '/api/ordering/orders/O-1002/cancellation',
            refusal: 'not-authenticated',
            sample: 'http/refusal-not-authenticated.json',
          });
          await user.click(within(dlg).getByRole('button', { name: 'Confirm cancellation' }));
        }

        expect(
          await screen.findByRole('heading', { name: 'Sign in to The Shop' }),
        ).toBeInTheDocument();
        expect(screen.getByRole('alert')).toHaveTextContent(/Session expired/i);
      });
    }
  });

  it('isolates stale in-flight 2xx, 4xx, 403 csrf-rejected, and finally submitting guards on PlaceOrderPanel and PayOrderDialog while mounted and on unmount', async () => {
    function createRequestGate() {
      let markEntered!: () => void;
      let release!: () => void;
      const entered = new Promise<void>((r) => {
        markEntered = r;
      });
      const gate = new Promise<void>((r) => {
        release = r;
      });
      return {
        entered,
        release,
        onRequest: async () => {
          markEntered();
          await gate;
        },
      };
    }

    await withContractTest(
      server,
      'PlaceOrderPanel and PayOrderDialog epoch guards while mounted and on unmount',
      async () => {
        const api = createStorefrontApiClient();
        api.setCsrfToken('csrf-customer-01');
        const user = userEvent.setup();

        // --- A. PlaceOrderPanel mounted epoch switches (201, 422, 403 csrf-rejected, finally submitting) + unmount ---
        const onOrderPlaced = vi.fn();
        const onSessionExpired = vi.fn();
        let csrfPlaceGate = createRequestGate();
        const onCsrfRejectedPlace = async (): Promise<CsrfResyncOutcome> => {
          await csrfPlaceGate.onRequest();
          return 'resynced';
        };

        const gatePlace1 = createRequestGate();
        server.useSample({
          method: 'post',
          path: '/api/ordering/orders',
          status: 201,
          sample: 'http/ordering-placed-order-response.json',
          onRequest: gatePlace1.onRequest,
        });

        const renderPlace = (epochVal: number) => (
          <DesignSystemProvider system="atelier" mode="light">
            <PlaceOrderPanel
              api={api}
              basketLines={SAMPLE_BASKET}
              basketEpoch={epochVal}
              defaultDeliveryDate="2026-03-04"
              onUpdateLineQuantity={vi.fn()}
              onRemoveLine={vi.fn()}
              onClearBasket={vi.fn()}
              onSessionExpired={onSessionExpired}
              onCsrfRejected={onCsrfRejectedPlace}
              onOrderPlaced={onOrderPlaced}
            />
          </DesignSystemProvider>
        );

        const mountedPlace = render(renderPlace(1));

        const fillAddress = async () => {
          await user.type(screen.getByLabelText('Recipient full name'), 'Ada Lovelace');
          await user.type(screen.getByLabelText('Street and number'), '12 High St');
          await user.type(screen.getByLabelText('City'), 'London');
          await user.type(screen.getByLabelText('Postcode'), 'SW1A 1AA');
        };
        await fillAddress();

        await user.click(screen.getByRole('button', { name: 'Place order' }));
        await gatePlace1.entered;
        expect(screen.getByRole('button', { name: /Placing order/i })).toBeDisabled();

        // Switch basketEpoch -> start a 2nd in-flight request -> resolve 1st stale 201 -> 2nd stays disabled (`finally` guard!) and onOrderPlaced NOT called
        mountedPlace.rerender(renderPlace(2));
        const gatePlace2 = createRequestGate();
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/orders',
          refusal: 'below-minimum-order-value',
          sample: 'http/refusal-below-minimum-order-value.json',
          onRequest: gatePlace2.onRequest,
        });
        await user.click(screen.getByRole('button', { name: 'Place order' }));
        await gatePlace2.entered;
        expect(screen.getByRole('button', { name: /Placing order/i })).toBeDisabled();

        await act(async () => {
          gatePlace1.release();
          await new Promise((r) => setTimeout(r, 35));
        });
        expect(onOrderPlaced).not.toHaveBeenCalled();
        expect(screen.getByRole('button', { name: /Placing order/i })).toBeDisabled();

        // Switch basketEpoch while 422 is in-flight -> late 422 renders zero alert
        mountedPlace.rerender(renderPlace(3));
        await act(async () => {
          gatePlace2.release();
          await new Promise((r) => setTimeout(r, 35));
        });
        expect(screen.queryByRole('alert')).not.toBeInTheDocument();

        // Switch basketEpoch while 403 csrf-rejected resync is in-flight -> late resync renders zero alert
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/orders',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
        });
        await user.click(screen.getByRole('button', { name: 'Place order' }));
        await csrfPlaceGate.entered;
        mountedPlace.rerender(renderPlace(4));
        await act(async () => {
          csrfPlaceGate.release();
          await new Promise((r) => setTimeout(r, 35));
        });
        expect(screen.queryByRole('alert')).not.toBeInTheDocument();

        // Unmount while 201 is in-flight -> zero callback after unmount
        const gatePlaceUnmount = createRequestGate();
        server.useSample({
          method: 'post',
          path: '/api/ordering/orders',
          status: 201,
          sample: 'http/ordering-placed-order-response.json',
          onRequest: gatePlaceUnmount.onRequest,
        });
        await user.click(screen.getByRole('button', { name: 'Place order' }));
        await gatePlaceUnmount.entered;
        mountedPlace.unmount();
        await act(async () => {
          gatePlaceUnmount.release();
          await new Promise((r) => setTimeout(r, 35));
        });
        expect(onOrderPlaced).not.toHaveBeenCalled();

        // --- B. PayOrderDialog mounted target switches (201, 409, 403 csrf-rejected, finally submitting) + unmount ---
        csrfPlaceGate = createRequestGate();
        const onPayClose = vi.fn();
        const onPaid = vi.fn();
        const ord1 = {
          order_number: 'O-1001',
          estimated_total_cents: 2471,
          maximum_total_cents: 2491,
          order_cut_off: '2026-03-03T20:00:00Z',
        };
        const ord2 = {
          order_number: 'O-1003',
          estimated_total_cents: 2270,
          maximum_total_cents: 2270,
          order_cut_off: '2026-03-05T20:00:00Z',
        };

        const gatePay1 = createRequestGate();
        server.useSample({
          method: 'post',
          path: '/api/billing/payments/O-1001/attempts',
          status: 201,
          sample: 'http/billing-attempt-authorized.json',
          onRequest: gatePay1.onRequest,
        });

        const renderPay = (target: typeof ord1) => (
          <DesignSystemProvider system="atelier" mode="light">
            <PayOrderDialog
              api={api}
              order={target}
              paymentPendingMaxAutoRetries={0}
              orderSyncMaxPolls={0}
              onClose={onPayClose}
              onSessionExpired={vi.fn()}
              onCsrfRejected={onCsrfRejectedPlace}
              onPaymentAuthorized={onPaid}
            />
          </DesignSystemProvider>
        );

        const mountedPay = render(renderPay(ord1));
        await user.type(
          within(await screen.findByRole('dialog')).getByLabelText('Payment method'),
          'card-visa-4242',
        );
        await user.click(
          within(screen.getByRole('dialog')).getByRole('button', {
            name: 'Confirm payment authorization',
          }),
        );
        await gatePay1.entered;
        expect(screen.getByRole('button', { name: /Authorizing payment/i })).toBeDisabled();

        // Switch to ord2 and start 2nd in-flight request -> resolve ord1 -> ord2 stays disabled (`finally` guard!)
        mountedPay.rerender(renderPay(ord2));
        const gatePay2 = createRequestGate();
        server.useRefusal({
          method: 'post',
          path: '/api/billing/payments/O-1003/attempts',
          refusal: 'payment-closed-to-attempts',
          sample: 'http/refusal-payment-closed-to-attempts.json',
          onRequest: gatePay2.onRequest,
        });
        await user.type(
          within(await screen.findByRole('dialog')).getByLabelText('Payment method'),
          'card-visa-4242',
        );
        await user.click(
          within(screen.getByRole('dialog')).getByRole('button', {
            name: 'Confirm payment authorization',
          }),
        );
        await gatePay2.entered;
        expect(screen.getByRole('button', { name: /Authorizing payment/i })).toBeDisabled();

        await act(async () => {
          gatePay1.release();
          await new Promise((r) => setTimeout(r, 35));
        });
        expect(onPayClose).not.toHaveBeenCalled();
        expect(onPaid).not.toHaveBeenCalled();
        expect(screen.getByRole('button', { name: /Authorizing payment/i })).toBeDisabled();

        // Switch back to ord1 while ord2 409 is in-flight -> zero alert
        mountedPay.rerender(renderPay(ord1));
        await act(async () => {
          gatePay2.release();
          await new Promise((r) => setTimeout(r, 35));
        });
        expect(screen.queryByRole('alert')).not.toBeInTheDocument();

        // Switch to ord2 while ord1 403 csrf-rejected resync is in-flight -> zero alert
        server.useRefusal({
          method: 'post',
          path: '/api/billing/payments/O-1001/attempts',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
        });
        await user.type(
          within(await screen.findByRole('dialog')).getByLabelText('Payment method'),
          'card-visa-4242',
        );
        await user.click(
          within(screen.getByRole('dialog')).getByRole('button', {
            name: 'Confirm payment authorization',
          }),
        );
        await csrfPlaceGate.entered;
        mountedPay.rerender(renderPay(ord2));
        await act(async () => {
          csrfPlaceGate.release();
          await new Promise((r) => setTimeout(r, 35));
        });
        expect(screen.queryByRole('alert')).not.toBeInTheDocument();

        // Unmount while 201 is in-flight -> zero callback
        const gatePayUnmount = createRequestGate();
        server.useSample({
          method: 'post',
          path: '/api/billing/payments/O-1003/attempts',
          status: 201,
          sample: 'http/billing-attempt-authorized-o1003.json',
          onRequest: gatePayUnmount.onRequest,
        });
        await user.type(
          within(await screen.findByRole('dialog')).getByLabelText('Payment method'),
          'card-visa-4242',
        );
        await user.click(
          within(screen.getByRole('dialog')).getByRole('button', {
            name: 'Confirm payment authorization',
          }),
        );
        await gatePayUnmount.entered;
        mountedPay.unmount();
        await act(async () => {
          gatePayUnmount.release();
          await new Promise((r) => setTimeout(r, 35));
        });
        expect(onPaid).not.toHaveBeenCalled();
      },
    );
  });

  it('isolates stale in-flight 2xx, 4xx, 403 csrf-rejected, and finally submitting guards on CancelOrderDialog and RequestRefundDialog while mounted and on unmount', async () => {
    function createRequestGate() {
      let markEntered!: () => void;
      let release!: () => void;
      const entered = new Promise<void>((r) => {
        markEntered = r;
      });
      const gate = new Promise<void>((r) => {
        release = r;
      });
      return {
        entered,
        release,
        onRequest: async () => {
          markEntered();
          await gate;
        },
      };
    }

    await withContractTest(
      server,
      'CancelOrderDialog and RequestRefundDialog epoch guards while mounted and on unmount',
      async () => {
        const api = createStorefrontApiClient();
        api.setCsrfToken('csrf-customer-01');
        const user = userEvent.setup();

        // --- A. CancelOrderDialog ---
        let csrfCancelGate = createRequestGate();
        const onCsrfCancel = async (): Promise<CsrfResyncOutcome> => {
          await csrfCancelGate.onRequest();
          return 'resynced';
        };
        const onCancelClose = vi.fn();
        const onCancelled = vi.fn();

        const c1 = {
          order_number: 'O-1001',
          stage: 'awaiting-payment',
          order_cut_off: '2026-03-03T20:00:00Z',
        };
        const c2 = {
          order_number: 'O-1002',
          stage: 'confirmed',
          order_cut_off: '2026-03-04T20:00:00Z',
        };

        const gateCancel1 = createRequestGate();
        server.useSample({
          method: 'put',
          path: '/api/ordering/orders/O-1001/cancellation',
          sample: 'http/ordering-cancellation-o1001-response.json',
          onRequest: gateCancel1.onRequest,
        });

        const renderCancel = (target: typeof c1) => (
          <DesignSystemProvider system="atelier" mode="light">
            <CancelOrderDialog
              api={api}
              order={target}
              onClose={onCancelClose}
              onSessionExpired={vi.fn()}
              onCsrfRejected={onCsrfCancel}
              onOrderCancelled={onCancelled}
            />
          </DesignSystemProvider>
        );

        const mountedCancel = render(renderCancel(c1));
        await user.click(
          within(await screen.findByRole('dialog')).getByRole('button', {
            name: 'Confirm cancellation',
          }),
        );
        await gateCancel1.entered;
        expect(screen.getByRole('button', { name: /Cancelling order/i })).toBeDisabled();

        mountedCancel.rerender(renderCancel(c2));
        const gateCancel2 = createRequestGate();
        server.useRefusal({
          method: 'put',
          path: '/api/ordering/orders/O-1002/cancellation',
          refusal: 'order-stage-too-late',
          sample: 'http/refusal-order-stage-too-late.json',
          onRequest: gateCancel2.onRequest,
        });
        await user.click(
          within(await screen.findByRole('dialog')).getByRole('button', {
            name: 'Confirm cancellation',
          }),
        );
        await gateCancel2.entered;
        expect(screen.getByRole('button', { name: /Cancelling order/i })).toBeDisabled();

        await act(async () => {
          gateCancel1.release();
          await new Promise((r) => setTimeout(r, 35));
        });
        expect(onCancelClose).not.toHaveBeenCalled();
        expect(onCancelled).not.toHaveBeenCalled();
        expect(screen.getByRole('button', { name: /Cancelling order/i })).toBeDisabled();

        mountedCancel.rerender(renderCancel(c1));
        await act(async () => {
          gateCancel2.release();
          await new Promise((r) => setTimeout(r, 35));
        });
        expect(screen.queryByRole('alert')).not.toBeInTheDocument();

        server.useRefusal({
          method: 'put',
          path: '/api/ordering/orders/O-1001/cancellation',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
        });
        await user.click(
          within(await screen.findByRole('dialog')).getByRole('button', {
            name: 'Confirm cancellation',
          }),
        );
        await csrfCancelGate.entered;
        mountedCancel.rerender(renderCancel(c2));
        await act(async () => {
          csrfCancelGate.release();
          await new Promise((r) => setTimeout(r, 35));
        });
        expect(screen.queryByRole('alert')).not.toBeInTheDocument();

        const gateCancelUnmount = createRequestGate();
        server.useSample({
          method: 'put',
          path: '/api/ordering/orders/O-1002/cancellation',
          sample: 'http/ordering-cancellation-response.json',
          onRequest: gateCancelUnmount.onRequest,
        });
        await user.click(
          within(await screen.findByRole('dialog')).getByRole('button', {
            name: 'Confirm cancellation',
          }),
        );
        await gateCancelUnmount.entered;
        mountedCancel.unmount();
        await act(async () => {
          gateCancelUnmount.release();
          await new Promise((r) => setTimeout(r, 35));
        });
        expect(onCancelled).not.toHaveBeenCalled();

        // --- B. RequestRefundDialog ---
        csrfCancelGate = createRequestGate();
        const onRefundClose = vi.fn();
        const onRefunded = vi.fn();

        const r1 = catalog.resolveOpenApiSample(
          'http/ordering-order-view-delivered.json',
        ) as OrderViewResponse;
        const r2 = catalog.resolveOpenApiSample(
          'http/ordering-order-view-special-order.json',
        ) as OrderViewResponse;

        const gateRef1 = createRequestGate();
        server.useSample({
          method: 'post',
          path: '/api/ordering/orders/O-1001/line-refunds',
          status: 201,
          sample: 'http/ordering-line-refund-response.json',
          onRequest: gateRef1.onRequest,
        });

        const renderRefund = (target: OrderViewResponse) => (
          <DesignSystemProvider system="atelier" mode="light">
            <RequestRefundDialog
              api={api}
              order={target}
              onClose={onRefundClose}
              onSessionExpired={vi.fn()}
              onCsrfRejected={onCsrfCancel}
              onRefundRequested={onRefunded}
            />
          </DesignSystemProvider>
        );

        const mountedRefund = render(renderRefund(r1));
        const selectDamagedAndSubmit = async () => {
          const dlg = await screen.findByRole('dialog');
          await user.click(within(dlg).getByLabelText('Refund reason'));
          await user.click(await screen.findByRole('option', { name: 'Damaged item' }));
          await user.click(
            within(dlg).getByRole('button', { name: 'Submit refund request' }),
          );
        };
        await selectDamagedAndSubmit();
        await gateRef1.entered;
        expect(screen.getByRole('button', { name: /Submitting refund/i })).toBeDisabled();

        mountedRefund.rerender(renderRefund(r2));
        const gateRef2 = createRequestGate();
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/orders/:order_number/line-refunds',
          refusal: 'nothing-charged',
          sample: 'http/refusal-nothing-charged.json',
          onRequest: gateRef2.onRequest,
        });
        await selectDamagedAndSubmit();
        await gateRef2.entered;
        expect(screen.getByRole('button', { name: /Submitting refund/i })).toBeDisabled();

        await act(async () => {
          gateRef1.release();
          await new Promise((r) => setTimeout(r, 35));
        });
        expect(onRefundClose).not.toHaveBeenCalled();
        expect(onRefunded).not.toHaveBeenCalled();
        expect(screen.getByRole('button', { name: /Submitting refund/i })).toBeDisabled();

        mountedRefund.rerender(renderRefund(r1));
        await act(async () => {
          gateRef2.release();
          await new Promise((r) => setTimeout(r, 35));
        });
        expect(screen.queryByRole('alert')).not.toBeInTheDocument();

        server.useRefusal({
          method: 'post',
          path: '/api/ordering/orders/O-1001/line-refunds',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
        });
        await selectDamagedAndSubmit();
        await csrfCancelGate.entered;
        mountedRefund.rerender(renderRefund(r2));
        await act(async () => {
          csrfCancelGate.release();
          await new Promise((r) => setTimeout(r, 35));
        });
        expect(screen.queryByRole('alert')).not.toBeInTheDocument();

        const gateRefUnmount = createRequestGate();
        server.useSample({
          method: 'post',
          path: '/api/ordering/orders/:order_number/line-refunds',
          status: 201,
          sample: 'http/ordering-line-refund-response.json',
          onRequest: gateRefUnmount.onRequest,
        });
        await selectDamagedAndSubmit();
        await gateRefUnmount.entered;
        mountedRefund.unmount();
        await act(async () => {
          gateRefUnmount.release();
          await new Promise((r) => setTimeout(r, 35));
        });
        expect(onRefunded).not.toHaveBeenCalled();
      },
    );
  });

  it('prevents M1 basket quantity draft desynchronization on repeated catalogue Add to basket and kills PlaceOrderPanel boundary mutants (S-P3, S-M19, S-M20)', async () => {
    await withContractTest(
      server,
      'M1 basket draft resynchronization after valid and malformed basket input edits + S-M20 + S-M19 429',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/catalogue',
          sample: 'http/ordering-offered-catalogue.json',
        });

        const user = userEvent.setup();
        renderStorefrontPortal('light');
        expect(await screen.findByText('Conference pears')).toBeInTheDocument();

        // Add PEAR-CONF (500 g) + OIL-OLIV-1L x 2 (2 pieces)
        await user.click(
          screen.getByRole('button', { name: 'Add to basket: Conference pears (PEAR-CONF)' }),
        );
        await user.click(
          screen.getByRole('button', { name: 'Add to basket: Olive oil, 1 litre (OIL-OLIV-1L)' }),
        );
        await user.click(
          screen.getByRole('button', { name: 'Add to basket: Olive oil, 1 litre (OIL-OLIV-1L)' }),
        );

        const checkoutRegion = screen.getByRole('region', {
          name: 'Shopping basket and checkout',
        });
        const pearBasketInput = within(checkoutRegion).getByLabelText(
          'Basket quantity for PEAR-CONF (grams)',
        ) as HTMLInputElement;
        expect(pearBasketInput.value).toBe('500');

        // Edit basket input manually from 500 -> 1000, then re-add PEAR-CONF (+500 g) from BrowseCatalogue
        await user.clear(pearBasketInput);
        await user.type(pearBasketInput, '1000');
        expect(pearBasketInput.value).toBe('1000');

        await user.click(
          screen.getByRole('button', { name: 'Add to basket: Conference pears (PEAR-CONF)' }),
        );
        expect(pearBasketInput.value).toBe('1500');
        expect(screen.getByText('In basket: 1500 g')).toBeInTheDocument();
        expect(within(checkoutRegion).getByText('€20.82')).toBeInTheDocument();
        expect(within(checkoutRegion).getByText('€25.72')).toBeInTheDocument();
        expect(within(checkoutRegion).getByText('€26.02')).toBeInTheDocument();

        // Leave malformed draft '1500.' with inline error, then re-add PEAR-CONF (+500 g) -> syncs to '2000' and clears error!
        await user.type(pearBasketInput, '.');
        expect(pearBasketInput.value).toBe('1500.');
        await user.click(within(checkoutRegion).getByRole('button', { name: 'Place order' }));
        expect(pearBasketInput).toHaveAttribute('aria-invalid', 'true');

        await user.click(
          screen.getByRole('button', { name: 'Add to basket: Conference pears (PEAR-CONF)' }),
        );
        expect(pearBasketInput.value).toBe('2000');
        expect(pearBasketInput).not.toHaveAttribute('aria-invalid', 'true');

        await user.type(within(checkoutRegion).getByLabelText('Recipient full name'), 'Ada Lovelace');
        await user.type(within(checkoutRegion).getByLabelText('Street and number'), '12 High St');
        await user.type(within(checkoutRegion).getByLabelText('City'), 'London');
        await user.type(within(checkoutRegion).getByLabelText('Postcode'), 'SW1A 1AA');

        // Submit against 422 refusal-order-request-invalid-multi.json (S-M20) -> verifies wire payload sent 2000 g AND delivery_date gets cut-off error
        const capturedBodies: Array<Record<string, unknown>> = [];
        const capturedKeys: Array<string | null> = [];
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/orders',
          refusal: 'order-request-invalid',
          sample: 'http/refusal-order-request-invalid-multi.json',
          onRequest: async ({ request }) => {
            capturedKeys.push(request.headers.get('idempotency-key'));
            capturedBodies.push((await request.clone().json()) as Record<string, unknown>);
          },
        });

        await user.click(within(checkoutRegion).getByRole('button', { name: 'Place order' }));
        const multiAlerts = await within(checkoutRegion).findAllByRole('alert');
        expect(multiAlerts.length).toBeGreaterThan(0);
        expect(capturedBodies[0]?.lines).toEqual([
          { product_code: 'PEAR-CONF', requested_quantity: { grams: 2000 } },
          { product_code: 'OIL-OLIV-1L', requested_quantity: { pieces: 2 } },
        ]);
        const dateInput = within(checkoutRegion).getByLabelText('Scheduled delivery date');
        expect(dateInput).toHaveAttribute('aria-invalid', 'true');

        // Clear date error, then submit against direct 409 order-cut-off-reached -> marks delivery_date invalid again (S-M20)
        await user.clear(dateInput);
        await user.type(dateInput, '2026-03-05');
        expect(dateInput).not.toHaveAttribute('aria-invalid', 'true');

        server.useRefusal({
          method: 'post',
          path: '/api/ordering/orders',
          refusal: 'order-cut-off-reached',
          sample: 'http/refusal-order-cut-off-reached.json',
          onRequest: ({ request }) => {
            capturedKeys.push(request.headers.get('idempotency-key'));
          },
        });
        await user.click(within(checkoutRegion).getByRole('button', { name: 'Place order' }));
        await within(checkoutRegion).findAllByRole('alert');
        expect(dateInput).toHaveAttribute('aria-invalid', 'true');
        expect(capturedKeys[1]).not.toBe(capturedKeys[0]);

        // 429 rate-limited (S-M19 / L4) -> renders Retry and preserves Idempotency-Key across Retry
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/orders',
          refusal: 'rate-limited',
          retryAfterSeconds: 5,
          onRequest: ({ request }) => {
            capturedKeys.push(request.headers.get('idempotency-key'));
          },
        });
        await user.click(within(checkoutRegion).getByRole('button', { name: 'Place order' }));
        const rateAlerts = await within(checkoutRegion).findAllByRole('alert');
        const rateAlert = rateAlerts[0]!;
        expect(capturedKeys[2]).not.toBe(capturedKeys[1]);

        server.useSample({
          method: 'post',
          path: '/api/ordering/orders',
          status: 201,
          sample: 'http/ordering-placed-order-response.json',
          onRequest: ({ request }) => {
            capturedKeys.push(request.headers.get('idempotency-key'));
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-empty.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders/O-1001',
          sample: 'http/ordering-order-view-o1001-awaiting-payment.json',
        });

        await user.click(within(rateAlert).getByRole('button', { name: 'Retry' }));
        expect(capturedKeys[3]).toBe(capturedKeys[2]);
        await waitFor(() => {
          expect(screen.getByRole('button', { name: 'Pay for order O-1001' })).toHaveFocus();
        });
      },
    );

    // Network transport failure (status === 0, L4 / S-M19) + exact €15.00 (1500 cents vs 1499 cents, S-P3) on PlaceOrderPanel
    cleanup();
    await withContractTest(
      server,
      'PlaceOrderPanel status === 0 network failure Retry key preservation and exact €15.00 S-P3 boundary',
      async () => {
        const transportKeys: string[] = [];
        let failNextPost = true;
        const api = createStorefrontApiClient({
          fetchImpl(input, init) {
            const hdrs = new Headers(init?.headers);
            const idem = hdrs.get('Idempotency-Key');
            if (idem) {
              transportKeys.push(idem);
            }
            if (failNextPost && init?.method === 'POST') {
              failNextPost = false;
              return Promise.reject(new TypeError('Failed to fetch'));
            }
            return globalThis.fetch(input, init);
          },
        });
        api.setCsrfToken('csrf-customer-01');

        const user = userEvent.setup();
        const belowMinLines: ReadonlyArray<BasketLineItem> = [
          {
            productCode: 'BOUND-1499',
            productName: 'Below minimum item',
            sellingMethod: 'unit',
            agreedPriceCents: 1499,
            quantity: 1,
          },
        ];
        const exactMinLines: ReadonlyArray<BasketLineItem> = [
          {
            productCode: 'BOUND-1500',
            productName: 'Exact minimum item',
            sellingMethod: 'unit',
            agreedPriceCents: 500,
            quantity: 3,
          },
        ];

        const onOrderPlaced = vi.fn();
        const renderBoundaryPanel = (lines: ReadonlyArray<BasketLineItem>) => (
          <DesignSystemProvider system="atelier" mode="light">
            <PlaceOrderPanel
              api={api}
              basketLines={lines}
              basketEpoch={1}
              defaultDeliveryDate="2026-03-04"
              onUpdateLineQuantity={vi.fn()}
              onRemoveLine={vi.fn()}
              onClearBasket={vi.fn()}
              onSessionExpired={vi.fn()}
              onCsrfRejected={async () => 'resynced'}
              onOrderPlaced={onOrderPlaced}
            />
          </DesignSystemProvider>
        );

        const mounted = render(renderBoundaryPanel(belowMinLines));
        expect(
          screen.getByText(/Add €0\.01 more merchandise to reach €15\.00 minimum/i),
        ).toBeInTheDocument();

        mounted.rerender(renderBoundaryPanel(exactMinLines));
        expect(screen.getByText('Minimum €15.00 merchandise value met')).toBeInTheDocument();
        expect(screen.queryByText(/more merchandise to reach €15\.00 minimum/i)).toBeNull();

        await user.type(screen.getByLabelText('Recipient full name'), 'Ada Lovelace');
        await user.type(screen.getByLabelText('Street and number'), '12 High St');
        await user.type(screen.getByLabelText('City'), 'London');
        await user.type(screen.getByLabelText('Postcode'), 'SW1A 1AA');

        server.useSample({
          method: 'post',
          path: '/api/ordering/orders',
          status: 201,
          sample: 'http/ordering-placed-order-response.json',
        });

        // 1st click fails with TypeError (status === 0) -> renders Retry banner
        await user.click(screen.getByRole('button', { name: 'Place order' }));
        const netAlert = await screen.findByRole('alert');
        expect(netAlert).toHaveTextContent(/Failed to fetch/i);

        // Retry succeeds with exact same Idempotency-Key
        await user.click(within(netAlert).getByRole('button', { name: 'Retry' }));
        await waitFor(() => {
          expect(onOrderPlaced).toHaveBeenCalledTimes(1);
        });
        expect(transportKeys).toHaveLength(2);
        expect(transportKeys[0]).toBeTruthy();
        expect(transportKeys[1]).toBe(transportKeys[0]);
      },
    );
  });

  it('kills PayOrderDialog & CancelOrderDialog mutants: S-M1 same-method declined key rotation, S-M4 default 8 auto-retries, S-M5/L2 default 10 sync polls fallback announcement, and S-M21/S-C1 in-flight close guards', async () => {
    await withContractTest(
      server,
      'PayOrderDialog S-M1 declined same-method key rotation, S-M4 default 8 retries, S-M5/L2 default 10 polls, and S-M21/S-C1 guards',
      async () => {
        const api = createStorefrontApiClient();
        api.setCsrfToken('csrf-customer-01');
        const user = userEvent.setup();
        const ord = {
          order_number: 'O-1003',
          estimated_total_cents: 2270,
          maximum_total_cents: 2270,
          order_cut_off: '2026-03-05T20:00:00Z',
        };

        // 1. S-M1 (same payment_method after 201 declined rotates Idempotency-Key) + S-M4 (default 8 auto-retries = 9 POSTs)
        const onClose = vi.fn();
        const onPaid = vi.fn();
        const mounted = render(
          <DesignSystemProvider system="atelier" mode="light">
            <PayOrderDialog
              api={api}
              order={ord}
              paymentPendingRetryDelayMs={0}
              orderSyncPollDelayMs={0}
              onClose={onClose}
              onSessionExpired={vi.fn()}
              onCsrfRejected={async () => 'resynced'}
              onPaymentAuthorized={onPaid}
            />
          </DesignSystemProvider>,
        );

        const dialog = await screen.findByRole('dialog');
        const methodInput = within(dialog).getByLabelText('Payment method');
        await user.type(methodInput, 'card-declined-0002');

        const declinedKeys: Array<string | null> = [];
        server.useSample({
          method: 'post',
          path: '/api/billing/payments/O-1003/attempts',
          status: 201,
          sample: 'http/billing-attempt-declined.json',
          onRequest: ({ request }) => {
            declinedKeys.push(request.headers.get('idempotency-key'));
          },
        });

        await user.click(
          within(dialog).getByRole('button', { name: 'Confirm payment authorization' }),
        );
        expect(await within(dialog).findByRole('alert')).toHaveTextContent(/insufficient funds/i);

        // Resubmit WITHOUT changing payment_method -> key MUST rotate (S-M1)
        await user.click(
          within(dialog).getByRole('button', { name: 'Confirm payment authorization' }),
        );
        expect(await within(dialog).findByRole('alert')).toHaveTextContent(/insufficient funds/i);
        expect(declinedKeys).toHaveLength(2);
        expect(declinedKeys[0]).toBeTruthy();
        expect(declinedKeys[1]).not.toBe(declinedKeys[0]);

        // S-M4: persistent 404 payment-pending with default paymentPendingMaxAutoRetries (8) -> 9 automatic POSTs + manual Retry = 10th POST with identical key
        const pendingKeys: Array<string | null> = [];
        server.useRefusal({
          method: 'post',
          path: '/api/billing/payments/O-1003/attempts',
          refusal: 'payment-pending',
          sample: 'http/refusal-payment-pending.json',
          onRequest: ({ request }) => {
            pendingKeys.push(request.headers.get('idempotency-key'));
          },
        });

        await user.click(
          within(dialog).getByRole('button', { name: 'Confirm payment authorization' }),
        );
        const pendingAlert = await within(dialog).findByRole('alert');
        expect(pendingKeys).toHaveLength(9);
        expect(new Set(pendingKeys).size).toBe(1);

        await user.click(within(pendingAlert).getByRole('button', { name: 'Retry' }));
        await within(dialog).findByRole('alert');
        expect(pendingKeys).toHaveLength(18);
        expect(new Set(pendingKeys).size).toBe(1);

        // S-M21 & S-C1: while POST is in-flight, inputs/buttons are disabled and Escape + Close dialog button do NOT close dialog
        let markInFlight!: () => void;
        let releaseInFlight!: () => void;
        const enteredInFlight = new Promise<void>((r) => {
          markInFlight = r;
        });
        const gateInFlight = new Promise<void>((r) => {
          releaseInFlight = r;
        });

        let trackPollCount = 0;
        server.useSample({
          method: 'post',
          path: '/api/billing/payments/O-1003/attempts',
          status: 201,
          sample: 'http/billing-attempt-authorized-o1003.json',
          onRequest: async () => {
            markInFlight();
            await gateInFlight;
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders/O-1003',
          sample: 'http/ordering-order-view-o1003-awaiting-payment.json',
          onRequest: () => {
            trackPollCount += 1;
          },
        });

        await user.clear(methodInput);
        await user.type(methodInput, 'card-visa-4242');
        await user.click(
          within(dialog).getByRole('button', { name: 'Confirm payment authorization' }),
        );
        await enteredInFlight;

        expect(methodInput).toBeDisabled();
        expect(within(dialog).getByRole('button', { name: 'Cancel' })).toBeDisabled();
        expect(
          within(dialog).getByRole('button', { name: /Authorizing payment/i }),
        ).toBeDisabled();

        await user.keyboard('{Escape}');
        await user.click(within(dialog).getByRole('button', { name: 'Close dialog' }));
        expect(onClose).not.toHaveBeenCalled();
        expect(screen.getByRole('dialog')).toBeInTheDocument();

        // Release -> S-M5 & L2: exhausts default 10 GET polls while order stays awaiting-payment and announces syncing message
        releaseInFlight();
        await waitFor(() => {
          expect(onPaid).toHaveBeenCalledTimes(1);
        });
        expect(trackPollCount).toBe(10);
        expect(onPaid).toHaveBeenCalledWith(
          'Authorized €22.70 for order O-1003. Order confirmation is syncing.',
          'O-1003',
        );
        mounted.unmount();

        // Also verify CancelOrderDialog in-flight Escape & Close dialog guard
        let markCancelInFlight!: () => void;
        let releaseCancelInFlight!: () => void;
        const cancelEntered = new Promise<void>((r) => {
          markCancelInFlight = r;
        });
        const cancelGate = new Promise<void>((r) => {
          releaseCancelInFlight = r;
        });
        const onCancelClose = vi.fn();
        const onCancelled = vi.fn();

        server.useSample({
          method: 'put',
          path: '/api/ordering/orders/O-1002/cancellation',
          sample: 'http/ordering-cancellation-response.json',
          onRequest: async () => {
            markCancelInFlight();
            await cancelGate;
          },
        });

        render(
          <DesignSystemProvider system="atelier" mode="light">
            <CancelOrderDialog
              api={api}
              order={{
                order_number: 'O-1002',
                stage: 'confirmed',
                order_cut_off: '2026-03-04T20:00:00Z',
              }}
              onClose={onCancelClose}
              onSessionExpired={vi.fn()}
              onCsrfRejected={async () => 'resynced'}
              onOrderCancelled={onCancelled}
            />
          </DesignSystemProvider>,
        );

        const cancelDialog = await screen.findByRole('dialog');
        await user.click(
          within(cancelDialog).getByRole('button', { name: 'Confirm cancellation' }),
        );
        await cancelEntered;

        expect(within(cancelDialog).getByRole('button', { name: 'Keep order' })).toBeDisabled();
        expect(
          within(cancelDialog).getByRole('button', { name: /Cancelling order/i }),
        ).toBeDisabled();
        await user.keyboard('{Escape}');
        await user.click(within(cancelDialog).getByRole('button', { name: 'Close dialog' }));
        expect(onCancelClose).not.toHaveBeenCalled();

        releaseCancelInFlight();
        await waitFor(() => {
          expect(onCancelled).toHaveBeenCalledWith(
            'Cancelled order O-1002 (Customer request, €0.00 charged).',
            'O-1002',
          );
        });
      },
    );
  });

  it('preserves Idempotency-Key across 403 csrf-rejected resync + Retry on all 4 mutations (S-M12..S-M14), enforces L1 principal sub mismatch expiry, and verifies L5 workspace/refund hygiene', async () => {
    // 1. PlaceOrderPanel + PayOrderDialog + CancelOrderDialog + RequestRefundDialog: 403 csrf-rejected -> Retry preserves exact Idempotency-Key and uses rotated CSRF token
    await withContractTest(
      server,
      'All 4 storefront mutations preserve Idempotency-Key across 403 csrf-rejected resync Retry',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/catalogue',
          sample: 'http/ordering-offered-catalogue.json',
        });

        const user = userEvent.setup();
        renderStorefrontPortal('light');
        expect(await screen.findByText('Conference pears')).toBeInTheDocument();

        // (a) PlaceOrderPanel CSRF resync -> Retry succeeds with same Idempotency-Key
        await user.click(
          screen.getByRole('button', { name: 'Add to basket: Olive oil, 1 litre (OIL-OLIV-1L)' }),
        );
        await user.click(
          screen.getByRole('button', { name: 'Add to basket: Olive oil, 1 litre (OIL-OLIV-1L)' }),
        );
        const checkout = screen.getByRole('region', { name: 'Shopping basket and checkout' });
        await user.type(within(checkout).getByLabelText('Recipient full name'), 'Ada Lovelace');
        await user.type(within(checkout).getByLabelText('Street and number'), '12 High St');
        await user.type(within(checkout).getByLabelText('City'), 'London');
        await user.type(within(checkout).getByLabelText('Postcode'), 'SW1A 1AA');

        const placeKeys: Array<string | null> = [];
        const placeCsrf: Array<string | null> = [];
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/orders',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
          onRequest: ({ request }) => {
            placeKeys.push(request.headers.get('idempotency-key'));
            placeCsrf.push(request.headers.get('x-csrf-token'));
          },
        });
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer-rotated.json',
        });

        await user.click(within(checkout).getByRole('button', { name: 'Place order' }));
        const placeCsrfAlert = await within(checkout).findByRole('alert');
        expect(placeCsrfAlert).toHaveTextContent(/Session security token synchronized/i);

        server.useSample({
          method: 'post',
          path: '/api/ordering/orders',
          status: 201,
          sample: 'http/ordering-placed-order-response.json',
          onRequest: ({ request }) => {
            placeKeys.push(request.headers.get('idempotency-key'));
            placeCsrf.push(request.headers.get('x-csrf-token'));
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-all.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders/O-1001',
          sample: 'http/ordering-order-view-delivered.json',
        });

        await user.click(within(placeCsrfAlert).getByRole('button', { name: 'Retry' }));
        expect(await screen.findByText('Order O-1001')).toBeInTheDocument();
        expect(placeKeys).toHaveLength(2);
        expect(placeKeys[1]).toBe(placeKeys[0]);
        expect(placeCsrf).toEqual(['csrf-customer-01', 'csrf-customer-rotated-02']);

        // (b) PayOrderDialog CSRF resync -> Retry preserves Idempotency-Key (S-M12..S-M14)
        await user.click(
          screen.getByRole('button', { name: 'Authorize payment for O-1003' }),
        );
        const payDlg = await screen.findByRole('dialog');
        await user.type(within(payDlg).getByLabelText('Payment method'), 'card-visa-4242');

        const payKeys: Array<string | null> = [];
        server.useRefusal({
          method: 'post',
          path: '/api/billing/payments/O-1003/attempts',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
          onRequest: ({ request }) => {
            payKeys.push(request.headers.get('idempotency-key'));
          },
        });
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });

        await user.click(
          within(payDlg).getByRole('button', { name: 'Confirm payment authorization' }),
        );
        const payCsrfAlert = await within(payDlg).findByRole('alert');
        expect(payCsrfAlert).toHaveTextContent(/Session security token synchronized/i);

        server.useSample({
          method: 'post',
          path: '/api/billing/payments/O-1003/attempts',
          status: 201,
          sample: 'http/billing-attempt-authorized-o1003.json',
          onRequest: ({ request }) => {
            payKeys.push(request.headers.get('idempotency-key'));
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders/O-1003',
          sample: 'http/ordering-order-view-o1003-confirmed.json',
        });
        await user.click(within(payCsrfAlert).getByRole('button', { name: 'Retry' }));
        await waitFor(() => {
          expect(screen.queryByRole('dialog')).toBeNull();
        });
        expect(payKeys).toHaveLength(2);
        expect(payKeys[1]).toBe(payKeys[0]);

        // (c) CancelOrderDialog CSRF resync -> Retry preserves Idempotency-Key (S-M12..S-M14)
        await user.click(screen.getByRole('button', { name: 'Cancel order O-1002' }));
        const cancelDlg = await screen.findByRole('dialog');
        const cancelKeys: Array<string | null> = [];
        server.useRefusal({
          method: 'put',
          path: '/api/ordering/orders/O-1002/cancellation',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
          onRequest: ({ request }) => {
            cancelKeys.push(request.headers.get('idempotency-key'));
          },
        });
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer-rotated.json',
        });

        await user.click(
          within(cancelDlg).getByRole('button', { name: 'Confirm cancellation' }),
        );
        const cancelCsrfAlert = await within(cancelDlg).findByRole('alert');
        expect(cancelCsrfAlert).toHaveTextContent(/Session security token synchronized/i);

        server.useSample({
          method: 'put',
          path: '/api/ordering/orders/O-1002/cancellation',
          sample: 'http/ordering-cancellation-response.json',
          onRequest: ({ request }) => {
            cancelKeys.push(request.headers.get('idempotency-key'));
          },
        });
        await user.click(within(cancelCsrfAlert).getByRole('button', { name: 'Retry' }));
        await waitFor(() => {
          expect(screen.queryByRole('dialog')).toBeNull();
        });
        expect(cancelKeys).toHaveLength(2);
        expect(cancelKeys[1]).toBe(cancelKeys[0]);

        // (d) RequestRefundDialog on delivered O-1001 (L5: skips refunded PEAR-CONF and zero-charged APPL-GALA to preselect OIL-OLIV-1L) + CSRF resync -> Retry preserves Idempotency-Key
        await user.click(
          screen.getByRole('button', { name: 'Request line refund for O-1001' }),
        );
        const refundDlg = await screen.findByRole('dialog');
        expect(within(refundDlg).getByLabelText('Order line')).toHaveTextContent(
          /Olive oil, 1 litre/i,
        );
        await user.click(within(refundDlg).getByLabelText('Refund reason'));
        await user.click(await screen.findByRole('option', { name: 'Damaged item' }));

        const refundKeys: Array<string | null> = [];
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/orders/O-1001/line-refunds',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
          onRequest: ({ request }) => {
            refundKeys.push(request.headers.get('idempotency-key'));
          },
        });
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });

        await user.click(
          within(refundDlg).getByRole('button', { name: 'Submit refund request' }),
        );
        const refundCsrfAlert = await within(refundDlg).findByRole('alert');
        expect(refundCsrfAlert).toHaveTextContent(/Session security token synchronized/i);

        server.useSample({
          method: 'post',
          path: '/api/ordering/orders/O-1001/line-refunds',
          status: 201,
          sample: 'http/ordering-line-refund-response.json',
          onRequest: ({ request }) => {
            refundKeys.push(request.headers.get('idempotency-key'));
          },
        });
        await user.click(within(refundCsrfAlert).getByRole('button', { name: 'Retry' }));
        await waitFor(() => {
          expect(screen.queryByRole('dialog')).toBeNull();
        });
        expect(refundKeys).toHaveLength(2);
        expect(refundKeys[1]).toBe(refundKeys[0]);

        // L5: Sign out clears selectedOrderNumber so re-signing in does NOT retain stale O-1001 detail view
        server.useNoContent({
          method: 'delete',
          path: '/auth/session',
        });
        await user.click(screen.getByRole('button', { name: 'Sign out' }));
        expect(
          await screen.findByRole('heading', { name: 'Sign in to The Shop' }),
        ).toBeInTheDocument();

        server.useSample({
          method: 'post',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        await user.type(screen.getByLabelText('Customer access token'), 'customer-jwt');
        await user.click(screen.getByRole('button', { name: /Sign in with customer token/i }));
        expect(await screen.findByText('O-1003')).toBeInTheDocument();
        expect(window.location.pathname).toBe('/orders');
        expect(
          screen.queryByRole('article', { name: 'Consolidated order detail for O-1001' }),
        ).toBeNull();

        // L1: 403 csrf-rejected where GET /auth/session returns different customer sub ('CUST-2' !== 'CUST-1') -> expires session immediately!
        await user.click(screen.getByRole('button', { name: 'Cancel order O-1002' }));
        const mismatchDlg = await screen.findByRole('dialog');
        server.useRefusal({
          method: 'put',
          path: '/api/ordering/orders/O-1002/cancellation',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
        });
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-other-customer.json',
        });
        await user.click(
          within(mismatchDlg).getByRole('button', { name: 'Confirm cancellation' }),
        );
        expect(
          await screen.findByRole('heading', { name: 'Sign in to The Shop' }),
        ).toBeInTheDocument();
        expect(screen.getByRole('alert')).toHaveTextContent(/Session expired/i);
      },
    );

    // L5: RequestRefundDialog when zero lines remain eligible does NOT preselect lines[0] and blocks submission cleanly
    cleanup();
    await withContractTest(
      server,
      'RequestRefundDialog with zero eligible lines leaves Order line unselected',
      async () => {
        const api = createStorefrontApiClient();
        const exhaustedOrder = catalog.resolveOpenApiSample(
          'http/ordering-order-view-after-line-refund.json',
        ) as OrderViewResponse;

        const user = userEvent.setup();
        render(
          <DesignSystemProvider system="atelier" mode="light">
            <RequestRefundDialog
              api={api}
              order={exhaustedOrder}
              onClose={vi.fn()}
              onSessionExpired={vi.fn()}
              onCsrfRejected={async () => 'resynced'}
              onRefundRequested={vi.fn()}
            />
          </DesignSystemProvider>,
        );

        const dlg = await screen.findByRole('dialog');
        expect(within(dlg).getByLabelText('Order line')).toHaveTextContent(
          'Select order line...',
        );
        await user.click(within(dlg).getByRole('button', { name: 'Submit refund request' }));
        expect(within(dlg).getByText('Select an order line to refund.')).toBeInTheDocument();
      },
      {
        isNoHttp: true,
        noHttpReason: 'Pure client-side validation when all delivered lines are already refunded or zero-charged',
      },
    );
  });

  it('kills BrowseCatalogue (S-M6, S-M7, S-M8, S-M15, S-M18) and OrderTracking (S-M2, S-M3, S-M9, S-M10, S-M11, S-M16, S-M17, L4, L5) query and projection mutants', async () => {
    await withContractTest(
      server,
      'BrowseCatalogue limit, Previous page, sort cursor reset, and 401 session expiry',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        const catUrls: string[] = [];
        server.useSample({
          method: 'get',
          path: '/api/ordering/catalogue',
          sample: 'http/ordering-offered-catalogue-page-1.json',
          onRequest: ({ request }) => {
            catUrls.push(request.url);
          },
        });

        const user = userEvent.setup();
        renderStorefrontPortal('light');
        expect(await screen.findByText('Conference pears')).toBeInTheDocument();

        // S-M18: default limit=20 & sort=name_asc
        const initialCatUrl = new URL(catUrls[0]!);
        expect(initialCatUrl.searchParams.get('limit')).toBe('20');
        expect(initialCatUrl.searchParams.get('sort')).toBe('name_asc');
        expect(initialCatUrl.searchParams.get('cursor')).toBeNull();

        // S-M7: changing Items per page to 2 sends limit=2
        await user.click(screen.getByLabelText('Items per page'));
        await user.click(await screen.findByRole('option', { name: '2' }));
        await waitFor(() => {
          const u = new URL(catUrls[catUrls.length - 1]!);
          expect(u.searchParams.get('limit')).toBe('2');
          expect(u.searchParams.get('cursor')).toBeNull();
        });

        // S-M6: Next page -> Page 2 (cursor set) -> Previous page -> Page 1 (cursor null)
        server.useSample({
          method: 'get',
          path: '/api/ordering/catalogue',
          sample: 'http/ordering-offered-catalogue-page-2.json',
          onRequest: ({ request }) => {
            catUrls.push(request.url);
          },
        });
        await user.click(screen.getByRole('button', { name: 'Next page' }));
        expect(await screen.findByText('Olive oil, 1 litre')).toBeInTheDocument();
        expect(new URL(catUrls[catUrls.length - 1]!).searchParams.get('cursor')).toBeTruthy();

        server.useSample({
          method: 'get',
          path: '/api/ordering/catalogue',
          sample: 'http/ordering-offered-catalogue-page-1.json',
          onRequest: ({ request }) => {
            catUrls.push(request.url);
          },
        });
        await user.click(screen.getByRole('button', { name: 'Previous page' }));
        expect(await screen.findByText('Conference pears')).toBeInTheDocument();
        expect(new URL(catUrls[catUrls.length - 1]!).searchParams.get('cursor')).toBeNull();

        // S-M8: advance to Page 2, then change Sort catalogue to Price (high to low) -> sort=price_desc AND cursor=null
        server.useSample({
          method: 'get',
          path: '/api/ordering/catalogue',
          sample: 'http/ordering-offered-catalogue-page-2.json',
          onRequest: ({ request }) => {
            catUrls.push(request.url);
          },
        });
        await user.click(screen.getByRole('button', { name: 'Next page' }));
        expect(await screen.findByText('Olive oil, 1 litre')).toBeInTheDocument();

        server.useSample({
          method: 'get',
          path: '/api/ordering/catalogue',
          sample: 'http/ordering-offered-catalogue-price-desc.json',
          onRequest: ({ request }) => {
            catUrls.push(request.url);
          },
        });
        await user.click(screen.getByLabelText('Sort catalogue'));
        await user.click(await screen.findByRole('option', { name: 'Price (high to low)' }));
        await waitFor(() => {
          const u = new URL(catUrls[catUrls.length - 1]!);
          expect(u.searchParams.get('sort')).toBe('price_desc');
          expect(u.searchParams.get('cursor')).toBeNull();
        });

        // S-M15: 401 not-authenticated on GET /api/ordering/catalogue transitions immediately to Sign-in
        server.useRefusal({
          method: 'get',
          path: '/api/ordering/catalogue',
          refusal: 'not-authenticated',
          sample: 'http/refusal-not-authenticated.json',
        });
        await user.click(screen.getByRole('button', { name: 'Refresh catalogue' }));
        expect(
          await screen.findByRole('heading', { name: 'Sign in to The Shop' }),
        ).toBeInTheDocument();
        expect(screen.getByRole('alert')).toHaveTextContent(/Session expired/i);
      },
    );

    cleanup();
    await withContractTest(
      server,
      'OrderTracking S-M2 limit/pagination, S-M3 est vs max, S-M9 awaiting-payment, S-M10 empty states, S-M11 cancellable, S-M16/S-M17 picked & final totals, and L4/L5',
      async () => {
        window.history.pushState({}, '', '/orders');
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-customer.json',
        });
        const ordUrls: string[] = [];
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-page-1.json',
          onRequest: ({ request }) => {
            ordUrls.push(request.url);
          },
        });

        const user = userEvent.setup();
        renderStorefrontPortal('light');
        expect(await screen.findByText('O-1003')).toBeInTheDocument();

        // S-M3: O-1002 row renders distinct estimated (€23.71) vs maximum (€23.81) totals
        expect(screen.getByText('Est. €23.71 (max €23.81)')).toBeInTheDocument();

        // S-M2: Orders per page -> 2 sends limit=2, Next page sends cursor + limit=2, Previous page clears cursor
        await user.click(screen.getByLabelText('Orders per page'));
        await user.click(await screen.findByRole('option', { name: '2' }));
        await waitFor(() => {
          const u = new URL(ordUrls[ordUrls.length - 1]!);
          expect(u.searchParams.get('limit')).toBe('2');
          expect(u.searchParams.get('cursor')).toBeNull();
        });

        const expectedPage1Cursor = (
          catalog.resolveOpenApiSample('http/ordering-customer-orders-page-1.json') as {
            next_cursor: string;
          }
        ).next_cursor;

        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-page-2.json',
          onRequest: ({ request }) => {
            ordUrls.push(request.url);
          },
        });
        await user.click(screen.getByRole('button', { name: 'Next page' }));
        expect(await screen.findByText('O-1001')).toBeInTheDocument();
        const page2Url = new URL(ordUrls[ordUrls.length - 1]!);
        expect(page2Url.searchParams.get('limit')).toBe('2');
        expect(page2Url.searchParams.get('cursor')).toBe(expectedPage1Cursor);

        // S-M16 & S-M17: View details of delivered O-1001 -> asserts Picked 540 g, Picked 0 g, and Finalized total: €23.79
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders/O-1001',
          sample: 'http/ordering-order-view-delivered.json',
        });
        await user.click(screen.getByRole('button', { name: 'View details for O-1001' }));
        const detailArticle = await screen.findByRole('article', {
          name: 'Consolidated order detail for O-1001',
        });
        expect(
          within(detailArticle).getByText('PEAR-CONF · Requested 500 g · Picked 540 g'),
        ).toBeInTheDocument();
        expect(
          within(detailArticle).getByText('APPL-GALA · Requested 500 g · Picked 0 g'),
        ).toBeInTheDocument();
        expect(
          within(detailArticle).getByText('Estimated: €24.71 (max €24.91)'),
        ).toBeInTheDocument();
        expect(within(detailArticle).getByText('Finalized total: €23.79')).toBeInTheDocument();

        // Previous page returns to Page 1 (cursor null)
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-page-1.json',
          onRequest: ({ request }) => {
            ordUrls.push(request.url);
          },
        });
        await user.click(screen.getByRole('button', { name: 'Previous page' }));
        expect(await screen.findByText('O-1003')).toBeInTheDocument();
        expect(new URL(ordUrls[ordUrls.length - 1]!).searchParams.get('cursor')).toBeNull();

        // L4 on detail banner (429 rate-limited offers Retry) + L5 human-readable cancellation_reason on cancelled O-1002 detail
        server.useRefusal({
          method: 'get',
          path: '/api/ordering/orders/O-1002',
          refusal: 'rate-limited',
        });
        await user.click(screen.getByRole('button', { name: 'View details for O-1002' }));
        const detail429 = await screen.findByRole('alert');
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders/O-1002',
          sample: 'http/ordering-order-view-o1002-cancelled.json',
        });
        await user.click(within(detail429).getByRole('button', { name: 'Retry' }));
        expect(
          await screen.findByText('Cancellation reason: Customer request'),
        ).toBeInTheDocument();

        // S-M9: filter Order stage = Awaiting payment -> stage=awaiting-payment
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-awaiting-payment.json',
          onRequest: ({ request }) => {
            ordUrls.push(request.url);
          },
        });
        await user.click(screen.getByLabelText('Order stage'));
        await user.click(await screen.findByRole('option', { name: 'Awaiting payment' }));
        await waitFor(() => {
          expect(new URL(ordUrls[ordUrls.length - 1]!).searchParams.get('stage')).toBe(
            'awaiting-payment',
          );
        });

        // S-M10: filtered empty state vs global empty state
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-empty.json',
        });
        await user.click(screen.getByRole('button', { name: 'Refresh orders' }));
        expect(
          await screen.findByText('No customer orders match the current filters'),
        ).toBeInTheDocument();

        await user.click(screen.getAllByRole('button', { name: /Clear filters/i })[0]!);
        expect(
          await screen.findByText('You have not placed any orders yet'),
        ).toBeInTheDocument();

        // S-M11 (confirmed order past cut-off with cancellable: false hides Cancel order) + L5 (awaiting-payment with payment_status: 'authorized' hides Authorize payment)
        server.useSample({
          method: 'get',
          path: '/api/ordering/orders',
          sample: 'http/ordering-customer-orders-confirmed-past-cutoff.json',
        });
        await user.click(screen.getByRole('button', { name: 'Refresh orders' }));
        expect(await screen.findByText('O-1002')).toBeInTheDocument();
        expect(screen.queryByRole('button', { name: 'Cancel order O-1002' })).toBeNull();
        expect(screen.getByRole('button', { name: 'Cancel order O-1003' })).toBeInTheDocument();
        expect(screen.queryByRole('button', { name: 'Authorize payment for O-1003' })).toBeNull();
      },
    );
  });
});
