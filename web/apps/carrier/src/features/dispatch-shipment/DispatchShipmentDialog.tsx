// @implements UC-007, BR-SHP-008, BR-SHP-009, BR-SHP-010, BR-SHP-012, BR-SHP-015
import { useEffect, useRef, useState, type FormEvent } from 'react';

import {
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

import {
  isCsrfRejectionProblem,
  toStructuredProblem,
  type CarrierApiClient,
  type CarrierShipmentSummaryItem,
  type PortalUiProblem,
} from '../../lib/api.js';
import {
  formatDeliveryAddressLines,
  formatUtcRfc3339Seconds,
  isTransientRetryableStatus,
  parseUtcRfc3339SecondsDraft,
} from '../../lib/timestamps.js';

export type CsrfResyncOutcome = 'resynced' | 'expired' | 'failed';

export function restoreControlledDialogFocus(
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

export function focusCarrierWorkspaceLandmark(): void {
  if (typeof document === 'undefined') {
    return;
  }
  const landmark = document.querySelector<HTMLElement>(
    'section[aria-label="Carrier shipments explorer"]',
  );
  landmark?.focus();
}

export interface DispatchShipmentDialogProps {
  readonly api: CarrierApiClient;
  readonly shipment: CarrierShipmentSummaryItem | null;
  readonly returnFocusTo?: HTMLElement | null;
  readonly onClose: () => void;
  readonly onDispatched: (announcement: string, orderNumber: string) => void | Promise<void>;
  readonly onSessionExpired?: () => void | Promise<void>;
  readonly onCsrfRejected?: () => Promise<CsrfResyncOutcome>;
}

export function DispatchShipmentDialog({
  api,
  shipment,
  returnFocusTo,
  onClose,
  onDispatched,
  onSessionExpired,
  onCsrfRejected,
}: DispatchShipmentDialogProps) {
  const [trackingDraft, setTrackingDraft] = useState('');
  const [handoverDraft, setHandoverDraft] = useState('');
  const [trackingError, setTrackingError] = useState<string | null>(null);
  const [handoverError, setHandoverError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [problem, setProblem] = useState<PortalUiProblem | null>(null);

  const submissionEpochRef = useRef(0);
  const lastOrderNumberRef = useRef<string | null>(null);
  const lastTriggerRef = useRef<HTMLElement | null>(null);
  const closedAfterMutationSuccessRef = useRef(false);

  useEffect(() => {
    submissionEpochRef.current += 1;
    closedAfterMutationSuccessRef.current = false;
    if (shipment) {
      lastOrderNumberRef.current = shipment.order_number;
      lastTriggerRef.current = returnFocusTo ?? null;
      setTrackingDraft('');
      setHandoverDraft(formatUtcRfc3339Seconds());
    } else {
      setTrackingDraft('');
      setHandoverDraft('');
    }
    setTrackingError(null);
    setHandoverError(null);
    setProblem(null);
    setSubmitting(false);
    return () => {
      submissionEpochRef.current += 1;
    };
  }, [shipment, returnFocusTo]);

  async function submitDispatch(): Promise<void> {
    if (!shipment) {
      return;
    }

    const missingTracking = trackingDraft.trim().length === 0;
    const parsedHandover = parseUtcRfc3339SecondsDraft(handoverDraft, 'Handover timestamp');

    setTrackingError(
      missingTracking ? 'Enter a tracking number before confirming collection.' : null,
    );
    setHandoverError(parsedHandover.valid ? null : parsedHandover.error);

    if (missingTracking || !parsedHandover.valid || parsedHandover.value === null) {
      setProblem(null);
      return;
    }

    const epoch = ++submissionEpochRef.current;
    setSubmitting(true);
    setProblem(null);
    try {
      const confirmed = await api.dispatchShipment(shipment.order_number, {
        // Send trackingDraft verbatim without silent trim so boundary whitespace violations
        // (BR-SHP-009) are faithfully verified rather than silently altered.
        tracking_number: trackingDraft,
        handed_over_at: parsedHandover.value,
      });
      if (epoch !== submissionEpochRef.current) {
        return;
      }
      closedAfterMutationSuccessRef.current = true;
      onClose();
      await onDispatched(
        `Dispatched ${confirmed.order_number} under tracking number ${confirmed.tracking_number}.`,
        confirmed.order_number,
      );
    } catch (err) {
      if (epoch !== submissionEpochRef.current) {
        return;
      }
      const nextProblem = toStructuredProblem(err);
      if (nextProblem.status === 401 || nextProblem.code === 'not-authenticated') {
        onClose();
        await onSessionExpired?.();
        return;
      }
      if (isCsrfRejectionProblem(nextProblem) && onCsrfRejected) {
        const syncOutcome = await onCsrfRejected();
        if (epoch !== submissionEpochRef.current) {
          return;
        }
        if (syncOutcome === 'expired') {
          onClose();
          return;
        }
        if (syncOutcome === 'resynced') {
          setProblem({
            ...nextProblem,
            uiKind: 'csrf-resynced',
            title: 'Session security token synchronized',
            detail:
              'Your session security token was refreshed from the active session. Retry confirming parcel dispatch now.',
          });
          return;
        }
      }
      setProblem(nextProblem);
    } finally {
      if (epoch === submissionEpochRef.current) {
        setSubmitting(false);
      }
    }
  }

  function handleSubmit(event: FormEvent<HTMLFormElement>): void {
    event.preventDefault();
    void submitDispatch();
  }

  const addressSummary = shipment ? formatDeliveryAddressLines(shipment.delivery_address) : null;

  return (
    <Dialog
      open={shipment !== null}
      onOpenChange={(nextOpen) => {
        if (!nextOpen && !submitting) {
          onClose();
        }
      }}
    >
      <DialogContent
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          if (closedAfterMutationSuccessRef.current) {
            closedAfterMutationSuccessRef.current = false;
            focusCarrierWorkspaceLandmark();
            return;
          }
          const ord = lastOrderNumberRef.current;
          restoreControlledDialogFocus(
            lastTriggerRef.current,
            ord ? [`Dispatch shipment for ${ord}`] : [],
          );
        }}
      >
        <DialogHeader>
          <DialogTitle>
            {shipment ? `Dispatch shipment ${shipment.order_number}` : 'Dispatch shipment'}
          </DialogTitle>
          <DialogDescription>
            {shipment && addressSummary
              ? `Delivery ${shipment.delivery_date} · ${addressSummary.recipient}, ${addressSummary.locality}. Assign a permanent, globally unique tracking number.`
              : 'Record parcel collection under a unique tracking number and UTC handover timestamp.'}
          </DialogDescription>
        </DialogHeader>

        {problem ? (
          <ProblemBanner
            problem={problem}
            heading={
              problem.uiKind === 'csrf-resynced'
                ? problem.title
                : 'Unable to confirm parcel dispatch'
            }
            onRetry={
              isTransientRetryableStatus(problem.status) || isCsrfRejectionProblem(problem)
                ? () => {
                    void submitDispatch();
                  }
                : undefined
            }
            onDismiss={() => setProblem(null)}
          />
        ) : null}

        {shipment ? (
          <form onSubmit={handleSubmit} noValidate className="flex flex-col gap-4">
            <FormField
              label="Tracking number"
              description="1 to 64 visible characters (permanent once recorded)."
              error={trackingError ?? undefined}
            >
              {(controlProps) => (
                <Input
                  {...controlProps}
                  type="text"
                  value={trackingDraft}
                  onChange={(e) => {
                    setTrackingDraft(e.target.value);
                    if (trackingError) {
                      setTrackingError(null);
                    }
                  }}
                  placeholder="TRK-1002"
                  autoComplete="off"
                  disabled={submitting}
                />
              )}
            </FormField>

            <div className="flex flex-col gap-2">
              <FormField
                label="Handover timestamp (UTC)"
                description="Whole-second UTC timestamp (YYYY-MM-DDTHH:MM:SSZ) between picking and current Shop time."
                error={handoverError ?? undefined}
              >
                {(controlProps) => (
                  <Input
                    {...controlProps}
                    type="text"
                    value={handoverDraft}
                    onChange={(e) => {
                      setHandoverDraft(e.target.value);
                      if (handoverError) {
                        setHandoverError(null);
                      }
                    }}
                    placeholder="2026-03-05T08:15:00Z"
                    autoComplete="off"
                    disabled={submitting}
                  />
                )}
              </FormField>
              <div>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  disabled={submitting}
                  onClick={() => {
                    setHandoverDraft(formatUtcRfc3339Seconds());
                    setHandoverError(null);
                  }}
                >
                  Use current UTC time
                </Button>
              </div>
            </div>

            <DialogFooter>
              <Button type="button" variant="outline" disabled={submitting} onClick={onClose}>
                Cancel
              </Button>
              <Button type="submit" variant="primary" disabled={submitting}>
                {submitting ? 'Recording dispatch...' : 'Confirm dispatch'}
              </Button>
            </DialogFooter>
          </form>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
