import type { StructuredProblem } from '@kit/http';
import { AlertCircle } from 'lucide-react';

import { Badge } from '../primitives/badge.js';
import { Button } from '../primitives/button.js';
import { cn } from '../utils.js';

export interface ProblemBannerProps {
  readonly problem: StructuredProblem;
  readonly heading?: string;
  readonly onRetry?: () => void;
  readonly retryLabel?: string;
  readonly onDismiss?: () => void;
  readonly dismissLabel?: string;
  readonly className?: string;
}

export function ProblemBanner({
  problem,
  heading,
  onRetry,
  retryLabel = 'Retry',
  onDismiss,
  dismissLabel = 'Dismiss',
  className,
}: ProblemBannerProps) {
  return (
    <div
      role="alert"
      aria-live="assertive"
      className={cn(
        'flex flex-col gap-3 rounded-surface border border-danger bg-surface p-4 text-surface-foreground shadow-surface',
        className,
      )}
    >
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex items-start gap-3">
          <AlertCircle className="mt-0.5 h-5 w-5 shrink-0 text-danger" aria-hidden="true" />
          <div className="flex flex-col gap-1">
            <div className="flex flex-wrap items-center gap-2">
              <span className="font-semibold text-foreground">{heading ?? problem.title}</span>
              <Badge tone="danger">{problem.code}</Badge>
              {problem.status >= 100 ? (
                <Badge tone="outline" className="tabular-nums">
                  HTTP {problem.status}
                </Badge>
              ) : null}
            </div>
            {problem.detail ? (
              <p className="text-sm text-muted-foreground">{problem.detail}</p>
            ) : null}
            {problem.retryAfterSeconds !== undefined ? (
              <p className="text-xs text-muted-foreground tabular-nums">
                Retry available in {problem.retryAfterSeconds}s.
              </p>
            ) : null}
          </div>
        </div>

        {onRetry || onDismiss ? (
          <div className="flex items-center gap-2">
            {onRetry ? (
              <Button variant="outline" size="sm" onClick={onRetry}>
                {retryLabel}
              </Button>
            ) : null}
            {onDismiss ? (
              <Button variant="ghost" size="sm" onClick={onDismiss}>
                {dismissLabel}
              </Button>
            ) : null}
          </div>
        ) : null}
      </div>

      {problem.items.length > 0 ? (
        <ul className="ml-8 list-disc space-y-1 text-sm text-foreground">
          {problem.items.map((item, idx) => {
            const parts: string[] = [];
            if (item.field) {
              parts.push(`${item.field}:`);
            }
            if (item.position !== undefined) {
              parts.push(`row #${item.position}:`);
            }
            parts.push(item.message ?? item.code);
            const attrEntries = Object.entries(item.attributes);
            if (attrEntries.length > 0) {
              const formattedAttrs = attrEntries
                .map(([k, v]) => `${k}: ${String(v)}`)
                .join(', ');
              parts.push(`(${formattedAttrs})`);
            }
            return (
              <li key={`${item.code}-${idx}`} className="tabular-nums">
                {parts.join(' ')}
              </li>
            );
          })}
        </ul>
      ) : null}
    </div>
  );
}
