// @implements UC-012, UC-013, BR-ORD-001, BR-ORD-025, BR-GEN-001
import { useEffect, useRef, useState, type FormEvent } from 'react';

import type { StructuredProblem } from '@kit/http';
import {
  AmountInput,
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
} from '@kit/ui';

import {
  toStructuredProblem,
  type CatalogueProductItem,
  type MerchandisingApiClient,
} from '../../lib/api.js';
import {
  createIdempotencyKeyTracker,
  isTransientRetryableStatus,
} from '../../lib/idempotency.js';
import {
  formatProductPriceLabel,
  formatSellingMethodLabel,
  type OfferStatus,
} from '../../lib/money.js';
import type { CsrfResyncOutcome } from '../add-product/AddProductDialog.js';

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

export interface UpdateProductPriceDialogProps {
  readonly api: MerchandisingApiClient;
  readonly product: CatalogueProductItem | null;
  readonly returnFocusTo?: HTMLElement | null;
  readonly onClose: () => void;
  readonly onPriceUpdated: (announcement: string) => void | Promise<void>;
  readonly onSessionExpired?: () => void | Promise<void>;
  readonly onCsrfRejected?: () => Promise<CsrfResyncOutcome>;
}

export function UpdateProductPriceDialog({
  api,
  product,
  returnFocusTo,
  onClose,
  onPriceUpdated,
  onSessionExpired,
  onCsrfRejected,
}: UpdateProductPriceDialogProps) {
  const [priceCents, setPriceCents] = useState<number | null>(product?.price_cents ?? null);
  const [priceDraftValid, setPriceDraftValid] = useState(true);
  const [priceFieldError, setPriceFieldError] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [problem, setProblem] = useState<StructuredProblem | null>(null);

  const idempotencyRef = useRef(createIdempotencyKeyTracker());
  const submissionEpochRef = useRef(0);
  const lastProductCodeRef = useRef<string | null>(null);
  const lastTriggerRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    submissionEpochRef.current += 1;
    if (product) {
      lastProductCodeRef.current = product.code;
      lastTriggerRef.current = returnFocusTo ?? null;
    }
    setPriceCents(product?.price_cents ?? null);
    setPriceDraftValid(true);
    setPriceFieldError(null);
    setProblem(null);
    setSubmitting(false);
    idempotencyRef.current.markSettled();
  }, [product, returnFocusTo]);

  async function submitPriceUpdate(): Promise<void> {
    if (!product) {
      return;
    }
    if (!priceDraftValid) {
      setProblem(null);
      setPriceFieldError(
        'Enter a valid decimal price using digits and a dot separator (for example 2.45).',
      );
      return;
    }
    if (priceCents === null) {
      setProblem(null);
      setPriceFieldError('Enter a replacement price of at least 0.01 before saving.');
      return;
    }

    setPriceFieldError(null);
    const fingerprint = `setProductPrice:${product.code}:${String(priceCents)}`;
    const idempotencyKey = idempotencyRef.current.acquire(fingerprint);
    const epoch = ++submissionEpochRef.current;

    setSubmitting(true);
    setProblem(null);
    try {
      const confirmed = await api.setProductPrice(
        product.code,
        { price_cents: priceCents },
        idempotencyKey,
      );
      if (epoch !== submissionEpochRef.current) {
        return;
      }
      idempotencyRef.current.markSettled();
      const formatted = formatProductPriceLabel(priceCents, product.selling_method);
      onClose();
      await onPriceUpdated(`Updated price for ${confirmed.product_code} to ${formatted}.`);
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
            title: 'Session security token synchronized',
            detail:
              'Your session security token was refreshed from the active session. Retry saving the price now.',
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
    void submitPriceUpdate();
  }

  return (
    <Dialog
      open={product !== null}
      onOpenChange={(nextOpen) => {
        if (!nextOpen && !submitting) {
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
          const code = lastProductCodeRef.current;
          restoreControlledDialogFocus(
            lastTriggerRef.current,
            code ? [`Set price for ${code}`] : [],
          );
        }}
      >
        <DialogHeader>
          <DialogTitle>
            {product ? `Update price for ${product.code}` : 'Update product price'}
          </DialogTitle>
          <DialogDescription>
            {product
              ? `${product.name} · ${formatSellingMethodLabel(product.selling_method)}. Existing orders retain their agreed prices.`
              : 'Set a positive replacement price for future orders.'}
          </DialogDescription>
        </DialogHeader>

        {problem ? (
          <ProblemBanner
            problem={problem}
            heading="Unable to update product price"
            onRetry={
              isTransientRetryableStatus(problem.status) || problem.code === 'csrf-rejected'
                ? () => {
                    void submitPriceUpdate();
                  }
                : undefined
            }
            onDismiss={() => setProblem(null)}
          />
        ) : null}

        {product ? (
          <form onSubmit={handleSubmit} noValidate className="flex flex-col gap-4">
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-control border border-border bg-muted px-3 py-2 text-xs">
              <span className="text-muted-foreground">Current listed price</span>
              <span className="font-mono font-semibold text-foreground tabular-nums">
                {formatProductPriceLabel(product.price_cents, product.selling_method)}
              </span>
            </div>

            <FormField
              label="New price"
              description={
                product.selling_method === 'weighed'
                  ? 'Positive amount per kilogram (minimum 0.01).'
                  : 'Positive amount per unit (minimum 0.01).'
              }
              error={priceFieldError ?? undefined}
            >
              {(controlProps) => (
                <AmountInput
                  key={product.code}
                  {...controlProps}
                  valueMinor={priceCents}
                  onChangeMinor={(next) => {
                    setPriceCents(next);
                    if (next !== null) {
                      setPriceFieldError(null);
                    }
                  }}
                  onValidityChange={(valid) => {
                    setPriceDraftValid(valid);
                    if (valid) {
                      setPriceFieldError(null);
                    }
                  }}
                  placeholder="0.00"
                  disabled={submitting}
                />
              )}
            </FormField>

            <DialogFooter>
              <Button type="button" variant="outline" disabled={submitting} onClick={onClose}>
                Cancel
              </Button>
              <Button type="submit" variant="primary" disabled={submitting}>
                {submitting ? 'Saving price...' : 'Save price'}
              </Button>
            </DialogFooter>
          </form>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}

export interface ChangeOfferStatusDialogProps {
  readonly api: MerchandisingApiClient;
  readonly product: CatalogueProductItem | null;
  readonly returnFocusTo?: HTMLElement | null;
  readonly onClose: () => void;
  readonly onOfferStatusChanged: (announcement: string) => void | Promise<void>;
  readonly onSessionExpired?: () => void | Promise<void>;
  readonly onCsrfRejected?: () => Promise<CsrfResyncOutcome>;
}

export function ChangeOfferStatusDialog({
  api,
  product,
  returnFocusTo,
  onClose,
  onOfferStatusChanged,
  onSessionExpired,
  onCsrfRejected,
}: ChangeOfferStatusDialogProps) {
  const [submitting, setSubmitting] = useState(false);
  const [problem, setProblem] = useState<StructuredProblem | null>(null);
  const idempotencyRef = useRef(createIdempotencyKeyTracker());
  const submissionEpochRef = useRef(0);
  const lastProductCodeRef = useRef<string | null>(null);
  const lastTriggerRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    submissionEpochRef.current += 1;
    if (product) {
      lastProductCodeRef.current = product.code;
      lastTriggerRef.current = returnFocusTo ?? null;
    }
    setProblem(null);
    setSubmitting(false);
    idempotencyRef.current.markSettled();
  }, [product, returnFocusTo]);

  const targetStatus: OfferStatus =
    product?.offer_status === 'on-offer' ? 'withdrawn' : 'on-offer';

  async function submitOfferChange(): Promise<void> {
    if (!product) {
      return;
    }
    const fingerprint = `changeOfferStatus:${product.code}:${targetStatus}`;
    const idempotencyKey = idempotencyRef.current.acquire(fingerprint);
    const epoch = ++submissionEpochRef.current;

    setSubmitting(true);
    setProblem(null);
    try {
      const confirmed = await api.changeOfferStatus(
        product.code,
        { offer_status: targetStatus },
        idempotencyKey,
      );
      if (epoch !== submissionEpochRef.current) {
        return;
      }
      idempotencyRef.current.markSettled();
      onClose();
      const message =
        targetStatus === 'withdrawn'
          ? `Product ${confirmed.product_code} is now withdrawn from offer.`
          : `Product ${confirmed.product_code} returned to offer.`;
      await onOfferStatusChanged(message);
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
            title: 'Session security token synchronized',
            detail:
              'Your session security token was refreshed from the active session. Retry changing offer status now.',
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

  return (
    <Dialog
      open={product !== null}
      onOpenChange={(nextOpen) => {
        if (!nextOpen && !submitting) {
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
          const code = lastProductCodeRef.current;
          restoreControlledDialogFocus(
            lastTriggerRef.current,
            code ? [`Withdraw ${code} from offer`, `Return to offer for ${code}`] : [],
          );
        }}
      >
        <DialogHeader>
          <DialogTitle>
            {product
              ? targetStatus === 'withdrawn'
                ? `Withdraw ${product.code} from offer`
                : `Return ${product.code} to offer`
              : 'Change product offer status'}
          </DialogTitle>
          <DialogDescription>
            {product
              ? targetStatus === 'withdrawn'
                ? `${product.name} will stop appearing in the customer storefront while remaining inspectable and editable here.`
                : `${product.name} will become orderable in the customer storefront at ${formatProductPriceLabel(product.price_cents, product.selling_method)}.`
              : ''}
          </DialogDescription>
        </DialogHeader>

        {problem ? (
          <ProblemBanner
            problem={problem}
            heading="Unable to change offer status"
            onRetry={
              isTransientRetryableStatus(problem.status) || problem.code === 'csrf-rejected'
                ? () => {
                    void submitOfferChange();
                  }
                : undefined
            }
            onDismiss={() => setProblem(null)}
          />
        ) : null}

        {product ? (
          <div className="flex flex-col gap-4">
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-control border border-border bg-muted px-3 py-2 text-xs">
              <span className="font-mono font-medium text-foreground">{product.code}</span>
              <div className="flex items-center gap-2">
                <Badge tone={product.offer_status === 'on-offer' ? 'success' : 'neutral'}>
                  {product.offer_status === 'on-offer' ? 'On offer' : 'Withdrawn'}
                </Badge>
                <span aria-hidden="true" className="text-muted-foreground">
                  →
                </span>
                <Badge tone={targetStatus === 'on-offer' ? 'success' : 'warning'}>
                  {targetStatus === 'on-offer' ? 'On offer' : 'Withdrawn'}
                </Badge>
              </div>
            </div>

            <DialogFooter>
              <Button type="button" variant="outline" disabled={submitting} onClick={onClose}>
                Cancel
              </Button>
              <Button
                type="button"
                variant={targetStatus === 'withdrawn' ? 'secondary' : 'primary'}
                disabled={submitting}
                onClick={() => {
                  void submitOfferChange();
                }}
              >
                {submitting
                  ? 'Updating status...'
                  : targetStatus === 'withdrawn'
                    ? 'Confirm withdrawal'
                    : 'Confirm return to offer'}
              </Button>
            </DialogFooter>
          </div>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
