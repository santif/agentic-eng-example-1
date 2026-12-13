// @implements UC-014, BR-ORD-028, BR-ORD-029, BR-GEN-003, BR-GEN-004
import { useEffect, useState, type FormEvent } from 'react';

import {
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
  EmptyState,
  FormField,
  Input,
  ProblemBanner,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Skeleton,
} from '@kit/ui';
import { useQuery } from '@tanstack/react-query';
import { RotateCcw, Search, ShoppingBag, ShoppingBasket } from 'lucide-react';

import {
  toStructuredProblem,
  type OfferedProductItem,
  type StorefrontApiClient,
} from '../../lib/api.js';
import {
  formatProductPriceLabel,
  parseStrictBasketQuantityDraft,
  type BasketLineItem,
  type CatalogueSortOrder,
  type SellingMethod,
} from '../../lib/pricing.js';

type SellingMethodFilterChoice = 'all' | SellingMethod;

export interface BrowseCatalogueProps {
  readonly api: StorefrontApiClient;
  readonly refreshVersion: number;
  readonly basketLines: ReadonlyArray<BasketLineItem>;
  readonly onAddToBasket: (product: OfferedProductItem, quantity: number) => void;
  readonly onSessionExpired?: () => void | Promise<void>;
}

export function BrowseCatalogue({
  api,
  refreshVersion,
  basketLines,
  onAddToBasket,
  onSessionExpired,
}: BrowseCatalogueProps) {
  const [searchDraft, setSearchDraft] = useState('');
  const [appliedQuery, setAppliedQuery] = useState('');
  const [sellingMethodFilter, setSellingMethodFilter] =
    useState<SellingMethodFilterChoice>('all');
  const [sortOrder, setSortOrder] = useState<CatalogueSortOrder>('name_asc');
  const [pageSize, setPageSize] = useState<number>(20);
  const [cursorTrail, setCursorTrail] = useState<ReadonlyArray<string | undefined>>([undefined]);

  const [addQuantityDrafts, setAddQuantityDrafts] = useState<Readonly<Record<string, string>>>({});
  const [addQuantityErrors, setAddQuantityErrors] = useState<Readonly<Record<string, string>>>({});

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
    setSellingMethodFilter('all');
    setSortOrder('name_asc');
    resetToFirstPage();
  }

  const hasActiveFilters =
    appliedQuery.length > 0 || sellingMethodFilter !== 'all' || sortOrder !== 'name_asc';

  const catalogueQuery = useQuery({
    queryKey: [
      'storefront-catalogue',
      refreshVersion,
      appliedQuery,
      sellingMethodFilter,
      sortOrder,
      pageSize,
      activeCursor ?? null,
    ],
    queryFn: () =>
      api.browseCatalogue({
        ...(appliedQuery ? { q: appliedQuery } : {}),
        ...(sellingMethodFilter !== 'all' ? { selling_method: sellingMethodFilter } : {}),
        sort: sortOrder,
        limit: pageSize,
        ...(activeCursor ? { cursor: activeCursor } : {}),
      }),
    retry: false,
  });

  const products = catalogueQuery.data?.products ?? [];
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

  function getQuantityDraft(product: OfferedProductItem): string {
    const existing = addQuantityDrafts[product.code];
    if (existing !== undefined) {
      return existing;
    }
    return product.selling_method === 'weighed' ? '500' : '1';
  }

  function handleAddProduct(product: OfferedProductItem): void {
    const rawDraft = getQuantityDraft(product);
    const parsed = parseStrictBasketQuantityDraft(rawDraft, product.selling_method);
    if (!parsed.valid || parsed.value === null) {
      setAddQuantityErrors((prev) => ({
        ...prev,
        [product.code]: parsed.error ?? 'Invalid quantity.',
      }));
      return;
    }
    setAddQuantityErrors((prev) => {
      if (!(product.code in prev)) {
        return prev;
      }
      const next = { ...prev };
      delete next[product.code];
      return next;
    });
    onAddToBasket(product, parsed.value);
  }

  const basketQuantityByCode = new Map<string, number>();
  for (const line of basketLines) {
    basketQuantityByCode.set(line.productCode, line.quantity);
  }

  return (
    <section
      aria-label="Fresh produce catalogue"
      tabIndex={-1}
      className="flex flex-col gap-4 focus:outline-none"
    >
      <div className="grid grid-cols-1 gap-3 rounded-surface border border-border bg-surface p-4 shadow-surface lg:grid-cols-12">
        <form
          onSubmit={handleSearchSubmit}
          noValidate
          className="flex items-end gap-2 lg:col-span-5"
        >
          <FormField label="Search catalogue" className="flex-1">
            {(controlProps) => (
              <Input
                {...controlProps}
                type="search"
                value={searchDraft}
                onChange={(e) => setSearchDraft(e.target.value)}
                placeholder="Search fruit, vegetables, or pantry..."
              />
            )}
          </FormField>
          <Button type="submit" variant="secondary">
            <Search className="h-4 w-4" aria-hidden="true" />
            <span>Search</span>
          </Button>
        </form>

        <FormField label="Selling method" className="lg:col-span-3">
          {(controlProps) => (
            <Select
              value={sellingMethodFilter}
              onValueChange={(val) => {
                setSellingMethodFilter(val as SellingMethodFilterChoice);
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
                <SelectItem value="all">All selling methods</SelectItem>
                <SelectItem value="weighed">Weighed (grams)</SelectItem>
                <SelectItem value="unit">Unit (pieces)</SelectItem>
              </SelectContent>
            </Select>
          )}
        </FormField>

        <FormField label="Sort catalogue" className="lg:col-span-2">
          {(controlProps) => (
            <Select
              value={sortOrder}
              onValueChange={(val) => {
                setSortOrder(val as CatalogueSortOrder);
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
                <SelectItem value="name_asc">Name (A–Z)</SelectItem>
                <SelectItem value="code_asc">Product code (A–Z)</SelectItem>
                <SelectItem value="price_asc">Price (low to high)</SelectItem>
                <SelectItem value="price_desc">Price (high to low)</SelectItem>
              </SelectContent>
            </Select>
          )}
        </FormField>

        <FormField label="Items per page" className="lg:col-span-2">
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

        {hasActiveFilters ? (
          <div className="flex items-center justify-end lg:col-span-12">
            <Button variant="ghost" size="sm" onClick={handleClearFilters}>
              <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />
              <span>Clear filters</span>
            </Button>
          </div>
        ) : null}
      </div>

      {catalogueQuery.isLoading ? (
        <div role="status" aria-label="Loading offered catalogue" className="grid grid-cols-1 gap-4 md:grid-cols-2">
          <Skeleton className="h-48 w-full" />
          <Skeleton className="h-48 w-full" />
        </div>
      ) : queryProblem && !isAuthExpiredProblem ? (
        <ProblemBanner
          problem={queryProblem}
          heading="Unable to load offered catalogue"
          onRetry={() => {
            if (queryProblem.code === 'cursor-invalid' && cursorTrail.length > 1) {
              resetToFirstPage();
            } else {
              void catalogueQuery.refetch();
            }
          }}
        />
      ) : products.length === 0 ? (
        <EmptyState
          icon={<ShoppingBag className="h-6 w-6" aria-hidden="true" />}
          title={
            hasActiveFilters || activeCursor !== undefined
              ? 'No offered products match the current filters'
              : 'No products are currently on offer'
          }
          description={
            hasActiveFilters
              ? 'Try clearing your search or selling-method filter to browse the full seasonal harvest.'
              : 'Our merchandisers are preparing the next seasonal harvest. Check back shortly.'
          }
          action={
            hasActiveFilters ? (
              <Button variant="secondary" onClick={handleClearFilters}>
                Clear filters
              </Button>
            ) : undefined
          }
        />
      ) : (
        <div role="list" aria-label="Offered products" className="grid grid-cols-1 gap-4 md:grid-cols-2">
          {products.map((product) => {
            const unitLabel = product.selling_method === 'weighed' ? 'grams' : 'pieces';
            const inBasketQty = basketQuantityByCode.get(product.code);
            return (
              <Card key={product.code} role="listitem">
                <CardHeader>
                  <div className="flex flex-wrap items-start justify-between gap-2">
                    <div>
                      <CardTitle>{product.name}</CardTitle>
                      <CardDescription className="mt-1 font-mono text-xs">
                        {product.code}
                      </CardDescription>
                    </div>
                    <div className="flex flex-col items-end gap-1">
                      <span className="font-mono text-base font-semibold tabular-nums text-foreground">
                        {formatProductPriceLabel(product.price_cents, product.selling_method)}
                      </span>
                      <Badge tone={product.selling_method === 'weighed' ? 'info' : 'neutral'}>
                        {product.selling_method === 'weighed'
                          ? 'Weighed · 50 g steps'
                          : 'Unit · by piece'}
                      </Badge>
                    </div>
                  </div>
                </CardHeader>
                <CardContent>
                  <FormField
                    label={`Quantity for ${product.name} (${unitLabel})`}
                    description={
                      product.selling_method === 'weighed'
                        ? '50 g – 10,000 g in 50 g increments (+10% picking tolerance)'
                        : '1 – 50 pieces'
                    }
                    error={addQuantityErrors[product.code]}
                  >
                    {(controlProps) => (
                      <Input
                        {...controlProps}
                        type="text"
                        inputMode="numeric"
                        value={getQuantityDraft(product)}
                        onChange={(e) => {
                          const val = e.target.value;
                          setAddQuantityDrafts((prev) => ({ ...prev, [product.code]: val }));
                          setAddQuantityErrors((prev) => {
                            if (!(product.code in prev)) {
                              return prev;
                            }
                            const next = { ...prev };
                            delete next[product.code];
                            return next;
                          });
                        }}
                      />
                    )}
                  </FormField>
                </CardContent>
                <CardFooter className="flex flex-wrap items-center justify-between gap-2">
                  {inBasketQty !== undefined ? (
                    <Badge tone="success">
                      In basket:{' '}
                      {product.selling_method === 'weighed'
                        ? `${String(inBasketQty)} g`
                        : inBasketQty === 1
                          ? '1 piece'
                          : `${String(inBasketQty)} pieces`}
                    </Badge>
                  ) : (
                    <span className="text-xs text-muted-foreground">On offer today</span>
                  )}
                  <Button
                    type="button"
                    variant="primary"
                    size="sm"
                    aria-label={`Add to basket: ${product.name} (${product.code})`}
                    onClick={() => handleAddProduct(product)}
                  >
                    <ShoppingBasket className="h-4 w-4" aria-hidden="true" />
                    <span>Add to basket</span>
                  </Button>
                </CardFooter>
              </Card>
            );
          })}
        </div>
      )}

      {!queryProblem && (products.length > 0 || currentPageNumber > 1) ? (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-surface border border-border bg-surface px-4 py-3 text-sm">
          <span className="text-muted-foreground">
            <strong className="font-semibold text-foreground">{`Page ${String(currentPageNumber)}`}</strong>{' '}
            · Showing <strong className="font-semibold text-foreground">{products.length}</strong>{' '}
            {products.length === 1 ? 'offered product' : 'offered products'}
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
              disabled={!nextCursor || catalogueQuery.isFetching}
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
    </section>
  );
}
