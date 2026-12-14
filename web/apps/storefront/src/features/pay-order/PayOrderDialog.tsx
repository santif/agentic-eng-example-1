// @implements UC-002, BR-BIL-001, BR-BIL-002, BR-ORD-017, BR-GEN-001
import { useEffect, useRef, useState, type FormEvent } from 'react';

import { normalizeProblemPayload } from '@kit/http';
import {
  Badge,
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FormField,
  Input,
  ProblemBanner,
} from '@kit/ui';
import { CreditCard } from 'lucide-react';

import {
  isCsrfRejectionProblem,
  isRetryableMutationProblem,
  toStructuredProblem,
  type AttemptStatusResponse,
  type PaymentAttemptRequestWire,
  type PortalUiProblem,
  type StorefrontApiClient,
} from '../../lib/api.js';
import { createRequestIdempotencyKey } from '../../lib/idempotency.js';
import { formatEuroCents, hasVisibleUnicodeChars } from '../../lib/pricing.js';
import type { CsrfResyncOutcome } from '../place-order/PlaceOrderPanel.js';

export interface PayOrderTarget {
  readonly order_number: string;
  readonly estimated_total_cents: number;
  readonly maximum_total_cents: number;
  readonly order_cut_off: string;
}

export interface PayOrderDialogProps {
  readonly api: StorefrontApiClient;
  readonly order: PayOrderTarget | null;
  readonly returnFocusTo?: HTMLElement | null;
  readonly paymentPendingMaxAutoRetries?: number;
  readonly paymentPendingRetryDelayMs?: number;
  readonly orderSyncMaxPolls?: number;
  readonly orderSyncPollDelayMs?: number;
  readonly onClose: () => void;
  readonly onSessionExpired: () => Promise<void>;
  readonly onCsrfRejected: () => Promise<CsrfResyncOutcome>;
  readonly onPaymentAuthorized: (
    announcement: string,
    orderNumber: string,
  ) => Promise<void> | void;
}

function abortableDelay(delayMs: number, signal: AbortSignal): Promise<void> {
  if (delayMs <= 0 || signal.aborted) {
    return Promise.resolve();
  }
  return new Promise((resolve) => {
    const onAbort = () => {
      clearTimeout(timer);
      resolve();
    };
    const timer = setTimeout(() => {
      signal.removeEventListener('abort', onAbort);
      resolve();
    }, delayMs);
    signal.addEventListener('abort', onAbort, { once: true });
  });
}

interface PaymentResilienceOutcome {
  readonly attempt: AttemptStatusResponse;
  readonly orderConfirmed: boolean;
}

async function performPaymentAttemptWithOutboxResilience(
  api: StorefrontApiClient,
  orderNumber: string,
  payload: PaymentAttemptRequestWire,
  idempotencyKey: string,
  maxAutoRetries: number,
  retryDelayMs: number,
  syncMaxPolls: number,
  syncPollDelayMs: number,
  signal: AbortSignal,
): Promise<PaymentResilienceOutcome> {
  let attemptResult: AttemptStatusResponse | null = null;

  for (let attemptIdx = 0; attemptIdx <= maxAutoRetries; attemptIdx += 1) {
    try {
      attemptResult = await api.payForOrder(orderNumber, payload, idempotencyKey);
      break;
    } catch (err) {
      const prob = toStructuredProblem(err);
      if (prob.code === 'payment-pending' && attemptIdx < maxAutoRetries && !signal.aborted) {
        await abortableDelay(retryDelayMs, signal);
        if (signal.aborted) {
          throw err;
        }
        continue;
      }
      throw err;
    }
  }

  const settled = attemptResult!;
  let orderConfirmed = false;
  if (settled.attempt_status === 'authorized' && syncMaxPolls > 0 && !signal.aborted) {
    for (let pollIdx = 0; pollIdx < syncMaxPolls; pollIdx += 1) {
      if (signal.aborted) {
        break;
      }
      try {
        const view = await api.trackOrder(orderNumber);
        if (
          view.stage !== 'awaiting-payment' ||
          view.payment.status === 'authorized' ||
          view.payment.status === 'captured'
        ) {
          orderConfirmed = true;
          break;
        }
      } catch {
        // Ignore transient read projection lag during post-authorization settlement poll
      }
      if (pollIdx + 1 < syncMaxPolls && !signal.aborted) {
        await abortableDelay(syncPollDelayMs, signal);
      }
    }
  }

  return { attempt: settled, orderConfirmed };
}

function restoreControlledDialogFocus(
  triggerElement: HTMLElement | null | undefined,
  fallbackAriaLabels: ReadonlyArray<string>,
): void {
  if (triggerElement && triggerElement.isConnected) {
    triggerElement.focus();
    return;
  }
  if (typeof document === 'undefined' || fallbackAriaLabels.length === 0) {
    return;
  }
  for (const label of fallbackAriaLabels) {
    for (const btn of document.querySelectorAll('button')) {
      if (btn.getAttribute('aria-label') === label) {
        btn.focus();
        return;
      }
    }
  }
}

function focusOrdersWorkspaceLandmark(): void {
  if (typeof document === 'undefined') {
    return;
  }
  const landmark = document.querySelector<HTMLElement>(
    'section[aria-label="Customer orders explorer"]',
  );
  landmark?.focus();
}

export function PayOrderDialog({
  api,
  order,
  returnFocusTo,
  paymentPendingMaxAutoRetries = 8,
  paymentPendingRetryDelayMs = 200,
  orderSyncMaxPolls = 10,
  orderSyncPollDelayMs = 200,
  onClose,
  onSessionExpired,
  onCsrfRejected,
  onPaymentAuthorized,
}: PayOrderDialogProps) {
  const [paymentMethodDraft, setPaymentMethodDraft] = useState('');
  const [methodFieldError, setMethodFieldError] = useState<string | null>(null);
  const [submitProblem, setSubmitProblem] = useState<PortalUiProblem | null>(null);
  const [submitting, setSubmitting] = useState(false);

  const activeEpochRef = useRef(0);
  const abortControllerRef = useRef<AbortController | null>(null);
  const idempotencyRef = useRef<{ fingerprint: string; key: string } | null>(null);
  const closeIntentRef = useRef<'cancel' | 'completed'>('cancel');
  const lastTriggerRef = useRef<HTMLElement | null>(null);
  const lastOrderNumberRef = useRef<string | null>(null);

  if (order) {
    lastOrderNumberRef.current = order.order_number;
    if (returnFocusTo) {
      lastTriggerRef.current = returnFocusTo;
    }
  }

  const targetOrderKey = order ? order.order_number : null;

  useEffect(() => {
    activeEpochRef.current += 1;
    abortControllerRef.current?.abort();
    const controller = new AbortController();
    abortControllerRef.current = controller;
    idempotencyRef.current = null;
    closeIntentRef.current = 'cancel';
    setPaymentMethodDraft('');
    setMethodFieldError(null);
    setSubmitProblem(null);
    setSubmitting(false);

    return () => {
      activeEpochRef.current += 1;
      controller.abort();
    };
  }, [targetOrderKey]);

  async function executePaymentAttempt(): Promise<void> {
    if (!order || submitting) {
      return;
    }
    const currentOrder = order;
    if (!hasVisibleUnicodeChars(paymentMethodDraft)) {
      setMethodFieldError('Enter a payment method identifier before authorizing payment.');
      return;
    }

    setMethodFieldError(null);
    const payload: PaymentAttemptRequestWire = {
      payment_method: paymentMethodDraft,
    };
    const fingerprint = JSON.stringify({
      orderNumber: currentOrder.order_number,
      payload,
    });
    if (!idempotencyRef.current || idempotencyRef.current.fingerprint !== fingerprint) {
      idempotencyRef.current = {
        fingerprint,
        key: createRequestIdempotencyKey(`pay-${currentOrder.order_number}`),
      };
    }

    const activeKey = idempotencyRef.current.key;
    const epoch = activeEpochRef.current;
    const signal = abortControllerRef.current?.signal ?? new AbortController().signal;

    setSubmitting(true);
    setSubmitProblem(null);

    try {
      const outcome = await performPaymentAttemptWithOutboxResilience(
        api,
        currentOrder.order_number,
        payload,
        activeKey,
        paymentPendingMaxAutoRetries,
        paymentPendingRetryDelayMs,
        orderSyncMaxPolls,
        orderSyncPollDelayMs,
        signal,
      );
      if (epoch !== activeEpochRef.current) {
        return;
      }
      const result = outcome.attempt;

      if (result.attempt_status === 'processing') {
        setSubmitProblem({
          ...normalizeProblemPayload(202, {
            code: 'payment-attempt-processing',
            title: 'Payment authorization still processing',
            detail:
              'Your payment attempt is awaiting settlement from the payment provider. Activate Retry to check completion using the same request key.',
          }),
          uiKind: 'payment-processing',
        });
        return;
      }

      if (result.attempt_status === 'declined') {
        idempotencyRef.current = null;
        setSubmitProblem({
          ...normalizeProblemPayload(422, {
            code: 'payment-declined',
            title: 'Payment attempt declined',
            detail: result.decline_reason
              ? `Payment provider declined the attempt (${result.decline_reason}). Enter another payment method and authorize again.`
              : 'Payment provider declined the attempt. Enter another payment method and authorize again.',
          }),
          uiKind: 'payment-declined',
        });
        return;
      }

      idempotencyRef.current = null;
      const authorizedCents = result.authorized_cents ?? currentOrder.maximum_total_cents;
      const announcement = outcome.orderConfirmed
        ? `Authorized ${formatEuroCents(authorizedCents)} for order ${result.order_number}. Order is now confirmed for fulfillment.`
        : `Authorized ${formatEuroCents(authorizedCents)} for order ${result.order_number}. Order confirmation is syncing.`;
      closeIntentRef.current = 'completed';
      onClose();
      await onPaymentAuthorized(announcement, result.order_number);
    } catch (err) {
      if (epoch !== activeEpochRef.current) {
        return;
      }
      const prob = toStructuredProblem(err);

      if (prob.status === 401 || prob.code === 'not-authenticated') {
        idempotencyRef.current = null;
        await onSessionExpired();
        return;
      }

      if (isCsrfRejectionProblem(prob)) {
        const syncOutcome = await onCsrfRejected();
        if (epoch !== activeEpochRef.current) {
          return;
        }
        if (syncOutcome === 'resynced') {
          setSubmitProblem({
            ...prob,
            uiKind: 'csrf-resynced',
            title: 'Session security token synchronized',
            detail:
              'Your storefront security token was refreshed from the active session. Activate Retry to submit this payment authorization with the same request key.',
          });
        } else if (syncOutcome === 'failed') {
          setSubmitProblem(prob);
        }
        return;
      }

      if (!isRetryableMutationProblem(prob)) {
        idempotencyRef.current = null;
      }

      if (prob.code === 'payment-method-blank') {
        setMethodFieldError('Enter a non-blank payment method identifier.');
      }
      setSubmitProblem(prob);
    } finally {
      if (epoch === activeEpochRef.current) {
        setSubmitting(false);
      }
    }
  }

  function handleFormSubmit(event: FormEvent<HTMLFormElement>): void {
    event.preventDefault();
    void executePaymentAttempt();
  }

  return (
    <Dialog
      open={order !== null}
      onOpenChange={(open) => {
        if (!open && !submitting) {
          closeIntentRef.current = 'cancel';
          onClose();
        }
      }}
    >
      <DialogContent
        onEscapeKeyDown={(event) => {
          if (submitting) {
            event.preventDefault();
          }
        }}
        onPointerDownOutside={(event) => {
          if (submitting) {
            event.preventDefault();
          }
        }}
        onInteractOutside={(event) => {
          if (submitting) {
            event.preventDefault();
          }
        }}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          if (closeIntentRef.current === 'completed') {
            focusOrdersWorkspaceLandmark();
            return;
          }
          const ord = lastOrderNumberRef.current;
          restoreControlledDialogFocus(
            lastTriggerRef.current,
            ord ? [`Authorize payment for ${ord}`, `Pay for order ${ord}`] : [],
          );
        }}
      >
        <DialogHeader>
          <DialogTitle>Authorize payment · {order?.order_number ?? ''}</DialogTitle>
          <DialogDescription>
            Authorizes the maximum order ceiling including +10% weighed produce tolerance. You are
            only captured for actual picked weights after warehouse picking.
          </DialogDescription>
        </DialogHeader>

        {order ? (
          <form onSubmit={handleFormSubmit} noValidate className="flex flex-col gap-4">
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-control border border-border bg-muted px-3.5 py-2.5 text-sm">
              <div className="flex flex-col">
                <span className="text-xs text-muted-foreground">Maximum authorization hold</span>
                <span className="font-mono text-base font-semibold tabular-nums text-foreground">
                  {formatEuroCents(order.maximum_total_cents)}
                </span>
              </div>
              <div className="flex flex-col items-end gap-1">
                <Badge tone="info">Estimated {formatEuroCents(order.estimated_total_cents)}</Badge>
                <span className="font-mono text-xs text-muted-foreground">
                  Cut-off {order.order_cut_off}
                </span>
              </div>
            </div>

            {submitProblem ? (
              <ProblemBanner
                problem={submitProblem}
                heading={submitProblem.title}
                onRetry={
                  isRetryableMutationProblem(submitProblem)
                    ? () => {
                        void executePaymentAttempt();
                      }
                    : undefined
                }
                onDismiss={() => setSubmitProblem(null)}
              />
            ) : null}

            <FormField
              label="Payment method"
              description="Payment token or card reference authorized for this order ceiling."
              error={methodFieldError ?? undefined}
            >
              {(controlProps) => (
                <Input
                  {...controlProps}
                  type="text"
                  value={paymentMethodDraft}
                  placeholder="card-visa-4242"
                  autoComplete="off"
                  disabled={submitting || submitProblem?.uiKind === 'payment-processing'}
                  onChange={(e) => {
                    idempotencyRef.current = null;
                    setPaymentMethodDraft(e.target.value);
                    setMethodFieldError(null);
                  }}
                />
              )}
            </FormField>

            <DialogFooter>
              <Button
                type="button"
                variant="outline"
                disabled={submitting}
                onClick={() => {
                  closeIntentRef.current = 'cancel';
                  onClose();
                }}
              >
                Cancel
              </Button>
              <Button type="submit" variant="primary" disabled={submitting}>
                <CreditCard className="h-4 w-4" aria-hidden="true" />
                <span>
                  {submitting ? 'Authorizing payment...' : 'Confirm payment authorization'}
                </span>
              </Button>
            </DialogFooter>
          </form>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
