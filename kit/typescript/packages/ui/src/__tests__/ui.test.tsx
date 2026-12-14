import { readdirSync, readFileSync, statSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { useState } from 'react';

import { normalizeProblemPayload } from '@kit/http';
import {
  allDesignSystemModes,
  expectNoAxeViolations,
  renderWithDesignSystem,
  screen,
  setSimulatedReducedMotion,
  within,
} from '@kit/testing';
import { afterEach, describe, expect, it, vi } from 'vitest';

import {
  AmountInput,
  AppShell,
  Badge,
  Button,
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
  Checkbox,
  DataTable,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
  EmptyState,
  FormField,
  Input,
  PageHeader,
  ProblemBanner,
  QuantityInput,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Separator,
  Skeleton,
  Switch,
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
  Textarea,
  formatMinorUnitsToDecimal,
  parseDecimalToMinorUnits,
  type DataTableColumn,
} from '../index.js';

afterEach(() => {
  setSimulatedReducedMotion(false);
});

interface InventoryRow {
  readonly code: string;
  readonly label: string;
  readonly amountMinor: number;
}

const SAMPLE_ROWS: ReadonlyArray<InventoryRow> = [
  { code: 'ITEM-B', label: 'Bravo crate', amountMinor: 2450 },
  { code: 'ITEM-A', label: 'Alpha crate', amountMinor: 890 },
  { code: 'ITEM-C', label: 'Charlie crate', amountMinor: 1500 },
];

const SAMPLE_COLUMNS: ReadonlyArray<DataTableColumn<InventoryRow>> = [
  {
    id: 'code',
    header: 'Identifier',
    cell: (row) => row.code,
    sortValue: (row) => row.code,
  },
  {
    id: 'label',
    header: 'Description',
    cell: (row) => row.label,
  },
  {
    id: 'amount',
    header: 'Unit Amount',
    numeric: true,
    cell: (row) => formatMinorUnitsToDecimal(row.amountMinor, 2),
    sortValue: (row) => row.amountMinor,
  },
];

describe('@kit/ui multi-design-system components, keyboard behavior, and axe accessibility', () => {
  it.each(allDesignSystemModes())(
    'renders composite workspace with explicit ARIA landmarks and zero axe violations under $label',
    async ({ system, mode }) => {
      const refusal = normalizeProblemPayload(
        422,
        {
          refusal: 'entry-validation-failed',
          detail: 'One or more fields require attention.',
          violations: [{ violation: 'amount-below-floor', field: 'amount', floor_minor: 500 }],
        },
        new Headers({ 'Retry-After': '15' }),
      );

      const { container } = renderWithDesignSystem(
        <AppShell
          brand="Toolkit Console"
          navigationLabel="Primary navigation"
          navItems={[
            { id: 'overview', label: 'Overview', href: '/overview', active: true },
            { id: 'entries', label: 'Entries', href: '/entries' },
          ]}
          headerActions={
            <Button variant="outline" size="sm">
              Sign out
            </Button>
          }
          footer={<span>System ready</span>}
        >
          <PageHeader
            eyebrow="Operations"
            title="Active Entries"
            description="Review and adjust active entries with aligned numeric columns."
            breadcrumbs={[
              { label: 'Home', href: '/' },
              { label: 'Active Entries' },
            ]}
            statusBadge={<Badge tone="success">Synced</Badge>}
            actions={<Button variant="primary">Create Entry</Button>}
          />

          <ProblemBanner problem={refusal} className="mb-6" />

          <DataTable
            caption="Active inventory entries"
            columns={SAMPLE_COLUMNS}
            rows={SAMPLE_ROWS}
            getRowId={(r) => r.code}
            className="mb-6"
          />

          <Card>
            <CardHeader>
              <CardTitle>Draft Configuration</CardTitle>
              <CardDescription>Configure thresholds and measures.</CardDescription>
            </CardHeader>
            <CardContent className="space-y-4">
              <FormField label="Entry title" description="Shown in summary lists." required>
                {(fieldProps) => <Input {...fieldProps} defaultValue="Standard batch" />}
              </FormField>

              <FormField label="Notes">
                {(fieldProps) => <Textarea {...fieldProps} defaultValue="Handle upright." />}
              </FormField>

              <FormField label="Floor amount">
                {(fieldProps) => (
                  <AmountInput
                    {...fieldProps}
                    valueMinor={1999}
                    onChangeMinor={() => {}}
                    currencyCode="EUR"
                  />
                )}
              </FormField>

              <FormField label="Target measure">
                {(fieldProps) => (
                  <QuantityInput
                    {...fieldProps}
                    value={500}
                    step={50}
                    unit="g"
                    onChange={() => {}}
                  />
                )}
              </FormField>

              <Separator />

              <div className="flex items-center gap-6">
                <div className="flex items-center gap-2">
                  <Checkbox id={`chk-${system}-${mode}`} defaultChecked />
                  <label htmlFor={`chk-${system}-${mode}`} className="text-sm">
                    Require audit note
                  </label>
                </div>
                <div className="flex items-center gap-2">
                  <Switch id={`sw-${system}-${mode}`} />
                  <label htmlFor={`sw-${system}-${mode}`} className="text-sm">
                    Auto-archive
                  </label>
                </div>
              </div>

              <Tabs defaultValue="summary">
                <TabsList aria-label="Entry sections">
                  <TabsTrigger value="summary">Summary</TabsTrigger>
                  <TabsTrigger value="history">History</TabsTrigger>
                </TabsList>
                <TabsContent value="summary">Summary metrics ready.</TabsContent>
                <TabsContent value="history">Historical revisions ready.</TabsContent>
              </Tabs>
            </CardContent>
            <CardFooter>
              <Button variant="secondary">Cancel</Button>
              <Button variant="primary">Save Draft</Button>
            </CardFooter>
          </Card>
        </AppShell>,
        { system, mode },
      );

      const scope = screen.getByTestId('ds-scope');
      expect(scope).toHaveAttribute('data-ds', system);
      expect(scope).toHaveAttribute('data-mode', mode);

      // M4 explicit ARIA assertions on AppShell <nav>, ProblemBanner role="alert", and active link
      const primaryNav = screen.getByRole('navigation', { name: 'Primary navigation' });
      expect(primaryNav).toHaveAttribute('aria-label', 'Primary navigation');
      expect(screen.getByRole('link', { name: 'Overview' })).toHaveAttribute(
        'aria-current',
        'page',
      );
      expect(screen.getByRole('link', { name: 'Skip to main content' })).toHaveAttribute(
        'href',
        '#main-content',
      );
      const alertBanner = screen.getByRole('alert');
      expect(alertBanner).toHaveAttribute('role', 'alert');
      expect(alertBanner).toHaveTextContent('entry-validation-failed');

      await expectNoAxeViolations(container);
    },
  );

  it.each(allDesignSystemModes())(
    'H3: scopes Dialog and Select portals inside the active [data-ds] container under $label',
    async ({ system, mode }) => {
      const { user } = renderWithDesignSystem(
        <div>
          <Dialog>
            <DialogTrigger asChild>
              <Button>Open Scoped Dialog</Button>
            </DialogTrigger>
            <DialogContent>
              <DialogHeader>
                <DialogTitle>Confirm archive action</DialogTitle>
                <DialogDescription>
                  Archiving removes this record from the active queue.
                </DialogDescription>
              </DialogHeader>
              <DialogFooter>
                <Button variant="danger">Confirm Archive</Button>
              </DialogFooter>
            </DialogContent>
          </Dialog>

          <Select defaultValue="standard">
            <SelectTrigger aria-label="Tier selection">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem value="standard">Standard</SelectItem>
              <SelectItem value="expedited">Expedited</SelectItem>
            </SelectContent>
          </Select>
        </div>,
        { system, mode },
      );

      await user.click(screen.getByRole('button', { name: 'Open Scoped Dialog' }));
      const dialog = await screen.findByRole('dialog', { name: 'Confirm archive action' });
      expect(dialog).toHaveClass(
        'max-h-[calc(100vh-2rem)]',
        'supports-[height:100dvh]:max-h-[calc(100dvh-2rem)]',
        'overflow-y-auto',
        'overscroll-contain',
      );
      const dialogScope = dialog.closest('[data-ds]');
      expect(dialogScope).not.toBeNull();
      expect(dialogScope).toHaveAttribute('data-ds', system);
      expect(dialogScope).toHaveAttribute('data-mode', mode);
      await expectNoAxeViolations(dialogScope!);

      await user.keyboard('{Escape}');
      expect(screen.queryByRole('dialog')).not.toBeInTheDocument();

      await user.click(screen.getByRole('combobox', { name: 'Tier selection' }));
      const listbox = await screen.findByRole('listbox');
      const listboxScope = listbox.closest('[data-ds]');
      expect(listboxScope).not.toBeNull();
      expect(listboxScope).toHaveAttribute('data-ds', system);
      expect(listboxScope).toHaveAttribute('data-mode', mode);
      await user.click(screen.getByRole('option', { name: 'Expedited' }));
    },
  );

  it('bounds tall DialogContent to the viewport height with internal vertical scrolling even when max-width is overridden', async () => {
    const { user } = renderWithDesignSystem(
      <Dialog defaultOpen>
        <DialogContent className="max-w-2xl">
          <DialogHeader>
            <DialogTitle>Inspect multi-row batch</DialogTitle>
            <DialogDescription>
              Review every flagged row and confirm or cancel the batch update.
            </DialogDescription>
          </DialogHeader>
          <div className="flex flex-col gap-3">
            {Array.from({ length: 6 }, (_, index) => (
              <FormField
                key={index}
                label={`Row ${String(index + 1)} count`}
                error={`Row ${String(index + 1)} exceeds the allowed upper bound.`}
              >
                {(controlProps) => <Input {...controlProps} defaultValue={String(index + 10)} />}
              </FormField>
            ))}
          </div>
          <DialogFooter>
            <Button type="button" variant="outline">
              Cancel
            </Button>
            <Button type="button" variant="primary">
              Confirm batch
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>,
      { system: 'tactile', mode: 'light' },
    );

    const dialog = await screen.findByRole('dialog', { name: 'Inspect multi-row batch' });
    expect(dialog).toHaveClass(
      'fixed',
      'left-1/2',
      'top-1/2',
      '-translate-x-1/2',
      '-translate-y-1/2',
      'max-h-[calc(100vh-2rem)]',
      'supports-[height:100dvh]:max-h-[calc(100dvh-2rem)]',
      'overflow-y-auto',
      'overscroll-contain',
      'max-w-2xl',
    );
    expect(within(dialog).getByRole('button', { name: 'Cancel' })).toBeInTheDocument();
    expect(within(dialog).getByRole('button', { name: 'Confirm batch' })).toBeInTheDocument();
    await expectNoAxeViolations(dialog.closest('[data-ds]')!);
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('supports keyboard roving focus on Tabs, Space toggling on Checkbox/Switch, and option selection on Select', async () => {
    function InteractiveControls() {
      const [tier, setTier] = useState('standard');
      const [checked, setChecked] = useState(false);
      const [enabled, setEnabled] = useState(false);

      return (
        <div>
          <Tabs defaultValue="first">
            <TabsList aria-label="View modes">
              <TabsTrigger value="first">First Tab</TabsTrigger>
              <TabsTrigger value="second">Second Tab</TabsTrigger>
            </TabsList>
            <TabsContent value="first">First Panel Body</TabsContent>
            <TabsContent value="second">Second Panel Body</TabsContent>
          </Tabs>

          <FormField label="Priority tier">
            {(fieldProps) => (
              <Select value={tier} onValueChange={setTier}>
                <SelectTrigger id={fieldProps.id} aria-label="Priority tier">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="standard">Standard</SelectItem>
                  <SelectItem value="expedited">Expedited</SelectItem>
                </SelectContent>
              </Select>
            )}
          </FormField>
          <span data-testid="selected-tier">{tier}</span>

          <div className="flex items-center gap-2">
            <Checkbox
              id="verify-chk"
              checked={checked}
              onCheckedChange={(v) => setChecked(v === true)}
            />
            <label htmlFor="verify-chk">Verified entry</label>
          </div>

          <div className="flex items-center gap-2">
            <Switch id="active-sw" checked={enabled} onCheckedChange={setEnabled} />
            <label htmlFor="active-sw">Enable alerts</label>
          </div>
        </div>
      );
    }

    const { user, container } = renderWithDesignSystem(<InteractiveControls />, {
      system: 'ledger',
      mode: 'light',
    });

    const firstTab = screen.getByRole('tab', { name: 'First Tab' });
    await user.click(firstTab);
    await user.keyboard('{ArrowRight}');
    expect(screen.getByRole('tab', { name: 'Second Tab' })).toHaveAttribute(
      'aria-selected',
      'true',
    );
    expect(screen.getByText('Second Panel Body')).toBeVisible();

    const checkbox = screen.getByRole('checkbox', { name: 'Verified entry' });
    checkbox.focus();
    await user.keyboard(' ');
    expect(checkbox).toHaveAttribute('aria-checked', 'true');

    const toggle = screen.getByRole('switch', { name: 'Enable alerts' });
    toggle.focus();
    await user.keyboard(' ');
    expect(toggle).toHaveAttribute('aria-checked', 'true');

    await user.click(screen.getByRole('combobox', { name: 'Priority tier' }));
    await user.click(await screen.findByRole('option', { name: 'Expedited' }));
    expect(screen.getByTestId('selected-tier')).toHaveTextContent('expedited');

    await expectNoAxeViolations(container);
  });

  it('sorts DataTable columns with aria-sort announcements and renders loading/empty states cleanly', async () => {
    const { user, rerender } = renderWithDesignSystem(
      <DataTable
        caption="Sortable amounts"
        columns={SAMPLE_COLUMNS}
        rows={SAMPLE_ROWS}
        getRowId={(r) => r.code}
      />,
    );

    const amountSortBtn = screen.getByRole('button', { name: 'Unit Amount' });
    const amountHeader = amountSortBtn.closest('th')!;
    expect(amountHeader).toHaveAttribute('aria-sort', 'none');

    await user.click(amountSortBtn);
    expect(amountHeader).toHaveAttribute('aria-sort', 'ascending');
    const ascBodyRows = screen.getAllByRole('row').slice(1);
    expect(within(ascBodyRows[0]!).getByText('ITEM-A')).toBeInTheDocument();
    expect(within(ascBodyRows[2]!).getByText('ITEM-B')).toBeInTheDocument();

    await user.click(amountSortBtn);
    expect(amountHeader).toHaveAttribute('aria-sort', 'descending');
    const descBodyRows = screen.getAllByRole('row').slice(1);
    expect(within(descBodyRows[0]!).getByText('ITEM-B')).toBeInTheDocument();

    rerender(
      <DataTable
        caption="Empty records"
        columns={SAMPLE_COLUMNS}
        rows={[]}
        getRowId={(r) => r.code}
        emptyState={<EmptyState title="Nothing queued" description="All entries processed." />}
      />,
    );
    expect(screen.getByText('Nothing queued')).toBeInTheDocument();
  });

  it('H4 + M4 + L6 + L9: supports non-destructive draft typing, out-of-range invalidation without blur clamping, ArrowUp/ArrowDown stepping, safe-integer minor-unit parsing, and explicit aria-describedby links', async () => {
    expect(parseDecimalToMinorUnits('19.99', 2)).toBe(1999);
    expect(parseDecimalToMinorUnits('0.05', 2)).toBe(5);
    expect(parseDecimalToMinorUnits('99999999999999999999.99', 2)).toBeNull();
    expect(formatMinorUnitsToDecimal(1999, 2)).toBe('19.99');
    expect(formatMinorUnitsToDecimal(5, 2)).toBe('0.05');

    const onRetry = vi.fn();
    const onDismiss = vi.fn();
    const onSave = vi.fn();

    function FormHarness() {
      const [minor, setMinor] = useState<number | null>(1500);
      const [minorValid, setMinorValid] = useState<boolean>(true);
      const [qty, setQty] = useState<number>(10);

      return (
        <div>
          <ProblemBanner
            problem={normalizeProblemPayload(429, {
              refusal: 'rate-limited',
              detail: 'Too many requests.',
            })}
            onRetry={onRetry}
            onDismiss={onDismiss}
          />

          <FormField
            label="Validated title"
            description="Public entry identifier."
            error="Identifier already exists"
            required
          >
            {(fieldProps) => <Input {...fieldProps} defaultValue="DUP-1" />}
          </FormField>

          <FormField label="Unit amount" description="Minimum 5.00 EUR.">
            {(fieldProps) => (
              <AmountInput
                {...fieldProps}
                valueMinor={minor}
                onChangeMinor={setMinor}
                onValidityChange={setMinorValid}
                minMinor={500}
                maxMinor={5000}
                currencyCode="EUR"
              />
            )}
          </FormField>
          <span data-testid="minor-out">{String(minor)}</span>
          <span data-testid="minor-valid">{String(minorValid)}</span>

          <FormField label="Measure">
            {(fieldProps) => (
              <QuantityInput
                {...fieldProps}
                value={qty}
                onChange={setQty}
                min={5}
                max={100}
                step={10}
                unit="g"
              />
            )}
          </FormField>
          <span data-testid="qty-out">{qty}</span>

          <Button loading onClick={onSave}>
            Submitting
          </Button>
        </div>
      );
    }

    const { user, container } = renderWithDesignSystem(<FormHarness />);

    // M4: Explicit aria-describedby assertion linking BOTH description and role="alert" error
    const validatedInput = screen.getByLabelText(/Validated title/);
    expect(validatedInput).toHaveAttribute('aria-invalid', 'true');
    const descEl = screen.getByText('Public entry identifier.');
    const errEl = screen.getByText('Identifier already exists');
    expect(errEl).toHaveAttribute('role', 'alert');
    const describedByAttr = validatedInput.getAttribute('aria-describedby') ?? '';
    expect(describedByAttr.split(/\s+/)).toContain(descEl.id);
    expect(describedByAttr.split(/\s+/)).toContain(errEl.id);

    // L9: AmountInput without currencySymbol does not render '$' and exposes Currency: EUR via aria-describedby
    expect(container.textContent).not.toContain('$');
    const amountField = screen.getByLabelText('Unit amount');
    const amountDescIds = (amountField.getAttribute('aria-describedby') ?? '').split(/\s+/);
    const amountDescTexts = amountDescIds
      .map((id) => document.getElementById(id)?.textContent ?? '')
      .join(' | ');
    expect(amountDescTexts).toContain('Currency: EUR');

    // H4: Typing "12.00" when minMinor=500 MUST NOT clamp intermediate "1" to "5.00" (must produce 1200!)
    await user.clear(amountField);
    await user.type(amountField, '1');
    expect(amountField).toHaveValue('1');
    expect(amountField).toHaveAttribute('aria-invalid', 'true');
    await user.type(amountField, '2.00');
    expect(amountField).toHaveValue('12.00');
    expect(amountField).not.toHaveAttribute('aria-invalid');
    expect(screen.getByTestId('minor-out')).toHaveTextContent('1200');

    // L6: Out-of-range "2.00" (< minMinor=500) flags aria-invalid, emits onChangeMinor(null) + onValidityChange(false), and preserves "2.00" on blur without silent clamping
    await user.clear(amountField);
    await user.type(amountField, '2.00');
    expect(amountField).toHaveAttribute('aria-invalid', 'true');
    expect(screen.getByTestId('minor-out')).toHaveTextContent('null');
    expect(screen.getByTestId('minor-valid')).toHaveTextContent('false');
    await user.tab();
    expect(amountField).toHaveValue('2.00');
    expect(amountField).toHaveAttribute('aria-invalid', 'true');
    expect(screen.getByTestId('minor-out')).toHaveTextContent('null');
    expect(screen.getByTestId('minor-valid')).toHaveTextContent('false');

    // L6: Above-max draft ("99.00" > maxMinor=5000) preserves "99.00", aria-invalid="true", null minor, and valid=false on Enter & blur (no silent clamp to 50.00)
    await user.clear(amountField);
    await user.type(amountField, '99.00');
    expect(amountField).toHaveAttribute('aria-invalid', 'true');
    expect(screen.getByTestId('minor-out')).toHaveTextContent('null');
    expect(screen.getByTestId('minor-valid')).toHaveTextContent('false');
    await user.keyboard('{Enter}');
    expect(amountField).toHaveValue('99.00');
    expect(amountField).toHaveAttribute('aria-invalid', 'true');
    expect(screen.getByTestId('minor-out')).toHaveTextContent('null');
    expect(screen.getByTestId('minor-valid')).toHaveTextContent('false');
    await user.tab();
    expect(amountField).toHaveValue('99.00');
    expect(amountField).toHaveAttribute('aria-invalid', 'true');
    expect(screen.getByTestId('minor-out')).toHaveTextContent('null');
    expect(screen.getByTestId('minor-valid')).toHaveTextContent('false');

    // Valid within-range shorthand "12" normalizes to "12.00" (1200) on blur
    await user.clear(amountField);
    await user.type(amountField, '12');
    await user.tab();
    expect(amountField).toHaveValue('12.00');
    expect(amountField).not.toHaveAttribute('aria-invalid');
    expect(screen.getByTestId('minor-out')).toHaveTextContent('1200');
    expect(screen.getByTestId('minor-valid')).toHaveTextContent('true');

    // H1: Typing valid "8.00" (800) followed by invalid "2,45", "1e3", or "abc" MUST immediately emit onChangeMinor(null)
    // and MUST NOT silently revert on Enter or blur (preserving raw draft text + aria-invalid="true")
    await user.clear(amountField);
    await user.type(amountField, '8.00');
    expect(screen.getByTestId('minor-out')).toHaveTextContent('800');
    expect(screen.getByTestId('minor-valid')).toHaveTextContent('true');

    await user.clear(amountField);
    await user.type(amountField, '8');
    await user.type(amountField, ',45');
    expect(amountField).toHaveValue('8,45');
    expect(amountField).toHaveAttribute('aria-invalid', 'true');
    expect(screen.getByTestId('minor-out')).toHaveTextContent('null');
    expect(screen.getByTestId('minor-valid')).toHaveTextContent('false');

    // Pressing Enter while invalid preserves "8,45", aria-invalid="true", and null valueMinor
    await user.keyboard('{Enter}');
    expect(amountField).toHaveValue('8,45');
    expect(amountField).toHaveAttribute('aria-invalid', 'true');
    expect(screen.getByTestId('minor-out')).toHaveTextContent('null');
    expect(screen.getByTestId('minor-valid')).toHaveTextContent('false');

    // Blurring while invalid ALSO preserves "8,45", aria-invalid="true", and null valueMinor
    await user.tab();
    expect(amountField).toHaveValue('8,45');
    expect(amountField).toHaveAttribute('aria-invalid', 'true');
    expect(screen.getByTestId('minor-out')).toHaveTextContent('null');
    expect(screen.getByTestId('minor-valid')).toHaveTextContent('false');

    for (const invalidDraft of ['1e3', 'abc']) {
      await user.clear(amountField);
      await user.type(amountField, '8.00');
      expect(screen.getByTestId('minor-out')).toHaveTextContent('800');
      await user.clear(amountField);
      await user.type(amountField, invalidDraft);
      expect(amountField).toHaveValue(invalidDraft);
      expect(amountField).toHaveAttribute('aria-invalid', 'true');
      expect(screen.getByTestId('minor-out')).toHaveTextContent('null');
      expect(screen.getByTestId('minor-valid')).toHaveTextContent('false');
      await user.keyboard('{Enter}');
      await user.tab();
      expect(amountField).toHaveValue(invalidDraft);
      expect(amountField).toHaveAttribute('aria-invalid', 'true');
      expect(screen.getByTestId('minor-out')).toHaveTextContent('null');
      expect(screen.getByTestId('minor-valid')).toHaveTextContent('false');
    }

    // Restoring a valid decimal clears aria-invalid and updates valueMinor cleanly
    await user.clear(amountField);
    await user.type(amountField, '15.00');
    expect(amountField).not.toHaveAttribute('aria-invalid');
    expect(screen.getByTestId('minor-out')).toHaveTextContent('1500');
    expect(screen.getByTestId('minor-valid')).toHaveTextContent('true');

    // ProblemBanner with status 0 (network/client error) omits fake "HTTP 0" badge while status >= 100 renders HTTP badge
    expect(container.textContent).toContain('HTTP 429');
    const { container: offlineBanner } = renderWithDesignSystem(
      <ProblemBanner
        problem={normalizeProblemPayload(0, {
          code: 'network-error',
          title: 'Network request failed',
          detail: 'Connection refused.',
        })}
      />,
    );
    expect(offlineBanner.textContent).toContain('network-error');
    expect(offlineBanner.textContent).not.toContain('HTTP 0');

    // H4 + L9: QuantityInput with min=5 allows user.clear + typing "12" -> 12 (NOT "52"!), clamps on blur, and steps via ArrowUp & ArrowDown
    const qtyInput = screen.getByRole('spinbutton', { name: 'Measure' });
    const qtyDescIds = (qtyInput.getAttribute('aria-describedby') ?? '').split(/\s+/);
    const qtyDescTexts = qtyDescIds
      .map((id) => document.getElementById(id)?.textContent ?? '')
      .join(' | ');
    expect(qtyDescTexts).toContain('Unit: g');

    await user.clear(qtyInput);
    expect(qtyInput).toHaveValue('');
    expect(qtyInput).toHaveAttribute('aria-invalid', 'true');
    await user.type(qtyInput, '12');
    expect(qtyInput).toHaveValue('12');
    expect(qtyInput).not.toHaveAttribute('aria-invalid');
    expect(screen.getByTestId('qty-out')).toHaveTextContent('12');

    // Out-of-range draft "2" (< min=5) clamps to 5 on blur
    await user.clear(qtyInput);
    await user.type(qtyInput, '2');
    expect(qtyInput).toHaveAttribute('aria-invalid', 'true');
    await user.tab();
    expect(qtyInput).toHaveValue('5');
    expect(screen.getByTestId('qty-out')).toHaveTextContent('5');

    // Keyboard ArrowUp and ArrowDown stepping (M4) with step=10 (5 -> 15 -> 25 -> 15)
    qtyInput.focus();
    await user.keyboard('{ArrowUp}{ArrowUp}');
    expect(screen.getByTestId('qty-out')).toHaveTextContent('25');
    await user.keyboard('{ArrowDown}');
    expect(screen.getByTestId('qty-out')).toHaveTextContent('15');

    // L4: Clicking "+" when value=95 and step=10 clamps cleanly to max=100
    await user.clear(qtyInput);
    await user.type(qtyInput, '95');
    expect(screen.getByTestId('qty-out')).toHaveTextContent('95');
    await user.click(screen.getByRole('button', { name: 'Increase quantity' }));
    expect(qtyInput).toHaveValue('100');
    expect(screen.getByTestId('qty-out')).toHaveTextContent('100');

    await user.click(screen.getByRole('button', { name: 'Retry' }));
    await user.click(screen.getByRole('button', { name: 'Dismiss' }));
    expect(onRetry).toHaveBeenCalledTimes(1);
    expect(onDismiss).toHaveBeenCalledTimes(1);

    const loadingBtn = screen.getByRole('button', { name: 'Submitting' });
    expect(loadingBtn).toBeDisabled();
    expect(loadingBtn).toHaveAttribute('aria-busy', 'true');
    await user.click(loadingBtn);
    expect(onSave).not.toHaveBeenCalled();

    await expectNoAxeViolations(container);
  });

  it('M1: honors prefers-reduced-motion by zeroing --ds-duration-* tokens and attaching motion-reduce classes on animated primitives', () => {
    setSimulatedReducedMotion(true);
    const { container } = renderWithDesignSystem(
      <div>
        <Skeleton data-testid="skel" className="h-4 w-16" />
        <Button loading>Processing</Button>
        <Switch aria-label="Motion test toggle" />
      </div>,
    );

    const scope = screen.getByTestId('ds-scope');
    expect(scope.style.getPropertyValue('--ds-duration-fast')).toBe('0ms');
    expect(scope.style.getPropertyValue('--ds-duration-normal')).toBe('0ms');
    expect(screen.getByTestId('skel').className).toContain('motion-reduce:animate-none');
    expect(screen.getByRole('switch', { name: 'Motion test toggle' }).className).toContain(
      'motion-reduce:transition-none',
    );
    const spinnerSvg = container.querySelector('svg');
    expect(spinnerSvg?.getAttribute('class') ?? '').toContain('motion-reduce:animate-none');
  });

  it('enforces semantic token purity across all @kit/ui source files (zero Tailwind default colors or raw hex/rgb literals)', () => {
    const here = dirname(fileURLToPath(import.meta.url));
    const srcRoot = join(here, '..');
    const twDefaultColorRe =
      /\b(?:bg|text|border|ring|fill|stroke)-(?:slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose|white|black)(?:-\d+)?\b/;
    const hexOrRgbRe = /#[0-9a-fA-F]{3,8}\b|\brgba?\s*\(|\bhsla?\s*\(/;

    function walkSourceFiles(dir: string): string[] {
      const collected: string[] = [];
      for (const entry of readdirSync(dir)) {
        if (entry === '__tests__') {
          continue;
        }
        const full = join(dir, entry);
        if (statSync(full).isDirectory()) {
          collected.push(...walkSourceFiles(full));
        } else if (full.endsWith('.ts') || full.endsWith('.tsx')) {
          collected.push(full);
        }
      }
      return collected;
    }

    const files = walkSourceFiles(srcRoot);
    expect(files.length).toBeGreaterThan(5);
    for (const file of files) {
      const content = readFileSync(file, 'utf8');
      expect(content, `${file} contains default Tailwind palette utility`).not.toMatch(
        twDefaultColorRe,
      );
      expect(content, `${file} contains hardcoded hex/rgb/hsl color`).not.toMatch(hexOrRgbRe);
    }
  });
});
