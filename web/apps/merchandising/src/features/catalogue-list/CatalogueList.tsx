// @implements UC-015, BR-ORD-029, BR-GEN-003, BR-GEN-004
import { useEffect, useMemo, useState, type FormEvent } from 'react';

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
import { PackageOpen, RotateCcw, Search } from 'lucide-react';

import {
  toStructuredProblem,
  type CatalogueProductItem,
  type CatalogueSortOrder,
  type MerchandisingApiClient,
} from '../../lib/api.js';
import {
  formatOfferStatusLabel,
  formatProductPriceLabel,
  formatSellingMethodLabel,
  type OfferStatus,
  type SellingMethod,
} from '../../lib/money.js';

type OfferFilterChoice = 'all' | OfferStatus;
type SellingMethodFilterChoice = 'all' | SellingMethod;

export interface CatalogueListProps {
  readonly api: MerchandisingApiClient;
  readonly refreshVersion: number;
  readonly onSelectUpdatePrice: (
    product: CatalogueProductItem,
    triggerElement?: HTMLElement | null,
  ) => void;
  readonly onSelectChangeOfferStatus: (
    product: CatalogueProductItem,
    triggerElement?: HTMLElement | null,
  ) => void;
  readonly onSessionExpired?: () => void | Promise<void>;
}

export function CatalogueList({
  api,
  refreshVersion,
  onSelectUpdatePrice,
  onSelectChangeOfferStatus,
  onSessionExpired,
}: CatalogueListProps) {
  const [searchDraft, setSearchDraft] = useState('');
  const [appliedQuery, setAppliedQuery] = useState('');
  const [offerFilter, setOfferFilter] = useState<OfferFilterChoice>('all');
  const [sellingMethodFilter, setSellingMethodFilter] = useState<SellingMethodFilterChoice>('all');
  const [sortOrder, setSortOrder] = useState<CatalogueSortOrder>('name_asc');
  const [pageSize, setPageSize] = useState<number>(20);
  // cursorTrail[0] is always `undefined` (page 1); subsequent entries store continuation cursors.
  const [cursorTrail, setCursorTrail] = useState<ReadonlyArray<string | undefined>>([undefined]);

  const activeCursor = cursorTrail[cursorTrail.length - 1];
  const currentPageNumber = cursorTrail.length;

  function resetToFirstPage(): void {
    setCursorTrail([undefined]);
  }

  function handleSearchSubmit(event: FormEvent<HTMLFormElement>): void {
    event.preventDefault();
    const nextTrimmed = searchDraft.trim();
    setAppliedQuery(nextTrimmed);
    resetToFirstPage();
  }

  function handleClearFilters(): void {
    setSearchDraft('');
    setAppliedQuery('');
    setOfferFilter('all');
    setSellingMethodFilter('all');
    setSortOrder('name_asc');
    resetToFirstPage();
  }

  const hasActiveFilters =
    appliedQuery.length > 0 ||
    searchDraft.trim().length > 0 ||
    offerFilter !== 'all' ||
    sellingMethodFilter !== 'all' ||
    sortOrder !== 'name_asc';

  const catalogueQuery = useQuery({
    queryKey: [
      'merchandising-catalogue-products',
      refreshVersion,
      appliedQuery,
      offerFilter,
      sellingMethodFilter,
      sortOrder,
      pageSize,
      activeCursor ?? null,
    ],
    queryFn: () =>
      api.listCatalogueProducts({
        ...(appliedQuery ? { q: appliedQuery } : {}),
        ...(offerFilter !== 'all' ? { offer_status: offerFilter } : {}),
        ...(sellingMethodFilter !== 'all' ? { selling_method: sellingMethodFilter } : {}),
        sort: sortOrder,
        limit: pageSize,
        ...(activeCursor ? { cursor: activeCursor } : {}),
      }),
    retry: false,
  });

  const columns: ReadonlyArray<DataTableColumn<CatalogueProductItem>> = useMemo(
    () => [
      {
        id: 'code',
        header: 'Code',
        cell: (row) => <span className="font-mono font-semibold text-foreground">{row.code}</span>,
      },
      {
        id: 'name',
        header: 'Product name',
        cell: (row) => <span className="font-medium text-foreground">{row.name}</span>,
      },
      {
        id: 'sellingMethod',
        header: 'Selling method',
        cell: (row) => (
          <Badge tone="outline">{formatSellingMethodLabel(row.selling_method)}</Badge>
        ),
      },
      {
        id: 'offerStatus',
        header: 'Offer status',
        cell: (row) => (
          <Badge tone={row.offer_status === 'on-offer' ? 'success' : 'neutral'}>
            {formatOfferStatusLabel(row.offer_status)}
          </Badge>
        ),
      },
      {
        id: 'price',
        header: 'Price',
        numeric: true,
        cell: (row) => formatProductPriceLabel(row.price_cents, row.selling_method),
      },
      {
        id: 'actions',
        header: 'Actions',
        cell: (row) => (
          <div className="flex flex-wrap items-center justify-end gap-1.5">
            <Button
              variant="outline"
              size="sm"
              aria-label={`Set price for ${row.code}`}
              onClick={(e) => onSelectUpdatePrice(row, e.currentTarget)}
            >
              Set price
            </Button>
            {row.offer_status === 'on-offer' ? (
              <Button
                variant="outline"
                size="sm"
                aria-label={`Withdraw ${row.code} from offer`}
                onClick={(e) => onSelectChangeOfferStatus(row, e.currentTarget)}
              >
                Withdraw
              </Button>
            ) : (
              <Button
                variant="secondary"
                size="sm"
                aria-label={`Return to offer for ${row.code}`}
                onClick={(e) => onSelectChangeOfferStatus(row, e.currentTarget)}
              >
                Return to offer
              </Button>
            )}
          </div>
        ),
      },
    ],
    [onSelectChangeOfferStatus, onSelectUpdatePrice],
  );

  const rows = catalogueQuery.data?.products ?? [];
  const nextCursor = catalogueQuery.data?.next_cursor ?? null;
  const queryProblem = catalogueQuery.error ? toStructuredProblem(catalogueQuery.error) : null;
  const isAuthExpiredProblem =
    queryProblem !== null &&
    (queryProblem.status === 401 || queryProblem.code === 'not-authenticated');

  useEffect(() => {
    if (isAuthExpiredProblem) {
      void onSessionExpired?.();
    }
  }, [isAuthExpiredProblem, onSessionExpired]);

  return (
    <section aria-label="Catalogue products explorer" className="flex flex-col gap-4">
      <div className="grid grid-cols-1 gap-3 rounded-surface border border-border bg-surface p-4 shadow-surface md:grid-cols-12">
        <form
          onSubmit={handleSearchSubmit}
          className="flex flex-col gap-2 sm:flex-row sm:items-end md:col-span-5"
        >
          <FormField label="Search catalogue" className="flex-1">
            {(controlProps) => (
              <Input
                {...controlProps}
                type="search"
                value={searchDraft}
                onChange={(e) => setSearchDraft(e.target.value)}
                placeholder="Filter by product code or name..."
              />
            )}
          </FormField>
          <div className="flex items-center gap-2">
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

        <FormField label="Offer status" className="md:col-span-2">
          {(controlProps) => (
            <Select
              value={offerFilter}
              onValueChange={(val) => {
                setOfferFilter(val as OfferFilterChoice);
                resetToFirstPage();
              }}
            >
              <SelectTrigger id={controlProps.id}>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="all">All</SelectItem>
                <SelectItem value="on-offer">On offer</SelectItem>
                <SelectItem value="withdrawn">Withdrawn</SelectItem>
              </SelectContent>
            </Select>
          )}
        </FormField>

        <FormField label="Selling method" className="md:col-span-2">
          {(controlProps) => (
            <Select
              value={sellingMethodFilter}
              onValueChange={(val) => {
                setSellingMethodFilter(val as SellingMethodFilterChoice);
                resetToFirstPage();
              }}
            >
              <SelectTrigger id={controlProps.id}>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="all">All</SelectItem>
                <SelectItem value="weighed">Weighed</SelectItem>
                <SelectItem value="unit">Unit</SelectItem>
              </SelectContent>
            </Select>
          )}
        </FormField>

        <FormField label="Sort by" className="md:col-span-2">
          {(controlProps) => (
            <Select
              value={sortOrder}
              onValueChange={(val) => {
                setSortOrder(val as CatalogueSortOrder);
                resetToFirstPage();
              }}
            >
              <SelectTrigger id={controlProps.id}>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="name_asc">Product name</SelectItem>
                <SelectItem value="code_asc">Product code</SelectItem>
                <SelectItem value="price_asc">Price: low to high</SelectItem>
                <SelectItem value="price_desc">Price: high to low</SelectItem>
              </SelectContent>
            </Select>
          )}
        </FormField>

        <FormField label="Rows per page" className="md:col-span-1">
          {(controlProps) => (
            <Select
              value={String(pageSize)}
              onValueChange={(val) => {
                setPageSize(Number.parseInt(val, 10));
                resetToFirstPage();
              }}
            >
              <SelectTrigger id={controlProps.id}>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="2">2</SelectItem>
                <SelectItem value="5">5</SelectItem>
                <SelectItem value="10">10</SelectItem>
                <SelectItem value="20">20</SelectItem>
                <SelectItem value="50">50</SelectItem>
                <SelectItem value="100">100</SelectItem>
              </SelectContent>
            </Select>
          )}
        </FormField>
      </div>

      {isAuthExpiredProblem ? null : queryProblem ? (
        <ProblemBanner
          problem={queryProblem}
          heading="Unable to load catalogue products"
          retryLabel={queryProblem.code === 'cursor-invalid' ? 'Return to first page' : 'Retry'}
          onRetry={() => {
            if (queryProblem.code === 'cursor-invalid' && activeCursor !== undefined) {
              resetToFirstPage();
            } else {
              void catalogueQuery.refetch();
            }
          }}
        />
      ) : (
        <>
          <DataTable
            caption="Catalogue products"
            hideCaption
            columns={columns}
            rows={rows}
            getRowId={(row) => row.code}
            loading={catalogueQuery.isLoading}
            emptyState={
              <EmptyState
                icon={<PackageOpen className="h-5 w-5" />}
                title="No catalogue products match"
                description={
                  hasActiveFilters
                    ? 'No stored products match the current search or filter selection.'
                    : 'No products have been registered in the Shop catalogue yet.'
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
              {rows.length === 1 ? 'product' : 'products'}
            </span>

            <div className="flex items-center gap-2">
              <Button
                variant="outline"
                size="sm"
                disabled={currentPageNumber <= 1 || catalogueQuery.isFetching}
                onClick={resetToFirstPage}
              >
                First page
              </Button>
              <Button
                variant="outline"
                size="sm"
                disabled={currentPageNumber <= 1 || catalogueQuery.isFetching}
                onClick={() => {
                  setCursorTrail((prev) => (prev.length > 1 ? prev.slice(0, -1) : prev));
                }}
              >
                Previous page
              </Button>
              <Button
                variant="outline"
                size="sm"
                disabled={nextCursor === null || catalogueQuery.isFetching}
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
