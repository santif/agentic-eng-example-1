// @implements UC-012, UC-013, BR-ORD-001, BR-ORD-025, BR-GEN-001
import { useEffect, useRef, useState, type FormEvent } from 'react';

import { normalizeProblemPayload, type StructuredProblem } from '@kit/http';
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

export interface UpdateProductPriceDialogProps {
  readonly api: MerchandisingApiClient;
  readonly product: CatalogueProductItem | null;
  readonly onClose: () => void;
  readonly onPriceUpdated: (announcement: string) => void | Promise<void>;
}

export function UpdateProductPriceDialog({
  api,
  product,
  onClose,
  onPriceUpdated,
}: UpdateProductPriceDialogProps) {
  const [priceCents, setPriceCents] = useState<number | null>(product?.price_cents ?? null);
  const [submitting, setSubmitting] = useState(false);
  const [problem, setProblem] = useState<StructuredProblem | null>(null);
  const idempotencyRef = useRef(createIdempotencyKeyTracker());

  useEffect(() => {
    setPriceCents(product?.price_cents ?? null);
    setProblem(null);
    setSubmitting(false);
    idempotencyRef.current.markSettled();
  }, [product]);

  async function submitPriceUpdate(): Promise<void> {
    if (!product) {
      return;
    }
    if (priceCents === null) {
      setProblem(
        normalizeProblemPayload(422, {
          code: 'product-price-below-one-cent',
          title: 'Product price below one cent',
          detail: 'Product price must be at least one cent (0.01).',
        }),
      );
      return;
    }

    const fingerprint = `setProductPrice:${product.code}:${String(priceCents)}`;
    const idempotencyKey = idempotencyRef.current.acquire(fingerprint);

    setSubmitting(true);
    setProblem(null);
    try {
      const confirmed = await api.setProductPrice(
        product.code,
        { price_cents: priceCents },
        idempotencyKey,
      );
      idempotencyRef.current.markSettled();
      const formatted = formatProductPriceLabel(priceCents, product.selling_method);
      onClose();
      await onPriceUpdated(`Updated price for ${confirmed.product_code} to ${formatted}.`);
    } catch (err) {
      const nextProblem = toStructuredProblem(err);
      if (isTransientRetryableStatus(nextProblem.status)) {
        idempotencyRef.current.markTransientFailure();
      } else {
        idempotencyRef.current.markSettled();
      }
      setProblem(nextProblem);
    } finally {
      setSubmitting(false);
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
        if (!nextOpen) {
          onClose();
        }
      }}
    >
      <DialogContent>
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
              isTransientRetryableStatus(problem.status)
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
            >
              {(controlProps) => (
                <AmountInput
                  id={controlProps.id}
                  aria-describedby={controlProps['aria-describedby']}
                  valueMinor={priceCents}
                  onChangeMinor={setPriceCents}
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
  readonly onClose: () => void;
  readonly onOfferStatusChanged: (announcement: string) => void | Promise<void>;
}

export function ChangeOfferStatusDialog({
  api,
  product,
  onClose,
  onOfferStatusChanged,
}: ChangeOfferStatusDialogProps) {
  const [submitting, setSubmitting] = useState(false);
  const [problem, setProblem] = useState<StructuredProblem | null>(null);
  const idempotencyRef = useRef(createIdempotencyKeyTracker());

  useEffect(() => {
    setProblem(null);
    setSubmitting(false);
    idempotencyRef.current.markSettled();
  }, [product]);

  const targetStatus: OfferStatus =
    product?.offer_status === 'on-offer' ? 'withdrawn' : 'on-offer';

  async function submitOfferChange(): Promise<void> {
    if (!product) {
      return;
    }
    const fingerprint = `changeOfferStatus:${product.code}:${targetStatus}`;
    const idempotencyKey = idempotencyRef.current.acquire(fingerprint);

    setSubmitting(true);
    setProblem(null);
    try {
      const confirmed = await api.changeOfferStatus(
        product.code,
        { offer_status: targetStatus },
        idempotencyKey,
      );
      idempotencyRef.current.markSettled();
      onClose();
      const message =
        targetStatus === 'withdrawn'
          ? `Product ${confirmed.product_code} is now withdrawn from offer.`
          : `Product ${confirmed.product_code} returned to offer.`;
      await onOfferStatusChanged(message);
    } catch (err) {
      const nextProblem = toStructuredProblem(err);
      if (isTransientRetryableStatus(nextProblem.status)) {
        idempotencyRef.current.markTransientFailure();
      } else {
        idempotencyRef.current.markSettled();
      }
      setProblem(nextProblem);
    } finally {
      setSubmitting(false);
    }
  }

  return (
    <Dialog
      open={product !== null}
      onOpenChange={(nextOpen) => {
        if (!nextOpen) {
          onClose();
        }
      }}
    >
      <DialogContent>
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
              isTransientRetryableStatus(problem.status)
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
