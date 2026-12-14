// @implements UC-001, BR-ORD-002, BR-ORD-003, BR-ORD-004, BR-ORD-005, BR-ORD-006, BR-ORD-007, BR-ORD-008, BR-ORD-009, BR-ORD-010, BR-ORD-011, BR-ORD-012, BR-ORD-013, BR-ORD-014, BR-ORD-015, BR-ORD-022, BR-ORD-026, BR-ORD-027, BR-GEN-001
import { useEffect, useMemo, useRef, useState, type FormEvent } from 'react';

import {
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  EmptyState,
  FormField,
  Input,
  ProblemBanner,
  Separator,
  Textarea,
} from '@kit/ui';
import { CheckCircle2, ShoppingBasket, Trash2 } from 'lucide-react';

import {
  isCsrfRejectionProblem,
  isRetryableMutationProblem,
  toStructuredProblem,
  type PlaceOrderRequestWire,
  type PlacedOrderResponse,
  type PortalUiProblem,
  type StorefrontApiClient,
} from '../../lib/api.js';
import { createRequestIdempotencyKey } from '../../lib/idempotency.js';
import {
  FREE_DELIVERY_THRESHOLD_CENTS,
  MINIMUM_ORDER_VALUE_CENTS,
  buildWireRequestedQuantity,
  computeBasketPricingSummary,
  formatEuroCents,
  formatPlacementViolationMessage,
  formatProductPriceLabel,
  parseStrictBasketQuantityDraft,
  parseStrictDeliveryDate,
  type BasketLineItem,
} from '../../lib/pricing.js';

export type CsrfResyncOutcome = 'resynced' | 'expired' | 'failed';

export interface PlaceOrderPanelProps {
  readonly api: StorefrontApiClient;
  readonly basketLines: ReadonlyArray<BasketLineItem>;
  readonly basketEpoch: number;
  readonly defaultDeliveryDate?: string;
  readonly onUpdateLineQuantity: (productCode: string, nextQuantity: number) => void;
  readonly onRemoveLine: (productCode: string) => void;
  readonly onClearBasket: () => void;
  readonly onSessionExpired: () => Promise<void>;
  readonly onCsrfRejected: () => Promise<CsrfResyncOutcome>;
  readonly onOrderPlaced: (
    placed: PlacedOrderResponse,
    announcement: string,
  ) => Promise<void> | void;
}

function defaultFutureIsoDate(): string {
  const future = new Date(Date.now() + 3 * 24 * 60 * 60 * 1_000);
  const year = future.getUTCFullYear();
  const month = String(future.getUTCMonth() + 1).padStart(2, '0');
  const day = String(future.getUTCDate()).padStart(2, '0');
  return `${String(year)}-${month}-${day}`;
}

export function PlaceOrderPanel({
  api,
  basketLines,
  basketEpoch,
  defaultDeliveryDate,
  onUpdateLineQuantity,
  onRemoveLine,
  onClearBasket,
  onSessionExpired,
  onCsrfRejected,
  onOrderPlaced,
}: PlaceOrderPanelProps) {
  const [lineDraftOverrides, setLineDraftOverrides] = useState<Readonly<Record<string, string>>>(
    {},
  );
  const [lineFieldErrors, setLineFieldErrors] = useState<Readonly<Record<string, string>>>({});

  const [deliveryDateDraft, setDeliveryDateDraft] = useState(
    () => defaultDeliveryDate ?? defaultFutureIsoDate(),
  );
  const [recipientNameDraft, setRecipientNameDraft] = useState('');
  const [streetDraft, setStreetDraft] = useState('');
  const [cityDraft, setCityDraft] = useState('');
  const [postcodeDraft, setPostcodeDraft] = useState('');
  const [deliveryNoteDraft, setDeliveryNoteDraft] = useState('');

  const [fieldErrors, setFieldErrors] = useState<Readonly<Record<string, string>>>({});
  const [submitProblem, setSubmitProblem] = useState<PortalUiProblem | null>(null);
  const [submitting, setSubmitting] = useState(false);

  const activeEpochRef = useRef(0);
  const idempotencyRef = useRef<{ fingerprint: string; key: string } | null>(null);
  const lastSyncedLinesRef = useRef<
    Map<string, { quantity: number; externalRevision: number }>
  >(new Map());

  useEffect(() => {
    activeEpochRef.current += 1;
    idempotencyRef.current = null;
    lastSyncedLinesRef.current = new Map();
    setLineDraftOverrides({});
    setLineFieldErrors({});
    setFieldErrors({});
    setSubmitProblem(null);
    setSubmitting(false);
    return () => {
      activeEpochRef.current += 1;
    };
  }, [basketEpoch]);

  useEffect(() => {
    const prevMap = lastSyncedLinesRef.current;
    const nextMap = new Map<string, { quantity: number; externalRevision: number }>();
    const codesToClear: string[] = [];
    const activeCodes = new Set<string>();

    for (const line of basketLines) {
      activeCodes.add(line.productCode);
      const rev = line.externalRevision ?? 0;
      const prev = prevMap.get(line.productCode);
      if (prev && (prev.quantity !== line.quantity || prev.externalRevision !== rev)) {
        codesToClear.push(line.productCode);
      }
      nextMap.set(line.productCode, { quantity: line.quantity, externalRevision: rev });
    }

    for (const oldCode of prevMap.keys()) {
      if (!activeCodes.has(oldCode)) {
        codesToClear.push(oldCode);
      }
    }

    lastSyncedLinesRef.current = nextMap;

    if (codesToClear.length > 0) {
      idempotencyRef.current = null;
      setLineDraftOverrides((prev) => {
        let changed = false;
        const next = { ...prev };
        for (const code of codesToClear) {
          if (code in next) {
            delete next[code];
            changed = true;
          }
        }
        return changed ? next : prev;
      });
      setLineFieldErrors((prev) => {
        let changed = false;
        const next = { ...prev };
        for (const code of codesToClear) {
          if (code in next) {
            delete next[code];
            changed = true;
          }
        }
        return changed ? next : prev;
      });
    }
  }, [basketLines]);

  const pricing = useMemo(() => computeBasketPricingSummary(basketLines), [basketLines]);

  function hasPendingExternalLineSync(line: BasketLineItem): boolean {
    const tracked = lastSyncedLinesRef.current.get(line.productCode);
    if (!tracked) {
      return false;
    }
    return (
      tracked.quantity !== line.quantity ||
      tracked.externalRevision !== (line.externalRevision ?? 0)
    );
  }

  function getLineDraft(line: BasketLineItem): string {
    if (hasPendingExternalLineSync(line)) {
      return String(line.quantity);
    }
    const override = lineDraftOverrides[line.productCode];
    return override !== undefined ? override : String(line.quantity);
  }

  function clearFieldError(fieldKey: string): void {
    setFieldErrors((prev) => {
      if (!(fieldKey in prev)) {
        return prev;
      }
      const next = { ...prev };
      delete next[fieldKey];
      return next;
    });
  }

  function handleLineDraftChange(line: BasketLineItem, rawValue: string): void {
    idempotencyRef.current = null;
    setSubmitProblem(null);
    const parsed = parseStrictBasketQuantityDraft(rawValue, line.sellingMethod);
    if (parsed.valid && parsed.value !== null) {
      const validQty = parsed.value;
      lastSyncedLinesRef.current.set(line.productCode, {
        quantity: validQty,
        externalRevision: line.externalRevision ?? 0,
      });
      if (rawValue === String(validQty)) {
        setLineDraftOverrides((prev) => {
          if (!(line.productCode in prev)) {
            return prev;
          }
          const next = { ...prev };
          delete next[line.productCode];
          return next;
        });
      } else {
        setLineDraftOverrides((prev) => ({ ...prev, [line.productCode]: rawValue }));
      }
      setLineFieldErrors((prev) => {
        if (!(line.productCode in prev)) {
          return prev;
        }
        const next = { ...prev };
        delete next[line.productCode];
        return next;
      });
      onUpdateLineQuantity(line.productCode, validQty);
      return;
    }
    setLineDraftOverrides((prev) => ({ ...prev, [line.productCode]: rawValue }));
  }

  function validateAndBuildPayload(): PlaceOrderRequestWire | null {
    const nextLineErrors: Record<string, string> = {};
    const nextFieldErrors: Record<string, string> = {};

    const wireLines = basketLines.map((line) => {
      const rawDraft = getLineDraft(line);
      const parsed = parseStrictBasketQuantityDraft(rawDraft, line.sellingMethod);
      if (!parsed.valid || parsed.value === null) {
        nextLineErrors[line.productCode] = parsed.error ?? 'Invalid quantity.';
        return null;
      }
      return {
        product_code: line.productCode,
        requested_quantity: buildWireRequestedQuantity(line.sellingMethod, parsed.value),
      };
    });

    const parsedDate = parseStrictDeliveryDate(deliveryDateDraft);
    if (!parsedDate.valid || !parsedDate.value) {
      nextFieldErrors.delivery_date = parsedDate.error ?? 'Enter a valid delivery date.';
    }

    if (
      Object.keys(nextLineErrors).length > 0 ||
      Object.keys(nextFieldErrors).length > 0 ||
      basketLines.length === 0
    ) {
      setLineFieldErrors(nextLineErrors);
      setFieldErrors(nextFieldErrors);
      return null;
    }

    setLineFieldErrors({});
    setFieldErrors({});

    return {
      delivery_date: parsedDate.value!,
      delivery_address: {
        recipient_name: recipientNameDraft,
        street_and_number: streetDraft,
        city: cityDraft,
        postcode: postcodeDraft,
      },
      // BR-ORD-027: omit when empty; send verbatim without .trim() when non-empty so leading/trailing ASCII spaces are never silently hidden
      ...(deliveryNoteDraft.length > 0 ? { delivery_note: deliveryNoteDraft } : {}),
      lines: wireLines.filter((item): item is NonNullable<typeof item> => item !== null),
    };
  }

  async function submitOrder(): Promise<void> {
    if (submitting) {
      return;
    }
    const payload = validateAndBuildPayload();
    if (!payload) {
      return;
    }

    const fingerprint = JSON.stringify(payload);
    if (!idempotencyRef.current || idempotencyRef.current.fingerprint !== fingerprint) {
      idempotencyRef.current = {
        fingerprint,
        key: createRequestIdempotencyKey('place-order'),
      };
    }

    const activeKey = idempotencyRef.current.key;
    const epoch = activeEpochRef.current;

    setSubmitting(true);
    setSubmitProblem(null);

    try {
      const placed = await api.placeOrder(payload, activeKey);
      if (epoch !== activeEpochRef.current) {
        return;
      }
      idempotencyRef.current = null;
      const announcement = `Placed order ${placed.order_number} (estimated total ${formatEuroCents(placed.estimated_total_cents)}, maximum authorization ${formatEuroCents(placed.maximum_total_cents)}). Authorize payment before ${placed.order_cut_off}.`;
      await onOrderPlaced(placed, announcement);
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
              'Your storefront security token was refreshed from the active session. Activate Retry to place your order with the same request key.',
          });
        } else if (syncOutcome === 'failed') {
          setSubmitProblem(prob);
        }
        return;
      }

      if (!isRetryableMutationProblem(prob)) {
        idempotencyRef.current = null;
      }

      if (prob.code === 'order-request-invalid' && prob.items.length > 0) {
        const mappedLineErrs: Record<string, string> = {};
        const mappedFieldErrs: Record<string, string> = {};
        for (const item of prob.items) {
          const msg = formatPlacementViolationMessage(item);
          const prodCode =
            typeof item.attributes.product_code === 'string' ? item.attributes.product_code : null;
          const field =
            item.field ??
            (typeof item.attributes.field === 'string' ? item.attributes.field : null);
          if (prodCode) {
            mappedLineErrs[prodCode] = msg;
          }
          if (field) {
            mappedFieldErrs[field] = msg;
          }
          if (item.code === 'order-cut-off-reached') {
            mappedFieldErrs.delivery_date = msg;
          }
        }
        setLineFieldErrors(mappedLineErrs);
        setFieldErrors(mappedFieldErrs);
      } else if (prob.code === 'order-cut-off-reached') {
        setFieldErrors((prev) => ({
          ...prev,
          delivery_date: prob.detail ?? prob.title,
        }));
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
    void submitOrder();
  }

  return (
    <section
      aria-label="Shopping basket and checkout"
      tabIndex={-1}
      className="flex flex-col gap-4 focus:outline-none"
    >
      <Card>
        <CardHeader>
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <CardTitle>Shopping Basket &amp; Checkout</CardTitle>
              <CardDescription>
                Minimum merchandise subtotal {formatEuroCents(MINIMUM_ORDER_VALUE_CENTS)} · Free
                delivery from {formatEuroCents(FREE_DELIVERY_THRESHOLD_CENTS)}
              </CardDescription>
            </div>
            {basketLines.length > 0 ? (
              <Button
                type="button"
                variant="ghost"
                size="sm"
                disabled={submitting}
                onClick={onClearBasket}
              >
                Clear basket
              </Button>
            ) : null}
          </div>
        </CardHeader>

        <CardContent className="flex flex-col gap-5">
          {submitProblem ? (
            <ProblemBanner
              problem={submitProblem}
              heading={
                submitProblem.uiKind === 'csrf-resynced'
                  ? submitProblem.title
                  : 'Order could not be placed'
              }
              onRetry={
                isRetryableMutationProblem(submitProblem)
                  ? () => {
                      void submitOrder();
                    }
                  : undefined
              }
              onDismiss={() => setSubmitProblem(null)}
            />
          ) : null}

          {basketLines.length === 0 ? (
            <EmptyState
              icon={<ShoppingBasket className="h-6 w-6" aria-hidden="true" />}
              title="Your basket is empty"
              description="Add fresh weighed produce or pantry staples from the catalogue to calculate live totals and place a delivery order."
            />
          ) : (
            <form onSubmit={handleFormSubmit} noValidate className="flex flex-col gap-5">
              <div role="list" aria-label="Basket lines" className="flex flex-col gap-3">
                {pricing.lines.map((line) => {
                  const unitNoun = line.sellingMethod === 'weighed' ? 'grams' : 'pieces';
                  return (
                    <div
                      key={line.productCode}
                      role="listitem"
                      className="rounded-control border border-border bg-surface p-3"
                    >
                      <div className="flex flex-wrap items-start justify-between gap-2">
                        <div>
                          <div className="font-medium text-foreground">{line.productName}</div>
                          <div className="font-mono text-xs text-muted-foreground">
                            {line.productCode} ·{' '}
                            {formatProductPriceLabel(line.agreedPriceCents, line.sellingMethod)}
                          </div>
                        </div>
                        <div className="flex items-center gap-2">
                          <span className="font-mono text-sm font-semibold tabular-nums text-foreground">
                            {formatEuroCents(line.estimatedAmountCents)}
                          </span>
                          <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            disabled={submitting}
                            aria-label={`Remove line ${line.productCode}`}
                            onClick={() => {
                              idempotencyRef.current = null;
                              setLineDraftOverrides((prev) => {
                                const next = { ...prev };
                                delete next[line.productCode];
                                return next;
                              });
                              onRemoveLine(line.productCode);
                            }}
                          >
                            <Trash2 className="h-3.5 w-3.5" aria-hidden="true" />
                            <span>Remove line</span>
                          </Button>
                        </div>
                      </div>

                      <div className="mt-2">
                        <FormField
                          label={`Basket quantity for ${line.productCode} (${unitNoun})`}
                          description={
                            line.upperWeightLimitGrams !== null
                              ? `+10% weighed tolerance up to ${String(line.upperWeightLimitGrams)} g`
                              : 'Exact piece count'
                          }
                          error={lineFieldErrors[line.productCode]}
                        >
                          {(controlProps) => (
                            <Input
                              {...controlProps}
                              type="text"
                              inputMode="numeric"
                              value={getLineDraft(line)}
                              disabled={submitting}
                              onChange={(e) => handleLineDraftChange(line, e.target.value)}
                            />
                          )}
                        </FormField>
                      </div>
                    </div>
                  );
                })}
              </div>

              <div className="rounded-control border border-border bg-muted p-3.5 text-sm">
                <div className="flex items-center justify-between py-1">
                  <span className="text-muted-foreground">Estimated merchandise subtotal</span>
                  <span className="font-mono font-medium tabular-nums text-foreground">
                    {formatEuroCents(pricing.estimatedMerchandiseTotalCents)}
                  </span>
                </div>
                <div className="flex items-center justify-between py-1">
                  <span className="text-muted-foreground">Delivery fee</span>
                  <span className="font-mono font-medium tabular-nums text-foreground">
                    {pricing.deliveryFeeCents === 0
                      ? '€0.00 (Free delivery)'
                      : formatEuroCents(pricing.deliveryFeeCents)}
                  </span>
                </div>
                <Separator className="my-2" />
                <div className="flex items-center justify-between py-1 font-semibold">
                  <span className="text-foreground">Estimated order total</span>
                  <span className="font-mono tabular-nums text-foreground">
                    {formatEuroCents(pricing.estimatedTotalCents)}
                  </span>
                </div>
                <div className="flex items-center justify-between py-1">
                  <span className="text-xs text-muted-foreground">
                    Maximum payment authorization (+10% weighed tolerance)
                  </span>
                  <span className="font-mono text-sm font-semibold tabular-nums text-foreground">
                    {formatEuroCents(pricing.maximumTotalCents)}
                  </span>
                </div>
                <div className="mt-2 flex flex-wrap items-center gap-2">
                  {pricing.meetsMinimumOrderValue ? (
                    <Badge tone="success">Minimum €15.00 merchandise value met</Badge>
                  ) : (
                    <Badge tone="warning">
                      Add {formatEuroCents(pricing.remainingForMinimumCents)} more merchandise to
                      reach €15.00 minimum
                    </Badge>
                  )}
                </div>
              </div>

              <div className="grid grid-cols-1 gap-3">
                <FormField
                  label="Scheduled delivery date"
                  description="Orders close at 20:00 Europe/London on the evening before delivery."
                  error={fieldErrors.delivery_date}
                >
                  {(controlProps) => (
                    <Input
                      {...controlProps}
                      type="text"
                      value={deliveryDateDraft}
                      placeholder="YYYY-MM-DD"
                      disabled={submitting}
                      onChange={(e) => {
                        idempotencyRef.current = null;
                        setDeliveryDateDraft(e.target.value);
                        clearFieldError('delivery_date');
                      }}
                    />
                  )}
                </FormField>

                <FormField label="Recipient full name" error={fieldErrors.recipient_name}>
                  {(controlProps) => (
                    <Input
                      {...controlProps}
                      type="text"
                      value={recipientNameDraft}
                      placeholder="Ada Lovelace"
                      disabled={submitting}
                      onChange={(e) => {
                        idempotencyRef.current = null;
                        setRecipientNameDraft(e.target.value);
                        clearFieldError('recipient_name');
                      }}
                    />
                  )}
                </FormField>

                <FormField label="Street and number" error={fieldErrors.street_and_number}>
                  {(controlProps) => (
                    <Input
                      {...controlProps}
                      type="text"
                      value={streetDraft}
                      placeholder="12 High St"
                      disabled={submitting}
                      onChange={(e) => {
                        idempotencyRef.current = null;
                        setStreetDraft(e.target.value);
                        clearFieldError('street_and_number');
                      }}
                    />
                  )}
                </FormField>

                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <FormField label="City" error={fieldErrors.city}>
                    {(controlProps) => (
                      <Input
                        {...controlProps}
                        type="text"
                        value={cityDraft}
                        placeholder="London"
                        disabled={submitting}
                        onChange={(e) => {
                          idempotencyRef.current = null;
                          setCityDraft(e.target.value);
                          clearFieldError('city');
                        }}
                      />
                    )}
                  </FormField>

                  <FormField label="Postcode" error={fieldErrors.postcode}>
                    {(controlProps) => (
                      <Input
                        {...controlProps}
                        type="text"
                        value={postcodeDraft}
                        placeholder="SW1A 1AA"
                        disabled={submitting}
                        onChange={(e) => {
                          idempotencyRef.current = null;
                          setPostcodeDraft(e.target.value);
                          clearFieldError('postcode');
                        }}
                      />
                    )}
                  </FormField>
                </div>

                <FormField
                  label="Delivery note (optional)"
                  description="1–200 characters, without leading or trailing spaces."
                  error={fieldErrors.delivery_note}
                >
                  {(controlProps) => (
                    <Textarea
                      {...controlProps}
                      rows={2}
                      value={deliveryNoteDraft}
                      placeholder="Leave by the back gate"
                      disabled={submitting}
                      onChange={(e) => {
                        idempotencyRef.current = null;
                        setDeliveryNoteDraft(e.target.value);
                        clearFieldError('delivery_note');
                      }}
                    />
                  )}
                </FormField>
              </div>

              <Button type="submit" variant="primary" disabled={submitting}>
                <CheckCircle2 className="h-4 w-4" aria-hidden="true" />
                <span>{submitting ? 'Placing order...' : 'Place order'}</span>
              </Button>
            </form>
          )}
        </CardContent>
      </Card>
    </section>
  );
}
