import {
  forwardRef,
  useLayoutEffect,
  useRef,
  type ComponentPropsWithoutRef,
  type ElementRef,
} from 'react';

import { useDesignSystem } from '@kit/design-systems';
import * as SelectPrimitive from '@radix-ui/react-select';
import { Check, ChevronDown } from 'lucide-react';

import { cn } from '../utils.js';

export const Select = SelectPrimitive.Root;
export const SelectGroup = SelectPrimitive.Group;
export const SelectValue = SelectPrimitive.Value;

export const SelectTrigger = forwardRef<
  ElementRef<typeof SelectPrimitive.Trigger>,
  ComponentPropsWithoutRef<typeof SelectPrimitive.Trigger>
>(({ className, children, ...props }, ref) => (
  <SelectPrimitive.Trigger
    ref={ref}
    className={cn(
      'flex min-h-[var(--ds-control-height-md)] w-full items-center justify-between gap-2 rounded-control border border-input bg-surface px-3 py-1.5 text-sm text-surface-foreground focus:outline-none focus:ring-2 focus:ring-ring disabled:cursor-not-allowed disabled:opacity-50 aria-[invalid=true]:border-danger',
      className,
    )}
    {...props}
  >
    {children}
    <SelectPrimitive.Icon asChild>
      <ChevronDown className="h-4 w-4 opacity-70" aria-hidden="true" />
    </SelectPrimitive.Icon>
  </SelectPrimitive.Trigger>
));
SelectTrigger.displayName = SelectPrimitive.Trigger.displayName;

function SelectOpenAccessibilityGuard({ regionLabel }: { readonly regionLabel: string }) {
  const probeRef = useRef<HTMLSpanElement | null>(null);

  useLayoutEffect(() => {
    const probeEl = probeRef.current;
    // When closed, Radix portals children into an unattached DocumentFragment (`isConnected === false`).
    // Only activate document-level accessibility guards when SelectContentImpl is mounted in the live DOM.
    if (!probeEl || !probeEl.isConnected) {
      return undefined;
    }

    const contentEl = probeEl.closest<HTMLElement>('[role="listbox"]') ?? probeEl;
    const doc = contentEl.ownerDocument;
    const hasModalDialog =
      doc.querySelector(
        'dialog[open], [role="dialog"]:not([aria-modal="false"]), [role="alertdialog"]:not([aria-modal="false"])',
      ) !== null;

    const excludedMains: HTMLElement[] = [];
    if (!hasModalDialog) {
      for (const mainEl of Array.from(doc.querySelectorAll<HTMLElement>('main, [role="main"]'))) {
        if (!mainEl.hasAttribute('data-radix-aria-hidden-exclude')) {
          mainEl.setAttribute('data-radix-aria-hidden-exclude', '');
          excludedMains.push(mainEl);
          mainEl.dispatchEvent(
            new Event('radix-aria-hidden-exclude-mount', {
              bubbles: true,
              composed: true,
            }),
          );
        }
      }
    }

    let landmarkWrapper: HTMLElement | null = null;
    if (
      !contentEl.closest(
        '[role="dialog"], [role="alertdialog"], main, [role="main"], [role="region"]',
      )
    ) {
      const wrapper = contentEl.parentElement;
      if (wrapper && !wrapper.hasAttribute('role')) {
        wrapper.setAttribute('role', 'region');
        wrapper.setAttribute('aria-label', regionLabel);
        landmarkWrapper = wrapper;
      }
    }

    const managedInertNodes = new Set<HTMLElement>();
    const syncInertWithAriaHidden = () => {
      for (const node of Array.from(managedInertNodes)) {
        if (node.getAttribute('data-aria-hidden') !== 'true') {
          node.inert = false;
          node.removeAttribute('inert');
          managedInertNodes.delete(node);
        }
      }
      for (const el of Array.from(
        doc.body.querySelectorAll<HTMLElement>('[data-aria-hidden="true"]'),
      )) {
        if (el === contentEl || el.contains(contentEl)) {
          continue;
        }
        if (!el.inert) {
          el.inert = true;
          managedInertNodes.add(el);
        }
      }
    };

    syncInertWithAriaHidden();
    const observer = new MutationObserver(() => {
      syncInertWithAriaHidden();
    });
    observer.observe(doc.body, {
      subtree: true,
      childList: true,
      attributes: true,
      attributeFilter: ['data-aria-hidden', 'aria-hidden'],
    });

    return () => {
      observer.disconnect();
      for (const node of managedInertNodes) {
        node.inert = false;
        node.removeAttribute('inert');
      }
      managedInertNodes.clear();

      if (landmarkWrapper) {
        landmarkWrapper.removeAttribute('role');
        landmarkWrapper.removeAttribute('aria-label');
      }

      for (const mainEl of excludedMains) {
        mainEl.removeAttribute('data-radix-aria-hidden-exclude');
        mainEl.dispatchEvent(
          new Event('radix-aria-hidden-exclude-unmount', {
            bubbles: true,
            composed: true,
          }),
        );
      }
    };
  }, [regionLabel]);

  return <span ref={probeRef} hidden aria-hidden="true" style={{ display: 'none' }} />;
}

export interface SelectContentProps
  extends ComponentPropsWithoutRef<typeof SelectPrimitive.Content> {
  readonly container?: HTMLElement | null;
  readonly regionLabel?: string;
}

export const SelectContent = forwardRef<
  ElementRef<typeof SelectPrimitive.Content>,
  SelectContentProps
>(
  (
    {
      className,
      children,
      position = 'popper',
      container,
      regionLabel = 'Popup options',
      ...props
    },
    ref,
  ) => {
    const { portalContainer } = useDesignSystem();
    return (
      <SelectPrimitive.Portal container={container ?? portalContainer ?? undefined}>
        <SelectPrimitive.Content
          ref={ref}
          position={position}
          className={cn(
            'relative z-50 min-w-[8rem] overflow-hidden rounded-surface border border-border bg-surface-raised text-surface-raised-foreground shadow-raised',
            className,
          )}
          {...props}
        >
          <SelectOpenAccessibilityGuard regionLabel={regionLabel} />
          <SelectPrimitive.Viewport className="p-1">{children}</SelectPrimitive.Viewport>
        </SelectPrimitive.Content>
      </SelectPrimitive.Portal>
    );
  },
);
SelectContent.displayName = SelectPrimitive.Content.displayName;

export const SelectLabel = forwardRef<
  ElementRef<typeof SelectPrimitive.Label>,
  ComponentPropsWithoutRef<typeof SelectPrimitive.Label>
>(({ className, ...props }, ref) => (
  <SelectPrimitive.Label
    ref={ref}
    className={cn('px-2 py-1.5 text-xs font-semibold text-muted-foreground', className)}
    {...props}
  />
));
SelectLabel.displayName = SelectPrimitive.Label.displayName;

export const SelectItem = forwardRef<
  ElementRef<typeof SelectPrimitive.Item>,
  ComponentPropsWithoutRef<typeof SelectPrimitive.Item>
>(({ className, children, ...props }, ref) => (
  <SelectPrimitive.Item
    ref={ref}
    className={cn(
      'relative flex w-full cursor-default select-none items-center rounded-control py-1.5 pl-8 pr-2 text-sm outline-none focus:bg-accent focus:text-accent-foreground data-[disabled]:pointer-events-none data-[disabled]:opacity-50',
      className,
    )}
    {...props}
  >
    <span className="absolute left-2 flex h-3.5 w-3.5 items-center justify-center">
      <SelectPrimitive.ItemIndicator>
        <Check className="h-4 w-4" aria-hidden="true" />
      </SelectPrimitive.ItemIndicator>
    </span>
    <SelectPrimitive.ItemText>{children}</SelectPrimitive.ItemText>
  </SelectPrimitive.Item>
));
SelectItem.displayName = SelectPrimitive.Item.displayName;
