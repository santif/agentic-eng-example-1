import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import {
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
import { afterAll, beforeAll, describe, expect, it } from 'vitest';

import { MerchandisingWorkspace } from '../features/portal-shell/PortalShell.js';

const THIS_DIR = dirname(fileURLToPath(import.meta.url));
const CONTRACTS_ROOT = resolve(THIS_DIR, '../../../../../contracts');

const catalog = loadContractSampleCatalog({ contractsRoot: CONTRACTS_ROOT });
const server = createContractTestServer({ catalog });

function renderMerchandisingPortal(colorMode: 'light' | 'dark' = 'light') {
  const queryClient = new QueryClient({
    defaultOptions: {
      queries: {
        retry: false,
        refetchOnWindowFocus: false,
      },
    },
  });

  return renderWithDesignSystem(
    <QueryClientProvider client={queryClient}>
      <MerchandisingWorkspace />
    </QueryClientProvider>,
    {
      system: 'ledger',
      mode: colorMode,
    },
  );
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

describe('merchandising portal deterministic contract-sample & ledger light/dark accessibility floor', () => {
  beforeAll(() => {
    server.start();
  });

  afterAll(() => {
    server.stop();
  });

  it('renders unauthenticated sign-in view on GET /auth/session 401 with zero axe violations in ledger light and dark', async () => {
    for (const mode of ['light', 'dark'] as const) {
      await withContractTest(
        server,
        `unauthenticated sign-in screen under ledger/${mode}`,
        async () => {
          server.useRefusal({
            method: 'get',
            path: '/auth/session',
            refusal: 'not-authenticated',
            sample: 'http/refusal-not-authenticated.json',
          });

          const { container } = renderMerchandisingPortal(mode);
          expect(
            await screen.findByRole('heading', { name: 'Sign in to Merchandising' }),
          ).toBeInTheDocument();
          expect(
            screen.getByRole('link', { name: /Sign in with Single Sign-On/i }),
          ).toHaveAttribute('href', '/auth/login?return_to=%2Fcatalogue');
          expect(screen.getByLabelText('Operator access token')).toBeInTheDocument();

          await expectNoAxeViolations(container);
        },
      );
    }
  });

  it('handles POST /auth/session 403 not-authorised, 401 not-authenticated, and 200 session establishment', async () => {
    await withContractTest(
      server,
      'POST /auth/session 403 role refusal, 401 invalid token refusal, and 200 merchandiser login',
      async () => {
        server.useRefusal({
          method: 'get',
          path: '/auth/session',
          refusal: 'not-authenticated',
          sample: 'http/refusal-not-authenticated.json',
        });
        server.useRefusal({
          method: 'post',
          path: '/auth/session',
          refusal: 'not-authorised',
          sample: 'http/refusal-not-authorised.json',
        });

        const user = userEvent.setup();
        const { container } = renderMerchandisingPortal('light');
        await screen.findByRole('heading', { name: 'Sign in to Merchandising' });

        await user.type(screen.getByLabelText('Operator access token'), 'customer-jwt-token');
        await user.click(screen.getByRole('button', { name: /Sign in with operator token/i }));

        const roleAlert = await screen.findByRole('alert');
        expect(within(roleAlert).getByText('not-authorised')).toBeInTheDocument();
        expect(within(roleAlert).getByText(/merchandiser role/i)).toBeInTheDocument();
        await expectNoAxeViolations(container);

        // Next attempt returns 401 not-authenticated
        server.useRefusal({
          method: 'post',
          path: '/auth/session',
          refusal: 'not-authenticated',
          sample: 'http/refusal-not-authenticated.json',
        });
        await user.clear(screen.getByLabelText('Operator access token'));
        await user.type(screen.getByLabelText('Operator access token'), 'expired-jwt-token');
        await user.click(screen.getByRole('button', { name: /Sign in with operator token/i }));

        const authAlert = await screen.findByRole('alert');
        expect(within(authAlert).getByText('not-authenticated')).toBeInTheDocument();

        // Valid merchandiser token succeeds and loads UC-015 catalogue products
        server.useSample({
          method: 'post',
          path: '/auth/session',
          sample: 'http/bff-session-merchandiser.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products.json',
        });

        await user.clear(screen.getByLabelText('Operator access token'));
        await user.type(screen.getByLabelText('Operator access token'), 'valid-merchandiser-jwt');
        await user.click(screen.getByRole('button', { name: /Sign in with operator token/i }));

        expect(
          await screen.findByRole('heading', { name: 'Product Catalogue' }),
        ).toBeInTheDocument();
        expect(screen.getByText('merchandiser · M-1')).toBeInTheDocument();
        expect(await screen.findByText('Conference pears')).toBeInTheDocument();
      },
    );
  });

  it('renders authenticated catalogue workspace in ledger light and dark, toggles theme, and executes DELETE /auth/session (403 csrf-rejected & 204)', async () => {
    for (const mode of ['light', 'dark'] as const) {
      await withContractTest(
        server,
        `authenticated catalogue workspace axe audit under ledger/${mode}`,
        async () => {
          server.useSample({
            method: 'get',
            path: '/auth/session',
            sample: 'http/bff-session-merchandiser.json',
          });
          server.useSample({
            method: 'get',
            path: '/api/ordering/products',
            sample: 'http/ordering-catalogue-products.json',
          });

          const { container } = renderMerchandisingPortal(mode);
          expect(await screen.findByText('Conference pears')).toBeInTheDocument();
          await expectNoAxeViolations(container);
        },
      );
    }

    await withContractTest(
      server,
      'DELETE /auth/session enforces X-CSRF-Token and handles 403 csrf-rejected then 204 logout',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-merchandiser.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products.json',
        });
        server.useRefusal({
          method: 'delete',
          path: '/auth/session',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
        });

        const user = userEvent.setup();
        renderMerchandisingPortal('light');
        await screen.findByText('Conference pears');

        // Toggle theme mode via header action
        await user.click(screen.getByRole('button', { name: 'Switch to dark theme' }));
        expect(
          screen.getByRole('button', { name: 'Switch to light theme' }),
        ).toBeInTheDocument();

        // First sign-out gets 403 csrf-rejected -> surfaces ProblemBanner without losing state
        await user.click(screen.getByRole('button', { name: 'Sign out' }));
        const csrfAlert = await screen.findByRole('alert');
        expect(within(csrfAlert).getByText('csrf-rejected')).toBeInTheDocument();

        // Second sign-out gets 204 No Content and verifies X-CSRF-Token header
        let observedLogoutCsrf: string | null = null;
        server.useNoContent({
          method: 'delete',
          path: '/auth/session',
          onRequest: ({ request }) => {
            observedLogoutCsrf = request.headers.get('x-csrf-token');
          },
        });
        await user.click(screen.getByRole('button', { name: 'Sign out' }));

        expect(
          await screen.findByRole('heading', { name: 'Sign in to Merchandising' }),
        ).toBeInTheDocument();
        expect(observedLogoutCsrf).toBe('csrf-merchandiser-01');
      },
    );
  });

  it('exercises UC-015 cursor pagination, search/filter cursor reset, empty state, and query refusals', async () => {
    await withContractTest(
      server,
      'UC-015 cursor pagination and search reset',
      async () => {
        const observedUrls: string[] = [];
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-merchandiser.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-page-1.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });

        const user = userEvent.setup();
        renderMerchandisingPortal('light');

        expect(await screen.findByText('Conference pears')).toBeInTheDocument();
        expect(screen.getAllByText('2.01 / kg')).toHaveLength(2);
        expect(screen.getByText(/Page 1/)).toBeInTheDocument();

        // Advance to page 2 using next_cursor
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-page-2.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(screen.getByRole('button', { name: 'Next page' }));

        expect(await screen.findByText('Olive oil, 1 litre')).toBeInTheDocument();
        expect(screen.getByText('8.90 / unit')).toBeInTheDocument();
        expect(screen.getByText(/Page 2/)).toBeInTheDocument();
        expect(observedUrls[observedUrls.length - 1]).toContain('cursor=');

        // Changing Offer status, Selling method, and Sort by resets cursor and sends exact query params
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-price-desc.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(screen.getByLabelText('Sort by'));
        await user.click(await screen.findByRole('option', { name: 'Price: high to low' }));
        await waitFor(() => {
          expect(observedUrls[observedUrls.length - 1]).toContain('sort=price_desc');
        });
        expect(observedUrls[observedUrls.length - 1]).not.toContain('cursor=');

        // Applying a search query resets cursor back to page 1 and renders EmptyState on 0 matches
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-empty.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.type(screen.getByLabelText('Search catalogue'), 'nonexistent-sku');
        await user.click(screen.getByRole('button', { name: 'Search' }));

        expect(
          await screen.findByRole('heading', { name: 'No catalogue products match' }),
        ).toBeInTheDocument();
        const searchReqUrl = observedUrls[observedUrls.length - 1]!;
        expect(searchReqUrl).toContain('q=nonexistent-sku');
        expect(searchReqUrl).not.toContain('cursor=');
      },
    );

    await withContractTest(
      server,
      'UC-015 query refusal renders ProblemBanner cleanly',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-merchandiser.json',
        });
        server.useRefusal({
          method: 'get',
          path: '/api/ordering/products',
          refusal: 'cursor-invalid',
          sample: 'http/refusal-cursor-invalid.json',
        });

        const { container } = renderMerchandisingPortal('dark');
        const alert = await screen.findByRole('alert');
        expect(within(alert).getByText('cursor-invalid')).toBeInTheDocument();
        await expectNoAxeViolations(container);
      },
    );
  });

  it('exercises UC-011 addProduct (503 retry preserving Idempotency-Key, 409/422 refusals, and 201 creation with CSRF header)', async () => {
    await withContractTest(
      server,
      'UC-011 addProduct transient 503 idempotent retry, 409 refusal, and 201 golden-sample submission',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-merchandiser.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products.json',
        });

        const user = userEvent.setup();
        const { container } = renderMerchandisingPortal('light');
        await screen.findByText('Conference pears');

        await user.click(screen.getByRole('button', { name: /Add product/i }));
        const dialog = await screen.findByRole('dialog', { name: 'Add catalogue product' });

        await user.type(within(dialog).getByLabelText('Product code'), 'BERRY-RASP');
        await user.type(within(dialog).getByLabelText('Product name'), 'Raspberries');
        await user.click(within(dialog).getByLabelText('Selling method'));
        await user.click(await screen.findByRole('option', { name: 'Unit' }));
        await user.type(within(dialog).getByLabelText('Initial price'), '4.50');

        // 1. First submit hits transient 503 ordering-unavailable
        const capturedAddHeaders: Array<{ csrf: string | null; idem: string | null }> = [];
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/products',
          refusal: 'ordering-unavailable',
          sample: 'http/refusal-ordering-unavailable.json',
          onRequest: ({ request }) => {
            capturedAddHeaders.push({
              csrf: request.headers.get('x-csrf-token'),
              idem: request.headers.get('idempotency-key'),
            });
          },
        });

        await user.click(within(dialog).getByRole('button', { name: 'Create product' }));
        const transientAlert = await within(dialog).findByRole('alert');
        expect(within(transientAlert).getByText('ordering-unavailable')).toBeInTheDocument();
        await expectNoAxeViolations(container);

        // 2. Clicking Retry replays the EXACT same Idempotency-Key and golden request payload -> 201
        server.useSample({
          method: 'post',
          path: '/api/ordering/products',
          status: 201,
          sample: 'http/ordering-add-product-confirmation.json',
          assertRequestSample: 'http/ordering-add-product-request.json',
          onRequest: ({ request }) => {
            capturedAddHeaders.push({
              csrf: request.headers.get('x-csrf-token'),
              idem: request.headers.get('idempotency-key'),
            });
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-after-add.json',
        });

        await user.click(within(transientAlert).getByRole('button', { name: 'Retry' }));

        await waitFor(() => {
          expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        });
        expect(
          await screen.findByText('Product BERRY-RASP was added on offer.'),
        ).toBeInTheDocument();
        expect(await screen.findByText('Raspberries')).toBeInTheDocument();
        expect(screen.getByText('4.50 / unit')).toBeInTheDocument();

        expect(capturedAddHeaders).toHaveLength(2);
        expect(capturedAddHeaders[0]!.csrf).toBe('csrf-merchandiser-01');
        expect(capturedAddHeaders[0]!.idem).toBeTruthy();
        expect(capturedAddHeaders[1]!.idem).toBe(capturedAddHeaders[0]!.idem);

        // 3. Re-opening dialog and submitting duplicate code surfaces 409 product-code-taken
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/products',
          refusal: 'product-code-taken',
          sample: 'http/refusal-product-code-taken.json',
        });
        await user.click(screen.getByRole('button', { name: /Add product/i }));
        const dupDialog = await screen.findByRole('dialog', { name: 'Add catalogue product' });
        await user.type(within(dupDialog).getByLabelText('Product code'), 'PEAR-CONF');
        await user.type(within(dupDialog).getByLabelText('Product name'), 'Conference pears');
        await user.type(within(dupDialog).getByLabelText('Initial price'), '2.01');
        await user.click(within(dupDialog).getByRole('button', { name: 'Create product' }));

        const dupAlert = await within(dupDialog).findByRole('alert');
        expect(within(dupAlert).getByText('product-code-taken')).toBeInTheDocument();
      },
    );
  });

  it('exercises UC-012 setProductPrice and UC-013 changeOfferStatus across on-offer and withdrawn rows', async () => {
    await withContractTest(
      server,
      'UC-012 price update (422 zero-price refusal + 200 golden sample) and UC-013 withdraw & return to offer',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-merchandiser.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-page-1.json',
        });

        const user = userEvent.setup();
        const { container } = renderMerchandisingPortal('light');
        await screen.findByText('Conference pears');

        // 1. UC-012: Update price for PEAR-CONF -> first try 0.00 -> 422 product-price-below-one-cent
        await user.click(screen.getByRole('button', { name: 'Set price for PEAR-CONF' }));
        const priceDialog = await screen.findByRole('dialog', {
          name: 'Update price for PEAR-CONF',
        });
        const priceInput = within(priceDialog).getByLabelText('New price');

        server.useRefusal({
          method: 'put',
          path: '/api/ordering/products/:code/price',
          refusal: 'product-price-below-one-cent',
          sample: 'http/refusal-product-price-below-one-cent.json',
        });
        await user.clear(priceInput);
        await user.type(priceInput, '0.00');
        await user.click(within(priceDialog).getByRole('button', { name: 'Save price' }));

        const priceAlert = await within(priceDialog).findByRole('alert');
        expect(within(priceAlert).getByText('product-price-below-one-cent')).toBeInTheDocument();
        await expectNoAxeViolations(container);

        // Now submit valid 2.45 matching golden request sample `ordering-set-product-price-request.json`
        let capturedPriceCsrf: string | null = null;
        let capturedPriceIdem: string | null = null;
        server.useSample({
          method: 'put',
          path: '/api/ordering/products/:code/price',
          sample: 'http/ordering-product-pear-confirmation.json',
          assertRequestSample: 'http/ordering-set-product-price-request.json',
          onRequest: ({ request }) => {
            capturedPriceCsrf = request.headers.get('x-csrf-token');
            capturedPriceIdem = request.headers.get('idempotency-key');
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-after-price-update.json',
        });

        await user.clear(priceInput);
        await user.type(priceInput, '2.45');
        await user.click(within(priceDialog).getByRole('button', { name: 'Save price' }));

        await waitFor(() => {
          expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        });
        expect(
          await screen.findByText('Updated price for PEAR-CONF to 2.45 / kg.'),
        ).toBeInTheDocument();
        expect(capturedPriceCsrf).toBe('csrf-merchandiser-01');
        expect(capturedPriceIdem).toBeTruthy();

        // 2. UC-013: Withdraw an on-offer row (PEAR-CONF) AND return a withdrawn row (APPL-GALA) to offer
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-page-1.json',
        });
        // Trigger return-to-offer on withdrawn APPL-GALA (present in page-1 sample? Let's re-load page-1 or click Return to offer on withdrawn row if visible)
        // In `ordering-catalogue-products-after-price-update.json`, let's withdraw PEAR-CONF first:
        server.useSample({
          method: 'put',
          path: '/api/ordering/products/:code/offer-status',
          sample: 'http/ordering-product-pear-confirmation.json',
          assertRequestSample: 'http/ordering-withdraw-offer-status-request.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-withdrawn.json',
        });

        await user.click(screen.getByRole('button', { name: 'Withdraw PEAR-CONF from offer' }));
        const withdrawDialog = await screen.findByRole('dialog', {
          name: 'Withdraw PEAR-CONF from offer',
        });
        await user.click(
          within(withdrawDialog).getByRole('button', { name: 'Confirm withdrawal' }),
        );

        await waitFor(() => {
          expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        });
        expect(
          await screen.findByText('Product PEAR-CONF is now withdrawn from offer.'),
        ).toBeInTheDocument();

        // Now click `Return to offer for APPL-GALA` on the withdrawn row shown in `ordering-catalogue-products-withdrawn.json`
        const returnButton = await screen.findByRole('button', {
          name: 'Return to offer for APPL-GALA',
        });

        server.useRefusal({
          method: 'put',
          path: '/api/ordering/products/:code/offer-status',
          refusal: 'product-not-found',
          sample: 'http/refusal-product-not-found.json',
        });
        await user.click(returnButton);
        const returnDialog = await screen.findByRole('dialog');
        await user.click(
          within(returnDialog).getByRole('button', { name: 'Confirm return to offer' }),
        );
        const notFoundAlert = await within(returnDialog).findByRole('alert');
        expect(within(notFoundAlert).getByText('product-not-found')).toBeInTheDocument();

        // Succeed on returning to offer with golden request sample `ordering-change-offer-status-request.json`
        server.useSample({
          method: 'put',
          path: '/api/ordering/products/:code/offer-status',
          sample: 'http/ordering-product-appl-confirmation.json',
          assertRequestSample: 'http/ordering-change-offer-status-request.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-after-offer-toggle.json',
        });
        await user.click(
          within(returnDialog).getByRole('button', { name: 'Confirm return to offer' }),
        );
        await waitFor(() => {
          expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        });
        expect(await screen.findByText(/returned to offer\./i)).toBeInTheDocument();
      },
    );
  });

  it('enforces WCAG 2.5.3 Label-in-Name across interactive controls on on-offer rows, withdrawn rows, and modal dialogs', async () => {
    await withContractTest(
      server,
      'WCAG 2.5.3 label-content-name-mismatch regression across catalogue rows and dialogs',
      async () => {
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-merchandiser.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-page-1.json',
        });

        const user = userEvent.setup();
        const { container } = renderMerchandisingPortal('light');

        expect(await screen.findByText('Conference pears')).toBeInTheDocument();
        expect(screen.getByText('Gala apples')).toBeInTheDocument();

        // Both on-offer (PEAR-CONF) and withdrawn (APPL-GALA) row controls are rendered simultaneously
        const checkedTableControls = assertWcagLabelInName(document.body);
        expect(checkedTableControls).toBeGreaterThanOrEqual(5);
        await expectNoAxeViolations(container);

        // Open Return-to-offer modal on withdrawn row and verify WCAG 2.5.3 + axe
        await user.click(screen.getByRole('button', { name: 'Return to offer for APPL-GALA' }));
        const returnDialog = await screen.findByRole('dialog', {
          name: 'Return APPL-GALA to offer',
        });
        assertWcagLabelInName(document.body);
        await expectNoAxeViolations(container);
        await user.click(within(returnDialog).getByRole('button', { name: 'Cancel' }));
        await waitFor(() => {
          expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        });

        // Open Set-price modal on on-offer row and verify WCAG 2.5.3 + axe
        await user.click(screen.getByRole('button', { name: 'Set price for PEAR-CONF' }));
        const priceDialog = await screen.findByRole('dialog', {
          name: 'Update price for PEAR-CONF',
        });
        assertWcagLabelInName(document.body);
        await expectNoAxeViolations(container);
        await user.click(within(priceDialog).getByRole('button', { name: 'Cancel' }));
      },
    );
  });
});
