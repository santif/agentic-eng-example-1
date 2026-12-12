import { useEffect, useId, useState, type ReactNode } from 'react';

import { Minus, Plus } from 'lucide-react';

import { Button } from '../primitives/button.js';
import { Input, Label } from '../primitives/inputs.js';
import { cn } from '../utils.js';

export interface FormFieldControlProps {
  readonly id: string;
  readonly 'aria-describedby'?: string;
  readonly 'aria-invalid'?: boolean;
  readonly required?: boolean;
}

export interface FormFieldProps {
  readonly label: string;
  readonly htmlFor?: string;
  readonly description?: string;
  readonly error?: string;
  readonly required?: boolean;
  readonly className?: string;
  readonly children: (controlProps: FormFieldControlProps) => ReactNode;
}

export function FormField({
  label,
  htmlFor,
  description,
  error,
  required = false,
  className,
  children,
}: FormFieldProps) {
  const reactId = useId();
  const controlId = htmlFor ?? `field-${reactId}`;
  const descriptionId = `${controlId}-desc`;
  const errorId = `${controlId}-err`;

  const describedByIds: string[] = [];
  if (description) {
    describedByIds.push(descriptionId);
  }
  if (error) {
    describedByIds.push(errorId);
  }
  const ariaDescribedBy = describedByIds.length > 0 ? describedByIds.join(' ') : undefined;

  return (
    <div className={cn('flex flex-col gap-1.5', className)}>
      <Label htmlFor={controlId} className="inline-flex items-center gap-1">
        <span>{label}</span>
        {required ? (
          <span aria-hidden="true" className="text-danger">
            *
          </span>
        ) : null}
      </Label>

      {children({
        id: controlId,
        ...(ariaDescribedBy !== undefined ? { 'aria-describedby': ariaDescribedBy } : {}),
        ...(error ? { 'aria-invalid': true } : {}),
        ...(required ? { required: true } : {}),
      })}

      {description ? (
        <p id={descriptionId} className="text-xs text-muted-foreground">
          {description}
        </p>
      ) : null}

      {error ? (
        <p id={errorId} role="alert" className="text-xs font-medium text-danger">
          {error}
        </p>
      ) : null}
    </div>
  );
}

/**
 * Formats integer minor units (e.g. `1999` with `scale = 2`) into an exact decimal string (`"19.99"`)
 * without floating-point rounding drift.
 */
export function formatMinorUnitsToDecimal(minorUnits: number, scale = 2): string {
  if (!Number.isFinite(minorUnits)) {
    return '';
  }
  const rounded = Math.trunc(minorUnits);
  const sign = rounded < 0 ? '-' : '';
  const abs = Math.abs(rounded);
  if (scale <= 0) {
    return `${sign}${abs}`;
  }
  const padded = String(abs).padStart(scale + 1, '0');
  const whole = padded.slice(0, padded.length - scale);
  const fraction = padded.slice(padded.length - scale);
  return `${sign}${whole}.${fraction}`;
}

/**
 * Parses a decimal string (e.g. `"19.99"`) into exact integer minor units (`1999` for `scale = 2`)
 * using string digit arithmetic (zero IEEE-754 float drift). Returns `null` if blank or malformed.
 */
export function parseDecimalToMinorUnits(raw: string, scale = 2): number | null {
  const trimmed = raw.trim();
  if (!trimmed) {
    return null;
  }
  const pattern =
    scale > 0
      ? new RegExp(`^(-?)(\\d+)(?:\\.(\\d{0,${scale}}))?$`)
      : /^(-?)(\d+)$/;
  const match = pattern.exec(trimmed);
  if (!match) {
    return null;
  }
  const negative = match[1] === '-';
  const wholePart = Number.parseInt(match[2] ?? '0', 10);
  const fracDigits = scale > 0 ? (match[3] ?? '').padEnd(scale, '0') : '';
  const fracPart = scale > 0 ? Number.parseInt(fracDigits, 10) : 0;
  const factor = Math.pow(10, Math.max(0, scale));
  const combined = wholePart * factor + fracPart;
  return negative ? -combined : combined;
}

export interface AmountInputProps {
  readonly id?: string;
  readonly valueMinor: number | null;
  readonly onChangeMinor: (nextMinor: number | null) => void;
  readonly currencySymbol?: string;
  readonly currencyCode?: string;
  readonly minorUnitScale?: number;
  readonly minMinor?: number;
  readonly maxMinor?: number;
  readonly placeholder?: string;
  readonly disabled?: boolean;
  readonly required?: boolean;
  readonly 'aria-label'?: string;
  readonly 'aria-describedby'?: string;
  readonly 'aria-invalid'?: boolean;
  readonly className?: string;
}

export function AmountInput({
  id,
  valueMinor,
  onChangeMinor,
  currencySymbol = '$',
  currencyCode,
  minorUnitScale = 2,
  minMinor,
  maxMinor,
  placeholder = '0.00',
  disabled = false,
  required = false,
  'aria-label': ariaLabel,
  'aria-describedby': ariaDescribedBy,
  'aria-invalid': ariaInvalid,
  className,
}: AmountInputProps) {
  const [textValue, setTextValue] = useState<string>(() =>
    valueMinor !== null ? formatMinorUnitsToDecimal(valueMinor, minorUnitScale) : '',
  );

  useEffect(() => {
    if (valueMinor === null) {
      setTextValue('');
      return;
    }
    const currentParsed = parseDecimalToMinorUnits(textValue, minorUnitScale);
    if (currentParsed !== valueMinor) {
      setTextValue(formatMinorUnitsToDecimal(valueMinor, minorUnitScale));
    }
  }, [valueMinor, minorUnitScale]);

  function clampMinor(val: number): number {
    let next = val;
    if (minMinor !== undefined && next < minMinor) {
      next = minMinor;
    }
    if (maxMinor !== undefined && next > maxMinor) {
      next = maxMinor;
    }
    return next;
  }

  return (
    <div className={cn('relative flex items-center', className)}>
      <span
        aria-hidden="true"
        className="pointer-events-none absolute left-3 select-none text-sm font-medium text-muted-foreground"
      >
        {currencySymbol}
      </span>
      <Input
        id={id}
        type="text"
        inputMode="decimal"
        value={textValue}
        placeholder={placeholder}
        disabled={disabled}
        required={required}
        aria-label={ariaLabel}
        aria-describedby={ariaDescribedBy}
        aria-invalid={ariaInvalid}
        onChange={(e) => {
          const nextRaw = e.target.value;
          setTextValue(nextRaw);
          if (nextRaw.trim() === '') {
            onChangeMinor(null);
            return;
          }
          const parsed = parseDecimalToMinorUnits(nextRaw, minorUnitScale);
          if (parsed !== null) {
            onChangeMinor(clampMinor(parsed));
          }
        }}
        onBlur={() => {
          setTextValue(
            valueMinor !== null ? formatMinorUnitsToDecimal(valueMinor, minorUnitScale) : '',
          );
        }}
        className={cn('pl-7 text-right font-mono tabular-nums', currencyCode ? 'pr-14' : undefined)}
      />
      {currencyCode ? (
        <span
          aria-hidden="true"
          className="pointer-events-none absolute right-3 select-none text-xs font-semibold uppercase text-muted-foreground"
        >
          {currencyCode}
        </span>
      ) : null}
    </div>
  );
}

export interface QuantityInputProps {
  readonly id?: string;
  readonly value: number;
  readonly onChange: (next: number) => void;
  readonly min?: number;
  readonly max?: number;
  readonly step?: number;
  readonly unit?: string;
  readonly disabled?: boolean;
  readonly required?: boolean;
  readonly decreaseLabel?: string;
  readonly increaseLabel?: string;
  readonly 'aria-label'?: string;
  readonly 'aria-describedby'?: string;
  readonly 'aria-invalid'?: boolean;
  readonly className?: string;
}

export function QuantityInput({
  id,
  value,
  onChange,
  min = 0,
  max,
  step = 1,
  unit,
  disabled = false,
  required = false,
  decreaseLabel = 'Decrease quantity',
  increaseLabel = 'Increase quantity',
  'aria-label': ariaLabel,
  'aria-describedby': ariaDescribedBy,
  'aria-invalid': ariaInvalid,
  className,
}: QuantityInputProps) {
  const stepPrecision = (String(step).split('.')[1] ?? '').length;

  function clamp(candidate: number): number {
    const rounded =
      stepPrecision > 0 ? Number(candidate.toFixed(stepPrecision)) : candidate;
    let next = rounded;
    if (next < min) {
      next = min;
    }
    if (max !== undefined && next > max) {
      next = max;
    }
    return next;
  }

  const canDecrease = !disabled && value > min;
  const canIncrease = !disabled && (max === undefined || value < max);

  return (
    <div className={cn('inline-flex items-center gap-1.5', className)}>
      <Button
        variant="outline"
        size="icon"
        disabled={!canDecrease}
        aria-label={decreaseLabel}
        onClick={() => onChange(clamp(value - step))}
      >
        <Minus className="h-4 w-4" aria-hidden="true" />
      </Button>

      <div className="relative flex items-center">
        <Input
          id={id}
          type="number"
          min={min}
          max={max}
          step={step}
          value={String(value)}
          disabled={disabled}
          required={required}
          aria-label={ariaLabel}
          aria-describedby={ariaDescribedBy}
          aria-invalid={ariaInvalid}
          onChange={(e) => {
            const parsed = Number.parseFloat(e.target.value);
            if (Number.isFinite(parsed)) {
              onChange(clamp(parsed));
            }
          }}
          onKeyDown={(e) => {
            if (e.key === 'ArrowUp') {
              e.preventDefault();
              if (canIncrease) {
                onChange(clamp(value + step));
              }
            } else if (e.key === 'ArrowDown') {
              e.preventDefault();
              if (canDecrease) {
                onChange(clamp(value - step));
              }
            }
          }}
          className={cn(
            'w-28 text-right font-mono tabular-nums',
            unit ? 'pr-11' : undefined,
          )}
        />
        {unit ? (
          <span
            aria-hidden="true"
            className="pointer-events-none absolute right-3 select-none text-xs font-medium text-muted-foreground"
          >
            {unit}
          </span>
        ) : null}
      </div>

      <Button
        variant="outline"
        size="icon"
        disabled={!canIncrease}
        aria-label={increaseLabel}
        onClick={() => onChange(clamp(value + step))}
      >
        <Plus className="h-4 w-4" aria-hidden="true" />
      </Button>
    </div>
  );
}
