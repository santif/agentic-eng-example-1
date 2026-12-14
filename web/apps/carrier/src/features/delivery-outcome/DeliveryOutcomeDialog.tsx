// @implements UC-008, BR-SHP-011, BR-SHP-013, BR-SHP-014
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
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@kit/ui';

import {
  isCsrfRejectionProblem,
  isNotDispatchingCarrierProblem,
  toStructuredProblem,
  type CarrierApiClient,
  type CarrierShipmentSummaryItem,
  type DeliveryOutcomeRequest,
  type PortalUiProblem,
} from '../../lib/api.js';
import {
  formatDeliveryAddressLines,
  formatFailureReasonLabel,
  formatUtcRfc3339Seconds,
  isTransientRetryableStatus,
  parseUtcRfc3339SecondsDraft,
  type DeliveryFailureReason,
  type DeliveryOutcomeChoice,
} from '../../lib/timestamps.js';
import {
  focusCarrierWorkspaceLandmark,
  restoreControlledDialogFocus,
  type CsrfResyncOutcome,
} from '../dispatch-shipment/DispatchShipmentDialog.js';

export interface DeliveryOutcomeDialogProps {
  readonly api: CarrierApiClient;
  readonly shipment: CarrierShipmentSummaryItem | null;
  readonly returnFocusTo?: HTMLElement | null;
  readonly onClose: () => void;
  readonly onOutcomeRecorded: (announcement: string, orderNumber: string) => void | Promise<void>;
  readonly onSessionExpired?: () => void | Promise<void>;
  readonly onCsrfRejected?: () => Promise<CsrfResyncOutcome>;
}

export function DeliveryOutcomeDialog({
  api,
  shipment,
  returnFocusTo,
  onClose,
  onOutcomeRecorded,
  onSessionExpired,
  onCsrfRejected,
}: DeliveryOutcomeDialogProps) {
  const [outcomeChoice, setOutcomeChoice] = useState<DeliveryOutcomeChoice>('delivered');
  const [deliveredAtDraft, setDeliveredAtDraft] = useState('');
  const [deliveredAtError, setDeliveredAtError] = useState<string | null>(null);
  const [failureReason, setFailureReason] = useState<DeliveryFailureReason | ''>('');
  const [failureReasonError, setFailureReasonError] = useState<string | null>(null);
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
      setOutcomeChoice('delivered');
      setDeliveredAtDraft(formatUtcRfc3339Seconds());
      setFailureReason('');
    } else {
      setDeliveredAtDraft('');
      setFailureReason('');
    }
    setDeliveredAtError(null);
    setFailureReasonError(null);
    setProblem(null);
    setSubmitting(false);
    return () => {
      submissionEpochRef.current += 1;
    };
  }, [shipment, returnFocusTo]);

  async function submitDeliveryOutcome(): Promise<void> {
    if (!shipment) {
      return;
    }

    let payload: DeliveryOutcomeRequest;
    if (outcomeChoice === 'delivered') {
      const parsedDeliveredAt = parseUtcRfc3339SecondsDraft(
        deliveredAtDraft,
        'Delivery timestamp',
      );
      if (!parsedDeliveredAt.valid || parsedDeliveredAt.value === null) {
        setDeliveredAtError(parsedDeliveredAt.error);
        setProblem(null);
        return;
      }
      setDeliveredAtError(null);
      setFailureReasonError(null);
      payload = {
        outcome: 'delivered',
        delivered_at: parsedDeliveredAt.value,
      };
    } else {
      setDeliveredAtError(null);
      if (!failureReason) {
        setFailureReasonError('Select a delivery failure reason before confirming.');
        setProblem(null);
        return;
      }
      setFailureReasonError(null);
      payload = {
        outcome: 'failed',
        failure_reason: failureReason,
      };
    }

    const selectedFailureReason = failureReason;
    const epoch = ++submissionEpochRef.current;
    setSubmitting(true);
    setProblem(null);
    try {
      const confirmed = await api.reportDeliveryOutcome(shipment.order_number, payload);
      if (epoch !== submissionEpochRef.current) {
        return;
      }
      closedAfterMutationSuccessRef.current = true;
      onClose();
      const announcement =
        confirmed.shipment_stage === 'delivered'
          ? `Recorded delivered outcome for ${confirmed.order_number}.`
          : `Recorded failed delivery for ${confirmed.order_number} (${formatFailureReasonLabel(selectedFailureReason || 'recipient-absent')}).`;
      await onOutcomeRecorded(announcement, confirmed.order_number);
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
      // Critical HTTP 403 distinction: ONLY `csrf-rejected` triggers BFF session resync;
      // `403 not-the-dispatching-carrier` (BR-SHP-014) is a domain authority refusal!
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
              'Your session security token was refreshed from the active session. Retry recording the delivery outcome now.',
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
    void submitDeliveryOutcome();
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
            ord ? [`Record outcome for ${ord}`] : [],
          );
        }}
      >
        <DialogHeader>
          <DialogTitle>
            {shipment ? `Record delivery outcome for ${shipment.order_number}` : 'Delivery outcome'}
          </DialogTitle>
          <DialogDescription>
            {shipment && addressSummary
              ? `Tracking ${shipment.tracking_number ?? 'assigned'} · Handed over ${shipment.handed_over_at ?? 'recorded'} · ${addressSummary.recipient}, ${addressSummary.locality}.`
              : 'Record the single terminal delivery or permanent delivery failure outcome.'}
          </DialogDescription>
        </DialogHeader>

        {problem ? (
          <ProblemBanner
            problem={problem}
            heading={
              problem.uiKind === 'csrf-resynced'
                ? problem.title
                : isNotDispatchingCarrierProblem(problem)
                  ? 'Carrier not authorized for this shipment'
                  : 'Unable to record delivery outcome'
            }
            onRetry={
              isTransientRetryableStatus(problem.status) || isCsrfRejectionProblem(problem)
                ? () => {
                    void submitDeliveryOutcome();
                  }
                : undefined
            }
            onDismiss={() => setProblem(null)}
          />
        ) : null}

        {shipment ? (
          <form onSubmit={handleSubmit} noValidate className="flex flex-col gap-4">
            <FormField label="Terminal delivery outcome">
              {(controlProps) => (
                <Select
                  value={outcomeChoice}
                  onValueChange={(val) => {
                    setOutcomeChoice(val as DeliveryOutcomeChoice);
                    setDeliveredAtError(null);
                    setFailureReasonError(null);
                    setProblem(null);
                  }}
                  disabled={submitting}
                >
                  <SelectTrigger
                    id={controlProps.id}
                    aria-describedby={controlProps['aria-describedby']}
                    aria-invalid={controlProps['aria-invalid']}
                  >
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="delivered">Delivered to recipient</SelectItem>
                    <SelectItem value="failed">Permanent delivery failure</SelectItem>
                  </SelectContent>
                </Select>
              )}
            </FormField>

            {outcomeChoice === 'delivered' ? (
              <div className="flex flex-col gap-2">
                <FormField
                  label="Delivery timestamp (UTC)"
                  description="Whole-second UTC timestamp (YYYY-MM-DDTHH:MM:SSZ) at or after handover."
                  error={deliveredAtError ?? undefined}
                >
                  {(controlProps) => (
                    <Input
                      {...controlProps}
                      type="text"
                      value={deliveredAtDraft}
                      onChange={(e) => {
                        setDeliveredAtDraft(e.target.value);
                        if (deliveredAtError) {
                          setDeliveredAtError(null);
                        }
                      }}
                      placeholder="2026-03-04T11:20:00Z"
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
                      setDeliveredAtDraft(formatUtcRfc3339Seconds());
                      setDeliveredAtError(null);
                    }}
                  >
                    Use current UTC time
                  </Button>
                </div>
              </div>
            ) : (
              <FormField
                label="Failure reason"
                description="Parcel damaged or parcel lost triggers automatic customer refund resolution in Ordering."
                error={failureReasonError ?? undefined}
              >
                {(controlProps) => (
                  <Select
                    value={failureReason}
                    onValueChange={(val) => {
                      setFailureReason(val as DeliveryFailureReason);
                      setFailureReasonError(null);
                      setProblem(null);
                    }}
                    disabled={submitting}
                  >
                    <SelectTrigger
                      id={controlProps.id}
                      aria-describedby={controlProps['aria-describedby']}
                      aria-invalid={controlProps['aria-invalid']}
                    >
                      <SelectValue placeholder="Select failure reason..." />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="recipient-absent">Recipient absent</SelectItem>
                      <SelectItem value="parcel-damaged">Parcel damaged</SelectItem>
                      <SelectItem value="parcel-lost">Parcel lost</SelectItem>
                    </SelectContent>
                  </Select>
                )}
              </FormField>
            )}

            <DialogFooter>
              <Button type="button" variant="outline" disabled={submitting} onClick={onClose}>
                Cancel
              </Button>
              <Button type="submit" variant="primary" disabled={submitting}>
                {submitting ? 'Recording outcome...' : 'Confirm delivery outcome'}
              </Button>
            </DialogFooter>
          </form>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
