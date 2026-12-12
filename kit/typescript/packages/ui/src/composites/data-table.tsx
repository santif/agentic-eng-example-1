import { useMemo, useState, type ReactNode } from 'react';

import { ArrowDown, ArrowUp, ArrowUpDown } from 'lucide-react';

import { Skeleton } from '../primitives/inputs.js';
import {
  Table,
  TableBody,
  TableCaption,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '../primitives/overlays-and-table.js';
import { cn } from '../utils.js';
import { EmptyState } from './layout.js';

export type SortDirection = 'asc' | 'desc';

export interface SortState {
  readonly columnId: string;
  readonly direction: SortDirection;
}

export interface DataTableColumn<TRow> {
  readonly id: string;
  readonly header: string;
  readonly cell: (row: TRow) => ReactNode;
  readonly numeric?: boolean;
  readonly sortValue?: (row: TRow) => string | number;
  readonly className?: string;
}

export interface DataTableProps<TRow> {
  readonly caption: string;
  readonly hideCaption?: boolean;
  readonly columns: ReadonlyArray<DataTableColumn<TRow>>;
  readonly rows: ReadonlyArray<TRow>;
  readonly getRowId: (row: TRow) => string;
  readonly loading?: boolean;
  readonly loadingRowCount?: number;
  readonly emptyState?: ReactNode;
  readonly initialSort?: SortState;
  readonly className?: string;
}

export function DataTable<TRow>({
  caption,
  hideCaption = false,
  columns,
  rows,
  getRowId,
  loading = false,
  loadingRowCount = 3,
  emptyState,
  initialSort,
  className,
}: DataTableProps<TRow>) {
  const [sortState, setSortState] = useState<SortState | null>(initialSort ?? null);

  const sortedRows = useMemo(() => {
    if (!sortState) {
      return rows;
    }
    const activeColumn = columns.find((col) => col.id === sortState.columnId);
    if (!activeColumn?.sortValue) {
      return rows;
    }
    const accessor = activeColumn.sortValue;
    const factor = sortState.direction === 'asc' ? 1 : -1;
    return [...rows].sort((left, right) => {
      const a = accessor(left);
      const b = accessor(right);
      if (typeof a === 'number' && typeof b === 'number') {
        return (a - b) * factor;
      }
      return String(a).localeCompare(String(b)) * factor;
    });
  }, [columns, rows, sortState]);

  function toggleSort(columnId: string) {
    setSortState((prev) => {
      if (!prev || prev.columnId !== columnId) {
        return { columnId, direction: 'asc' };
      }
      return {
        columnId,
        direction: prev.direction === 'asc' ? 'desc' : 'asc',
      };
    });
  }

  if (!loading && rows.length === 0) {
    return (
      <div className={className}>
        {emptyState ?? <EmptyState title="No records available" />}
      </div>
    );
  }

  return (
    <div
      aria-busy={loading ? true : undefined}
      className={cn(
        'overflow-hidden rounded-surface border border-border bg-surface text-surface-foreground shadow-surface',
        className,
      )}
    >
      <Table>
        <TableCaption className={hideCaption ? 'sr-only' : undefined}>{caption}</TableCaption>
        <TableHeader>
          <TableRow>
            {columns.map((col) => {
              const isSorted = sortState?.columnId === col.id;
              const ariaSort: 'ascending' | 'descending' | 'none' | undefined = col.sortValue
                ? isSorted
                  ? sortState.direction === 'asc'
                    ? 'ascending'
                    : 'descending'
                  : 'none'
                : undefined;

              return (
                <TableHead
                  key={col.id}
                  aria-sort={ariaSort}
                  className={cn(col.numeric ? 'text-right tabular-nums' : undefined, col.className)}
                >
                  {col.sortValue ? (
                    <button
                      type="button"
                      onClick={() => toggleSort(col.id)}
                      className={cn(
                        'inline-flex items-center gap-1 rounded-control px-1 py-0.5 font-semibold uppercase tracking-wide text-muted-foreground hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                        col.numeric ? 'ml-auto' : undefined,
                      )}
                    >
                      <span>{col.header}</span>
                      {isSorted ? (
                        sortState.direction === 'asc' ? (
                          <ArrowUp className="h-3.5 w-3.5" aria-hidden="true" />
                        ) : (
                          <ArrowDown className="h-3.5 w-3.5" aria-hidden="true" />
                        )
                      ) : (
                        <ArrowUpDown className="h-3.5 w-3.5 opacity-60" aria-hidden="true" />
                      )}
                    </button>
                  ) : (
                    col.header
                  )}
                </TableHead>
              );
            })}
          </TableRow>
        </TableHeader>
        <TableBody>
          {loading
            ? Array.from({ length: loadingRowCount }).map((_, rIdx) => (
                <TableRow key={`loading-${rIdx}`}>
                  {columns.map((col) => (
                    <TableCell key={col.id}>
                      <Skeleton className="h-4 w-24" />
                    </TableCell>
                  ))}
                </TableRow>
              ))
            : sortedRows.map((row) => (
                <TableRow key={getRowId(row)}>
                  {columns.map((col) => (
                    <TableCell
                      key={col.id}
                      className={cn(
                        col.numeric ? 'text-right tabular-nums font-mono' : undefined,
                        col.className,
                      )}
                    >
                      {col.cell(row)}
                    </TableCell>
                  ))}
                </TableRow>
              ))}
        </TableBody>
      </Table>
    </div>
  );
}
