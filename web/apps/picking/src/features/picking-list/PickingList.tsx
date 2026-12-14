// @implements UC-005, BR-SHP-002, BR-SHP-003
import { useEffect, useRef } from 'react';

import {
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
  EmptyState,
  ProblemBanner,
  Skeleton,
} from '@kit/ui';
import { useQuery } from '@tanstack/react-query';
import { ClipboardCheck, ClipboardList, StickyNote } from 'lucide-react';

import {
  toStructuredProblem,
  type PickingApiClient,
  type PickingListShipmentItem,
} from '../../lib/api.js';
import {
  formatAllowedPickingRangeLabel,
  formatRequestedQuantityLabel,
  isGramsQuantity,
} from '../../lib/quantities.js';

export interface PickingListProps {
  readonly api: PickingApiClient;
  readonly refreshVersion: number;
  readonly completedMutationVersion?: number;
  readonly onSelectRecordPicking: (
    shipment: PickingListShipmentItem,
    triggerElement?: HTMLElement | null,
  ) => void;
  readonly onSessionExpired?: () => void | Promise<void>;
}

export function PickingList({
  api,
  refreshVersion,
  completedMutationVersion,
  onSelectRecordPicking,
  onSessionExpired,
}: PickingListProps) {
  const sectionRef = useRef<HTMLElement | null>(null);
  const lastFocusedMutationVersionRef = useRef(0);
  const pickingListQuery = useQuery({
    queryKey: ['warehouse-picking-list', refreshVersion],
    queryFn: () => api.viewPickingList(),
    retry: false,
  });

  const shipments = pickingListQuery.data?.shipments ?? [];
  const queryProblem = pickingListQuery.error ? toStructuredProblem(pickingListQuery.error) : null;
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
      completedMutationVersion === undefined ||
      completedMutationVersion <= 0 ||
      completedMutationVersion !== refreshVersion ||
      lastFocusedMutationVersionRef.current === completedMutationVersion ||
      pickingListQuery.isLoading ||
      pickingListQuery.isFetching
    ) {
      return;
    }
    const root = sectionRef.current;
    if (!root) {
      return;
    }
    if (pickingListQuery.isError && !isAuthExpiredProblem) {
      lastFocusedMutationVersionRef.current = completedMutationVersion;
      root.focus();
      return;
    }
    if (!pickingListQuery.isSuccess) {
      return;
    }
    lastFocusedMutationVersionRef.current = completedMutationVersion;
    const buttons = Array.from(root.querySelectorAll('button'));
    const firstPickBtn = buttons.find((btn) =>
      (btn.getAttribute('aria-label') ?? '').startsWith('Record picking for '),
    );
    if (firstPickBtn) {
      firstPickBtn.focus();
      return;
    }
    const checkQueueAgainBtn = buttons.find(
      (btn) => btn.textContent?.trim() === 'Check queue again',
    );
    if (checkQueueAgainBtn) {
      checkQueueAgainBtn.focus();
      return;
    }
    root.focus();
  }, [
    completedMutationVersion,
    refreshVersion,
    pickingListQuery.isLoading,
    pickingListQuery.isFetching,
    pickingListQuery.isSuccess,
    pickingListQuery.isError,
    isAuthExpiredProblem,
    shipments,
  ]);

  return (
    <section
      ref={sectionRef}
      aria-label="Awaiting picking shipments"
      tabIndex={-1}
      className="space-y-4 focus:outline-none"
    >
      {pickingListQuery.isLoading ? (
        <div role="status" aria-label="Loading picking queue" className="space-y-4">
          <Skeleton className="h-44 w-full" />
          <Skeleton className="h-44 w-full" />
        </div>
      ) : queryProblem && !isAuthExpiredProblem ? (
        <ProblemBanner
          problem={queryProblem}
          heading="Unable to load picking queue"
          onRetry={() => {
            void pickingListQuery.refetch();
          }}
        />
      ) : shipments.length === 0 ? (
        <EmptyState
          icon={<ClipboardCheck className="h-6 w-6" aria-hidden="true" />}
          title="No shipments awaiting picking"
          description="All eligible post-cut-off orders have been picked. Refresh the queue when the next order cut-off window closes."
          action={
            <Button
              variant="secondary"
              onClick={() => {
                void pickingListQuery.refetch();
              }}
            >
              Check queue again
            </Button>
          }
        />
      ) : (
        <>
          <div className="flex items-center justify-between text-sm text-muted-foreground">
        <span>
          Showing <strong className="font-semibold text-foreground">{shipments.length}</strong>{' '}
          {shipments.length === 1 ? 'shipment' : 'shipments'} ready for warehouse picking
        </span>
      </div>

      <div className="grid grid-cols-1 gap-4">
        {shipments.map((shipment) => (
          <Card key={shipment.order_number}>
            <CardHeader className="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
              <div className="space-y-1">
                <div className="flex flex-wrap items-center gap-2">
                  <CardTitle className="font-mono text-lg">{shipment.order_number}</CardTitle>
                  <Badge tone="info">Delivery {shipment.delivery_date}</Badge>
                  <Badge tone="outline">
                    {shipment.lines.length} {shipment.lines.length === 1 ? 'line' : 'lines'}
                  </Badge>
                </div>
                <CardDescription>
                  Awaiting physical picking · Ordered by earliest scheduled delivery date
                </CardDescription>
              </div>

              <Button
                variant="primary"
                aria-label={`Record picking for ${shipment.order_number}`}
                onClick={(e) => onSelectRecordPicking(shipment, e.currentTarget)}
              >
                <ClipboardList className="h-4 w-4" aria-hidden="true" />
                <span>Record picking</span>
              </Button>
            </CardHeader>

            <CardContent className="space-y-4">
              {shipment.delivery_note ? (
                <div className="flex items-start gap-2.5 rounded-control border border-border-strong bg-muted px-3.5 py-2.5 text-sm">
                  <StickyNote className="mt-0.5 h-4 w-4 shrink-0 text-foreground" aria-hidden="true" />
                  <div>
                    <span className="font-semibold text-foreground">Delivery note: </span>
                    <span className="text-foreground">{shipment.delivery_note}</span>
                  </div>
                </div>
              ) : null}

              <div className="overflow-x-auto rounded-control border border-border">
                <table
                  aria-label={`Lines for ${shipment.order_number}`}
                  className="w-full border-collapse text-left text-sm"
                >
                  <thead className="border-b border-border bg-muted text-xs font-semibold uppercase tracking-wide text-muted-foreground">
                    <tr>
                      <th scope="col" className="px-3 py-2.5">
                        Product code
                      </th>
                      <th scope="col" className="px-3 py-2.5">
                        Product name
                      </th>
                      <th scope="col" className="px-3 py-2.5">
                        Method
                      </th>
                      <th scope="col" className="px-3 py-2.5 text-right">
                        Requested
                      </th>
                      <th scope="col" className="px-3 py-2.5 text-right">
                        Allowed picking range
                      </th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-border bg-surface">
                    {shipment.lines.map((line) => {
                      const weighed = isGramsQuantity(line.requested_quantity);
                      return (
                        <tr key={line.product_code}>
                          <td className="px-3 py-2.5 font-mono font-semibold text-foreground">
                            {line.product_code}
                          </td>
                          <td className="px-3 py-2.5 font-medium text-foreground">
                            {line.product_name}
                          </td>
                          <td className="px-3 py-2.5">
                            <Badge tone="outline">{weighed ? 'Weighed' : 'Unit'}</Badge>
                          </td>
                          <td className="px-3 py-2.5 text-right font-mono tabular-nums text-foreground">
                            {formatRequestedQuantityLabel(line.requested_quantity)}
                          </td>
                          <td className="px-3 py-2.5 text-right font-mono tabular-nums text-muted-foreground">
                            {formatAllowedPickingRangeLabel(
                              line.requested_quantity,
                              line.upper_weight_limit_grams,
                            )}
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            </CardContent>
          </Card>
        ))}
      </div>
        </>
      )}
    </section>
  );
}
