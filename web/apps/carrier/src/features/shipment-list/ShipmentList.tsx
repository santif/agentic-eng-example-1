// @implements UC-017, BR-SHP-016, BR-SHP-017, BR-GEN-003, BR-GEN-004
import { useEffect, useMemo, useRef, useState, type FormEvent } from 'react';

import {
  Badge,
  Button,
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
  type DataTableColumn,
} from '@kit/ui';
import { useQuery } from '@tanstack/react-query';
import { PackageCheck, RotateCcw, Search, StickyNote, Truck } from 'lucide-react';

import {
  toStructuredProblem,
  type CarrierApiClient,
  type CarrierShipmentSummaryItem,
} from '../../lib/api.js';
import {
  carrierStageBadgeTone,
  formatCarrierStageLabel,
  formatDeliveryAddressLines,
  formatFailureReasonLabel,
  parseStrictIsoDateFilter,
  type CarrierSortOrder,
  type CarrierVisibleStage,
} from '../../lib/timestamps.js';

type StageFilterChoice = 'all' | CarrierVisibleStage;

export interface CompletedCarrierMutation {
  readonly orderNumber: string;
  readonly kind: 'dispatched' | 'outcome-recorded';
  readonly version: number;
}

export interface ShipmentListProps {
  readonly api: CarrierApiClient;
  readonly refreshVersion: number;
  readonly completedMutation?: CompletedCarrierMutation | null;
  readonly onSelectDispatchShipment: (
    shipment: CarrierShipmentSummaryItem,
    triggerElement?: HTMLElement | null,
  ) => void;
  readonly onSelectRecordOutcome: (
    shipment: CarrierShipmentSummaryItem,
    triggerElement?: HTMLElement | null,
  ) => void;
  readonly onSessionExpired?: () => void | Promise<void>;
}

export function ShipmentList({
  api,
  refreshVersion,
  completedMutation,
  onSelectDispatchShipment,
  onSelectRecordOutcome,
  onSessionExpired,
}: ShipmentListProps) {
  const sectionRef = useRef<HTMLElement | null>(null);
  const lastFocusedMutationVersionRef = useRef(0);
  const [searchDraft, setSearchDraft] = useState('');
  const [appliedQuery, setAppliedQuery] = useState('');
  const [dateDraft, setDateDraft] = useState('');
  const [appliedDeliveryDate, setAppliedDeliveryDate] = useState<string | undefined>(undefined);
  const [dateFieldError, setDateFieldError] = useState<string | null>(null);
  const [stageFilter, setStageFilter] = useState<StageFilterChoice>('all');
  const [sortOrder, setSortOrder] = useState<CarrierSortOrder>('delivery_date_asc');
  const [pageSize, setPageSize] = useState<number>(20);
  const [cursorTrail, setCursorTrail] = useState<ReadonlyArray<string | undefined>>([undefined]);

  const activeCursor = cursorTrail[cursorTrail.length - 1];
  const currentPageNumber = cursorTrail.length;

  function resetToFirstPage(): void {
    setCursorTrail([undefined]);
  }

  function handleFilterSubmit(event: FormEvent<HTMLFormElement>): void {
    event.preventDefault();
    const parsedDate = parseStrictIsoDateFilter(dateDraft);
    if (!parsedDate.valid) {
      setDateFieldError(parsedDate.error);
      return;
    }
    setDateFieldError(null);
    setAppliedDeliveryDate(parsedDate.value);
    setAppliedQuery(searchDraft.trim());
    resetToFirstPage();
  }

  function handleClearFilters(): void {
    setSearchDraft('');
    setAppliedQuery('');
    setDateDraft('');
    setAppliedDeliveryDate(undefined);
    setDateFieldError(null);
    setStageFilter('all');
    setSortOrder('delivery_date_asc');
    resetToFirstPage();
  }

  const hasActiveFilters =
    appliedQuery.length > 0 ||
    appliedDeliveryDate !== undefined ||
    stageFilter !== 'all' ||
    sortOrder !== 'delivery_date_asc';

  const shipmentsQuery = useQuery({
    queryKey: [
      'carrier-shipments',
      refreshVersion,
      appliedQuery,
      stageFilter,
      appliedDeliveryDate ?? null,
      sortOrder,
      pageSize,
      activeCursor ?? null,
    ],
    queryFn: () =>
      api.listCarrierShipments({
        ...(appliedQuery ? { q: appliedQuery } : {}),
        ...(stageFilter !== 'all' ? { stage: stageFilter } : {}),
        ...(appliedDeliveryDate ? { delivery_date: appliedDeliveryDate } : {}),
        sort: sortOrder,
        limit: pageSize,
        ...(activeCursor ? { cursor: activeCursor } : {}),
      }),
    retry: false,
  });

  const columns: ReadonlyArray<DataTableColumn<CarrierShipmentSummaryItem>> = useMemo(
    () => [
      {
        id: 'order',
        header: 'Order & Stage',
        cell: (row) => (
          <div className="flex flex-col gap-1.5">
            <div className="flex flex-wrap items-center gap-2">
              <span className="font-mono font-semibold text-foreground">{row.order_number}</span>
              <Badge tone={carrierStageBadgeTone(row.shipment_stage)}>
                {formatCarrierStageLabel(row.shipment_stage)}
              </Badge>
            </div>
            <span className="font-mono text-xs tabular-nums text-muted-foreground">
              Delivery {row.delivery_date} · {row.line_count}{' '}
              {row.line_count === 1 ? 'line' : 'lines'}
            </span>
          </div>
        ),
      },
      {
        id: 'destination',
        header: 'Delivery address & notes',
        cell: (row) => {
          const addr = formatDeliveryAddressLines(row.delivery_address);
          return (
            <div className="flex flex-col gap-1">
              <span className="font-medium text-foreground">{addr.recipient}</span>
              <span className="text-xs text-muted-foreground">{addr.locality}</span>
              {row.delivery_note ? (
                <div className="mt-1 inline-flex items-center gap-1.5 rounded-control border border-border-strong bg-muted px-2 py-1 text-xs text-foreground">
                  <StickyNote className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                  <span>{row.delivery_note}</span>
                </div>
              ) : null}
            </div>
          );
        },
      },
      {
        id: 'custody',
        header: 'Tracking & custody',
        cell: (row) => {
          if (!row.tracking_number) {
            return (
              <span className="text-xs text-muted-foreground">
                Awaiting carrier collection
              </span>
            );
          }
          return (
            <div className="flex flex-col gap-1 text-xs">
              <span className="font-mono font-semibold text-foreground">
                {row.tracking_number}
              </span>
              {row.handed_over_at ? (
                <span className="font-mono tabular-nums text-muted-foreground">
                  Handed over {row.handed_over_at}
                </span>
              ) : null}
              {row.delivered_at ? (
                <span className="font-mono tabular-nums text-foreground">
                  Delivered {row.delivered_at}
                </span>
              ) : null}
              {row.failure_reason ? (
                <span className="font-medium text-foreground">
                  Failed: {formatFailureReasonLabel(row.failure_reason)}
                </span>
              ) : null}
            </div>
          );
        },
      },
      {
        id: 'actions',
        header: 'Actions',
        cell: (row) => {
          if (row.shipment_stage === 'picked') {
            return (
              <div className="flex justify-end">
                <Button
                  variant="primary"
                  size="sm"
                  aria-label={`Dispatch shipment for ${row.order_number}`}
                  onClick={(e) => onSelectDispatchShipment(row, e.currentTarget)}
                >
                  <Truck className="h-4 w-4" aria-hidden="true" />
                  <span>Dispatch shipment</span>
                </Button>
              </div>
            );
          }
          if (row.shipment_stage === 'dispatched') {
            return (
              <div className="flex justify-end">
                <Button
                  variant="secondary"
                  size="sm"
                  aria-label={`Record outcome for ${row.order_number}`}
                  onClick={(e) => onSelectRecordOutcome(row, e.currentTarget)}
                >
                  <PackageCheck className="h-4 w-4" aria-hidden="true" />
                  <span>Record outcome</span>
                </Button>
              </div>
            );
          }
          return (
            <div className="flex justify-end">
              <span className="text-xs font-medium text-muted-foreground">Terminal outcome</span>
            </div>
          );
        },
      },
    ],
    [onSelectDispatchShipment, onSelectRecordOutcome],
  );

  const rows = shipmentsQuery.data?.shipments ?? [];
  const nextCursor = shipmentsQuery.data?.next_cursor ?? null;
  const queryProblem = shipmentsQuery.error ? toStructuredProblem(shipmentsQuery.error) : null;
  const isAuthExpiredProblem =
    queryProblem !== null &&
    (queryProblem.status === 401 || queryProblem.code === 'not-authenticated');

  useEffect(() => {
    if (isAuthExpiredProblem) {
      void onSessionExpired?.();
    }
  }, [isAuthExpiredProblem, onSessionExpired]);

  useEffect(() => {
    if (
      !completedMutation ||
      completedMutation.version <= 0 ||
      completedMutation.version !== refreshVersion ||
      lastFocusedMutationVersionRef.current === completedMutation.version ||
      shipmentsQuery.isLoading ||
      shipmentsQuery.isFetching
    ) {
      return;
    }
    const root = sectionRef.current;
    if (!root) {
      return;
    }
    if (shipmentsQuery.isError && !isAuthExpiredProblem) {
      lastFocusedMutationVersionRef.current = completedMutation.version;
      root.focus();
      return;
    }
    if (!shipmentsQuery.isSuccess) {
      return;
    }
    lastFocusedMutationVersionRef.current = completedMutation.version;
    const buttons = Array.from(root.querySelectorAll('button'));
    if (completedMutation.kind === 'dispatched') {
      const targetOutcomeLabel = `Record outcome for ${completedMutation.orderNumber}`;
      const sameOrderOutcomeBtn = buttons.find(
        (btn) => btn.getAttribute('aria-label') === targetOutcomeLabel,
      );
      if (sameOrderOutcomeBtn) {
        sameOrderOutcomeBtn.focus();
        return;
      }
    }
    const firstRowActionBtn = buttons.find((btn) => {
      const label = btn.getAttribute('aria-label') ?? '';
      return (
        label.startsWith('Dispatch shipment for ') ||
        label.startsWith('Record outcome for ')
      );
    });
    if (firstRowActionBtn) {
      firstRowActionBtn.focus();
      return;
    }
    const clearFiltersBtn = buttons.find(
      (btn) => btn.textContent?.trim() === 'Clear filters',
    );
    if (clearFiltersBtn) {
      clearFiltersBtn.focus();
      return;
    }
    root.focus();
  }, [
    completedMutation,
    refreshVersion,
    shipmentsQuery.isLoading,
    shipmentsQuery.isFetching,
    shipmentsQuery.isSuccess,
    shipmentsQuery.isError,
    isAuthExpiredProblem,
    rows,
  ]);

  return (
    <section
      ref={sectionRef}
      aria-label="Carrier shipments explorer"
      tabIndex={-1}
      className="flex flex-col gap-4 focus:outline-none"
    >
      <div className="grid grid-cols-1 gap-3 rounded-surface border border-border bg-surface p-4 shadow-surface lg:grid-cols-12">
        <form
          onSubmit={handleFilterSubmit}
          noValidate
          className="grid grid-cols-1 gap-3 sm:grid-cols-12 lg:col-span-7"
        >
          <FormField label="Search shipments" className="sm:col-span-6">
            {(controlProps) => (
              <Input
                {...controlProps}
                type="search"
                value={searchDraft}
                onChange={(e) => setSearchDraft(e.target.value)}
                placeholder="Order, tracking, or postcode..."
              />
            )}
          </FormField>

          <FormField
            label="Delivery date (YYYY-MM-DD)"
            error={dateFieldError ?? undefined}
            className="sm:col-span-4"
          >
            {(controlProps) => (
              <Input
                {...controlProps}
                type="text"
                value={dateDraft}
                onChange={(e) => {
                  setDateDraft(e.target.value);
                  if (dateFieldError) {
                    setDateFieldError(null);
                  }
                }}
                placeholder="2026-03-04"
              />
            )}
          </FormField>

          <div className="flex flex-wrap items-end gap-2 sm:col-span-2">
            <Button type="submit" variant="secondary">
              <Search className="h-4 w-4" aria-hidden="true" />
              <span>Search</span>
            </Button>
            {hasActiveFilters ? (
              <Button type="button" variant="ghost" onClick={handleClearFilters}>
                <RotateCcw className="h-4 w-4" aria-hidden="true" />
                <span>Clear filters</span>
              </Button>
            ) : null}
          </div>
        </form>

        <FormField label="Shipment stage" className="lg:col-span-2">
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
                <SelectItem value="all">All visible stages</SelectItem>
                <SelectItem value="picked">Picked (ready)</SelectItem>
                <SelectItem value="dispatched">Dispatched</SelectItem>
                <SelectItem value="delivered">Delivered</SelectItem>
                <SelectItem value="delivery-failed">Delivery failed</SelectItem>
              </SelectContent>
            </Select>
          )}
        </FormField>

        <FormField label="Sort by" className="lg:col-span-2">
          {(controlProps) => (
            <Select
              value={sortOrder}
              onValueChange={(val) => {
                setSortOrder(val as CarrierSortOrder);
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
                <SelectItem value="delivery_date_asc">Delivery date (earliest)</SelectItem>
                <SelectItem value="order_number_asc">Order number (A–Z)</SelectItem>
              </SelectContent>
            </Select>
          )}
        </FormField>

        <FormField label="Rows per page" className="lg:col-span-1">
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
                <SelectItem value="5">5</SelectItem>
                <SelectItem value="10">10</SelectItem>
                <SelectItem value="20">20</SelectItem>
                <SelectItem value="50">50</SelectItem>
              </SelectContent>
            </Select>
          )}
        </FormField>
      </div>

      {isAuthExpiredProblem ? null : queryProblem ? (
        <ProblemBanner
          problem={queryProblem}
          heading="Unable to load carrier shipments"
          retryLabel={queryProblem.code === 'cursor-invalid' ? 'Return to first page' : 'Retry'}
          onRetry={() => {
            if (queryProblem.code === 'cursor-invalid' && activeCursor !== undefined) {
              resetToFirstPage();
            } else {
              void shipmentsQuery.refetch();
            }
          }}
        />
      ) : (
        <>
          <DataTable
            caption="Carrier shipments"
            hideCaption
            columns={columns}
            rows={rows}
            getRowId={(row) => row.order_number}
            loading={shipmentsQuery.isLoading}
            emptyState={
              <EmptyState
                icon={<Truck className="h-5 w-5" aria-hidden="true" />}
                title={
                  hasActiveFilters
                    ? 'No shipments match active filters'
                    : 'No carrier shipments available'
                }
                description={
                  hasActiveFilters
                    ? 'No picked or assigned shipments match the current search, stage, or delivery-date filter.'
                    : 'No picked shipments await parcel collection and no post-dispatch shipments are assigned to your carrier account yet.'
                }
                action={
                  hasActiveFilters ? (
                    <Button variant="outline" onClick={handleClearFilters}>
                      Clear filters
                    </Button>
                  ) : undefined
                }
              />
            }
          />

          <div className="flex flex-wrap items-center justify-between gap-3 rounded-surface border border-border bg-surface px-4 py-2.5 text-xs text-muted-foreground">
            <span className="font-mono tabular-nums">
              Page {currentPageNumber} · Showing {rows.length}{' '}
              {rows.length === 1 ? 'shipment' : 'shipments'}
            </span>

            <div className="flex items-center gap-2">
              <Button
                variant="outline"
                size="sm"
                disabled={currentPageNumber <= 1 || shipmentsQuery.isFetching}
                onClick={resetToFirstPage}
              >
                First page
              </Button>
              <Button
                variant="outline"
                size="sm"
                disabled={currentPageNumber <= 1 || shipmentsQuery.isFetching}
                onClick={() => {
                  setCursorTrail((prev) => (prev.length > 1 ? prev.slice(0, -1) : prev));
                }}
              >
                Previous page
              </Button>
              <Button
                variant="outline"
                size="sm"
                disabled={nextCursor === null || shipmentsQuery.isFetching}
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
        </>
      )}
    </section>
  );
}
