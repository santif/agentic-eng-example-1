// @implements UC-003, BR-ORD-018, BR-GEN-001
import { useEffect, useRef, useState, type FormEvent } from 'react';

import {
  Badge,
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  ProblemBanner,
} from '@kit/ui';
import { Ban } from 'lucide-react';

import {
  isCsrfRejectionProblem,
  isRetryableMutationProblem,
  toStructuredProblem,
  type PortalUiProblem,
  type StorefrontApiClient,
} from '../../lib/api.js';
import { createRequestIdempotencyKey } from '../../lib/idempotency.js';
import {
  formatCancellationReasonLabel,
  formatOrderStageLabel,
  orderStageBadgeTone,
} from '../../lib/pricing.js';
import type { CsrfResyncOutcome } from '../place-order/PlaceOrderPanel.js';

export interface CancelOrderTarget {
  readonly order_number: string;
  readonly stage: string;
  readonly order_cut_off: string;
}

export interface CancelOrderDialogProps {
  readonly api: StorefrontApiClient;
  readonly order: CancelOrderTarget | null;
  readonly returnFocusTo?: HTMLElement | null;
  readonly onClose: () => void;
  readonly onSessionExpired: () => Promise<void>;
  readonly onCsrfRejected: () => Promise<CsrfResyncOutcome>;
  readonly onOrderCancelled: (
    announcement: string,
    orderNumber: string,
  ) => Promise<void> | void;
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

export function CancelOrderDialog({
  api,
  order,
  returnFocusTo,
  onClose,
  onSessionExpired,
  onCsrfRejected,
  onOrderCancelled,
}: CancelOrderDialogProps) {
  const [submitProblem, setSubmitProblem] = useState<PortalUiProblem | null>(null);
  const [submitting, setSubmitting] = useState(false);

  const activeEpochRef = useRef(0);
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
    idempotencyRef.current = null;
    closeIntentRef.current = 'cancel';
    setSubmitProblem(null);
    setSubmitting(false);

    return () => {
      activeEpochRef.current += 1;
    };
  }, [targetOrderKey]);

  async function executeCancellation(): Promise<void> {
    if (!order || submitting) {
      return;
    }
    const currentOrder = order;
    const fingerprint = JSON.stringify({ orderNumber: currentOrder.order_number });
    if (!idempotencyRef.current || idempotencyRef.current.fingerprint !== fingerprint) {
      idempotencyRef.current = {
        fingerprint,
        key: createRequestIdempotencyKey(`cancel-${currentOrder.order_number}`),
      };
    }

    const activeKey = idempotencyRef.current.key;
    const epoch = activeEpochRef.current;

    setSubmitting(true);
    setSubmitProblem(null);

    try {
      const cancelled = await api.cancelOrder(currentOrder.order_number, activeKey);
      if (epoch !== activeEpochRef.current) {
        return;
      }
      idempotencyRef.current = null;
      const announcement = `Cancelled order ${cancelled.order_number} (${formatCancellationReasonLabel(cancelled.cancellation_reason)}, €0.00 charged).`;
      closeIntentRef.current = 'completed';
      onClose();
      await onOrderCancelled(announcement, cancelled.order_number);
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
              'Your storefront security token was refreshed from the active session. Activate Retry to confirm cancellation with the same request key.',
          });
        } else if (syncOutcome === 'failed') {
          setSubmitProblem(prob);
        }
        return;
      }

      if (!isRetryableMutationProblem(prob)) {
        idempotencyRef.current = null;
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
    void executeCancellation();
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
            ord ? [`Cancel order ${ord}`, `Cancel this order ${ord}`] : [],
          );
        }}
      >
        <DialogHeader>
          <DialogTitle>Cancel order · {order?.order_number ?? ''}</DialogTitle>
          <DialogDescription>
            Cancelling before the 20:00 Shop-time order cut-off closes this order at €0.00 charge
            and releases any active payment authorization.
          </DialogDescription>
        </DialogHeader>

        {order ? (
          <form onSubmit={handleFormSubmit} noValidate className="flex flex-col gap-4">
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-control border border-border bg-muted px-3.5 py-2.5 text-sm">
              <div className="flex items-center gap-2">
                <span className="font-mono font-semibold text-foreground">
                  {order.order_number}
                </span>
                <Badge tone={orderStageBadgeTone(order.stage)}>
                  {formatOrderStageLabel(order.stage)}
                </Badge>
              </div>
              <div className="flex flex-col items-end">
                <span className="font-mono text-xs font-semibold text-foreground">
                  Cancellation charge: €0.00
                </span>
                <span className="font-mono text-xs text-muted-foreground">
                  Cut-off {order.order_cut_off}
                </span>
              </div>
            </div>

            {submitProblem ? (
              <ProblemBanner
                problem={submitProblem}
                heading={
                  submitProblem.uiKind === 'csrf-resynced'
                    ? submitProblem.title
                    : 'Order cancellation refused'
                }
                onRetry={
                  isRetryableMutationProblem(submitProblem)
                    ? () => {
                        void executeCancellation();
                      }
                    : undefined
                }
                onDismiss={() => setSubmitProblem(null)}
              />
            ) : null}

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
                Keep order
              </Button>
              <Button type="submit" variant="danger" disabled={submitting}>
                <Ban className="h-4 w-4" aria-hidden="true" />
                <span>{submitting ? 'Cancelling order...' : 'Confirm cancellation'}</span>
              </Button>
            </DialogFooter>
          </form>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
