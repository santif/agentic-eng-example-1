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

import { PickingWorkspace } from '../features/portal-shell/PortalShell.js';
import { RecordPickingDialog } from '../features/record-picking/RecordPickingDialog.js';
import {
  createPickingApiClient,
  type PickingApiClient,
  type PickingListResponse,
} from '../lib/api.js';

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
          sample: 'http/bff-session-picker-rotated.json',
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
        expect(signOutCsrf).toBe('csrf-picker-rotated-02');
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

          // P-M7: Assert deterministic card ordering (O-1001 strictly precedes O-1002)
          const recordBtns = screen.getAllByRole('button', { name: /^Record picking for / });
          expect(recordBtns.map((b) => b.getAttribute('aria-label'))).toEqual([
            'Record picking for O-1001',
            'Record picking for O-1002',
          ]);

          // P-M8: Assert exact Weighed (grams) vs Unit (pieces) method badges per line row
          const o1001Table = screen.getByRole('table', { name: 'Lines for O-1001' });
          const o1001Rows = within(o1001Table).getAllByRole('row');
          const pearRow = o1001Rows.find((r) => r.textContent?.includes('PEAR-CONF'));
          const oilRow = o1001Rows.find((r) => r.textContent?.includes('OIL-OLIV-1L'));
          expect(pearRow).toBeDefined();
          expect(oilRow).toBeDefined();
          expect(within(pearRow!).getByText('Weighed')).toBeInTheDocument();
          expect(within(pearRow!).queryByText('Unit')).not.toBeInTheDocument();
          expect(within(oilRow!).getByText('Unit')).toBeInTheDocument();
          expect(within(oilRow!).queryByText('Weighed')).not.toBeInTheDocument();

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
            'supports-[height:100dvh]:max-h-[calc(100dvh-2rem)]',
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
      await waitFor(() => {
        expect(screen.getByRole('button', { name: 'Record picking for O-1002' })).toHaveFocus();
      });
      expect(document.activeElement).not.toBe(document.body);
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
        const pearField = within(dialog).getByLabelText(
          'Picked quantity for PEAR-CONF (grams)',
        ) as HTMLInputElement;
        const oilField = within(dialog).getByLabelText(
          'Picked quantity for OIL-OLIV-1L (pieces)',
        ) as HTMLInputElement;

        // P-M13: "Set all to zero" -> "Fill requested quantities" restores requested quantities (500, 2), then back to zero
        await user.click(within(dialog).getByRole('button', { name: 'Set all to zero' }));
        expect(pearField.value).toBe('0');
        expect(oilField.value).toBe('0');
        expect(within(dialog).getByText('Unfulfillable (all lines 0)')).toBeInTheDocument();

        await user.click(within(dialog).getByRole('button', { name: 'Fill requested quantities' }));
        expect(pearField.value).toBe('500');
        expect(oilField.value).toBe('2');
        expect(within(dialog).getByText('Picked (ready for dispatch)')).toBeInTheDocument();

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
        await waitFor(() => {
          expect(
            screen.getByRole('button', { name: 'Record picking for O-1001/B' }),
          ).toHaveFocus();
        });
        expect(document.activeElement).not.toBe(document.body);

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
        await waitFor(() => {
          expect(screen.getByRole('button', { name: 'Check queue again' })).toHaveFocus();
        });
        expect(document.activeElement).not.toBe(document.body);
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

      let putCalls = 0;
      server.useSample({
        method: 'put',
        path: '/api/shipping/shipments/O-1001/picking-result',
        sample: 'http/shipping-picking-confirmation-picked.json',
        onRequest: () => {
          putCalls += 1;
        },
      });

      for (const badDraft of ['540.5', '540.', '2.0', '2,5', '1.5', '1e2', '-5', 'abc', '']) {
        await user.clear(pearInput);
        if (badDraft.length > 0) {
          await user.type(pearInput, badDraft);
        }
        expect(pearInput.value).toBe(badDraft);
        await user.click(within(dialog).getByRole('button', { name: 'Confirm picking result' }));
        expect(pearInput).toHaveAttribute('aria-invalid', 'true');
        if (badDraft.length > 0) {
          expect(within(dialog).getByText(/using digits only/i)).toBeInTheDocument();
        }
        expect(within(dialog).queryByText(/HTTP 0|HTTP 422/)).not.toBeInTheDocument();
      }
      expect(putCalls).toBe(0);
    });
  });

  it('keeps focus on the Awaiting picking shipments landmark when post-mutation queue refresh fails with 503', async () => {
    await withContractTest(
      server,
      'UC-006 post-mutation 503 queue refresh focus fallback',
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

        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          sample: 'http/shipping-picking-confirmation-picked.json',
        });
        server.useRefusal({
          method: 'get',
          path: '/api/shipping/picking-list',
          refusal: 'shipping-unavailable',
          sample: 'http/refusal-shipping-unavailable.json',
        });

        await user.click(within(dialog).getByRole('button', { name: 'Confirm picking result' }));
        expect(await screen.findByRole('alert')).toHaveTextContent(/Unable to load picking queue/i);
        await waitFor(() => {
          expect(
            screen.getByRole('region', { name: 'Awaiting picking shipments' }),
          ).toHaveFocus();
        });
        expect(document.activeElement).not.toBe(document.body);
      },
    );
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
        expect(within(banner422).queryByRole('button', { name: /retry/i })).toBeNull();
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);

        // P-M9: Repeating the exact same submission after 422 MUST mint a fresh Idempotency-Key!
        // P-M5: Serve 422 line-not-covered violation and verify its line-coverage message
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          refusal: 'picking-result-invalid',
          sample: 'http/refusal-picking-result-invalid-line-not-covered.json',
          onRequest: ({ request }) => {
            seenKeys.push(request.headers.get('idempotency-key') ?? '');
          },
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm picking result' }));
        const lineNotCoveredAlerts = await within(dialog).findAllByRole('alert');
        expect(lineNotCoveredAlerts[0]).toHaveTextContent(
          /APPL-GALA: every shipment line must be included in the picking result/i,
        );
        expect(within(lineNotCoveredAlerts[0]!).queryByRole('button', { name: /retry/i })).toBeNull();
        expect(seenKeys[1]).not.toBe(seenKeys[0]);

        // 2. Restore valid quantities ("Fill requested quantities") -> hits 502, 503, 504 preserving same Idempotency-Key (P-M6)
        await user.click(
          within(dialog).getByRole('button', { name: 'Fill requested quantities' }),
        );
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          refusal: 'upstream-unavailable',
          onRequest: ({ request }) => {
            seenKeys.push(request.headers.get('idempotency-key') ?? '');
          },
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm picking result' }));
        const alert502 = await within(dialog).findByRole('alert');
        expect(within(alert502).getByRole('button', { name: 'Retry' })).toBeInTheDocument();

        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          refusal: 'shipping-unavailable',
          sample: 'http/refusal-shipping-unavailable.json',
          onRequest: ({ request }) => {
            seenKeys.push(request.headers.get('idempotency-key') ?? '');
          },
        });
        await user.click(within(alert502).getByRole('button', { name: 'Retry' }));
        const alert503 = await within(dialog).findByRole('alert');
        expect(alert503).toHaveTextContent(/shipping-unavailable/i);
        expect(within(alert503).getByRole('button', { name: 'Retry' })).toBeInTheDocument();

        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          refusal: 'upstream-timeout',
          onRequest: ({ request }) => {
            seenKeys.push(request.headers.get('idempotency-key') ?? '');
          },
        });
        await user.click(within(alert503).getByRole('button', { name: 'Retry' }));
        const alert504 = await within(dialog).findByRole('alert');
        expect(within(alert504).getByRole('button', { name: 'Retry' })).toBeInTheDocument();
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);
        expect(seenKeys[3]).toBe(seenKeys[2]);
        expect(seenKeys[4]).toBe(seenKeys[2]);

        // P-M10: Changing quantity draft after transient 5xx MUST mint a fresh Idempotency-Key!
        await user.clear(pearInput);
        await user.type(pearInput, '520');

        // Suppose shipment was cancelled meanwhile -> 409 shipment-not-awaiting-picking ("cancelled")
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          refusal: 'shipment-not-awaiting-picking',
          sample: 'http/refusal-shipment-not-awaiting-picking.json',
          onRequest: ({ request }) => {
            seenKeys.push(request.headers.get('idempotency-key') ?? '');
          },
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm picking result' }));
        expect(seenKeys[5]).not.toBe(seenKeys[4]);
        const alert409 = await within(dialog).findByRole('alert');
        expect(alert409).toHaveTextContent(/is no longer awaiting picking/i);
        expect(alert409).toHaveTextContent(/Return any gathered produce to warehouse stock/i);
        expect(within(alert409).queryByRole('button', { name: /retry/i })).toBeNull();
        expect(screen.queryAllByRole('status', { hidden: true })).toEqual([]);

        // Non-cancelled shipment-not-awaiting-picking ("picked") AND explicit 409 shipment-cancelled (P-M3)
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          refusal: 'shipment-not-awaiting-picking',
          sample: 'http/refusal-shipment-not-awaiting-picking-picked.json',
          onRequest: ({ request }) => {
            seenKeys.push(request.headers.get('idempotency-key') ?? '');
          },
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm picking result' }));
        expect(seenKeys[6]).not.toBe(seenKeys[5]); // settled 409 minted fresh key on identical payload!
        const alertPickedStage = await within(dialog).findByRole('alert');
        expect(alertPickedStage).toHaveTextContent(/already stands in stage "Picked"/i);
        expect(alertPickedStage).not.toHaveTextContent(/Return any gathered produce/i);
        expect(within(alertPickedStage).queryByRole('button', { name: /retry/i })).toBeNull();

        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          refusal: 'shipment-cancelled',
          sample: 'http/refusal-shipment-cancelled.json',
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm picking result' }));
        const alertExplicitCancelled = await within(dialog).findByRole('alert');
        expect(alertExplicitCancelled).toHaveTextContent(
          /was cancelled and is no longer awaiting picking/i,
        );
        expect(within(alertExplicitCancelled).queryByRole('button', { name: /retry/i })).toBeNull();

        // Concurrent 409 picking-conflict also explains shipment is no longer awaiting picking (zero Retry button)
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          refusal: 'picking-conflict',
          sample: 'http/refusal-picking-conflict.json',
        });
        await user.click(within(dialog).getByRole('button', { name: 'Confirm picking result' }));
        const conflictAlert = await within(dialog).findByRole('alert');
        expect(conflictAlert).toHaveTextContent(/is no longer awaiting picking/i);
        expect(within(conflictAlert).queryByRole('button', { name: /retry/i })).toBeNull();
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

        // 1. P-M1: 403 csrf-rejected -> GET /auth/session rotates token -> Retry sends rotated X-CSRF-Token & same Idempotency-Key
        const csrfAttemptKeys: string[] = [];
        const csrfAttemptTokens: Array<string | null> = [];
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
          onRequest: ({ request }) => {
            csrfAttemptKeys.push(request.headers.get('idempotency-key') ?? '');
            csrfAttemptTokens.push(request.headers.get('x-csrf-token'));
          },
        });
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-picker-rotated.json',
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
            csrfAttemptTokens.push(request.headers.get('x-csrf-token'));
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
        expect(csrfAttemptTokens).toEqual(['csrf-picker-01', 'csrf-picker-rotated-02']);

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

  it('transitions directly to Sign-in on 401 not-authenticated from PUT and recovers via 503 Retry on RecordPickingDialog', async () => {
    await withContractTest(
      server,
      'UC-006 503 Retry recovery and direct PUT 401 session expiry',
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
        renderPickingPortal('light');

        // 1. 503 shipping-unavailable -> Retry button succeeds -> 200 OK
        await user.click(
          await screen.findByRole('button', { name: 'Record picking for O-1001' }),
        );
        const dialog1 = await screen.findByRole('dialog');
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          refusal: 'shipping-unavailable',
          sample: 'http/refusal-shipping-unavailable.json',
        });
        await user.click(within(dialog1).getByRole('button', { name: 'Confirm picking result' }));
        const alert503 = await within(dialog1).findByRole('alert');
        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          sample: 'http/shipping-picking-confirmation-picked.json',
        });
        server.useSample({
          method: 'get',
          path: '/api/shipping/picking-list',
          sample: 'http/shipping-picking-list-after-o1001.json',
        });
        await user.click(within(alert503).getByRole('button', { name: 'Retry' }));
        expect(await screen.findByRole('status')).toHaveTextContent(
          /Recorded picking result for O-1001/i,
        );

        // 2. P-M11: Direct 401 not-authenticated on PUT transitions to Sign-in "Session expired"
        await user.click(
          await screen.findByRole('button', { name: 'Record picking for O-1002' }),
        );
        const dialog2 = await screen.findByRole('dialog');
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/picking-result',
          refusal: 'not-authenticated',
          sample: 'http/refusal-not-authenticated.json',
        });
        await user.click(within(dialog2).getByRole('button', { name: 'Confirm picking result' }));
        expect(
          await screen.findByRole('heading', { name: 'Sign in to Warehouse Picking' }),
        ).toBeInTheDocument();
        expect(screen.getByRole('alert')).toHaveTextContent(/Session expired/i);
      },
    );
  });

  it('isolates stale in-flight 200, 422, and 403 csrf-rejected responses on RecordPickingDialog while mounted and on unmount', async () => {
    await withContractTest(
      server,
      'RecordPickingDialog epoch guards while mounted and on unmount',
      async () => {
        const multiSample = catalog.resolveOpenApiSample(
          'http/shipping-picking-list-multi.json',
        ) as PickingListResponse;
        const shp1 = multiSample.shipments[0]!;
        const shp2 = multiSample.shipments[1]!;

        const api = createPickingApiClient();
        api.setCsrfToken('csrf-picker-01');
        const user = userEvent.setup();

        // 1. Mounted dialog switches shipment while PUT 200 is in-flight -> late 200 ignored
        const onClose1 = vi.fn();
        const onPickingRecorded1 = vi.fn();
        const onSessionExpired1 = vi.fn();
        const onCsrfRejected1 = vi.fn();

        let release200!: () => void;
        const gate200 = new Promise<void>((r) => {
          release200 = r;
        });
        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          sample: 'http/shipping-picking-confirmation-picked.json',
          onRequest: async () => {
            await gate200;
          },
        });

        const mounted = renderWithDesignSystem(
          <RecordPickingDialog
            api={api}
            shipment={shp1}
            onClose={onClose1}
            onPickingRecorded={onPickingRecorded1}
            onSessionExpired={onSessionExpired1}
            onCsrfRejected={onCsrfRejected1}
          />,
          { system: 'tactile', mode: 'light' },
        );

        await user.click(
          within(await screen.findByRole('dialog')).getByRole('button', {
            name: 'Confirm picking result',
          }),
        );
        await waitFor(() => {
          expect(screen.getByRole('button', { name: /Submitting picking result/i })).toBeDisabled();
        });

        // Switch shipment prop while workspace/dialog stays mounted!
        mounted.rerender(
          <RecordPickingDialog
            api={api}
            shipment={shp2}
            onClose={onClose1}
            onPickingRecorded={onPickingRecorded1}
            onSessionExpired={onSessionExpired1}
            onCsrfRejected={onCsrfRejected1}
          />,
        );
        release200();
        await new Promise((r) => setTimeout(r, 25));
        expect(onClose1).not.toHaveBeenCalled();
        expect(onPickingRecorded1).not.toHaveBeenCalled();

        // 2. Mounted dialog switches shipment while PUT 422 is in-flight -> zero late ProblemBanner
        let release422!: () => void;
        const gate422 = new Promise<void>((r) => {
          release422 = r;
        });
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/picking-result',
          refusal: 'picking-result-invalid',
          sample: 'http/refusal-picking-result-invalid.json',
          onRequest: async () => {
            await gate422;
          },
        });

        await user.click(
          within(await screen.findByRole('dialog')).getByRole('button', {
            name: 'Confirm picking result',
          }),
        );
        await waitFor(() => {
          expect(screen.getByRole('button', { name: /Submitting picking result/i })).toBeDisabled();
        });
        mounted.rerender(
          <RecordPickingDialog
            api={api}
            shipment={shp1}
            onClose={onClose1}
            onPickingRecorded={onPickingRecorded1}
            onSessionExpired={onSessionExpired1}
            onCsrfRejected={onCsrfRejected1}
          />,
        );
        release422();
        await new Promise((r) => setTimeout(r, 25));
        expect(screen.queryByRole('alert')).not.toBeInTheDocument();

        // 3. Mounted dialog switches shipment while 403 csrf-rejected resync (GET /auth/session) is in-flight -> late resync banner suppressed
        let releaseCsrfSession!: () => void;
        const gateCsrfSession = new Promise<void>((r) => {
          releaseCsrfSession = r;
        });
        let sessionFetches = 0;
        server.useRefusal({
          method: 'put',
          path: '/api/shipping/shipments/O-1001/picking-result',
          refusal: 'csrf-rejected',
          sample: 'http/refusal-csrf-rejected.json',
        });
        server.useSample({
          method: 'get',
          path: '/auth/session',
          sample: 'http/bff-session-picker-rotated.json',
          onRequest: async () => {
            sessionFetches += 1;
            await gateCsrfSession;
          },
        });

        mounted.rerender(
          <RecordPickingDialog
            api={api}
            shipment={shp1}
            onClose={onClose1}
            onPickingRecorded={onPickingRecorded1}
            onSessionExpired={onSessionExpired1}
            onCsrfRejected={async () => {
              await api.getBffSession();
              return 'resynced';
            }}
          />,
        );
        await user.click(
          within(await screen.findByRole('dialog')).getByRole('button', {
            name: 'Confirm picking result',
          }),
        );
        await waitFor(() => {
          expect(sessionFetches).toBe(1);
        });
        mounted.rerender(
          <RecordPickingDialog
            api={api}
            shipment={shp2}
            onClose={onClose1}
            onPickingRecorded={onPickingRecorded1}
            onSessionExpired={onSessionExpired1}
          />,
        );
        releaseCsrfSession();
        await new Promise((r) => setTimeout(r, 25));
        expect(screen.queryByRole('alert')).not.toBeInTheDocument();

        // 4. Direct unmount() while PUT 200 is in-flight -> useEffect cleanup increments epoch so callbacks never fire!
        const onCloseUnmount = vi.fn();
        const onPickingRecordedUnmount = vi.fn();
        const onSessionExpiredUnmount = vi.fn();
        const onCsrfRejectedUnmount = vi.fn();

        let releaseUnmountPut!: () => void;
        const gateUnmountPut = new Promise<void>((r) => {
          releaseUnmountPut = r;
        });
        server.useSample({
          method: 'put',
          path: '/api/shipping/shipments/O-1002/picking-result',
          sample: 'http/shipping-picking-confirmation-picked.json',
          onRequest: async () => {
            await gateUnmountPut;
          },
        });

        mounted.rerender(
          <RecordPickingDialog
            api={api}
            shipment={shp2}
            onClose={onCloseUnmount}
            onPickingRecorded={onPickingRecordedUnmount}
            onSessionExpired={onSessionExpiredUnmount}
            onCsrfRejected={onCsrfRejectedUnmount}
          />,
        );
        await user.click(
          within(await screen.findByRole('dialog')).getByRole('button', {
            name: 'Confirm picking result',
          }),
        );
        await waitFor(() => {
          expect(screen.getByRole('button', { name: /Submitting picking result/i })).toBeDisabled();
        });

        mounted.unmount();
        releaseUnmountPut();
        await new Promise((r) => setTimeout(r, 25));
        expect(onCloseUnmount).not.toHaveBeenCalled();
        expect(onPickingRecordedUnmount).not.toHaveBeenCalled();
        expect(onSessionExpiredUnmount).not.toHaveBeenCalled();
        expect(onCsrfRejectedUnmount).not.toHaveBeenCalled();
      },
    );
  });
});
