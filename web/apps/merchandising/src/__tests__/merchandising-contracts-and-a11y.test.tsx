import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import {
  createContractTestServer,
  expectNoAxeViolations,
  fireEvent,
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
import { createMerchandisingApiClient, type MerchandisingApiClient } from '../lib/api.js';

const THIS_DIR = dirname(fileURLToPath(import.meta.url));
const CONTRACTS_ROOT = resolve(THIS_DIR, '../../../../../contracts');

const catalog = loadContractSampleCatalog({ contractsRoot: CONTRACTS_ROOT });
const server = createContractTestServer({ catalog });

function renderMerchandisingPortal(
  colorMode: 'light' | 'dark' = 'light',
  apiClient?: MerchandisingApiClient,
) {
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
      <MerchandisingWorkspace {...(apiClient ? { apiClient } : {})} />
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

  it('renders unauthenticated sign-in view on GET /auth/session 401 with zero error alerts and zero axe violations in ledger light and dark', async () => {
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
          // M1.7: Initial anonymous 401 session probe MUST NOT render an error alert
          expect(screen.queryByRole('alert')).not.toBeInTheDocument();
          expect(
            screen.getByRole('link', { name: /Sign in with Single Sign-On/i }),
          ).toHaveAttribute('href', '/auth/login?return_to=%2Fcatalogue');
          expect(screen.getByLabelText('Operator access token')).toBeInTheDocument();

          await expectNoAxeViolations(container);
        },
      );
    }
  });

  it('handles POST /auth/session refusals, propagates session CSRF token into post-login mutations, and clears CSRF state on DELETE /auth/session', async () => {
    await withContractTest(
      server,
      'POST /auth/session 403/401 refusals, 200 CSRF lifecycle propagation to mutation, and DELETE /auth/session cleanup',
      async () => {
        let postAuthCalls = 0;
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
          onRequest: () => {
            postAuthCalls += 1;
          },
        });

        const api = createMerchandisingApiClient();
        const user = userEvent.setup();
        const { container } = renderMerchandisingPortal('light', api);
        await screen.findByRole('heading', { name: 'Sign in to Merchandising' });
        expect(api.getCsrfToken()).toBeNull();

        // Blank operator token triggers client-side validation with zero HTTP calls and zero fake HTTP badge
        await user.click(screen.getByRole('button', { name: /Sign in with operator token/i }));
        const blankTokenAlert = await screen.findByRole('alert');
        expect(within(blankTokenAlert).getByText('credential-required')).toBeInTheDocument();
        expect(blankTokenAlert.textContent).not.toMatch(/HTTP\s+\d+/);
        expect(postAuthCalls).toBe(0);

        await user.type(screen.getByLabelText('Operator access token'), 'customer-jwt-token');
        await user.click(screen.getByRole('button', { name: /Sign in with operator token/i }));

        const roleAlert = await screen.findByRole('alert');
        expect(within(roleAlert).getByText('not-authorised')).toBeInTheDocument();
        expect(
          within(roleAlert).getByText(
            'This credential does not hold the merchandiser role required for catalogue administration.',
          ),
        ).toBeInTheDocument();
        expect(api.getCsrfToken()).toBeNull();
        await expectNoAxeViolations(container);

        // Next attempt returns 401 not-authenticated with REFUSAL_DESCRIPTIONS detail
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
        expect(
          within(authAlert).getByText(
            'Your session is not authenticated or the supplied credential could not be verified.',
          ),
        ).toBeInTheDocument();
        expect(api.getCsrfToken()).toBeNull();

        // Valid merchandiser token succeeds, stores csrf_token in memory, and sends it on the next mutation (M1.2)
        server.useSample({
          method: 'post',
          path: '/auth/session',
          sample: 'http/bff-session-merchandiser.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-page-1.json',
        });

        await user.clear(screen.getByLabelText('Operator access token'));
        await user.type(screen.getByLabelText('Operator access token'), 'valid-merchandiser-jwt');
        await user.click(screen.getByRole('button', { name: /Sign in with operator token/i }));

        expect(
          await screen.findByRole('heading', { name: 'Product Catalogue' }),
        ).toBeInTheDocument();
        expect(screen.getByText('merchandiser · M-1')).toBeInTheDocument();
        expect(await screen.findByText('Conference pears')).toBeInTheDocument();
        expect(api.getCsrfToken()).toBe('csrf-merchandiser-01');

        let mutationCsrfAfterTokenLogin: string | null = null;
        server.useSample({
          method: 'put',
          path: '/api/ordering/products/:code/price',
          sample: 'http/ordering-product-pear-confirmation.json',
          assertRequestSample: 'http/ordering-set-product-price-request.json',
          onRequest: ({ request }) => {
            mutationCsrfAfterTokenLogin = request.headers.get('x-csrf-token');
          },
        });
        await user.click(screen.getByRole('button', { name: 'Set price for PEAR-CONF' }));
        const priceDialog = await screen.findByRole('dialog', {
          name: 'Update price for PEAR-CONF',
        });
        const priceInput = within(priceDialog).getByLabelText('New price');
        await user.clear(priceInput);
        await user.type(priceInput, '2.45');
        await user.click(within(priceDialog).getByRole('button', { name: 'Save price' }));
        await waitFor(() => {
          expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        });
        expect(mutationCsrfAfterTokenLogin).toBe('csrf-merchandiser-01');

        // DELETE /auth/session sends X-CSRF-Token and clears in-memory CSRF state (M1.2)
        let logoutCsrfHeader: string | null = null;
        server.useNoContent({
          method: 'delete',
          path: '/auth/session',
          onRequest: ({ request }) => {
            logoutCsrfHeader = request.headers.get('x-csrf-token');
          },
        });
        await user.click(screen.getByRole('button', { name: 'Sign out' }));
        expect(
          await screen.findByRole('heading', { name: 'Sign in to Merchandising' }),
        ).toBeInTheDocument();
        expect(logoutCsrfHeader).toBe('csrf-merchandiser-01');
        expect(api.getCsrfToken()).toBeNull();
      },
    );
  });

  it('renders authenticated catalogue workspace in ledger light and dark, toggles theme, and handles DELETE /auth/session (403 csrf-rejected resync, 204, and 401 already-closed)', async () => {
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
      'DELETE /auth/session resynchronizes session on 403 csrf-rejected then completes 204 logout',
      async () => {
        let sessionProbeCount = 0;
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-merchandiser.json',
          onRequest: () => {
            sessionProbeCount += 1;
          },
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
        expect(sessionProbeCount).toBe(1);

        // Toggle theme mode via header action
        await user.click(screen.getByRole('button', { name: 'Switch to dark theme' }));
        expect(
          screen.getByRole('button', { name: 'Switch to light theme' }),
        ).toBeInTheDocument();

        // First sign-out gets 403 csrf-rejected -> re-queries GET /auth/session once and surfaces synchronized banner
        await user.click(screen.getByRole('button', { name: 'Sign out' }));
        const csrfAlert = await screen.findByRole('alert');
        expect(
          within(csrfAlert).getByText('Session security token synchronized'),
        ).toBeInTheDocument();
        expect(within(csrfAlert).getByText('csrf-rejected')).toBeInTheDocument();
        expect(within(csrfAlert).getByText(/refreshed from the active session/i)).toBeInTheDocument();
        expect(sessionProbeCount).toBe(2);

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

    // M3.1: DELETE /auth/session returning 401 not-authenticated treats session as already closed cleanly
    await withContractTest(
      server,
      'DELETE /auth/session 401 transitions cleanly to sign-in with zero blocking error and cleared CSRF',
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
          refusal: 'not-authenticated',
          sample: 'http/refusal-not-authenticated.json',
        });

        const api = createMerchandisingApiClient();
        const user = userEvent.setup();
        renderMerchandisingPortal('light', api);
        await screen.findByText('Conference pears');
        expect(api.getCsrfToken()).toBe('csrf-merchandiser-01');

        await user.click(screen.getByRole('button', { name: 'Sign out' }));
        expect(
          await screen.findByRole('heading', { name: 'Sign in to Merchandising' }),
        ).toBeInTheDocument();
        expect(screen.queryByRole('alert')).not.toBeInTheDocument();
        expect(api.getCsrfToken()).toBeNull();
      },
    );
  });

  it('exercises UC-015 Next/Previous/First page navigation, cursor reset from Page 2 across all filters/search/limit, and cursor-invalid recovery', async () => {
    await withContractTest(
      server,
      'UC-015 forward/backward cursor pagination and exhaustive BR-GEN-004 cursor reset from Page 2',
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

        const advanceToPage2 = async () => {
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
          expect(screen.getByText(/Page 2/)).toBeInTheDocument();
          expect(observedUrls[observedUrls.length - 1]).toContain('cursor=');
        };

        // 1. M1.5: Page 1 -> Next page (Page 2) -> Previous page restores Page 1 with zero cursor
        await advanceToPage2();
        expect(screen.getByText('8.90 / unit')).toBeInTheDocument();

        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-page-1.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(screen.getByRole('button', { name: 'Previous page' }));
        expect(await screen.findByText('Conference pears')).toBeInTheDocument();
        expect(screen.getByText(/Page 1/)).toBeInTheDocument();
        expect(observedUrls[observedUrls.length - 1]).not.toContain('cursor=');

        // 2. M1.5: Page 1 -> Next page (Page 2) -> First page restores Page 1 with zero cursor
        await advanceToPage2();
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-page-1.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(screen.getByRole('button', { name: 'First page' }));
        expect(await screen.findByText('Conference pears')).toBeInTheDocument();
        expect(screen.getByText(/Page 1/)).toBeInTheDocument();
        expect(observedUrls[observedUrls.length - 1]).not.toContain('cursor=');

        // 3. M1.4: Changing Offer status FROM Page 2 sends offer_status=withdrawn and strips cursor
        await advanceToPage2();
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-page-1.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(screen.getByLabelText('Offer status'));
        await user.click(await screen.findByRole('option', { name: 'Withdrawn' }));
        await waitFor(() => {
          expect(observedUrls[observedUrls.length - 1]).toContain('offer_status=withdrawn');
        });
        expect(observedUrls[observedUrls.length - 1]).not.toContain('cursor=');
        expect(screen.getByText(/Page 1/)).toBeInTheDocument();

        // 4. M1.4: Changing Selling method FROM Page 2 sends selling_method=unit and strips cursor
        await advanceToPage2();
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-page-1.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(screen.getByLabelText('Selling method'));
        await user.click(await screen.findByRole('option', { name: 'Unit' }));
        await waitFor(() => {
          expect(observedUrls[observedUrls.length - 1]).toContain('selling_method=unit');
        });
        expect(observedUrls[observedUrls.length - 1]).not.toContain('cursor=');

        // 5. M1.4: Changing Sort by FROM Page 2 sends sort=price_desc and strips cursor
        await advanceToPage2();
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-page-1.json',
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

        // 6. M1.4: Changing Rows per page (limit) FROM Page 2 sends limit=10 and strips cursor
        await advanceToPage2();
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-page-1.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(screen.getByLabelText('Rows per page'));
        await user.click(await screen.findByRole('option', { name: '10' }));
        await waitFor(() => {
          expect(observedUrls[observedUrls.length - 1]).toContain('limit=10');
        });
        expect(observedUrls[observedUrls.length - 1]).not.toContain('cursor=');

        // 7. M1.4: Submitting search query FROM Page 2 sends q=... and strips cursor, rendering EmptyState
        await advanceToPage2();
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
        expect(searchReqUrl).toContain('offer_status=withdrawn');
        expect(searchReqUrl).toContain('selling_method=unit');
        expect(searchReqUrl).toContain('sort=price_desc');
        expect(searchReqUrl).toContain('limit=10');
        expect(searchReqUrl).not.toContain('cursor=');

        // 8. L5 + W7c: Clear filters from EmptyState restores Page 1, and Clear filters FROM Page 2 with active filter strips cursor
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-page-1.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        const clearButtonsOnEmpty = screen.getAllByRole('button', { name: 'Clear filters' });
        await user.click(clearButtonsOnEmpty[clearButtonsOnEmpty.length - 1]!);
        expect(await screen.findByText('Conference pears')).toBeInTheDocument();
        expect(screen.getByText(/Page 1/)).toBeInTheDocument();

        // Activate Offer status = Withdrawn, advance to Page 2 (cursor active), then click Clear filters (W7c)
        await user.click(screen.getByLabelText('Offer status'));
        await user.click(await screen.findByRole('option', { name: 'Withdrawn' }));
        await waitFor(() => {
          expect(observedUrls[observedUrls.length - 1]).toContain('offer_status=withdrawn');
        });
        await advanceToPage2();
        expect(observedUrls[observedUrls.length - 1]).toContain('cursor=');
        expect(observedUrls[observedUrls.length - 1]).toContain('offer_status=withdrawn');

        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-page-1.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(screen.getByRole('button', { name: 'Clear filters' }));
        await waitFor(() => {
          expect(observedUrls[observedUrls.length - 1]).not.toContain('offer_status=');
        });
        expect(await screen.findByText('Conference pears')).toBeInTheDocument();
        expect(screen.getByText(/Page 1/)).toBeInTheDocument();
        const clearedFromPage2Url = observedUrls[observedUrls.length - 1]!;
        expect(clearedFromPage2Url).not.toContain('cursor=');
        expect(clearedFromPage2Url).not.toContain('offer_status=');
        expect(clearedFromPage2Url).not.toContain('selling_method=');
        expect(clearedFromPage2Url).not.toContain('q=');
        expect(clearedFromPage2Url).toContain('sort=name_asc');
      },
    );

    // M3.4: cursor-invalid on Page 2 offers direct "Return to first page" recovery clearing cursor
    await withContractTest(
      server,
      'UC-015 cursor-invalid refusal on Page 2 recovers to Page 1 without cursor',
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
        const { container } = renderMerchandisingPortal('dark');
        await screen.findByText('Conference pears');

        server.useRefusal({
          method: 'get',
          path: '/api/ordering/products',
          refusal: 'cursor-invalid',
          sample: 'http/refusal-cursor-invalid.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(screen.getByRole('button', { name: 'Next page' }));

        const alert = await screen.findByRole('alert');
        expect(within(alert).getByText('cursor-invalid')).toBeInTheDocument();
        expect(
          within(alert).getByText(
            'Pagination cursor no longer matches the active search, filter, or sort criteria.',
          ),
        ).toBeInTheDocument();
        await expectNoAxeViolations(container);

        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-page-1.json',
          onRequest: ({ request }) => {
            observedUrls.push(request.url);
          },
        });
        await user.click(within(alert).getByRole('button', { name: 'Return to first page' }));
        expect(await screen.findByText('Conference pears')).toBeInTheDocument();
        expect(screen.getByText(/Page 1/)).toBeInTheDocument();
        expect(observedUrls[observedUrls.length - 1]).not.toContain('cursor=');
      },
    );
  });

  it('exercises UC-011 addProduct (H1 invalid decimal drafts, 422/409 refusal descriptions without optimistic status, and 503 Idempotency-Key preservation + post-settlement rotation)', async () => {
    await withContractTest(
      server,
      'UC-011 addProduct H1 client validation, 422/503/201/409 lifecycle',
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

        let postAttemptCount = 0;
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/products',
          refusal: 'product-price-below-one-cent',
          sample: 'http/refusal-product-price-below-one-cent.json',
          onRequest: () => {
            postAttemptCount += 1;
          },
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

        const initialPriceInput = within(dialog).getByLabelText('Initial price');

        // H1: Invalid drafts ("2" -> "2,45", "1e3", "abc") block Enter & Save with 0 HTTP calls and zero fake HTTP badges
        for (const badDraft of ['2,45', '1e3', 'abc']) {
          await user.clear(initialPriceInput);
          await user.type(initialPriceInput, '2');
          await user.clear(initialPriceInput);
          await user.type(initialPriceInput, badDraft);
          await user.keyboard('{Enter}');
          await user.click(within(dialog).getByRole('button', { name: 'Create product' }));

          expect(postAttemptCount).toBe(0);
          expect(initialPriceInput).toHaveValue(badDraft);
          expect(initialPriceInput).toHaveAttribute('aria-invalid', 'true');
          const validationAlert = await within(dialog).findByRole('alert');
          expect(validationAlert).toHaveTextContent(/valid decimal price/i);
          expect(dialog.textContent).not.toMatch(/HTTP\s+\d+/);
          expect(screen.queryAllByRole('status', { hidden: true })).toHaveLength(0);
        }

        // Submitting "0.00" sends wire request -> 422 product-price-below-one-cent with descriptive detail and zero optimistic status
        await user.clear(initialPriceInput);
        await user.type(initialPriceInput, '0.00');
        await user.click(within(dialog).getByRole('button', { name: 'Create product' }));
        expect(postAttemptCount).toBe(1);
        const zeroPriceAlert = await within(dialog).findByRole('alert');
        expect(within(zeroPriceAlert).getByText('product-price-below-one-cent')).toBeInTheDocument();
        expect(
          within(zeroPriceAlert).getByText('Product price must be at least one cent (0.01).'),
        ).toBeInTheDocument();
        expect(screen.queryAllByRole('status', { hidden: true })).toHaveLength(0);

        // 1. Valid 4.50 first hits transient 503 ordering-unavailable
        await user.clear(initialPriceInput);
        await user.type(initialPriceInput, '4.50');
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

        // Dismiss the previous confirmation notice so we can assert zero optimistic notice on 409 refusal (M1.6)
        await user.click(screen.getByRole('button', { name: 'Dismiss notice' }));
        expect(screen.queryByRole('status')).not.toBeInTheDocument();

        // 3. Re-opening dialog and submitting duplicate code uses a rotated Idempotency-Key and surfaces 409 description
        let duplicateAttemptIdem: string | null = null;
        server.useRefusal({
          method: 'post',
          path: '/api/ordering/products',
          refusal: 'product-code-taken',
          sample: 'http/refusal-product-code-taken.json',
          onRequest: ({ request }) => {
            duplicateAttemptIdem = request.headers.get('idempotency-key');
          },
        });
        await user.click(screen.getByRole('button', { name: /Add product/i }));
        const dupDialog = await screen.findByRole('dialog', { name: 'Add catalogue product' });
        await user.type(within(dupDialog).getByLabelText('Product code'), 'PEAR-CONF');
        await user.type(within(dupDialog).getByLabelText('Product name'), 'Conference pears');
        await user.type(within(dupDialog).getByLabelText('Initial price'), '2.01');
        await user.click(within(dupDialog).getByRole('button', { name: 'Create product' }));

        const dupAlert = await within(dupDialog).findByRole('alert');
        expect(within(dupAlert).getByText('product-code-taken')).toBeInTheDocument();
        expect(
          within(dupAlert).getByText(
            'This product code is already registered in the catalogue.',
          ),
        ).toBeInTheDocument();
        expect(duplicateAttemptIdem).toBeTruthy();
        expect(duplicateAttemptIdem).not.toBe(capturedAddHeaders[0]!.idem);
        expect(screen.queryAllByRole('status', { hidden: true })).toHaveLength(0);

        await user.click(within(dupDialog).getByRole('button', { name: 'Cancel' }));
        await waitFor(() => {
          expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        });
        expect(screen.queryAllByRole('status', { hidden: true })).toHaveLength(0);
        expect(document.activeElement).toBe(screen.getByRole('button', { name: /Add product/i }));
      },
    );
  });

  it('exercises UC-012 & UC-013 (H1 invalid drafts, 503 Idempotency-Key preservation & rotation, offer-status headers/encoded path, and M2 WCAG 2.4.3 focus restoration)', async () => {
    await withContractTest(
      server,
      'UC-012 & UC-013 H1 validation, 503 retries, headers/paths, and M2 focus restoration',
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

        const api = createMerchandisingApiClient();
        const user = userEvent.setup();
        const { container } = renderMerchandisingPortal('light', api);
        await screen.findByText('Conference pears');

        // M2: Opening Update price and pressing Escape restores focus to the trigger button
        const setPriceTrigger = screen.getByRole('button', { name: 'Set price for PEAR-CONF' });
        await user.click(setPriceTrigger);
        await screen.findByRole('dialog', { name: 'Update price for PEAR-CONF' });
        await user.keyboard('{Escape}');
        await waitFor(() => {
          expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        });
        expect(document.activeElement).toBe(
          screen.getByRole('button', { name: 'Set price for PEAR-CONF' }),
        );

        // H1 + M2: Re-open Update price, test "2,45", "1e3", "abc" -> 0 PUT requests, Cancel restores focus & preserves 2.01 / kg
        let putPriceCalls = 0;
        server.useRefusal({
          method: 'put',
          path: '/api/ordering/products/:code/price',
          refusal: 'product-price-below-one-cent',
          sample: 'http/refusal-product-price-below-one-cent.json',
          onRequest: () => {
            putPriceCalls += 1;
          },
        });

        await user.click(screen.getByRole('button', { name: 'Set price for PEAR-CONF' }));
        const invalidDialog = await screen.findByRole('dialog', {
          name: 'Update price for PEAR-CONF',
        });
        const invalidInput = within(invalidDialog).getByLabelText('New price');
        expect(invalidInput).toHaveValue('2.01');

        for (const badPrice of ['2,45', '1e3', 'abc']) {
          await user.clear(invalidInput);
          await user.type(invalidInput, '2');
          await user.clear(invalidInput);
          await user.type(invalidInput, badPrice);
          await user.keyboard('{Enter}');
          await user.click(within(invalidDialog).getByRole('button', { name: 'Save price' }));

          expect(putPriceCalls).toBe(0);
          expect(invalidInput).toHaveValue(badPrice);
          expect(invalidInput).toHaveAttribute('aria-invalid', 'true');
          const fieldAlert = await within(invalidDialog).findByRole('alert');
          expect(fieldAlert).toHaveTextContent(/valid decimal price/i);
          expect(invalidDialog.textContent).not.toMatch(/HTTP\s+\d+/);
          expect(screen.queryAllByRole('status', { hidden: true })).toHaveLength(0);
        }

        await user.click(within(invalidDialog).getByRole('button', { name: 'Cancel' }));
        await waitFor(() => {
          expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        });
        expect(document.activeElement).toBe(
          screen.getByRole('button', { name: 'Set price for PEAR-CONF' }),
        );
        expect(screen.getAllByText('2.01 / kg')).toHaveLength(2);
        expect(screen.queryAllByRole('status', { hidden: true })).toHaveLength(0);

        // 1. UC-012: Update price for PEAR-CONF -> "0.00" -> 422 product-price-below-one-cent (with REFUSAL_DESCRIPTIONS & zero optimistic status)
        await user.click(screen.getByRole('button', { name: 'Set price for PEAR-CONF' }));
        const price422Dialog = await screen.findByRole('dialog', {
          name: 'Update price for PEAR-CONF',
        });
        const price422Input = within(price422Dialog).getByLabelText('New price');

        await user.clear(price422Input);
        await user.type(price422Input, '0.00');
        await user.click(within(price422Dialog).getByRole('button', { name: 'Save price' }));
        expect(putPriceCalls).toBe(1);

        const priceAlert = await within(price422Dialog).findByRole('alert');
        expect(within(priceAlert).getByText('product-price-below-one-cent')).toBeInTheDocument();
        expect(
          within(priceAlert).getByText('Product price must be at least one cent (0.01).'),
        ).toBeInTheDocument();
        // L1 (W13): queryAllByRole with { hidden: true } inspects background workspace behind aria-modal Dialog
        expect(screen.queryAllByRole('status', { hidden: true })).toHaveLength(0);
        await expectNoAxeViolations(container);

        await user.click(within(price422Dialog).getByRole('button', { name: 'Cancel' }));
        await waitFor(() => {
          expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        });
        expect(screen.queryAllByRole('status', { hidden: true })).toHaveLength(0);
        expect(document.activeElement).toBe(
          screen.getByRole('button', { name: 'Set price for PEAR-CONF' }),
        );

        // Re-open dialog for M1.3: Valid 2.45 hits transient 503 ordering-unavailable first, then Retry preserves exact Idempotency-Key -> 200
        await user.click(screen.getByRole('button', { name: 'Set price for PEAR-CONF' }));
        const priceDialog = await screen.findByRole('dialog', {
          name: 'Update price for PEAR-CONF',
        });
        const priceInput = within(priceDialog).getByLabelText('New price');
        const capturedPriceRequests: Array<{
          pathname: string;
          csrf: string | null;
          idem: string | null;
        }> = [];
        server.useRefusal({
          method: 'put',
          path: '/api/ordering/products/:code/price',
          refusal: 'ordering-unavailable',
          sample: 'http/refusal-ordering-unavailable.json',
          onRequest: ({ request }) => {
            capturedPriceRequests.push({
              pathname: new URL(request.url).pathname,
              csrf: request.headers.get('x-csrf-token'),
              idem: request.headers.get('idempotency-key'),
            });
          },
        });

        await user.clear(priceInput);
        await user.type(priceInput, '2.45');
        await user.click(within(priceDialog).getByRole('button', { name: 'Save price' }));
        const price503Alert = await within(priceDialog).findByRole('alert');
        expect(within(price503Alert).getByText('ordering-unavailable')).toBeInTheDocument();

        server.useSample({
          method: 'put',
          path: '/api/ordering/products/:code/price',
          sample: 'http/ordering-product-pear-confirmation.json',
          assertRequestSample: 'http/ordering-set-product-price-request.json',
          onRequest: ({ request }) => {
            capturedPriceRequests.push({
              pathname: new URL(request.url).pathname,
              csrf: request.headers.get('x-csrf-token'),
              idem: request.headers.get('idempotency-key'),
            });
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-after-price-update.json',
        });

        await user.click(within(price503Alert).getByRole('button', { name: 'Retry' }));

        await waitFor(() => {
          expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        });
        // M2: Focus restores to Set price for PEAR-CONF after successful save
        expect(document.activeElement).toBe(
          screen.getByRole('button', { name: 'Set price for PEAR-CONF' }),
        );
        expect(
          await screen.findByText('Updated price for PEAR-CONF to 2.45 / kg.'),
        ).toBeInTheDocument();
        expect(capturedPriceRequests).toHaveLength(2);
        expect(capturedPriceRequests[0]!.pathname).toBe('/api/ordering/products/PEAR-CONF/price');
        expect(capturedPriceRequests[0]!.csrf).toBe('csrf-merchandiser-01');
        expect(capturedPriceRequests[0]!.idem).toBeTruthy();
        expect(capturedPriceRequests[1]!.idem).toBe(capturedPriceRequests[0]!.idem);

        // M1.3: Re-opening price dialog after settlement mints a fresh Idempotency-Key
        await user.click(screen.getByRole('button', { name: 'Set price for PEAR-CONF' }));
        const secondPriceDialog = await screen.findByRole('dialog', {
          name: 'Update price for PEAR-CONF',
        });
        await user.click(within(secondPriceDialog).getByRole('button', { name: 'Save price' }));
        await waitFor(() => {
          expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        });
        expect(capturedPriceRequests).toHaveLength(3);
        expect(capturedPriceRequests[2]!.idem).not.toBe(capturedPriceRequests[0]!.idem);

        // 2. UC-013 + M2 + M1.1 + M1.3: Withdraw dialog Escape/Cancel focus restoration, 503 Idempotency-Key preservation, and exact headers/path
        await user.click(screen.getByRole('button', { name: 'Withdraw PEAR-CONF from offer' }));
        await screen.findByRole('dialog', { name: 'Withdraw PEAR-CONF from offer' });
        await user.keyboard('{Escape}');
        await waitFor(() => {
          expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        });
        expect(document.activeElement).toBe(
          screen.getByRole('button', { name: 'Withdraw PEAR-CONF from offer' }),
        );

        await user.click(screen.getByRole('button', { name: 'Withdraw PEAR-CONF from offer' }));
        const cancelWithdrawDialog = await screen.findByRole('dialog', {
          name: 'Withdraw PEAR-CONF from offer',
        });
        await user.click(within(cancelWithdrawDialog).getByRole('button', { name: 'Cancel' }));
        await waitFor(() => {
          expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        });
        expect(document.activeElement).toBe(
          screen.getByRole('button', { name: 'Withdraw PEAR-CONF from offer' }),
        );

        const capturedOfferRequests: Array<{
          pathname: string;
          csrf: string | null;
          idem: string | null;
        }> = [];
        server.useRefusal({
          method: 'put',
          path: '/api/ordering/products/:code/offer-status',
          refusal: 'ordering-unavailable',
          sample: 'http/refusal-ordering-unavailable.json',
          onRequest: ({ request }) => {
            capturedOfferRequests.push({
              pathname: new URL(request.url).pathname,
              csrf: request.headers.get('x-csrf-token'),
              idem: request.headers.get('idempotency-key'),
            });
          },
        });

        await user.click(screen.getByRole('button', { name: 'Withdraw PEAR-CONF from offer' }));
        const withdrawDialog = await screen.findByRole('dialog', {
          name: 'Withdraw PEAR-CONF from offer',
        });
        await user.click(
          within(withdrawDialog).getByRole('button', { name: 'Confirm withdrawal' }),
        );
        const offer503Alert = await within(withdrawDialog).findByRole('alert');
        expect(within(offer503Alert).getByText('ordering-unavailable')).toBeInTheDocument();

        server.useSample({
          method: 'put',
          path: '/api/ordering/products/:code/offer-status',
          sample: 'http/ordering-product-pear-confirmation.json',
          assertRequestSample: 'http/ordering-withdraw-offer-status-request.json',
          onRequest: ({ request }) => {
            capturedOfferRequests.push({
              pathname: new URL(request.url).pathname,
              csrf: request.headers.get('x-csrf-token'),
              idem: request.headers.get('idempotency-key'),
            });
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-withdrawn.json',
        });

        await user.click(within(offer503Alert).getByRole('button', { name: 'Retry' }));

        await waitFor(() => {
          expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        });
        expect(
          await screen.findByText('Product PEAR-CONF is now withdrawn from offer.'),
        ).toBeInTheDocument();
        expect(capturedOfferRequests).toHaveLength(2);
        expect(capturedOfferRequests[0]!.pathname).toBe(
          '/api/ordering/products/PEAR-CONF/offer-status',
        );
        expect(capturedOfferRequests[0]!.csrf).toBe('csrf-merchandiser-01');
        expect(capturedOfferRequests[0]!.idem).toBeTruthy();
        expect(capturedOfferRequests[1]!.idem).toBe(capturedOfferRequests[0]!.idem);

        await user.click(screen.getByRole('button', { name: 'Dismiss notice' }));
        expect(screen.queryByRole('status')).not.toBeInTheDocument();

        // Return to offer for APPL-GALA: 404 product-not-found description + zero optimistic notice, then 200
        const returnButton = await screen.findByRole('button', {
          name: 'Return to offer for APPL-GALA',
        });
        server.useRefusal({
          method: 'put',
          path: '/api/ordering/products/:code/offer-status',
          refusal: 'product-not-found',
          sample: 'http/refusal-product-not-found.json',
          onRequest: ({ request }) => {
            capturedOfferRequests.push({
              pathname: new URL(request.url).pathname,
              csrf: request.headers.get('x-csrf-token'),
              idem: request.headers.get('idempotency-key'),
            });
          },
        });
        await user.click(returnButton);
        const returnDialog = await screen.findByRole('dialog');
        await user.click(
          within(returnDialog).getByRole('button', { name: 'Confirm return to offer' }),
        );
        const notFoundAlert = await within(returnDialog).findByRole('alert');
        expect(within(notFoundAlert).getByText('product-not-found')).toBeInTheDocument();
        expect(
          within(notFoundAlert).getByText(
            'The requested product code is not registered in the catalogue.',
          ),
        ).toBeInTheDocument();
        expect(screen.queryAllByRole('status', { hidden: true })).toHaveLength(0);

        // Cancel after 404 to verify zero confirmation notice once closed + focus restoration, then re-open to verify 404->200 key rotation
        await user.click(within(returnDialog).getByRole('button', { name: 'Cancel' }));
        await waitFor(() => {
          expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        });
        expect(screen.queryAllByRole('status', { hidden: true })).toHaveLength(0);
        expect(document.activeElement).toBe(
          screen.getByRole('button', { name: 'Return to offer for APPL-GALA' }),
        );

        await user.click(screen.getByRole('button', { name: 'Return to offer for APPL-GALA' }));
        const reopenedReturnDialog = await screen.findByRole('dialog');
        await user.click(
          within(reopenedReturnDialog).getByRole('button', { name: 'Confirm return to offer' }),
        );
        await within(reopenedReturnDialog).findByRole('alert');
        expect(screen.queryAllByRole('status', { hidden: true })).toHaveLength(0);

        server.useSample({
          method: 'put',
          path: '/api/ordering/products/:code/offer-status',
          sample: 'http/ordering-product-appl-confirmation.json',
          assertRequestSample: 'http/ordering-change-offer-status-request.json',
          onRequest: ({ request }) => {
            capturedOfferRequests.push({
              pathname: new URL(request.url).pathname,
              csrf: request.headers.get('x-csrf-token'),
              idem: request.headers.get('idempotency-key'),
            });
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-after-offer-toggle.json',
        });
        await user.click(
          within(reopenedReturnDialog).getByRole('button', { name: 'Confirm return to offer' }),
        );
        await waitFor(() => {
          expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        });
        expect(await screen.findByText(/returned to offer\./i)).toBeInTheDocument();
        expect(capturedOfferRequests[2]!.pathname).toBe(
          '/api/ordering/products/APPL-GALA/offer-status',
        );
        expect(capturedOfferRequests[4]!.idem).not.toBe(capturedOfferRequests[3]!.idem);

        // M1.1: Reserved slash/dot product codes are percent-encoded via encodeURIComponent in both price and offer-status paths
        let encodedOfferPathname = '';
        server.useSample({
          method: 'put',
          path: '/api/ordering/products/:code/offer-status',
          sample: 'http/ordering-product-pear-confirmation.json',
          onRequest: ({ request }) => {
            encodedOfferPathname = new URL(request.url).pathname;
          },
        });
        await api.changeOfferStatus('SKU/A..B', { offer_status: 'withdrawn' }, 'idem-reserved-1');
        expect(encodedOfferPathname).toBe('/api/ordering/products/SKU%2FA..B/offer-status');
      },
    );
  });

  it('recovers from mid-session 403 csrf-rejected mutations and transitions cleanly to sign-in on mid-session 401 expiration', async () => {
    await withContractTest(
      server,
      'M3 mutation 403 csrf-rejected resyncs session once and 401 transitions to Session expired sign-in',
      async () => {
        let sessionCheckCalls = 0;
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-merchandiser.json',
          onRequest: () => {
            sessionCheckCalls += 1;
          },
        });
        server.useSample({
          method: 'get',
          path: '/api/ordering/products',
          sample: 'http/ordering-catalogue-products-page-1.json',
        });

        const api = createMerchandisingApiClient();
        const user = userEvent.setup();
        renderMerchandisingPortal('light', api);
        await screen.findByText('Conference pears');
        expect(sessionCheckCalls).toBe(1);

        // 1. M3.3: Mutation receives 403 csrf-rejected -> re-queries GET /auth/session once and enables one-click Retry
        server.useRefusal({
          method: 'put',
          path: '/api/ordering/products/:code/price',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
        });
        await user.click(screen.getByRole('button', { name: 'Set price for PEAR-CONF' }));
        const priceDialog = await screen.findByRole('dialog', {
          name: 'Update price for PEAR-CONF',
        });
        const priceInput = within(priceDialog).getByLabelText('New price');
        await user.clear(priceInput);
        await user.type(priceInput, '2.45');
        await user.click(within(priceDialog).getByRole('button', { name: 'Save price' }));

        const syncAlert = await within(priceDialog).findByRole('alert');
        expect(
          within(syncAlert).getByText('Session security token synchronized'),
        ).toBeInTheDocument();
        expect(within(syncAlert).getByText('csrf-rejected')).toBeInTheDocument();
        expect(within(syncAlert).getByText(/refreshed from the active session/i)).toBeInTheDocument();
        expect(sessionCheckCalls).toBe(2);

        server.useSample({
          method: 'put',
          path: '/api/ordering/products/:code/price',
          sample: 'http/ordering-product-pear-confirmation.json',
          assertRequestSample: 'http/ordering-set-product-price-request.json',
        });
        await user.click(within(syncAlert).getByRole('button', { name: 'Retry' }));
        await waitFor(() => {
          expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        });

        // 2. M3.2: Next mutation receives 401 not-authenticated -> clears CSRF and transitions to sign-in with Session expired notice
        server.useRefusal({
          method: 'put',
          path: '/api/ordering/products/:code/offer-status',
          refusal: 'not-authenticated',
          sample: 'http/refusal-not-authenticated.json',
        });
        await user.click(screen.getByRole('button', { name: 'Withdraw PEAR-CONF from offer' }));
        const withdrawDialog = await screen.findByRole('dialog', {
          name: 'Withdraw PEAR-CONF from offer',
        });
        await user.click(
          within(withdrawDialog).getByRole('button', { name: 'Confirm withdrawal' }),
        );

        expect(
          await screen.findByRole('heading', { name: 'Sign in to Merchandising' }),
        ).toBeInTheDocument();
        const expiredAlert = await screen.findByRole('alert');
        expect(within(expiredAlert).getByText('Session expired')).toBeInTheDocument();
        expect(api.getCsrfToken()).toBeNull();
      },
    );

    // M3.2: Mid-session catalogue query returning 401 not-authenticated transitions to Sign in instead of a Retry loop
    await withContractTest(
      server,
      'M3 catalogue query 401 transitions automatically to Session expired sign-in screen',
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

        const api = createMerchandisingApiClient();
        const user = userEvent.setup();
        renderMerchandisingPortal('light', api);
        await screen.findByText('Conference pears');

        server.useRefusal({
          method: 'get',
          path: '/api/ordering/products',
          refusal: 'not-authenticated',
          sample: 'http/refusal-not-authenticated.json',
        });
        await user.click(screen.getByRole('button', { name: 'Next page' }));

        expect(
          await screen.findByRole('heading', { name: 'Sign in to Merchandising' }),
        ).toBeInTheDocument();
        const expiredAlert = await screen.findByRole('alert');
        expect(within(expiredAlert).getByText('Session expired')).toBeInTheDocument();
        expect(api.getCsrfToken()).toBeNull();
      },
    );

    // L2 (N12): POST /api/ordering/products returning 401 not-authenticated closes Add product dialog and transitions to Session expired sign-in
    await withContractTest(
      server,
      'L2 (N12) Add product POST 401 closes dialog, clears CSRF, and transitions to Session expired sign-in',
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
          method: 'post',
          path: '/api/ordering/products',
          refusal: 'not-authenticated',
          sample: 'http/refusal-not-authenticated.json',
        });

        const api = createMerchandisingApiClient();
        const user = userEvent.setup();
        renderMerchandisingPortal('light', api);
        await screen.findByText('Conference pears');
        expect(api.getCsrfToken()).toBe('csrf-merchandiser-01');

        await user.click(screen.getByRole('button', { name: /Add product/i }));
        const addDialog = await screen.findByRole('dialog', { name: 'Add catalogue product' });
        await user.type(within(addDialog).getByLabelText('Product code'), 'BERRY-RASP');
        await user.type(within(addDialog).getByLabelText('Product name'), 'Raspberries');
        await user.type(within(addDialog).getByLabelText('Initial price'), '4.50');
        await user.click(within(addDialog).getByRole('button', { name: 'Create product' }));

        expect(
          await screen.findByRole('heading', { name: 'Sign in to Merchandising' }),
        ).toBeInTheDocument();
        expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
        const expiredAlert = await screen.findByRole('alert');
        expect(within(expiredAlert).getByText('Session expired')).toBeInTheDocument();
        expect(api.getCsrfToken()).toBeNull();
      },
    );
  });

  it('keeps mutation dialog open on Escape while PUT is in flight (N8) and suppresses late responses after session epoch changes (N9)', async () => {
    await withContractTest(
      server,
      'L2 (N8 & N9) in-flight Escape dismissal guard and post-logout/re-login epoch isolation',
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

        let markPutInFlight!: () => void;
        let releaseInFlightPut!: () => void;
        const putInFlight = new Promise<void>((resolve) => {
          markPutInFlight = resolve;
        });
        const holdPut = new Promise<void>((resolve) => {
          releaseInFlightPut = resolve;
        });

        server.useSample({
          method: 'put',
          path: '/api/ordering/products/:code/price',
          sample: 'http/ordering-product-pear-confirmation.json',
          assertRequestSample: 'http/ordering-set-product-price-request.json',
          onRequest: async () => {
            markPutInFlight();
            await holdPut;
          },
        });

        const user = userEvent.setup();
        renderMerchandisingPortal('light');
        await screen.findByText('Conference pears');

        await user.click(screen.getByRole('button', { name: 'Set price for PEAR-CONF' }));
        const priceDialog = await screen.findByRole('dialog', {
          name: 'Update price for PEAR-CONF',
        });
        const priceInput = within(priceDialog).getByLabelText('New price');
        await user.clear(priceInput);
        await user.type(priceInput, '2.45');
        await user.click(within(priceDialog).getByRole('button', { name: 'Save price' }));

        await putInFlight;
        expect(
          within(priceDialog).getByRole('button', { name: 'Saving price...' }),
        ).toBeDisabled();

        // L2 (N8): Pressing Escape while PUT is in flight must NOT close the dialog
        await user.keyboard('{Escape}');
        expect(
          screen.getByRole('dialog', { name: 'Update price for PEAR-CONF' }),
        ).toBeInTheDocument();

        // L2 (N9): Session closes while PUT is still in flight, and operator signs into a new session
        // before the stale PUT resolves -> late resolution must NOT emit a confirmation notice
        server.useNoContent({
          method: 'delete',
          path: '/auth/session',
        });
        fireEvent.click(screen.getByRole('button', { name: 'Sign out', hidden: true }));
        expect(
          await screen.findByRole('heading', { name: 'Sign in to Merchandising' }),
        ).toBeInTheDocument();
        expect(screen.queryByRole('dialog')).not.toBeInTheDocument();

        server.useSample({
          method: 'post',
          path: '/auth/session',
          sample: 'http/bff-session-merchandiser.json',
        });
        await user.type(screen.getByLabelText('Operator access token'), 'fresh-merchandiser-jwt');
        await user.click(screen.getByRole('button', { name: /Sign in with operator token/i }));
        expect(await screen.findByText('Conference pears')).toBeInTheDocument();

        releaseInFlightPut();
        await new Promise((resolve) => setTimeout(resolve, 40));

        expect(screen.queryAllByRole('status', { hidden: true })).toHaveLength(0);
        expect(screen.queryByText(/Updated price for PEAR-CONF/i)).not.toBeInTheDocument();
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
