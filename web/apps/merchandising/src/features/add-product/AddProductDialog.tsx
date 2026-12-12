// @implements UC-011, BR-ORD-001, BR-ORD-023, BR-ORD-024, BR-ORD-025, BR-GEN-001
import { useRef, useState, type FormEvent } from 'react';

import { normalizeProblemPayload, type StructuredProblem } from '@kit/http';
import {
  AmountInput,
  Button,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
  FormField,
  Input,
  ProblemBanner,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@kit/ui';
import { Plus } from 'lucide-react';

import { toStructuredProblem, type AddProductRequest, type MerchandisingApiClient } from '../../lib/api.js';
import {
  createIdempotencyKeyTracker,
  isTransientRetryableStatus,
} from '../../lib/idempotency.js';
import type { SellingMethod } from '../../lib/money.js';

export interface AddProductDialogProps {
  readonly api: MerchandisingApiClient;
  readonly onProductAdded: (announcement: string) => void | Promise<void>;
}

export function AddProductDialog({ api, onProductAdded }: AddProductDialogProps) {
  const [open, setOpen] = useState(false);
  const [code, setCode] = useState('');
  const [name, setName] = useState('');
  const [sellingMethod, setSellingMethod] = useState<SellingMethod>('weighed');
  const [priceCents, setPriceCents] = useState<number | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [problem, setProblem] = useState<StructuredProblem | null>(null);

  const idempotencyRef = useRef(createIdempotencyKeyTracker());

  function resetForm(): void {
    setCode('');
    setName('');
    setSellingMethod('weighed');
    setPriceCents(null);
    setProblem(null);
    setSubmitting(false);
    idempotencyRef.current.markSettled();
  }

  async function submitAddProduct(): Promise<void> {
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

    const payload: AddProductRequest = {
      code: code.trim(),
      name: name.trim(),
      selling_method: sellingMethod,
      price_cents: priceCents,
    };
    const fingerprint = `addProduct:${JSON.stringify(payload)}`;
    const idempotencyKey = idempotencyRef.current.acquire(fingerprint);

    setSubmitting(true);
    setProblem(null);
    try {
      const confirmed = await api.addProduct(payload, idempotencyKey);
      idempotencyRef.current.markSettled();
      const addedCode = confirmed.product_code;
      setOpen(false);
      resetForm();
      await onProductAdded(`Product ${addedCode} was added on offer.`);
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

  function handleFormSubmit(event: FormEvent<HTMLFormElement>): void {
    event.preventDefault();
    void submitAddProduct();
  }

  return (
    <Dialog
      open={open}
      onOpenChange={(nextOpen) => {
        setOpen(nextOpen);
        if (!nextOpen) {
          resetForm();
        }
      }}
    >
      <DialogTrigger asChild>
        <Button variant="primary">
          <Plus className="h-4 w-4" aria-hidden="true" />
          <span>Add product</span>
        </Button>
      </DialogTrigger>

      <DialogContent>
        <DialogHeader>
          <DialogTitle>Add catalogue product</DialogTitle>
          <DialogDescription>
            Register a new product on offer. Selling method is permanent once saved.
          </DialogDescription>
        </DialogHeader>

        {problem ? (
          <ProblemBanner
            problem={problem}
            heading="Unable to add product"
            onRetry={
              isTransientRetryableStatus(problem.status)
                ? () => {
                    void submitAddProduct();
                  }
                : undefined
            }
            onDismiss={() => setProblem(null)}
          />
        ) : null}

        <form onSubmit={handleFormSubmit} noValidate className="flex flex-col gap-4">
          <FormField
            label="Product code"
            description="Unique catalogue identifier (for example PEAR-CONF)."
          >
            {(controlProps) => (
              <Input
                {...controlProps}
                value={code}
                onChange={(e) => setCode(e.target.value)}
                placeholder="PEAR-CONF"
                autoComplete="off"
                disabled={submitting}
              />
            )}
          </FormField>

          <FormField label="Product name">
            {(controlProps) => (
              <Input
                {...controlProps}
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="Conference pears"
                autoComplete="off"
                disabled={submitting}
              />
            )}
          </FormField>

          <FormField
            label="Selling method"
            description="Permanent measure: weighed per kilogram or counted per unit."
          >
            {(controlProps) => (
              <Select
                value={sellingMethod}
                onValueChange={(val) => setSellingMethod(val as SellingMethod)}
                disabled={submitting}
              >
                <SelectTrigger
                  id={controlProps.id}
                  aria-describedby={controlProps['aria-describedby']}
                >
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="weighed">Weighed</SelectItem>
                  <SelectItem value="unit">Unit</SelectItem>
                </SelectContent>
              </Select>
            )}
          </FormField>

          <FormField
            label="Initial price"
            description={
              sellingMethod === 'weighed'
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
            <Button
              type="button"
              variant="outline"
              disabled={submitting}
              onClick={() => setOpen(false)}
            >
              Cancel
            </Button>
            <Button type="submit" variant="primary" disabled={submitting}>
              {submitting ? 'Saving product...' : 'Create product'}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
