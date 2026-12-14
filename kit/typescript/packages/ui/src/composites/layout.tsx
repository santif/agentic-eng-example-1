import type { ReactNode } from 'react';

import { ChevronRight } from 'lucide-react';

import { cn } from '../utils.js';

export interface AppShellNavItem {
  readonly id: string;
  readonly label: string;
  readonly href?: string;
  readonly active?: boolean;
  readonly icon?: ReactNode;
  readonly badge?: ReactNode;
  readonly onSelect?: () => void;
}

export interface AppShellProps {
  readonly brand: ReactNode;
  readonly navigationLabel?: string;
  readonly navItems: ReadonlyArray<AppShellNavItem>;
  readonly headerActions?: ReactNode;
  readonly footer?: ReactNode;
  readonly mainId?: string;
  readonly skipLinkLabel?: string;
  readonly className?: string;
  readonly children: ReactNode;
}

export function AppShell({
  brand,
  navigationLabel = 'Primary navigation',
  navItems,
  headerActions,
  footer,
  mainId = 'main-content',
  skipLinkLabel = 'Skip to main content',
  className,
  children,
}: AppShellProps) {
  return (
    <div className={cn('min-h-screen bg-background text-foreground flex flex-col', className)}>
      <a
        href={`#${mainId}`}
        className="sr-only focus:not-sr-only focus:fixed focus:left-4 focus:top-4 focus:z-50 focus:rounded-control focus:bg-primary focus:px-4 focus:py-2 focus:text-sm focus:font-medium focus:text-primary-foreground focus:shadow-raised"
      >
        {skipLinkLabel}
      </a>

      <header className="sticky top-0 z-30 border-b border-border bg-surface text-surface-foreground">
        <div className="mx-auto flex max-w-7xl flex-wrap items-center justify-between gap-4 px-[var(--ds-container-pad)] py-3">
          <div className="flex items-center gap-6">
            <div className="font-display text-base font-semibold tracking-tight">{brand}</div>
            {navItems.length > 0 ? (
              <nav aria-label={navigationLabel}>
                <ul className="flex flex-wrap items-center gap-1">
                  {navItems.map((item) => {
                    const itemClasses = cn(
                      'inline-flex min-h-[var(--ds-control-height-sm)] items-center gap-2 rounded-control px-3 py-1.5 text-sm font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring',
                      item.active
                        ? 'bg-accent text-accent-foreground'
                        : 'text-muted-foreground hover:bg-muted hover:text-foreground',
                    );

                    return (
                      <li key={item.id}>
                        {item.href ? (
                          <a
                            href={item.href}
                            aria-current={item.active ? 'page' : undefined}
                            onClick={(e) => {
                              if (item.onSelect) {
                                e.preventDefault();
                                item.onSelect();
                              }
                            }}
                            className={itemClasses}
                          >
                            {item.icon ? <span aria-hidden="true">{item.icon}</span> : null}
                            <span>{item.label}</span>
                            {item.badge ?? null}
                          </a>
                        ) : (
                          <button
                            type="button"
                            aria-current={item.active ? 'page' : undefined}
                            onClick={item.onSelect}
                            className={itemClasses}
                          >
                            {item.icon ? <span aria-hidden="true">{item.icon}</span> : null}
                            <span>{item.label}</span>
                            {item.badge ?? null}
                          </button>
                        )}
                      </li>
                    );
                  })}
                </ul>
              </nav>
            ) : null}
          </div>

          {headerActions ? <div className="flex items-center gap-2">{headerActions}</div> : null}
        </div>
      </header>

      <main
        id={mainId}
        tabIndex={-1}
        className="mx-auto w-full max-w-7xl flex-1 px-[var(--ds-container-pad)] py-6 focus:outline-none"
      >
        {children}
      </main>

      {footer ? (
        <footer className="border-t border-border bg-surface px-[var(--ds-container-pad)] py-4 text-xs text-muted-foreground">
          <div className="mx-auto max-w-7xl">{footer}</div>
        </footer>
      ) : null}
    </div>
  );
}

export interface BreadcrumbItem {
  readonly label: string;
  readonly href?: string;
  readonly onSelect?: () => void;
}

export interface PageHeaderProps {
  readonly title: string;
  readonly eyebrow?: string;
  readonly description?: string;
  readonly breadcrumbs?: ReadonlyArray<BreadcrumbItem>;
  readonly statusBadge?: ReactNode;
  readonly actions?: ReactNode;
  readonly className?: string;
}

export function PageHeader({
  title,
  eyebrow,
  description,
  breadcrumbs,
  statusBadge,
  actions,
  className,
}: PageHeaderProps) {
  return (
    <div
      className={cn(
        'mb-6 flex flex-col gap-4 border-b border-border pb-5 sm:flex-row sm:items-start sm:justify-between',
        className,
      )}
    >
      <div className="flex flex-col gap-1.5">
        {breadcrumbs && breadcrumbs.length > 0 ? (
          <nav aria-label="Breadcrumb">
            <ol className="flex flex-wrap items-center gap-1.5 text-xs text-muted-foreground">
              {breadcrumbs.map((crumb, index) => {
                const isLast = index === breadcrumbs.length - 1;
                return (
                  <li key={`${crumb.label}-${index}`} className="inline-flex items-center gap-1.5">
                    {index > 0 ? <ChevronRight className="h-3.5 w-3.5" aria-hidden="true" /> : null}
                    {isLast ? (
                      <span aria-current="page" className="font-medium text-foreground">
                        {crumb.label}
                      </span>
                    ) : crumb.href ? (
                      <a
                        href={crumb.href}
                        onClick={(e) => {
                          if (crumb.onSelect) {
                            e.preventDefault();
                            crumb.onSelect();
                          }
                        }}
                        className="hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
                      >
                        {crumb.label}
                      </a>
                    ) : (
                      <span>{crumb.label}</span>
                    )}
                  </li>
                );
              })}
            </ol>
          </nav>
        ) : null}

        {eyebrow ? (
          <p className="text-xs font-semibold uppercase tracking-wider text-muted-foreground">
            {eyebrow}
          </p>
        ) : null}

        <div className="flex flex-wrap items-center gap-3">
          <h1 className="font-display text-2xl font-semibold tracking-tight text-foreground">
            {title}
          </h1>
          {statusBadge ?? null}
        </div>

        {description ? <p className="max-w-2xl text-sm text-muted-foreground">{description}</p> : null}
      </div>

      {actions ? <div className="flex flex-wrap items-center gap-2">{actions}</div> : null}
    </div>
  );
}

export interface EmptyStateProps {
  readonly title: string;
  readonly description?: string;
  readonly icon?: ReactNode;
  readonly action?: ReactNode;
  readonly secondaryAction?: ReactNode;
  readonly className?: string;
}

export function EmptyState({
  title,
  description,
  icon,
  action,
  secondaryAction,
  className,
}: EmptyStateProps) {
  return (
    <section
      aria-label={title}
      className={cn(
        'flex flex-col items-center justify-center gap-3 rounded-surface border border-dashed border-border-strong bg-surface px-6 py-10 text-center text-surface-foreground',
        className,
      )}
    >
      {icon ? (
        <div
          aria-hidden="true"
          className="flex h-11 w-11 items-center justify-center rounded-pill bg-muted text-muted-foreground"
        >
          {icon}
        </div>
      ) : null}
      <div className="flex max-w-md flex-col gap-1">
        <h2 className="font-display text-base font-semibold text-foreground">{title}</h2>
        {description ? <p className="text-sm text-muted-foreground">{description}</p> : null}
      </div>
      {action || secondaryAction ? (
        <div className="mt-2 flex flex-wrap items-center justify-center gap-2">
          {action}
          {secondaryAction}
        </div>
      ) : null}
    </section>
  );
}
