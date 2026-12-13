// @implements UC-016, UC-010, BR-ORD-016, BR-ORD-030, BR-GEN-002, BR-GEN-003, BR-GEN-004
import { useEffect, useMemo, useRef, useState, type FormEvent } from 'react';

import {
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  DataTable,
  EmptyState,
  FormField,
  Input,
  ProblemBanner,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Separator,
  Skeleton,
  type DataTableColumn,
} from '@kit/ui';
import { useQuery } from '@tanstack/react-query';
import {
  Ban,
  CreditCard,
  Eye,
  Package,
  RotateCcw,
  Search,
  StickyNote,
  Truck,
} from 'lucide-react';

import {
  toStructuredProblem,
  type CustomerOrderSummaryItem,
  type OrderViewResponse,
  type PlacedOrderResponse,
  type StorefrontApiClient,
} from '../../lib/api.js';
import {
  formatCancellationReasonLabel,
  formatEuroCents,
  formatOrderStageLabel,
  formatPaymentStatusLabel,
  formatRefundReasonLabel,
  formatShipmentFailureReasonLabel,
  formatWireQuantityLabel,
  orderStageBadgeTone,
  type CustomerOrderSortOrder,
  type OrderStageValue,
} from '../../lib/pricing.js';
import type { CancelOrderTarget } from '../cancel-order/CancelOrderDialog.js';
import type { PayOrderTarget } from '../pay-order/PayOrderDialog.js';

type StageFilterChoice = 'all' | OrderStageValue;

export interface CompletedOrderMutation {
  readonly orderNumber: string;
  readonly kind: 'placed' | 'paid' | 'cancelled' | 'refunded';
  readonly version: number;
}

export interface OrderTrackingProps {
  readonly api: StorefrontApiClient;
  readonly refreshVersion: number;
  readonly selectedOrderNumber: string | null;
  readonly recentlyPlacedOrder?: PlacedOrderResponse | null;
  readonly completedMutation?: CompletedOrderMutation | null;
  readonly onSelectOrderNumber: (orderNumber: string | null) => void;
  readonly onSelectPayOrder: (
    target: PayOrderTarget,
    triggerElement?: HTMLElement | null,
  ) => void;
  readonly onSelectCancelOrder: (
    target: CancelOrderTarget,
    triggerElement?: HTMLElement | null,
  ) => void;
  readonly onSelectRequestRefund: (
    order: OrderViewResponse,
    triggerElement?: HTMLElement | null,
  ) => void;
  readonly onSessionExpired?: () => void | Promise<void>;
}

export function OrderTracking({
  api,
  refreshVersion,
  selectedOrderNumber,
  recentlyPlacedOrder,
  completedMutation,
  onSelectOrderNumber,
  onSelectPayOrder,
  onSelectCancelOrder,
  onSelectRequestRefund,
  onSessionExpired,
}: OrderTrackingProps) {
  const sectionRef = useRef<HTMLElement | null>(null);
  const lastFocusedMutationVersionRef = useRef(0);

  const [searchDraft, setSearchDraft] = useState('');
  const [appliedQuery, setAppliedQuery] = useState('');
  const [stageFilter, setStageFilter] = useState<StageFilterChoice>('all');
  const [sortOrder, setSortOrder] = useState<CustomerOrderSortOrder>('placed_at_desc');
  const [pageSize, setPageSize] = useState<number>(20);
  const [cursorTrail, setCursorTrail] = useState<ReadonlyArray<string | undefined>>([undefined]);

  const [lookupDraft, setLookupDraft] = useState('');
  const [lookupError, setLookupError] = useState<string | null>(null);

  const activeCursor = cursorTrail[cursorTrail.length - 1];
  const currentPageNumber = cursorTrail.length;

  function resetToFirstPage(): void {
    setCursorTrail([undefined]);
  }

  function handleSearchSubmit(event: FormEvent<HTMLFormElement>): void {
    event.preventDefault();
    setAppliedQuery(searchDraft.trim());
    resetToFirstPage();
  }

  function handleClearFilters(): void {
    setSearchDraft('');
    setAppliedQuery('');
    setStageFilter('all');
    setSortOrder('placed_at_desc');
    resetToFirstPage();
  }

  function handleLookupSubmit(event: FormEvent<HTMLFormElement>): void {
    event.preventDefault();
    const trimmed = lookupDraft.trim();
    if (!trimmed) {
      setLookupError('Enter an order number to inspect (for example O-1001).');
      return;
    }
    setLookupError(null);
    onSelectOrderNumber(trimmed);
  }

  const hasActiveFilters =
    appliedQuery.length > 0 || stageFilter !== 'all' || sortOrder !== 'placed_at_desc';

  const ordersQuery = useQuery({
    queryKey: [
      'storefront-customer-orders',
      refreshVersion,
      appliedQuery,
      stageFilter,
      sortOrder,
      pageSize,
      activeCursor ?? null,
    ],
    queryFn: () =>
      api.listCustomerOrders({
        ...(appliedQuery ? { q: appliedQuery } : {}),
        ...(stageFilter !== 'all' ? { stage: stageFilter } : {}),
        sort: sortOrder,
        limit: pageSize,
        ...(activeCursor ? { cursor: activeCursor } : {}),
      }),
    retry: false,
  });

  const detailQuery = useQuery({
    queryKey: ['storefront-order-detail', selectedOrderNumber, refreshVersion],
    queryFn: () => api.trackOrder(selectedOrderNumber!),
    enabled: Boolean(selectedOrderNumber),
    retry: false,
  });

  const rows = ordersQuery.data?.orders ?? [];
  const nextCursor = ordersQuery.data?.next_cursor ?? null;
  const ordersProblem = ordersQuery.error ? toStructuredProblem(ordersQuery.error) : null;
  const detailProblem = detailQuery.error ? toStructuredProblem(detailQuery.error) : null;

  const isOrdersAuthExpired =
    ordersProblem !== null &&
    (ordersProblem.status === 401 || ordersProblem.code === 'not-authenticated');
  const isDetailAuthExpired =
    detailProblem !== null &&
    (detailProblem.status === 401 || detailProblem.code === 'not-authenticated');

  useEffect(() => {
    if (isOrdersAuthExpired || isDetailAuthExpired) {
      void onSessionExpired?.();
    }
  }, [isOrdersAuthExpired, isDetailAuthExpired, onSessionExpired]);

  useEffect(() => {
    if (
      !completedMutation ||
      completedMutation.version <= 0 ||
      completedMutation.version !== refreshVersion ||
      lastFocusedMutationVersionRef.current === completedMutation.version ||
      ordersQuery.isLoading ||
      ordersQuery.isFetching ||
      (Boolean(selectedOrderNumber) && (detailQuery.isLoading || detailQuery.isFetching))
    ) {
      return;
    }
    const root = sectionRef.current;
    if (!root) {
      return;
    }
    if (
      (ordersQuery.isError && !isOrdersAuthExpired) ||
      (Boolean(selectedOrderNumber) && detailQuery.isError && !isDetailAuthExpired)
    ) {
      lastFocusedMutationVersionRef.current = completedMutation.version;
      root.focus();
      return;
    }
    if (!ordersQuery.isSuccess) {
      return;
    }

    lastFocusedMutationVersionRef.current = completedMutation.version;
    const buttons = Array.from(root.querySelectorAll('button'));
    const ord = completedMutation.orderNumber;

    const findButtonByAriaLabel = (expected: string) =>
      buttons.find((btn) => btn.getAttribute('aria-label') === expected);

    if (completedMutation.kind === 'placed') {
      const target =
        findButtonByAriaLabel(`Authorize payment for ${ord}`) ??
        findButtonByAriaLabel(`Pay for order ${ord}`) ??
        findButtonByAriaLabel(`View details for ${ord}`);
      if (target) {
        target.focus();
        return;
      }
    }

    if (completedMutation.kind === 'paid') {
      const target =
        findButtonByAriaLabel(`Cancel order ${ord}`) ??
        findButtonByAriaLabel(`Cancel this order ${ord}`) ??
        findButtonByAriaLabel(`View details for ${ord}`);
      if (target) {
        target.focus();
        return;
      }
    }

    if (completedMutation.kind === 'cancelled') {
      const target = findButtonByAriaLabel(`View details for ${ord}`);
      if (target) {
        target.focus();
        return;
      }
    }

    if (completedMutation.kind === 'refunded') {
      const target =
        findButtonByAriaLabel(`Request line refund for ${ord}`) ??
        findButtonByAriaLabel(`View details for ${ord}`);
      if (target) {
        target.focus();
        return;
      }
    }

    const firstRowBtn = buttons.find((btn) =>
      (btn.getAttribute('aria-label') ?? '').startsWith('View details for '),
    );
    if (firstRowBtn) {
      firstRowBtn.focus();
      return;
    }

    const clearFiltersBtn = buttons.find((btn) => btn.textContent?.trim() === 'Clear filters');
    if (clearFiltersBtn) {
      clearFiltersBtn.focus();
      return;
    }
    root.focus();
  }, [
    completedMutation,
    refreshVersion,
    selectedOrderNumber,
    ordersQuery.isLoading,
    ordersQuery.isFetching,
    ordersQuery.isSuccess,
    ordersQuery.isError,
    isOrdersAuthExpired,
    detailQuery.isLoading,
    detailQuery.isFetching,
    detailQuery.isError,
    isDetailAuthExpired,
    rows,
    detailQuery.data,
  ]);

  const columns: ReadonlyArray<DataTableColumn<CustomerOrderSummaryItem>> = useMemo(
    () => [
      {
        id: 'order',
        header: 'Order & Stage',
        cell: (row) => (
          <div className="flex flex-col gap-1">
            <div className="flex flex-wrap items-center gap-2">
              <span className="font-mono font-semibold text-foreground">{row.order_number}</span>
              <Badge tone={orderStageBadgeTone(row.stage)}>
                {formatOrderStageLabel(row.stage)}
              </Badge>
            </div>
            <span className="font-mono text-xs tabular-nums text-muted-foreground">
              Placed {row.placed_at} · {row.line_count} {row.line_count === 1 ? 'line' : 'lines'}
            </span>
          </div>
        ),
      },
      {
        id: 'schedule',
        header: 'Delivery & Cut-off',
        cell: (row) => (
          <div className="flex flex-col gap-1 font-mono text-xs tabular-nums">
            <span className="font-semibold text-foreground">Delivery {row.delivery_date}</span>
            <span className="text-muted-foreground">Cut-off {row.order_cut_off}</span>
          </div>
        ),
      },
      {
        id: 'totals',
        header: 'Totals & Payment',
        cell: (row) => (
          <div className="flex flex-col gap-1 text-xs">
            <span className="font-mono font-semibold tabular-nums text-foreground">
              {row.final_total_cents !== undefined
                ? `Final ${formatEuroCents(row.final_total_cents)}`
                : `Est. ${formatEuroCents(row.estimated_total_cents)} (max ${formatEuroCents(row.maximum_total_cents)})`}
            </span>
            <span className="text-muted-foreground">
              Payment: {formatPaymentStatusLabel(row.payment_status)}
            </span>
          </div>
        ),
      },
      {
        id: 'actions',
        header: 'Actions',
        className: 'text-right',
        cell: (row) => (
          <div className="flex flex-wrap items-center justify-end gap-1.5">
            <Button
              type="button"
              variant={selectedOrderNumber === row.order_number ? 'secondary' : 'outline'}
              size="sm"
              aria-label={`View details for ${row.order_number}`}
              onClick={() => onSelectOrderNumber(row.order_number)}
            >
              <Eye className="h-3.5 w-3.5" aria-hidden="true" />
              <span>View details</span>
            </Button>

            {row.stage === 'awaiting-payment' ? (
              <Button
                type="button"
                variant="primary"
                size="sm"
                aria-label={`Authorize payment for ${row.order_number}`}
                onClick={(e) =>
                  onSelectPayOrder(
                    {
                      order_number: row.order_number,
                      estimated_total_cents: row.estimated_total_cents,
                      maximum_total_cents: row.maximum_total_cents,
                      order_cut_off: row.order_cut_off,
                    },
                    e.currentTarget,
                  )
                }
              >
                <CreditCard className="h-3.5 w-3.5" aria-hidden="true" />
                <span>Authorize payment</span>
              </Button>
            ) : null}

            {row.cancellable ? (
              <Button
                type="button"
                variant="outline"
                size="sm"
                aria-label={`Cancel order ${row.order_number}`}
                onClick={(e) =>
                  onSelectCancelOrder(
                    {
                      order_number: row.order_number,
                      stage: row.stage,
                      order_cut_off: row.order_cut_off,
                    },
                    e.currentTarget,
                  )
                }
              >
                <Ban className="h-3.5 w-3.5" aria-hidden="true" />
                <span>Cancel order</span>
              </Button>
            ) : null}
          </div>
        ),
      },
    ],
    [selectedOrderNumber, onSelectOrderNumber, onSelectPayOrder, onSelectCancelOrder],
  );

  const detail = detailQuery.data ?? null;
  const isDetailRetryable =
    detailProblem !== null &&
    (detailProblem.status === 502 ||
      detailProblem.status === 503 ||
      detailProblem.status === 504 ||
      detailProblem.status === 0);

  return (
    <section
      ref={sectionRef}
      aria-label="Customer orders explorer"
      tabIndex={-1}
      className="flex flex-col gap-5 focus:outline-none"
    >
      {recentlyPlacedOrder && recentlyPlacedOrder.order_number === selectedOrderNumber ? (
        <Card>
          <CardHeader>
            <div className="flex flex-wrap items-start justify-between gap-2">
              <div>
                <CardTitle>
                  Order placed · {recentlyPlacedOrder.order_number}
                </CardTitle>
                <CardDescription>
                  Authorize payment before cut-off {recentlyPlacedOrder.order_cut_off} to confirm
                  warehouse fulfillment.
                </CardDescription>
              </div>
              <Badge tone="warning">Awaiting payment authorization</Badge>
            </div>
          </CardHeader>
          <CardContent className="flex flex-wrap items-center justify-between gap-4 text-sm">
            <div className="flex flex-wrap items-center gap-4 font-mono tabular-nums">
              <span>
                Delivery fee: <strong>{formatEuroCents(recentlyPlacedOrder.delivery_fee_cents)}</strong>
              </span>
              <span>
                Estimated total:{' '}
                <strong>{formatEuroCents(recentlyPlacedOrder.estimated_total_cents)}</strong>
              </span>
              <span>
                Maximum authorization:{' '}
                <strong>{formatEuroCents(recentlyPlacedOrder.maximum_total_cents)}</strong>
              </span>
            </div>
            {recentlyPlacedOrder.delivery_note ? (
              <div className="inline-flex items-center gap-1.5 rounded-control border border-border-strong bg-muted px-2.5 py-1 text-xs text-foreground">
                <StickyNote className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                <span>{recentlyPlacedOrder.delivery_note}</span>
              </div>
            ) : null}
          </CardContent>
        </Card>
      ) : null}

      <div className="grid grid-cols-1 gap-3 rounded-surface border border-border bg-surface p-4 shadow-surface lg:grid-cols-12">
        <form
          onSubmit={handleSearchSubmit}
          noValidate
          className="flex items-end gap-2 lg:col-span-4"
        >
          <FormField label="Search orders" className="flex-1">
            {(controlProps) => (
              <Input
                {...controlProps}
                type="search"
                value={searchDraft}
                onChange={(e) => setSearchDraft(e.target.value)}
                placeholder="Filter by order number..."
              />
            )}
          </FormField>
          <Button type="submit" variant="secondary">
            <Search className="h-4 w-4" aria-hidden="true" />
            <span>Search orders</span>
          </Button>
        </form>

        <FormField label="Order stage" className="lg:col-span-3">
          {(controlProps) => (
            <Select
              value={stageFilter}
              onValueChange={(val) => {
                setStageFilter(val as StageFilterChoice);
                resetToFirstPage();
              }}
            >
              <SelectTrigger
                id={controlProps.id}
                aria-describedby={controlProps['aria-describedby']}
                aria-invalid={controlProps['aria-invalid']}
              >
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="all">All stages</SelectItem>
                <SelectItem value="awaiting-payment">Awaiting payment</SelectItem>
                <SelectItem value="confirmed">Confirmed</SelectItem>
                <SelectItem value="finalized">Finalized</SelectItem>
                <SelectItem value="dispatched">Dispatched</SelectItem>
                <SelectItem value="delivered">Delivered</SelectItem>
                <SelectItem value="undelivered">Undelivered</SelectItem>
                <SelectItem value="cancelled">Cancelled</SelectItem>
              </SelectContent>
            </Select>
          )}
        </FormField>

        <FormField label="Sort orders" className="lg:col-span-3">
          {(controlProps) => (
            <Select
              value={sortOrder}
              onValueChange={(val) => {
                setSortOrder(val as CustomerOrderSortOrder);
                resetToFirstPage();
              }}
            >
              <SelectTrigger
                id={controlProps.id}
                aria-describedby={controlProps['aria-describedby']}
                aria-invalid={controlProps['aria-invalid']}
              >
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="placed_at_desc">Newest placed</SelectItem>
                <SelectItem value="delivery_date_asc">Delivery date (earliest)</SelectItem>
              </SelectContent>
            </Select>
          )}
        </FormField>

        <FormField label="Orders per page" className="lg:col-span-2">
          {(controlProps) => (
            <Select
              value={String(pageSize)}
              onValueChange={(val) => {
                setPageSize(Number.parseInt(val, 10));
                resetToFirstPage();
              }}
            >
              <SelectTrigger
                id={controlProps.id}
                aria-describedby={controlProps['aria-describedby']}
                aria-invalid={controlProps['aria-invalid']}
              >
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="2">2</SelectItem>
                <SelectItem value="10">10</SelectItem>
                <SelectItem value="20">20</SelectItem>
                <SelectItem value="50">50</SelectItem>
              </SelectContent>
            </Select>
          )}
        </FormField>

        <form
          onSubmit={handleLookupSubmit}
          noValidate
          className="flex items-end gap-2 lg:col-span-8"
        >
          <FormField
            label="Track order number"
            error={lookupError ?? undefined}
            className="flex-1"
          >
            {(controlProps) => (
              <Input
                {...controlProps}
                type="text"
                value={lookupDraft}
                onChange={(e) => {
                  setLookupDraft(e.target.value);
                  setLookupError(null);
                }}
                placeholder="Direct lookup by order number (e.g. O-1001)..."
              />
            )}
          </FormField>
          <Button type="submit" variant="outline">
            <span>Lookup order</span>
          </Button>
        </form>

        {hasActiveFilters ? (
          <div className="flex items-end justify-end lg:col-span-4">
            <Button variant="ghost" size="sm" onClick={handleClearFilters}>
              <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Clear filters</span>
            </Button>
          </div>
        ) : null}
      </div>

      {ordersProblem && !isOrdersAuthExpired ? (
        <ProblemBanner
          problem={ordersProblem}
          heading="Unable to load customer orders"
          onRetry={() => {
            if (ordersProblem.code === 'cursor-invalid' && cursorTrail.length > 1) {
              resetToFirstPage();
            } else {
              void ordersQuery.refetch();
            }
          }}
        />
      ) : (
        <DataTable
          caption="Customer orders"
          columns={columns}
          rows={rows}
          getRowId={(row) => row.order_number}
          loading={ordersQuery.isLoading}
          emptyState={
            <EmptyState
              icon={<Package className="h-6 w-6" aria-hidden="true" />}
              title={
                hasActiveFilters || activeCursor !== undefined
                  ? 'No customer orders match the current filters'
                  : 'You have not placed any orders yet'
              }
              description={
                hasActiveFilters
                  ? 'Clear your active search or stage filter to view all orders under your customer account.'
                  : 'Browse our seasonal produce catalogue to compose your first delivery basket.'
              }
              action={
                hasActiveFilters ? (
                  <Button variant="secondary" onClick={handleClearFilters}>
                    Clear filters
                  </Button>
                ) : undefined
              }
            />
          }
        />
      )}

      {!ordersProblem && (rows.length > 0 || currentPageNumber > 1) ? (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-surface border border-border bg-surface px-4 py-3 text-sm">
          <span className="text-muted-foreground">
            <strong className="font-semibold text-foreground">{`Page ${String(currentPageNumber)}`}</strong>{' '}
            · Showing <strong className="font-semibold text-foreground">{rows.length}</strong>{' '}
            {rows.length === 1 ? 'order' : 'orders'}
          </span>
          <div className="flex items-center gap-2">
            {currentPageNumber > 1 ? (
              <Button variant="ghost" size="sm" onClick={resetToFirstPage}>
                First page
              </Button>
            ) : null}
            <Button
              variant="outline"
              size="sm"
              disabled={currentPageNumber <= 1 || ordersQuery.isFetching}
              onClick={() => {
                setCursorTrail((prev) => (prev.length > 1 ? prev.slice(0, -1) : prev));
              }}
            >
              Previous page
            </Button>
            <Button
              variant="outline"
              size="sm"
              disabled={!nextCursor || ordersQuery.isFetching}
              onClick={() => {
                if (nextCursor) {
                  setCursorTrail((prev) => [...prev, nextCursor]);
                }
              }}
            >
              Next page
            </Button>
          </div>
        </div>
      ) : null}

      {selectedOrderNumber ? (
        <article
          aria-label={`Consolidated order detail for ${selectedOrderNumber}`}
          className="flex flex-col gap-4"
        >
          {detailQuery.isLoading ? (
            <div role="status" aria-label="Loading order details" className="space-y-3">
              <Skeleton className="h-32 w-full" />
              <Skeleton className="h-48 w-full" />
            </div>
          ) : detailProblem && !isDetailAuthExpired ? (
            <ProblemBanner
              problem={detailProblem}
              heading={detailProblem.title}
              onRetry={
                isDetailRetryable
                  ? () => {
                      void detailQuery.refetch();
                    }
                  : undefined
              }
              onDismiss={() => onSelectOrderNumber(null)}
            />
          ) : detail ? (
            <Card>
              <CardHeader>
                <div className="flex flex-wrap items-start justify-between gap-3">
                  <div className="flex flex-col gap-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <CardTitle>Order {detail.order_number}</CardTitle>
                      <Badge tone={orderStageBadgeTone(detail.stage)}>
                        {formatOrderStageLabel(detail.stage)}
                      </Badge>
                    </div>
                    <CardDescription className="font-mono text-xs">
                      Delivery {detail.delivery_date} · Cut-off {detail.order_cut_off}
                    </CardDescription>
                    {detail.cancellation_reason ? (
                      <span className="text-xs font-medium text-danger">
                        Cancellation reason:{' '}
                        {formatCancellationReasonLabel(detail.cancellation_reason)}
                      </span>
                    ) : null}
                  </div>

                  <div className="flex flex-wrap items-center gap-2">
                    {detail.stage === 'awaiting-payment' ? (
                      <Button
                        type="button"
                        variant="primary"
                        size="sm"
                        aria-label={`Pay for order ${detail.order_number}`}
                        onClick={(e) =>
                          onSelectPayOrder(
                            {
                              order_number: detail.order_number,
                              estimated_total_cents: detail.totals.estimated_total_cents,
                              maximum_total_cents: detail.totals.maximum_total_cents,
                              order_cut_off: detail.order_cut_off,
                            },
                            e.currentTarget,
                          )
                        }
                      >
                        <CreditCard className="h-4 w-4" aria-hidden="true" />
                        <span>Pay for order</span>
                      </Button>
                    ) : null}

                    {detail.can_be_cancelled ? (
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        aria-label={`Cancel this order ${detail.order_number}`}
                        onClick={(e) =>
                          onSelectCancelOrder(
                            {
                              order_number: detail.order_number,
                              stage: detail.stage,
                              order_cut_off: detail.order_cut_off,
                            },
                            e.currentTarget,
                          )
                        }
                      >
                        <Ban className="h-4 w-4" aria-hidden="true" />
                        <span>Cancel this order</span>
                      </Button>
                    ) : null}

                    {detail.stage === 'delivered' ? (
                      <Button
                        type="button"
                        variant="secondary"
                        size="sm"
                        aria-label={`Request line refund for ${detail.order_number}`}
                        onClick={(e) => onSelectRequestRefund(detail, e.currentTarget)}
                      >
                        <RotateCcw className="h-4 w-4" aria-hidden="true" />
                        <span>Request line refund</span>
                      </Button>
                    ) : null}

                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      aria-label={`Close details for ${detail.order_number}`}
                      onClick={() => onSelectOrderNumber(null)}
                    >
                      Close details
                    </Button>
                  </div>
                </div>
              </CardHeader>

              <CardContent className="flex flex-col gap-5 text-sm">
                <div className="grid grid-cols-1 gap-4 md:grid-cols-3">
                  <div className="rounded-control border border-border bg-muted p-3">
                    <div className="text-xs font-semibold uppercase tracking-wide text-muted-foreground">
                      Delivery destination
                    </div>
                    <div className="mt-1 font-medium text-foreground">
                      {detail.delivery_address.recipient_name}
                    </div>
                    <div className="text-xs text-muted-foreground">
                      {detail.delivery_address.street_and_number}, {detail.delivery_address.city}{' '}
                      {detail.delivery_address.postcode}
                    </div>
                    {detail.delivery_note ? (
                      <div className="mt-2 inline-flex items-center gap-1.5 rounded-control border border-border-strong bg-surface px-2 py-1 text-xs text-foreground">
                        <StickyNote className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                        <span>{detail.delivery_note}</span>
                      </div>
                    ) : null}
                  </div>

                  <div className="rounded-control border border-border bg-muted p-3">
                    <div className="text-xs font-semibold uppercase tracking-wide text-muted-foreground">
                      Totals &amp; Payment
                    </div>
                    <div className="mt-1 flex flex-col gap-1 font-mono text-xs tabular-nums">
                      <span>
                        Status: <strong>{formatPaymentStatusLabel(detail.payment.status)}</strong>
                      </span>
                      <span>
                        Delivery fee: {formatEuroCents(detail.totals.delivery_fee_cents)}
                      </span>
                      <span>
                        Estimated: {formatEuroCents(detail.totals.estimated_total_cents)} (max{' '}
                        {formatEuroCents(detail.totals.maximum_total_cents)})
                      </span>
                      {detail.totals.final_total_cents !== undefined ? (
                        <span className="font-semibold text-foreground">
                          Finalized total: {formatEuroCents(detail.totals.final_total_cents)}
                        </span>
                      ) : null}
                      {detail.payment.authorized_cents !== undefined ? (
                        <span>
                          Authorized: {formatEuroCents(detail.payment.authorized_cents)}
                        </span>
                      ) : null}
                      {detail.payment.captured_cents !== undefined ? (
                        <span>Captured: {formatEuroCents(detail.payment.captured_cents)}</span>
                      ) : null}
                      {detail.payment.released_cents !== undefined ? (
                        <span>Released: {formatEuroCents(detail.payment.released_cents)}</span>
                      ) : null}
                      <span>Refunded paid: {formatEuroCents(detail.payment.refunded_cents)}</span>
                      {detail.payment.latest_decline_reason ? (
                        <span className="text-danger">
                          Earlier decline: {detail.payment.latest_decline_reason}
                        </span>
                      ) : null}
                    </div>
                  </div>

                  <div className="rounded-control border border-border bg-muted p-3">
                    <div className="text-xs font-semibold uppercase tracking-wide text-muted-foreground">
                      Shipment &amp; Carrier
                    </div>
                    {detail.shipment ? (
                      <div className="mt-1 flex flex-col gap-1 text-xs">
                        <div className="inline-flex items-center gap-1.5 font-mono font-semibold text-foreground">
                          <Truck className="h-3.5 w-3.5" aria-hidden="true" />
                          <span>
                            {detail.shipment.carrier_id} · {detail.shipment.tracking_number}
                          </span>
                        </div>
                        {detail.shipment.outcome ? (
                          <span>
                            Outcome:{' '}
                            <strong>
                              {detail.shipment.outcome === 'delivered'
                                ? 'Delivered'
                                : 'Delivery failed'}
                            </strong>
                          </span>
                        ) : (
                          <span>In transit</span>
                        )}
                        {detail.shipment.delivered_at ? (
                          <span className="font-mono text-muted-foreground">
                            Delivered {detail.shipment.delivered_at}
                          </span>
                        ) : null}
                        {detail.shipment.failure_reason ? (
                          <span className="font-medium text-danger">
                            Failure:{' '}
                            {formatShipmentFailureReasonLabel(detail.shipment.failure_reason)}
                          </span>
                        ) : null}
                      </div>
                    ) : (
                      <div className="mt-1 text-xs text-muted-foreground">
                        Shipment tracking appears once warehouse picking and carrier dispatch
                        complete.
                      </div>
                    )}
                  </div>
                </div>

                <div>
                  <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-muted-foreground">
                    Order lines
                  </h3>
                  <div className="divide-y divide-border rounded-control border border-border">
                    {detail.lines.map((line) => (
                      <div
                        key={line.product_code}
                        className="flex flex-wrap items-center justify-between gap-2 px-3.5 py-2.5"
                      >
                        <div className="flex flex-col">
                          <span className="font-medium text-foreground">{line.product_name}</span>
                          <span className="font-mono text-xs text-muted-foreground">
                            {line.product_code} · Requested{' '}
                            {formatWireQuantityLabel(line.requested_quantity)}
                            {line.picked_quantity
                              ? ` · Picked ${formatWireQuantityLabel(line.picked_quantity)}`
                              : ''}
                          </span>
                        </div>
                        <div className="flex flex-col items-end font-mono text-xs tabular-nums">
                          {line.final_amount_cents !== undefined ? (
                            <>
                              <span className="font-semibold text-foreground">
                                Final {formatEuroCents(line.final_amount_cents)}
                              </span>
                              <span className="text-muted-foreground">
                                Est. {formatEuroCents(line.estimated_amount_cents)}
                              </span>
                            </>
                          ) : (
                            <span className="font-semibold text-foreground">
                              Est. {formatEuroCents(line.estimated_amount_cents)}
                            </span>
                          )}
                        </div>
                      </div>
                    ))}
                  </div>
                </div>

                <Separator />

                <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
                  <div>
                    <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-muted-foreground">
                      Refunds ({detail.refunds.length})
                    </h3>
                    {detail.refunds.length === 0 ? (
                      <p className="text-xs text-muted-foreground">
                        No refunds recorded for this order.
                      </p>
                    ) : (
                      <ul className="space-y-2 text-xs">
                        {detail.refunds.map((ref) => (
                          <li
                            key={ref.reference}
                            className="flex flex-wrap items-center justify-between gap-2 rounded-control border border-border px-3 py-2"
                          >
                            <div className="flex flex-col">
                              <span className="font-mono font-semibold text-foreground">
                                {ref.reference} · {formatEuroCents(ref.amount_cents)}
                              </span>
                              <span className="text-muted-foreground">
                                {ref.cause === 'delivery-refund'
                                  ? 'Automatic failed-delivery refund'
                                  : `Line refund · ${ref.product_code ?? ''}${
                                      ref.reason ? ` (${formatRefundReasonLabel(ref.reason)})` : ''
                                    }`}
                              </span>
                            </div>
                            <Badge tone={ref.stage === 'paid' ? 'success' : 'info'}>
                              {ref.stage === 'paid' ? 'Paid' : 'Granted'}
                            </Badge>
                          </li>
                        ))}
                      </ul>
                    )}
                  </div>

                  <div>
                    <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-muted-foreground">
                      Chronological history ({detail.history.length})
                    </h3>
                    <ol className="space-y-1.5 text-xs">
                      {detail.history.map((entry, idx) => (
                        <li
                          key={`${entry.event}-${entry.occurred_at}-${String(idx)}`}
                          className="flex items-center justify-between gap-2 rounded-control border border-border px-3 py-1.5"
                        >
                          <span className="font-medium text-foreground">{entry.event}</span>
                          <span className="font-mono text-muted-foreground">
                            {entry.occurred_at}
                          </span>
                        </li>
                      ))}
                    </ol>
                  </div>
                </div>
              </CardContent>
            </Card>
          ) : null}
        </article>
      ) : null}
    </section>
  );
}
