// @implements UC-014, UC-016, ADR-0013, ADR-0014, FR-GEN-001
import { useCallback, useEffect, useMemo, useRef, useState, type FormEvent } from 'react';

import { useDesignSystem } from '@kit/design-systems';
import { isProblemError, normalizeProblemPayload } from '@kit/http';
import {
  AppShell,
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  FormField,
  Input,
  PageHeader,
  ProblemBanner,
  Skeleton,
  buttonVariants,
} from '@kit/ui';
import { useQueryClient } from '@tanstack/react-query';
import {
  CheckCircle2,
  KeyRound,
  LogOut,
  Moon,
  RefreshCw,
  ShieldCheck,
  Sun,
} from 'lucide-react';

import {
  createStorefrontApiClient,
  isCsrfRejectionProblem,
  toStructuredProblem,
  type BffSessionResponse,
  type OfferedProductItem,
  type OrderViewResponse,
  type PlacedOrderResponse,
  type PortalUiProblem,
  type StorefrontApiClient,
} from '../../lib/api.js';
import type { BasketLineItem } from '../../lib/pricing.js';
import { writePersistedThemeMode } from '../../lib/theme.js';
import { BrowseCatalogue } from '../browse-catalogue/BrowseCatalogue.js';
import {
  CancelOrderDialog,
  type CancelOrderTarget,
} from '../cancel-order/CancelOrderDialog.js';
import {
  OrderTracking,
  type CompletedOrderMutation,
} from '../order-tracking/OrderTracking.js';
import {
  PayOrderDialog,
  type PayOrderTarget,
} from '../pay-order/PayOrderDialog.js';
import {
  PlaceOrderPanel,
  type CsrfResyncOutcome,
} from '../place-order/PlaceOrderPanel.js';
import { RequestRefundDialog } from '../request-refund/RequestRefundDialog.js';

type StorefrontSection = 'shop' | 'orders';

interface ControlledDialogState<TTarget> {
  readonly target: TTarget;
  readonly trigger: HTMLElement | null;
}

function parseRouteFromPathname(pathname: string): {
  readonly section: StorefrontSection;
  readonly orderNumber: string | null;
} {
  if (pathname === '/orders' || pathname === '/orders/') {
    return { section: 'orders', orderNumber: null };
  }
  if (pathname.startsWith('/orders/')) {
    const rawSegment = pathname.slice('/orders/'.length);
    try {
      const decoded = decodeURIComponent(rawSegment).trim();
      return {
        section: 'orders',
        orderNumber: decoded.length > 0 ? decoded : null,
      };
    } catch {
      return { section: 'orders', orderNumber: rawSegment || null };
    }
  }
  return { section: 'shop', orderNumber: null };
}

export interface StorefrontWorkspaceProps {
  readonly apiClient?: StorefrontApiClient;
  readonly defaultDeliveryDate?: string;
  readonly paymentPendingMaxAutoRetries?: number;
  readonly paymentPendingRetryDelayMs?: number;
  readonly orderSyncMaxPolls?: number;
  readonly orderSyncPollDelayMs?: number;
}

export function StorefrontWorkspace({
  apiClient,
  defaultDeliveryDate,
  paymentPendingMaxAutoRetries,
  paymentPendingRetryDelayMs,
  orderSyncMaxPolls,
  orderSyncPollDelayMs,
}: StorefrontWorkspaceProps) {
  const defaultClient = useMemo(() => createStorefrontApiClient(), []);
  const api = apiClient ?? defaultClient;
  const queryClient = useQueryClient();
  const { resolvedMode, setModePreference } = useDesignSystem();

  const initialRoute = useMemo(
    () =>
      parseRouteFromPathname(
        typeof window !== 'undefined' ? window.location.pathname : '/',
      ),
    [],
  );

  const [sessionState, setSessionState] = useState<'checking' | 'unauthenticated' | 'authenticated'>(
    'checking',
  );
  const [session, setSession] = useState<BffSessionResponse | null>(null);
  const sessionSubRef = useRef<string | null>(null);
  const [authProblem, setAuthProblem] = useState<PortalUiProblem | null>(null);
  const [tokenInput, setTokenInput] = useState('');
  const [signingIn, setSigningIn] = useState(false);
  const [signingOut, setSigningOut] = useState(false);

  const [activeSection, setActiveSection] = useState<StorefrontSection>(initialRoute.section);
  const [selectedOrderNumber, setSelectedOrderNumber] = useState<string | null>(
    initialRoute.orderNumber,
  );
  const [recentlyPlacedOrder, setRecentlyPlacedOrder] = useState<PlacedOrderResponse | null>(null);

  const [basketLines, setBasketLines] = useState<ReadonlyArray<BasketLineItem>>([]);
  const [basketEpoch, setBasketEpoch] = useState(0);

  // L5: Pure state updates — monotonic ref computed outside setState updaters
  const refreshVersionRef = useRef(0);
  const [refreshVersion, setRefreshVersion] = useState(0);
  const [completedMutation, setCompletedMutation] = useState<CompletedOrderMutation | null>(null);
  const [statusNotice, setStatusNotice] = useState<string | null>(null);

  const [payDialogState, setPayDialogState] =
    useState<ControlledDialogState<PayOrderTarget> | null>(null);
  const [cancelDialogState, setCancelDialogState] =
    useState<ControlledDialogState<CancelOrderTarget> | null>(null);
  const [refundDialogState, setRefundDialogState] =
    useState<ControlledDialogState<OrderViewResponse> | null>(null);

  useEffect(() => {
    if (typeof window === 'undefined') {
      return undefined;
    }
    const onPopState = () => {
      const next = parseRouteFromPathname(window.location.pathname);
      setActiveSection(next.section);
      setSelectedOrderNumber(next.orderNumber);
    };
    window.addEventListener('popstate', onPopState);
    return () => window.removeEventListener('popstate', onPopState);
  }, []);

  const syncBrowserPath = useCallback((nextPath: string): void => {
    if (typeof window !== 'undefined' && window.location.pathname !== nextPath) {
      window.history.pushState({}, '', nextPath);
    }
  }, []);

  const navigateToSection = useCallback(
    (nextSection: StorefrontSection, orderNumber: string | null = null): void => {
      setActiveSection(nextSection);
      if (nextSection === 'shop') {
        syncBrowserPath('/');
      } else if (orderNumber) {
        setSelectedOrderNumber(orderNumber);
        syncBrowserPath(`/orders/${encodeURIComponent(orderNumber)}`);
      } else {
        syncBrowserPath('/orders');
      }
    },
    [syncBrowserPath],
  );

  const handleSelectOrderNumber = useCallback(
    (orderNumber: string | null): void => {
      setSelectedOrderNumber(orderNumber);
      if (orderNumber) {
        syncBrowserPath(`/orders/${encodeURIComponent(orderNumber)}`);
      } else {
        syncBrowserPath('/orders');
      }
    },
    [syncBrowserPath],
  );

  const clearAuthenticatedWorkspaceState = useCallback(
    async (signInBanner: PortalUiProblem | null): Promise<void> => {
      api.setCsrfToken(null);
      await queryClient.cancelQueries({ queryKey: ['storefront-catalogue'] });
      await queryClient.cancelQueries({ queryKey: ['storefront-customer-orders'] });
      await queryClient.cancelQueries({ queryKey: ['storefront-order-detail'] });
      queryClient.removeQueries({ queryKey: ['storefront-catalogue'] });
      queryClient.removeQueries({ queryKey: ['storefront-customer-orders'] });
      queryClient.removeQueries({ queryKey: ['storefront-order-detail'] });
      sessionSubRef.current = null;
      setSession(null);
      setSelectedOrderNumber(null);
      if (typeof window !== 'undefined' && window.location.pathname.startsWith('/orders/')) {
        syncBrowserPath('/orders');
      }
      setStatusNotice(null);
      setBasketLines([]);
      setBasketEpoch((prev) => prev + 1);
      setRecentlyPlacedOrder(null);
      setPayDialogState(null);
      setCancelDialogState(null);
      setRefundDialogState(null);
      setCompletedMutation(null);
      setAuthProblem(signInBanner);
      setSessionState('unauthenticated');
    },
    [api, queryClient, syncBrowserPath],
  );

  const handleSessionExpired = useCallback(async (): Promise<void> => {
    await clearAuthenticatedWorkspaceState({
      ...normalizeProblemPayload(401, {
        code: 'not-authenticated',
        title: 'Session expired',
        detail: 'Your customer storefront session expired. Sign in again to continue shopping.',
      }),
      uiKind: 'session-expired',
    });
  }, [clearAuthenticatedWorkspaceState]);

  const handleCsrfRejected = useCallback(async (): Promise<CsrfResyncOutcome> => {
    try {
      const previousSub = sessionSubRef.current;
      const refreshed = await api.getBffSession();
      if (previousSub !== null && refreshed.sub !== previousSub) {
        await handleSessionExpired();
        return 'expired';
      }
      sessionSubRef.current = refreshed.sub;
      setSession(refreshed);
      return 'resynced';
    } catch (err) {
      if (isProblemError(err) && err.problem.status === 401) {
        await handleSessionExpired();
        return 'expired';
      }
      return 'failed';
    }
  }, [api, handleSessionExpired]);

  useEffect(() => {
    let cancelled = false;
    setSessionState('checking');
    api
      .getBffSession()
      .then((activeSession) => {
        if (cancelled) {
          return;
        }
        sessionSubRef.current = activeSession.sub;
        setSession(activeSession);
        setAuthProblem(null);
        setSessionState('authenticated');
      })
      .catch((err) => {
        if (cancelled) {
          return;
        }
        api.setCsrfToken(null);
        sessionSubRef.current = null;
        setSession(null);
        if (isProblemError(err) && err.problem.status === 401) {
          setAuthProblem(null);
        } else {
          setAuthProblem(toStructuredProblem(err));
        }
        setSessionState('unauthenticated');
      });

    return () => {
      cancelled = true;
    };
  }, [api]);

  async function handleTokenSignIn(event: FormEvent<HTMLFormElement>): Promise<void> {
    event.preventDefault();
    const trimmedToken = tokenInput.trim();
    if (!trimmedToken) {
      setAuthProblem(
        normalizeProblemPayload(0, {
          code: 'credential-required',
          title: 'Customer credential required',
          detail: 'Enter a valid customer access token before signing in.',
        }),
      );
      return;
    }

    setSigningIn(true);
    setAuthProblem(null);
    try {
      const established = await api.exchangeDevBffSession(trimmedToken);
      setTokenInput('');
      sessionSubRef.current = established.sub;
      setSession(established);
      setStatusNotice(null);
      setSessionState('authenticated');
    } catch (err) {
      api.setCsrfToken(null);
      setAuthProblem(toStructuredProblem(err));
      sessionSubRef.current = null;
      setSession(null);
      setSessionState('unauthenticated');
    } finally {
      setSigningIn(false);
    }
  }

  async function handleSignOut(): Promise<void> {
    setSigningOut(true);
    setAuthProblem(null);
    try {
      await api.deleteBffSession();
      await clearAuthenticatedWorkspaceState(null);
    } catch (err) {
      const prob = toStructuredProblem(err);
      if (prob.status === 401 || prob.code === 'not-authenticated') {
        await clearAuthenticatedWorkspaceState(null);
      } else if (isCsrfRejectionProblem(prob)) {
        const syncOutcome = await handleCsrfRejected();
        if (syncOutcome === 'resynced') {
          setAuthProblem({
            ...prob,
            uiKind: 'csrf-resynced',
            title: 'Session security token synchronized',
            detail:
              'Your session security token was refreshed from the active session. Activate Sign out again to close the session.',
          });
        } else if (syncOutcome === 'failed') {
          setAuthProblem(prob);
        }
      } else {
        setAuthProblem(prob);
      }
    } finally {
      setSigningOut(false);
    }
  }

  function handleAddToBasket(product: OfferedProductItem, quantityToAdd: number): void {
    setBasketLines((prev) => {
      const existingIdx = prev.findIndex((line) => line.productCode === product.code);
      if (existingIdx === -1) {
        return [
          ...prev,
          {
            productCode: product.code,
            productName: product.name,
            sellingMethod: product.selling_method,
            agreedPriceCents: product.price_cents,
            quantity: quantityToAdd,
          },
        ];
      }
      const maxCap = product.selling_method === 'weighed' ? 10_000 : 50;
      return prev.map((line, idx) =>
        idx === existingIdx
          ? {
              ...line,
              agreedPriceCents: product.price_cents,
              quantity: Math.min(maxCap, line.quantity + quantityToAdd),
              externalRevision: (line.externalRevision ?? 0) + 1,
            }
          : line,
      );
    });
  }

  function handleUpdateLineQuantity(productCode: string, nextQuantity: number): void {
    setBasketLines((prev) =>
      prev.map((line) =>
        line.productCode === productCode ? { ...line, quantity: nextQuantity } : line,
      ),
    );
  }

  function handleRemoveBasketLine(productCode: string): void {
    setBasketLines((prev) => prev.filter((line) => line.productCode !== productCode));
  }

  function handleClearBasket(): void {
    setBasketLines([]);
    setBasketEpoch((prev) => prev + 1);
  }

  async function recordOrderMutation(
    announcement: string,
    orderNumber: string,
    kind: CompletedOrderMutation['kind'],
  ): Promise<void> {
    setStatusNotice(announcement);
    const next = refreshVersionRef.current + 1;
    refreshVersionRef.current = next;
    setRefreshVersion(next);
    setCompletedMutation({ orderNumber, kind, version: next });
    await queryClient.invalidateQueries({ queryKey: ['storefront-customer-orders'] });
    await queryClient.invalidateQueries({ queryKey: ['storefront-order-detail'] });
  }

  async function handleOrderPlaced(
    placed: PlacedOrderResponse,
    announcement: string,
  ): Promise<void> {
    setBasketLines([]);
    setBasketEpoch((prev) => prev + 1);
    setRecentlyPlacedOrder(placed);
    navigateToSection('orders', placed.order_number);
    await recordOrderMutation(announcement, placed.order_number, 'placed');
  }

  function handleRefreshWorkspace(): void {
    const next = refreshVersionRef.current + 1;
    refreshVersionRef.current = next;
    setRefreshVersion(next);
  }

  const nextThemeMode = resolvedMode === 'dark' ? 'light' : 'dark';
  const themeButtonLabel =
    resolvedMode === 'dark' ? 'Switch to light theme' : 'Switch to dark theme';

  const themeToggleButton = (
    <Button
      variant="outline"
      size="sm"
      aria-label={themeButtonLabel}
      onClick={() => {
        writePersistedThemeMode(nextThemeMode);
        setModePreference(nextThemeMode);
      }}
    >
      {resolvedMode === 'dark' ? (
        <Sun className="h-4 w-4" aria-hidden="true" />
      ) : (
        <Moon className="h-4 w-4" aria-hidden="true" />
      )}
      <span>{themeButtonLabel}</span>
    </Button>
  );

  if (sessionState === 'checking') {
    return (
      <AppShell
        brand="The Shop · Fresh Produce & Pantry"
        navItems={[]}
        headerActions={themeToggleButton}
      >
        <div role="status" aria-label="Checking active session" className="space-y-4">
          <Skeleton className="h-8 w-64" />
          <Skeleton className="h-48 w-full" />
        </div>
      </AppShell>
    );
  }

  if (sessionState === 'unauthenticated' || !session) {
    return (
      <AppShell
        brand="The Shop · Fresh Produce & Pantry"
        navItems={[]}
        headerActions={themeToggleButton}
      >
        <div className="mx-auto flex max-w-xl flex-col gap-6 py-6">
          <PageHeader
            eyebrow="Customer Storefront · Atelier Market"
            title="Sign in to The Shop"
            description="Sign in with your customer account to browse today's seasonal harvest, place next-day delivery orders before the 20:00 cut-off, and track your deliveries."
          />

          {authProblem ? (
            <ProblemBanner
              problem={authProblem}
              heading={
                authProblem.uiKind === 'session-expired'
                  ? 'Session expired'
                  : authProblem.code === 'not-authorised' ||
                      authProblem.code === 'credential-required'
                    ? authProblem.title
                    : 'Sign-in refused'
              }
              onDismiss={() => setAuthProblem(null)}
            />
          ) : null}

          <Card>
            <CardHeader>
              <CardTitle>Single Sign-On</CardTitle>
              <CardDescription>
                Continue through the customer identity provider using OpenID Connect.
              </CardDescription>
            </CardHeader>
            <CardContent>
              <a
                href="/auth/login?return_to=%2F"
                className={buttonVariants({ variant: 'primary' })}
              >
                <ShieldCheck className="h-4 w-4" aria-hidden="true" />
                <span>Sign in with Single Sign-On</span>
              </a>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>Customer Token Exchange</CardTitle>
              <CardDescription>
                Exchange a verified customer JWT for an HttpOnly storefront session cookie.
              </CardDescription>
            </CardHeader>
            <CardContent>
              <form
                onSubmit={(e) => {
                  void handleTokenSignIn(e);
                }}
                noValidate
                className="flex flex-col gap-4"
              >
                <FormField label="Customer access token">
                  {(controlProps) => (
                    <Input
                      {...controlProps}
                      type="password"
                      value={tokenInput}
                      onChange={(e) => setTokenInput(e.target.value)}
                      placeholder="Paste signed customer token..."
                      autoComplete="off"
                      disabled={signingIn}
                    />
                  )}
                </FormField>

                <div className="flex justify-end">
                  <Button type="submit" variant="secondary" disabled={signingIn}>
                    <KeyRound className="h-4 w-4" aria-hidden="true" />
                    <span>
                      {signingIn ? 'Verifying credential...' : 'Sign in with customer token'}
                    </span>
                  </Button>
                </div>
              </form>
            </CardContent>
          </Card>
        </div>
      </AppShell>
    );
  }

  return (
    <AppShell
      brand="The Shop · Fresh Produce & Pantry"
      navItems={[
        {
          id: 'shop',
          label: 'Catalogue & Basket',
          href: '/',
          active: activeSection === 'shop',
          badge: basketLines.length > 0 ? String(basketLines.length) : undefined,
          onSelect: () => navigateToSection('shop'),
        },
        {
          id: 'orders',
          label: 'My Orders',
          href: '/orders',
          active: activeSection === 'orders',
          onSelect: () => navigateToSection('orders', selectedOrderNumber),
        },
      ]}
      headerActions={
        <div className="flex flex-wrap items-center gap-2">
          <Badge tone="info" aria-label="Authenticated principal">
            {session.role} · {session.sub}
            {session.email ? ` (${session.email})` : ''}
          </Badge>
          {themeToggleButton}
          <Button
            variant="outline"
            size="sm"
            disabled={signingOut}
            onClick={() => {
              void handleSignOut();
            }}
          >
            <LogOut className="h-4 w-4" aria-hidden="true" />
            <span>{signingOut ? 'Signing out...' : 'Sign out'}</span>
          </Button>
        </div>
      }
    >
      <PageHeader
        eyebrow={
          activeSection === 'shop'
            ? 'Seasonal Harvest · Fresh Produce & Pantry'
            : 'Personal Deliveries · Order Tracking & Support'
        }
        title={activeSection === 'shop' ? 'Catalogue & Basket' : 'My Orders'}
        description={
          activeSection === 'shop'
            ? 'Browse currently offered weighed produce and unit pantry goods, review exact +10% weighed tolerance pricing, and place delivery orders before the 20:00 Europe/London cut-off.'
            : 'Inspect your orders across every stage, authorize payments, cancel before cut-off at €0.00 charge, or request partial line refunds within 48 hours of delivery.'
        }
        actions={
          <Button variant="secondary" onClick={handleRefreshWorkspace}>
            <RefreshCw className="h-4 w-4" aria-hidden="true" />
            <span>{activeSection === 'shop' ? 'Refresh catalogue' : 'Refresh orders'}</span>
          </Button>
        }
      />

      {authProblem ? (
        <ProblemBanner
          problem={authProblem}
          heading={
            authProblem.uiKind === 'csrf-resynced' ? authProblem.title : 'Session action refused'
          }
          onRetry={
            authProblem.code === 'csrf-rejected'
              ? () => {
                  void handleSignOut();
                }
              : undefined
          }
          retryLabel={authProblem.code === 'csrf-rejected' ? 'Retry sign out' : 'Retry'}
          onDismiss={() => setAuthProblem(null)}
          className="mb-4"
        />
      ) : null}

      {statusNotice ? (
        <div
          role="status"
          aria-live="polite"
          className="mb-4 flex flex-wrap items-center justify-between gap-3 rounded-surface border border-border-strong bg-surface px-4 py-3 text-sm text-surface-foreground shadow-surface"
        >
          <div className="flex items-center gap-2.5">
            <CheckCircle2 className="h-4 w-4 shrink-0 text-success" aria-hidden="true" />
            <span className="font-medium text-foreground">{statusNotice}</span>
          </div>
          <Button variant="ghost" size="sm" onClick={() => setStatusNotice(null)}>
            Dismiss notice
          </Button>
        </div>
      ) : null}

      {activeSection === 'shop' ? (
        <div className="grid grid-cols-1 gap-6 xl:grid-cols-12">
          <div className="xl:col-span-7">
            <BrowseCatalogue
              api={api}
              refreshVersion={refreshVersion}
              basketLines={basketLines}
              onAddToBasket={handleAddToBasket}
              onSessionExpired={handleSessionExpired}
            />
          </div>
          <div className="xl:col-span-5">
            <PlaceOrderPanel
              api={api}
              basketLines={basketLines}
              basketEpoch={basketEpoch}
              defaultDeliveryDate={defaultDeliveryDate}
              onUpdateLineQuantity={handleUpdateLineQuantity}
              onRemoveLine={handleRemoveBasketLine}
              onClearBasket={handleClearBasket}
              onSessionExpired={handleSessionExpired}
              onCsrfRejected={handleCsrfRejected}
              onOrderPlaced={handleOrderPlaced}
            />
          </div>
        </div>
      ) : (
        <OrderTracking
          api={api}
          refreshVersion={refreshVersion}
          selectedOrderNumber={selectedOrderNumber}
          recentlyPlacedOrder={recentlyPlacedOrder}
          completedMutation={completedMutation}
          onSelectOrderNumber={handleSelectOrderNumber}
          onSelectPayOrder={(target, trigger) =>
            setPayDialogState({ target, trigger: trigger ?? null })
          }
          onSelectCancelOrder={(target, trigger) =>
            setCancelDialogState({ target, trigger: trigger ?? null })
          }
          onSelectRequestRefund={(order, trigger) =>
            setRefundDialogState({ target: order, trigger: trigger ?? null })
          }
          onSessionExpired={handleSessionExpired}
        />
      )}

      <PayOrderDialog
        api={api}
        order={payDialogState?.target ?? null}
        returnFocusTo={payDialogState?.trigger ?? null}
        paymentPendingMaxAutoRetries={paymentPendingMaxAutoRetries}
        paymentPendingRetryDelayMs={paymentPendingRetryDelayMs}
        orderSyncMaxPolls={orderSyncMaxPolls}
        orderSyncPollDelayMs={orderSyncPollDelayMs}
        onClose={() => setPayDialogState(null)}
        onSessionExpired={handleSessionExpired}
        onCsrfRejected={handleCsrfRejected}
        onPaymentAuthorized={async (msg, orderNumber) => {
          setRecentlyPlacedOrder((prev) => (prev?.order_number === orderNumber ? null : prev));
          await recordOrderMutation(msg, orderNumber, 'paid');
        }}
      />

      <CancelOrderDialog
        api={api}
        order={cancelDialogState?.target ?? null}
        returnFocusTo={cancelDialogState?.trigger ?? null}
        onClose={() => setCancelDialogState(null)}
        onSessionExpired={handleSessionExpired}
        onCsrfRejected={handleCsrfRejected}
        onOrderCancelled={async (msg, orderNumber) => {
          setRecentlyPlacedOrder((prev) => (prev?.order_number === orderNumber ? null : prev));
          await recordOrderMutation(msg, orderNumber, 'cancelled');
        }}
      />

      <RequestRefundDialog
        api={api}
        order={refundDialogState?.target ?? null}
        returnFocusTo={refundDialogState?.trigger ?? null}
        onClose={() => setRefundDialogState(null)}
        onSessionExpired={handleSessionExpired}
        onCsrfRejected={handleCsrfRejected}
        onRefundRequested={async (msg, orderNumber) => {
          await recordOrderMutation(msg, orderNumber, 'refunded');
        }}
      />
    </AppShell>
  );
}
