// @implements UC-009, BR-ORD-021, BR-GEN-001
import { useEffect, useMemo, useRef, useState, type FormEvent } from 'react';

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
  ProblemBanner,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@kit/ui';
import { RotateCcw } from 'lucide-react';

import {
  isCsrfRejectionProblem,
  isRetryableMutationProblem,
  toStructuredProblem,
  type LineRefundRequestWire,
  type OrderViewResponse,
  type PortalUiProblem,
  type StorefrontApiClient,
} from '../../lib/api.js';
import { createRequestIdempotencyKey } from '../../lib/idempotency.js';
import { formatEuroCents, type LineRefundReason } from '../../lib/pricing.js';
import type { CsrfResyncOutcome } from '../place-order/PlaceOrderPanel.js';

export interface RequestRefundDialogProps {
  readonly api: StorefrontApiClient;
  readonly order: OrderViewResponse | null;
  readonly returnFocusTo?: HTMLElement | null;
  readonly onClose: () => void;
  readonly onSessionExpired: () => Promise<void>;
  readonly onCsrfRejected: () => Promise<CsrfResyncOutcome>;
  readonly onRefundRequested: (
    announcement: string,
    orderNumber: string,
  ) => Promise<void> | void;
}

const VALID_REFUND_REASONS = new Set<string>(['damaged', 'poor-quality', 'wrong-product']);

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

export function RequestRefundDialog({
  api,
  order,
  returnFocusTo,
  onClose,
  onSessionExpired,
  onCsrfRejected,
  onRefundRequested,
}: RequestRefundDialogProps) {
  const [selectedProductCode, setSelectedProductCode] = useState('');
  const [reasonDraft, setReasonDraft] = useState<LineRefundReason | ''>('');
  const [lineFieldError, setLineFieldError] = useState<string | null>(null);
  const [reasonFieldError, setReasonFieldError] = useState<string | null>(null);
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

  const refundedLineCodes = useMemo(() => {
    const codes = new Set<string>();
    for (const ref of order?.refunds ?? []) {
      if (ref.cause === 'line-refund' && ref.product_code) {
        codes.add(ref.product_code);
      }
    }
    return codes;
  }, [order]);

  const targetOrderKey = order ? order.order_number : null;

  useEffect(() => {
    activeEpochRef.current += 1;
    idempotencyRef.current = null;
    closeIntentRef.current = 'cancel';

    const lines = order?.lines ?? [];
    const firstEligible = lines.find(
      (l) => (l.final_amount_cents ?? 0) > 0 && !refundedLineCodes.has(l.product_code),
    );
    setSelectedProductCode(firstEligible?.product_code ?? lines[0]?.product_code ?? '');
    // Strictly empty initial reason — never preselected by default
    setReasonDraft('');
    setLineFieldError(null);
    setReasonFieldError(null);
    setSubmitProblem(null);
    setSubmitting(false);

    return () => {
      activeEpochRef.current += 1;
    };
  }, [targetOrderKey, refundedLineCodes, order]);

  async function executeRefundRequest(): Promise<void> {
    if (!order || submitting) {
      return;
    }
    const currentOrder = order;
    let hasValidationError = false;

    if (!selectedProductCode.trim()) {
      setLineFieldError('Select an order line to refund.');
      hasValidationError = true;
    } else {
      setLineFieldError(null);
    }

    if (!VALID_REFUND_REASONS.has(reasonDraft)) {
      setReasonFieldError('Select a refund reason before submitting your request.');
      hasValidationError = true;
    } else {
      setReasonFieldError(null);
    }

    if (hasValidationError) {
      return;
    }

    const payload: LineRefundRequestWire = {
      product_code: selectedProductCode,
      reason: reasonDraft as LineRefundReason,
    };
    const fingerprint = JSON.stringify({
      orderNumber: currentOrder.order_number,
      payload,
    });
    if (!idempotencyRef.current || idempotencyRef.current.fingerprint !== fingerprint) {
      idempotencyRef.current = {
        fingerprint,
        key: createRequestIdempotencyKey(`refund-${currentOrder.order_number}`),
      };
    }

    const activeKey = idempotencyRef.current.key;
    const epoch = activeEpochRef.current;

    setSubmitting(true);
    setSubmitProblem(null);

    try {
      const granted = await api.requestLineRefund(
        currentOrder.order_number,
        payload,
        activeKey,
      );
      if (epoch !== activeEpochRef.current) {
        return;
      }
      idempotencyRef.current = null;
      const announcement = `Granted line refund ${granted.reference} of ${formatEuroCents(granted.amount_cents)} for ${granted.product_code ?? payload.product_code} (${granted.stage}).`;
      closeIntentRef.current = 'completed';
      onClose();
      await onRefundRequested(announcement, currentOrder.order_number);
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
              'Your storefront security token was refreshed from the active session. Activate Retry to submit this line refund with the same request key.',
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
    void executeRefundRequest();
  }

  const selectedLine = order?.lines.find((l) => l.product_code === selectedProductCode) ?? null;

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
            ord ? [`Request line refund for ${ord}`] : [],
          );
        }}
      >
        <DialogHeader>
          <DialogTitle>Request line refund · {order?.order_number ?? ''}</DialogTitle>
          <DialogDescription>
            Available within 48 hours of delivery for charged order lines that arrived damaged,
            poor quality, or as the wrong product.
          </DialogDescription>
        </DialogHeader>

        {order ? (
          <form onSubmit={handleFormSubmit} noValidate className="flex flex-col gap-4">
            {selectedLine ? (
              <div className="flex flex-wrap items-center justify-between gap-2 rounded-control border border-border bg-muted px-3.5 py-2.5 text-sm">
                <div className="flex flex-col">
                  <span className="font-medium text-foreground">{selectedLine.product_name}</span>
                  <span className="font-mono text-xs text-muted-foreground">
                    {selectedLine.product_code}
                  </span>
                </div>
                <Badge tone="info">
                  Finalized amount{' '}
                  {formatEuroCents(
                    selectedLine.final_amount_cents ?? selectedLine.estimated_amount_cents,
                  )}
                </Badge>
              </div>
            ) : null}

            {submitProblem ? (
              <ProblemBanner
                problem={submitProblem}
                heading={
                  submitProblem.uiKind === 'csrf-resynced'
                    ? submitProblem.title
                    : 'Line refund refused'
                }
                onRetry={
                  isRetryableMutationProblem(submitProblem)
                    ? () => {
                        void executeRefundRequest();
                      }
                    : undefined
                }
                onDismiss={() => setSubmitProblem(null)}
              />
            ) : null}

            <FormField label="Order line" error={lineFieldError ?? undefined}>
              {(controlProps) => (
                <Select
                  value={selectedProductCode}
                  disabled={submitting}
                  onValueChange={(val) => {
                    idempotencyRef.current = null;
                    setSelectedProductCode(val);
                    setLineFieldError(null);
                  }}
                >
                  <SelectTrigger
                    id={controlProps.id}
                    aria-describedby={controlProps['aria-describedby']}
                    aria-invalid={controlProps['aria-invalid']}
                  >
                    <SelectValue placeholder="Select order line..." />
                  </SelectTrigger>
                  <SelectContent>
                    {order.lines.map((line) => {
                      const amt = line.final_amount_cents ?? line.estimated_amount_cents;
                      const isRefunded = refundedLineCodes.has(line.product_code);
                      return (
                        <SelectItem key={line.product_code} value={line.product_code}>
                          {line.product_name} ({line.product_code}) · {formatEuroCents(amt)}
                          {isRefunded ? ' · already refunded' : ''}
                        </SelectItem>
                      );
                    })}
                  </SelectContent>
                </Select>
              )}
            </FormField>

            <FormField label="Refund reason" error={reasonFieldError ?? undefined}>
              {(controlProps) => (
                <Select
                  value={reasonDraft}
                  disabled={submitting}
                  onValueChange={(val) => {
                    idempotencyRef.current = null;
                    setReasonDraft(val as LineRefundReason);
                    setReasonFieldError(null);
                  }}
                >
                  <SelectTrigger
                    id={controlProps.id}
                    aria-describedby={controlProps['aria-describedby']}
                    aria-invalid={controlProps['aria-invalid']}
                  >
                    <SelectValue placeholder="Select refund reason..." />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="damaged">Damaged item</SelectItem>
                    <SelectItem value="poor-quality">Poor quality</SelectItem>
                    <SelectItem value="wrong-product">Wrong product</SelectItem>
                  </SelectContent>
                </Select>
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
                <RotateCcw className="h-4 w-4" aria-hidden="true" />
                <span>{submitting ? 'Submitting refund...' : 'Submit refund request'}</span>
              </Button>
            </DialogFooter>
          </form>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
