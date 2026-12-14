// @implements UC-005, ADR-0013, ADR-0014, FR-GEN-001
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
import { CheckCircle2, KeyRound, LogOut, Moon, RefreshCw, ShieldCheck, Sun } from 'lucide-react';

import {
  createPickingApiClient,
  toStructuredProblem,
  type BffSessionResponse,
  type PickingApiClient,
  type PickingListShipmentItem,
  type PortalUiProblem,
} from '../../lib/api.js';
import { PickingList } from '../picking-list/PickingList.js';
import {
  RecordPickingDialog,
  type CsrfResyncOutcome,
} from '../record-picking/RecordPickingDialog.js';

interface ControlledPickingDialogState {
  readonly shipment: PickingListShipmentItem;
  readonly trigger: HTMLElement | null;
}

export interface PickingWorkspaceProps {
  readonly apiClient?: PickingApiClient;
}

export function PickingWorkspace({ apiClient }: PickingWorkspaceProps) {
  const defaultClient = useMemo(() => createPickingApiClient(), []);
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

  const refreshVersionRef = useRef(0);
  const [refreshVersion, setRefreshVersion] = useState(0);
  const [completedMutationVersion, setCompletedMutationVersion] = useState(0);
  const [statusNotice, setStatusNotice] = useState<string | null>(null);
  const [pickingDialogState, setPickingDialogState] = useState<ControlledPickingDialogState | null>(
    null,
  );

  const clearAuthenticatedWorkspaceState = useCallback(
    async (signInBanner: PortalUiProblem | null): Promise<void> => {
      api.setCsrfToken(null);
      await queryClient.cancelQueries({ queryKey: ['warehouse-picking-list'] });
      queryClient.removeQueries({ queryKey: ['warehouse-picking-list'] });
      setSession(null);
      setStatusNotice(null);
      setPickingDialogState(null);
      setCompletedMutationVersion(0);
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
        detail: 'Your warehouse picking session expired. Sign in again to continue.',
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
          detail: 'Enter a valid picker operator token before signing in.',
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

  async function handlePickingRecorded(announcement: string): Promise<void> {
    setStatusNotice(announcement);
    const next = refreshVersionRef.current + 1;
    refreshVersionRef.current = next;
    setRefreshVersion(next);
    setCompletedMutationVersion(next);
    await queryClient.invalidateQueries({ queryKey: ['warehouse-picking-list'] });
  }

  function handleRefreshQueue(): void {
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
        brand="The Shop · Warehouse Picking"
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
        brand="The Shop · Warehouse Picking"
        navItems={[]}
        headerActions={themeToggleButton}
      >
        <div className="mx-auto flex max-w-xl flex-col gap-6 py-6">
          <PageHeader
            eyebrow="Actor Portal · Tactile Warehouse Terminal"
            title="Sign in to Warehouse Picking"
            description="Authenticate with a verified picker session to inspect eligible post-cut-off orders and record physical picking quantities."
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
                href="/auth/login?return_to=%2Fpicking"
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
                Exchange a verified picker operator JWT for an HttpOnly portal session cookie.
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
                      placeholder="Paste signed picker token..."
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
      brand="The Shop · Warehouse Picking"
      navItems={[
        {
          id: 'picking',
          label: 'Picking Queue',
          href: '/picking',
          active: true,
          onSelect: () => {
            if (typeof window !== 'undefined' && window.location.pathname !== '/picking') {
              window.history.pushState({}, '', '/picking');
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
        eyebrow="Shipping Context · Warehouse Fulfillment"
        title="Picking Queue"
        description="Awaiting-picking shipments whose order cut-off has passed, ordered by earliest delivery date with +10% weight limits for weighed produce."
        actions={
          <Button variant="secondary" onClick={handleRefreshQueue}>
            <RefreshCw className="h-4 w-4" aria-hidden="true" />
            <span>Refresh queue</span>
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

      <PickingList
        api={api}
        refreshVersion={refreshVersion}
        completedMutationVersion={completedMutationVersion}
        onSessionExpired={handleSessionExpired}
        onSelectRecordPicking={(shipment, triggerElement) =>
          setPickingDialogState({ shipment, trigger: triggerElement ?? null })
        }
      />

      <RecordPickingDialog
        api={api}
        shipment={pickingDialogState?.shipment ?? null}
        returnFocusTo={pickingDialogState?.trigger ?? null}
        onClose={() => setPickingDialogState(null)}
        onSessionExpired={handleSessionExpired}
        onCsrfRejected={handleCsrfRejected}
        onPickingRecorded={async (msg) => {
          await handlePickingRecorded(msg);
        }}
      />
    </AppShell>
  );
}
