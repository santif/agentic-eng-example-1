// @implements UC-015, ADR-0013, ADR-0014, FR-GEN-001
import { useCallback, useEffect, useMemo, useState, type FormEvent } from 'react';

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
import { CheckCircle2, KeyRound, LogOut, Moon, ShieldCheck, Sun } from 'lucide-react';

import {
  createMerchandisingApiClient,
  toStructuredProblem,
  type BffSessionResponse,
  type CatalogueProductItem,
  type MerchandisingApiClient,
  type PortalUiProblem,
} from '../../lib/api.js';
import { AddProductDialog, type CsrfResyncOutcome } from '../add-product/AddProductDialog.js';
import { CatalogueList } from '../catalogue-list/CatalogueList.js';
import {
  ChangeOfferStatusDialog,
  UpdateProductPriceDialog,
} from '../manage-product/ManageProductDialogs.js';

interface ControlledProductDialogState {
  readonly product: CatalogueProductItem;
  readonly trigger: HTMLElement | null;
}

export interface MerchandisingWorkspaceProps {
  readonly apiClient?: MerchandisingApiClient;
}

export function MerchandisingWorkspace({ apiClient }: MerchandisingWorkspaceProps) {
  const defaultClient = useMemo(() => createMerchandisingApiClient(), []);
  const api = apiClient ?? defaultClient;
  const queryClient = useQueryClient();
  const { resolvedMode, setModePreference } = useDesignSystem();

  const [sessionState, setSessionState] = useState<'checking' | 'unauthenticated' | 'authenticated'>(
    'checking',
  );
  const [session, setSession] = useState<BffSessionResponse | null>(null);
  const [authProblem, setAuthProblem] = useState<PortalUiProblem | null>(null);
  const [tokenInput, setTokenInput] = useState('');
  const [signingIn, setSigningIn] = useState(false);
  const [signingOut, setSigningOut] = useState(false);

  const [refreshVersion, setRefreshVersion] = useState(0);
  const [statusNotice, setStatusNotice] = useState<string | null>(null);
  const [priceDialogState, setPriceDialogState] = useState<ControlledProductDialogState | null>(
    null,
  );
  const [offerDialogState, setOfferDialogState] = useState<ControlledProductDialogState | null>(
    null,
  );

  const clearAuthenticatedWorkspaceState = useCallback(
    async (signInBanner: PortalUiProblem | null): Promise<void> => {
      api.setCsrfToken(null);
      await queryClient.cancelQueries({ queryKey: ['merchandising-catalogue-products'] });
      queryClient.removeQueries({ queryKey: ['merchandising-catalogue-products'] });
      setSession(null);
      setStatusNotice(null);
      setPriceDialogState(null);
      setOfferDialogState(null);
      setAuthProblem(signInBanner);
      setSessionState('unauthenticated');
    },
    [api, queryClient],
  );

  const handleSessionExpired = useCallback(async (): Promise<void> => {
    await clearAuthenticatedWorkspaceState({
      ...normalizeProblemPayload(401, {
        code: 'not-authenticated',
        title: 'Session expired',
        detail: 'Your merchandising session expired. Sign in again to continue.',
      }),
      uiKind: 'session-expired',
    });
  }, [clearAuthenticatedWorkspaceState]);

  const handleCsrfRejected = useCallback(async (): Promise<CsrfResyncOutcome> => {
    try {
      const refreshed = await api.getBffSession();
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
        setSession(activeSession);
        setAuthProblem(null);
        setSessionState('authenticated');
      })
      .catch((err) => {
        if (cancelled) {
          return;
        }
        api.setCsrfToken(null);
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
          title: 'Operator credential required',
          detail: 'Enter a valid merchandiser operator token before signing in.',
        }),
      );
      return;
    }

    setSigningIn(true);
    setAuthProblem(null);
    try {
      const established = await api.exchangeDevBffSession(trimmedToken);
      setTokenInput('');
      setSession(established);
      setStatusNotice(null);
      setSessionState('authenticated');
    } catch (err) {
      api.setCsrfToken(null);
      setAuthProblem(toStructuredProblem(err));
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
      } else if (prob.status === 403 && prob.code === 'csrf-rejected') {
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

  async function handleCatalogueMutated(announcement: string): Promise<void> {
    setStatusNotice(announcement);
    setRefreshVersion((prev) => prev + 1);
    await queryClient.invalidateQueries({ queryKey: ['merchandising-catalogue-products'] });
  }

  const nextThemeMode = resolvedMode === 'dark' ? 'light' : 'dark';
  const themeButtonLabel =
    resolvedMode === 'dark' ? 'Switch to light theme' : 'Switch to dark theme';

  const themeToggleButton = (
    <Button
      variant="outline"
      size="sm"
      aria-label={themeButtonLabel}
      onClick={() => setModePreference(nextThemeMode)}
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
        brand="The Shop · Merchandising"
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
        brand="The Shop · Merchandising"
        navItems={[]}
        headerActions={themeToggleButton}
      >
        <div className="mx-auto flex max-w-xl flex-col gap-6 py-6">
          <PageHeader
            eyebrow="Actor Portal · Ledger Workspace"
            title="Sign in to Merchandising"
            description="Authenticate with a verified merchandiser session to administer product codes, pricing, and offer availability."
          />

          {authProblem ? (
            <ProblemBanner
              problem={authProblem}
              heading={
                authProblem.uiKind === 'session-expired' ? 'Session expired' : 'Sign-in refused'
              }
              onDismiss={() => setAuthProblem(null)}
            />
          ) : null}

          <Card>
            <CardHeader>
              <CardTitle>Single Sign-On</CardTitle>
              <CardDescription>
                Authenticate through the organization identity provider using OpenID Connect.
              </CardDescription>
            </CardHeader>
            <CardContent>
              <a
                href="/auth/login?return_to=%2Fcatalogue"
                className={buttonVariants({ variant: 'primary' })}
              >
                <ShieldCheck className="h-4 w-4" aria-hidden="true" />
                <span>Sign in with Single Sign-On</span>
              </a>
            </CardContent>
          </Card>

          <Card>
            <CardHeader>
              <CardTitle>Operator Token Exchange</CardTitle>
              <CardDescription>
                Exchange a verified merchandiser operator JWT for an HttpOnly portal session cookie.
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
                <FormField label="Operator access token">
                  {(controlProps) => (
                    <Input
                      {...controlProps}
                      type="password"
                      value={tokenInput}
                      onChange={(e) => setTokenInput(e.target.value)}
                      placeholder="Paste signed merchandiser token..."
                      autoComplete="off"
                      disabled={signingIn}
                    />
                  )}
                </FormField>

                <div className="flex justify-end">
                  <Button type="submit" variant="secondary" disabled={signingIn}>
                    <KeyRound className="h-4 w-4" aria-hidden="true" />
                    <span>
                      {signingIn ? 'Verifying credential...' : 'Sign in with operator token'}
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
      brand="The Shop · Merchandising"
      navItems={[
        {
          id: 'catalogue',
          label: 'Catalogue',
          href: '/catalogue',
          active: true,
          onSelect: () => {
            if (typeof window !== 'undefined' && window.location.pathname !== '/catalogue') {
              window.history.pushState({}, '', '/catalogue');
            }
          },
        },
      ]}
      headerActions={
        <div className="flex flex-wrap items-center gap-2">
          <Badge tone="info" aria-label="Authenticated principal">
            {session.role} · {session.sub}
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
        eyebrow="Ordering Context · Catalogue Administration"
        title="Product Catalogue"
        description="Inspect on-offer and withdrawn products, register new items, adjust positive prices, and control storefront availability."
        actions={
          <AddProductDialog
            api={api}
            onSessionExpired={handleSessionExpired}
            onCsrfRejected={handleCsrfRejected}
            onProductAdded={async (msg) => {
              await handleCatalogueMutated(msg);
            }}
          />
        }
      />

      {authProblem ? (
        <ProblemBanner
          problem={authProblem}
          heading={
            authProblem.uiKind === 'csrf-resynced'
              ? authProblem.title
              : 'Session action refused'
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

      <CatalogueList
        api={api}
        refreshVersion={refreshVersion}
        onSessionExpired={handleSessionExpired}
        onSelectUpdatePrice={(product, triggerElement) =>
          setPriceDialogState({ product, trigger: triggerElement ?? null })
        }
        onSelectChangeOfferStatus={(product, triggerElement) =>
          setOfferDialogState({ product, trigger: triggerElement ?? null })
        }
      />

      <UpdateProductPriceDialog
        api={api}
        product={priceDialogState?.product ?? null}
        returnFocusTo={priceDialogState?.trigger ?? null}
        onClose={() => setPriceDialogState(null)}
        onSessionExpired={handleSessionExpired}
        onCsrfRejected={handleCsrfRejected}
        onPriceUpdated={async (msg) => {
          await handleCatalogueMutated(msg);
        }}
      />

      <ChangeOfferStatusDialog
        api={api}
        product={offerDialogState?.product ?? null}
        returnFocusTo={offerDialogState?.trigger ?? null}
        onClose={() => setOfferDialogState(null)}
        onSessionExpired={handleSessionExpired}
        onCsrfRejected={handleCsrfRejected}
        onOfferStatusChanged={async (msg) => {
          await handleCatalogueMutated(msg);
        }}
      />
    </AppShell>
  );
}
