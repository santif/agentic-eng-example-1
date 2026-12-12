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
  within,
} from '@kit/testing';
import { describe, expect, it, vi } from 'vitest';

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
    'renders composite workspace with zero axe violations under $label',
    async ({ system, mode }) => {
      const refusal = normalizeProblemPayload(
        422,
        {
          refusal: 'entry-validation-failed',
          detail: 'One or more fields require attention.',
          violations: [{ violation: 'amount-below-floor', field: 'amount' }],
        },
        new Headers({ 'Retry-After': '15' }),
      );

      const { container } = renderWithDesignSystem(
        <AppShell
          brand="Toolkit Console"
          navItems={[
            { id: 'overview', label: 'Overview', href: '/overview', active: true },
            { id: 'entries', label: 'Entries', href: '/entries' },
          ]}
          headerActions={<Button variant="outline" size="sm">Sign out</Button>}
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
                    currencyCode="USD"
                  />
                )}
              </FormField>

              <FormField label="Target measure">
                {(fieldProps) => (
                  <QuantityInput {...fieldProps} value={500} step={50} unit="g" onChange={() => {}} />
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
      expect(screen.getByRole('link', { name: 'Overview' })).toHaveAttribute(
        'aria-current',
        'page',
      );
      expect(screen.getByRole('link', { name: 'Skip to main content' })).toHaveAttribute(
        'href',
        '#main-content',
      );

      await expectNoAxeViolations(container);
    },
  );

  it('supports keyboard Escape dismissal and focus management on Dialog with zero axe violations', async () => {
    const { user } = renderWithDesignSystem(
      <Dialog>
        <DialogTrigger asChild>
          <Button>Open Confirmation</Button>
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
      </Dialog>,
      { system: 'tactile', mode: 'dark' },
    );

    await user.click(screen.getByRole('button', { name: 'Open Confirmation' }));
    const dialog = await screen.findByRole('dialog', { name: 'Confirm archive action' });
    expect(dialog).toBeInTheDocument();
    await expectNoAxeViolations(document.body);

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

  it('handles exact integer minor-unit math in AmountInput, bounds/Arrow keys in QuantityInput, FormField errors, ProblemBanner actions, and loading Button guard', async () => {
    // 19.99 * 100 in IEEE-754 float is 1998.9999999999998; parseDecimalToMinorUnits MUST return exact 1999!
    expect(parseDecimalToMinorUnits('19.99', 2)).toBe(1999);
    expect(parseDecimalToMinorUnits('0.05', 2)).toBe(5);
    expect(formatMinorUnitsToDecimal(1999, 2)).toBe('19.99');
    expect(formatMinorUnitsToDecimal(5, 2)).toBe('0.05');

    const onRetry = vi.fn();
    const onDismiss = vi.fn();
    const onSave = vi.fn();

    function FormHarness() {
      const [minor, setMinor] = useState<number | null>(1500);
      const [qty, setQty] = useState<number>(200);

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
            label="Unit amount"
            description="Enter decimal value."
            error="Amount exceeds ceiling"
            required
          >
            {(fieldProps) => (
              <AmountInput
                {...fieldProps}
                valueMinor={minor}
                onChangeMinor={setMinor}
                minMinor={100}
                maxMinor={5000}
              />
            )}
          </FormField>
          <span data-testid="minor-out">{String(minor)}</span>

          <FormField label="Measure">
            {(fieldProps) => (
              <QuantityInput
                {...fieldProps}
                value={qty}
                onChange={setQty}
                min={100}
                max={300}
                step={100}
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

    const amountField = screen.getByLabelText(/Unit amount/);
    expect(amountField).toHaveAttribute('aria-invalid', 'true');
    expect(screen.getByText('Amount exceeds ceiling')).toHaveAttribute('role', 'alert');

    await user.clear(amountField);
    await user.type(amountField, '19.99');
    expect(screen.getByTestId('minor-out')).toHaveTextContent('1999');

    const qtyInput = screen.getByLabelText('Measure');
    qtyInput.focus();
    await user.keyboard('{ArrowUp}');
    expect(screen.getByTestId('qty-out')).toHaveTextContent('300');
    expect(screen.getByRole('button', { name: 'Increase quantity' })).toBeDisabled();

    await user.click(screen.getByRole('button', { name: 'Decrease quantity' }));
    await user.click(screen.getByRole('button', { name: 'Decrease quantity' }));
    expect(screen.getByTestId('qty-out')).toHaveTextContent('100');
    expect(screen.getByRole('button', { name: 'Decrease quantity' })).toBeDisabled();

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
