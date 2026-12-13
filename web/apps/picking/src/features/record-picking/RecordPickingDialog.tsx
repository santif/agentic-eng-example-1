// @implements UC-006, BR-SHP-002, BR-SHP-003, BR-SHP-004, BR-SHP-005, BR-SHP-006, BR-SHP-007, BR-GEN-001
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
  Input,
  ProblemBanner,
} from '@kit/ui';

import {
  toStructuredProblem,
  type PickingApiClient,
  type PickingListShipmentItem,
  type PickingResultLinePayload,
  type PortalUiProblem,
} from '../../lib/api.js';
import {
  createIdempotencyKeyTracker,
  isTransientRetryableStatus,
} from '../../lib/idempotency.js';
import {
  buildWireQuantity,
  classifyDraftPickingOutcome,
  formatAllowedPickingRangeLabel,
  formatRequestedQuantityLabel,
  getLineUnitKind,
  getRequestedIntegerAmount,
  parsePickedIntegerDraft,
} from '../../lib/quantities.js';

export type CsrfResyncOutcome = 'resynced' | 'expired' | 'failed';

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

function focusPickingWorkspaceLandmark(): void {
  if (typeof document === 'undefined') {
    return;
  }
  const landmark = document.querySelector<HTMLElement>(
    'section[aria-label="Awaiting picking shipments"]',
  );
  landmark?.focus();
}

export interface RecordPickingDialogProps {
  readonly api: PickingApiClient;
  readonly shipment: PickingListShipmentItem | null;
  readonly returnFocusTo?: HTMLElement | null;
  readonly onClose: () => void;
  readonly onPickingRecorded: (announcement: string) => void | Promise<void>;
  readonly onSessionExpired?: () => void | Promise<void>;
  readonly onCsrfRejected?: () => Promise<CsrfResyncOutcome>;
}

export function RecordPickingDialog({
  api,
  shipment,
  returnFocusTo,
  onClose,
  onPickingRecorded,
  onSessionExpired,
  onCsrfRejected,
}: RecordPickingDialogProps) {
  const [lineDrafts, setLineDrafts] = useState<Record<string, string>>({});
  const [touchedLines, setTouchedLines] = useState<Record<string, boolean>>({});
  const [submitAttempted, setSubmitAttempted] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [problem, setProblem] = useState<PortalUiProblem | null>(null);

  const idempotencyRef = useRef(createIdempotencyKeyTracker());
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
      const initialDrafts: Record<string, string> = {};
      for (const line of shipment.lines) {
        initialDrafts[line.product_code] = String(
          getRequestedIntegerAmount(line.requested_quantity),
        );
      }
      setLineDrafts(initialDrafts);
    } else {
      setLineDrafts({});
    }
    setTouchedLines({});
    setSubmitAttempted(false);
    setProblem(null);
    setSubmitting(false);
    idempotencyRef.current.markSettled();
    return () => {
      submissionEpochRef.current += 1;
    };
  }, [shipment, returnFocusTo]);

  const evaluatedLines = useMemo(() => {
    if (!shipment) {
      return [];
    }
    return shipment.lines.map((line) => {
      const unitKind = getLineUnitKind(line.requested_quantity);
      const raw = lineDrafts[line.product_code] ?? '';
      const parsed = parsePickedIntegerDraft(raw, unitKind);
      return {
        line,
        unitKind,
        raw,
        parsed,
      };
    });
  }, [shipment, lineDrafts]);

  const draftOutcome = useMemo(
    () => classifyDraftPickingOutcome(evaluatedLines.map((item) => item.parsed.value)),
    [evaluatedLines],
  );

  const serverViolationsByCode = useMemo(() => {
    const byCode: Record<string, string> = {};
    if (!problem) {
      return byCode;
    }
    for (const item of problem.items) {
      const pCode = item.attributes.product_code;
      if (typeof pCode === 'string' && item.message && !byCode[pCode]) {
        byCode[pCode] = item.message;
      }
    }
    return byCode;
  }, [problem]);

  function handleFillRequestedQuantities(): void {
    if (!shipment) {
      return;
    }
    const next: Record<string, string> = {};
    for (const line of shipment.lines) {
      next[line.product_code] = String(getRequestedIntegerAmount(line.requested_quantity));
    }
    setLineDrafts(next);
    setProblem(null);
  }

  function handleSetAllToZero(): void {
    if (!shipment) {
      return;
    }
    const next: Record<string, string> = {};
    for (const line of shipment.lines) {
      next[line.product_code] = '0';
    }
    setLineDrafts(next);
    setProblem(null);
  }

  async function submitPickingResult(): Promise<void> {
    if (!shipment) {
      return;
    }
    setSubmitAttempted(true);

    const hasInvalidLine = evaluatedLines.some((item) => !item.parsed.valid);
    if (hasInvalidLine) {
      setProblem(null);
      return;
    }

    const payloadLines: PickingResultLinePayload[] = evaluatedLines.map((item) => ({
      product_code: item.line.product_code,
      picked_quantity: buildWireQuantity(item.unitKind, item.parsed.value ?? 0),
    }));

    const fingerprint = `pickShipment:${shipment.order_number}:${payloadLines
      .map((l) =>
        'grams' in l.picked_quantity
          ? `${l.product_code}=g${String(l.picked_quantity.grams)}`
          : `${l.product_code}=p${String(l.picked_quantity.pieces)}`,
      )
      .join('|')}`;
    const idempotencyKey = idempotencyRef.current.acquire(fingerprint);
    const epoch = ++submissionEpochRef.current;

    setSubmitting(true);
    setProblem(null);
    try {
      const confirmation = await api.pickShipment(
        shipment.order_number,
        { lines: payloadLines },
        idempotencyKey,
      );
      if (epoch !== submissionEpochRef.current) {
        return;
      }
      idempotencyRef.current.markSettled();
      closedAfterMutationSuccessRef.current = true;
      onClose();
      const outcomeMessage =
        confirmation.shipment_stage === 'unfulfillable'
          ? `Recorded picking result for ${confirmation.order_number} as unfulfillable (all lines 0).`
          : `Recorded picking result for ${confirmation.order_number} — shipment is picked and ready for carrier collection.`;
      await onPickingRecorded(outcomeMessage);
    } catch (err) {
      if (epoch !== submissionEpochRef.current) {
        return;
      }
      const nextProblem = toStructuredProblem(err);
      if (nextProblem.status === 401 || nextProblem.code === 'not-authenticated') {
        idempotencyRef.current.markSettled();
        onClose();
        await onSessionExpired?.();
        return;
      }
      if (nextProblem.status === 403 && nextProblem.code === 'csrf-rejected' && onCsrfRejected) {
        idempotencyRef.current.markTransientFailure();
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
              'Your session security token was refreshed from the active session. Retry confirming the picking result now.',
          });
          return;
        }
      }
      if (isTransientRetryableStatus(nextProblem.status)) {
        idempotencyRef.current.markTransientFailure();
      } else {
        idempotencyRef.current.markSettled();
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
    void submitPickingResult();
  }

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
        className="max-w-2xl"
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          if (closedAfterMutationSuccessRef.current) {
            closedAfterMutationSuccessRef.current = false;
            focusPickingWorkspaceLandmark();
            return;
          }
          const ord = lastOrderNumberRef.current;
          restoreControlledDialogFocus(
            lastTriggerRef.current,
            ord ? [`Record picking for ${ord}`] : [],
          );
        }}
      >
        <DialogHeader>
          <DialogTitle>
            {shipment ? `Record picking result for ${shipment.order_number}` : 'Record picking'}
          </DialogTitle>
          <DialogDescription>
            {shipment
              ? `Delivery ${shipment.delivery_date} · Enter non-negative whole quantities for every line. Setting all lines to 0 marks the shipment unfulfillable.`
              : 'Enter picked quantities for every shipment line.'}
          </DialogDescription>
        </DialogHeader>

        {problem ? (
          <ProblemBanner
            problem={problem}
            heading={
              problem.uiKind === 'csrf-resynced'
                ? problem.title
                : 'Unable to record picking result'
            }
            onRetry={
              isTransientRetryableStatus(problem.status) || problem.code === 'csrf-rejected'
                ? () => {
                    void submitPickingResult();
                  }
                : undefined
            }
            onDismiss={() => setProblem(null)}
          />
        ) : null}

        {shipment ? (
          <form onSubmit={handleSubmit} noValidate className="flex flex-col gap-3">
            {shipment.delivery_note ? (
              <div className="rounded-control border border-border-strong bg-muted px-3 py-2 text-xs text-foreground">
                <span className="font-semibold">Customer delivery note: </span>
                <span>{shipment.delivery_note}</span>
              </div>
            ) : null}

            <div className="flex flex-wrap items-center justify-between gap-2 rounded-control border border-border bg-muted px-3 py-2 text-xs">
              <div className="flex items-center gap-2">
                <span className="text-muted-foreground">Outcome preview:</span>
                {draftOutcome === 'picked' ? (
                  <Badge tone="success">Picked (ready for dispatch)</Badge>
                ) : draftOutcome === 'unfulfillable' ? (
                  <Badge tone="warning">Unfulfillable (all lines 0)</Badge>
                ) : (
                  <Badge tone="outline">Check invalid line quantities</Badge>
                )}
              </div>
              <div className="flex flex-wrap items-center gap-1.5">
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  disabled={submitting}
                  onClick={handleFillRequestedQuantities}
                >
                  Fill requested quantities
                </Button>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  disabled={submitting}
                  onClick={handleSetAllToZero}
                >
                  Set all to zero
                </Button>
              </div>
            </div>

            <div className="flex flex-col gap-2.5">
              {evaluatedLines.map(({ line, unitKind, raw, parsed }) => {
                const showClientError =
                  (submitAttempted || Boolean(touchedLines[line.product_code])) && !parsed.valid;
                const fieldError = showClientError
                  ? parsed.error
                  : (serverViolationsByCode[line.product_code] ?? null);

                return (
                  <div
                    key={line.product_code}
                    className="rounded-control border border-border bg-surface p-2.5"
                  >
                    <div className="mb-1.5 flex flex-wrap items-center justify-between gap-2 text-xs">
                      <span className="font-medium text-foreground">
                        <span className="font-mono font-semibold">{line.product_code}</span> ·{' '}
                        {line.product_name}
                      </span>
                      <span className="font-mono tabular-nums text-muted-foreground">
                        Requested {formatRequestedQuantityLabel(line.requested_quantity)} · Allowed{' '}
                        {formatAllowedPickingRangeLabel(
                          line.requested_quantity,
                          line.upper_weight_limit_grams,
                        )}
                      </span>
                    </div>

                    <FormField
                      label={`Picked quantity for ${line.product_code} (${unitKind})`}
                      error={fieldError ?? undefined}
                    >
                      {(controlProps) => (
                        <Input
                          {...controlProps}
                          type="text"
                          inputMode="numeric"
                          value={raw}
                          onChange={(e) => {
                            const nextVal = e.target.value;
                            setLineDrafts((prev) => ({
                              ...prev,
                              [line.product_code]: nextVal,
                            }));
                            setTouchedLines((prev) => ({
                              ...prev,
                              [line.product_code]: true,
                            }));
                            if (serverViolationsByCode[line.product_code]) {
                              setProblem(null);
                            }
                          }}
                          disabled={submitting}
                        />
                      )}
                    </FormField>
                  </div>
                );
              })}
            </div>

            <DialogFooter>
              <Button type="button" variant="outline" disabled={submitting} onClick={onClose}>
                Cancel
              </Button>
              <Button type="submit" variant="primary" disabled={submitting}>
                {submitting ? 'Submitting picking result...' : 'Confirm picking result'}
              </Button>
            </DialogFooter>
          </form>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
