import { useEffect, useId, useRef, useState, type ReactNode } from 'react';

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
  if (
    !Number.isFinite(minorUnits) ||
    !Number.isSafeInteger(minorUnits) ||
    !Number.isSafeInteger(scale) ||
    scale < 0 ||
    scale > 15
  ) {
    return '';
  }
  const rounded = minorUnits;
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
 * using string digit arithmetic (zero IEEE-754 float drift) and `Number.isSafeInteger` bounds.
 * Returns `null` if blank, malformed, or outside `Number.MAX_SAFE_INTEGER`.
 */
export function parseDecimalToMinorUnits(raw: string, scale = 2): number | null {
  const trimmed = raw.trim();
  if (!trimmed) {
    return null;
  }
  const pattern =
    scale > 0 ? new RegExp(`^(-?)(\\d+)(?:\\.(\\d{0,${scale}}))?$`) : /^(-?)(\d+)$/;
  const match = pattern.exec(trimmed);
  if (!match) {
    return null;
  }
  const negative = match[1] === '-';
  const wholeDigits = match[2] ?? '0';
  if (wholeDigits.length > 15) {
    const asNum = Number(wholeDigits);
    if (!Number.isSafeInteger(asNum)) {
      return null;
    }
  }
  const wholePart = Number.parseInt(wholeDigits, 10);
  if (!Number.isSafeInteger(wholePart)) {
    return null;
  }
  const fracDigits = scale > 0 ? (match[3] ?? '').padEnd(scale, '0') : '';
  const fracPart = scale > 0 ? Number.parseInt(fracDigits, 10) : 0;
  const factor = Math.pow(10, Math.max(0, scale));
  if (!Number.isSafeInteger(factor)) {
    return null;
  }
  const combined = wholePart * factor + fracPart;
  if (!Number.isSafeInteger(combined)) {
    return null;
  }
  const signed = negative ? -combined : combined;
  return Number.isSafeInteger(signed) ? signed : null;
}

export interface AmountInputProps {
  readonly id?: string;
  readonly valueMinor: number | null;
  readonly onChangeMinor: (nextMinor: number | null) => void;
  readonly onValidityChange?: (valid: boolean) => void;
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
  onValidityChange,
  currencySymbol,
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
  const hintReactId = useId();
  const currencyHintId = `${id ?? `amount-${hintReactId}`}-currency`;

  const [isFocused, setIsFocused] = useState(false);
  const [draftText, setDraftText] = useState<string>(() =>
    valueMinor !== null ? formatMinorUnitsToDecimal(valueMinor, minorUnitScale) : '',
  );
  const [draftInvalid, setDraftInvalid] = useState(false);
  const internalInvalidNullRef = useRef(false);

  useEffect(() => {
    if (isFocused) {
      return;
    }
    if (valueMinor !== null) {
      internalInvalidNullRef.current = false;
      setDraftText(formatMinorUnitsToDecimal(valueMinor, minorUnitScale));
      setDraftInvalid(false);
      return;
    }
    if (internalInvalidNullRef.current) {
      return;
    }
    setDraftText('');
    setDraftInvalid(false);
  }, [valueMinor, minorUnitScale, isFocused]);

  function isWithinBounds(val: number): boolean {
    if (minMinor !== undefined && val < minMinor) {
      return false;
    }
    if (maxMinor !== undefined && val > maxMinor) {
      return false;
    }
    return true;
  }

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

  function commitDraft(rawDraft: string): void {
    const trimmed = rawDraft.trim();
    if (trimmed === '') {
      internalInvalidNullRef.current = false;
      setDraftText('');
      setDraftInvalid(false);
      onValidityChange?.(true);
      onChangeMinor(null);
      return;
    }
    const parsed = parseDecimalToMinorUnits(trimmed, minorUnitScale);
    if (parsed !== null) {
      internalInvalidNullRef.current = false;
      const clamped = clampMinor(parsed);
      onChangeMinor(clamped);
      setDraftText(formatMinorUnitsToDecimal(clamped, minorUnitScale));
      setDraftInvalid(false);
      onValidityChange?.(true);
    } else {
      internalInvalidNullRef.current = true;
      setDraftText(rawDraft);
      setDraftInvalid(true);
      onValidityChange?.(false);
      onChangeMinor(null);
    }
  }

  const currencyAnnouncement = currencyCode ?? currencySymbol;
  const mergedDescribedBy =
    [ariaDescribedBy, currencyAnnouncement ? currencyHintId : undefined]
      .filter(Boolean)
      .join(' ') || undefined;
  const effectiveInvalid = Boolean(ariaInvalid) || draftInvalid;

  return (
    <div className={cn('relative flex items-center', className)}>
      {currencySymbol ? (
        <span
          aria-hidden="true"
          className="pointer-events-none absolute left-3 select-none text-sm font-medium text-muted-foreground"
        >
          {currencySymbol}
        </span>
      ) : null}
      <Input
        id={id}
        type="text"
        inputMode="decimal"
        value={draftText}
        placeholder={placeholder}
        disabled={disabled}
        required={required}
        aria-label={ariaLabel}
        aria-describedby={mergedDescribedBy}
        aria-invalid={effectiveInvalid ? true : undefined}
        onFocus={() => setIsFocused(true)}
        onChange={(e) => {
          const nextRaw = e.target.value;
          setDraftText(nextRaw);
          if (nextRaw.trim() === '') {
            internalInvalidNullRef.current = false;
            setDraftInvalid(false);
            onValidityChange?.(true);
            onChangeMinor(null);
            return;
          }
          const parsed = parseDecimalToMinorUnits(nextRaw, minorUnitScale);
          if (parsed === null || !isWithinBounds(parsed)) {
            internalInvalidNullRef.current = true;
            setDraftInvalid(true);
            onValidityChange?.(parsed !== null);
            onChangeMinor(null);
            return;
          }
          internalInvalidNullRef.current = false;
          setDraftInvalid(false);
          onValidityChange?.(true);
          onChangeMinor(parsed);
        }}
        onKeyDown={(e) => {
          if (e.key === 'Enter') {
            commitDraft(draftText);
          }
        }}
        onBlur={() => {
          setIsFocused(false);
          commitDraft(draftText);
        }}
        className={cn(
          'text-right font-mono tabular-nums',
          currencySymbol ? 'pl-7' : undefined,
          currencyCode ? 'pr-14' : undefined,
        )}
      />
      {currencyCode ? (
        <span
          aria-hidden="true"
          className="pointer-events-none absolute right-3 select-none text-xs font-semibold uppercase text-muted-foreground"
        >
          {currencyCode}
        </span>
      ) : null}
      {currencyAnnouncement ? (
        <span id={currencyHintId} className="sr-only">
          Currency: {currencyAnnouncement}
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
  const hintReactId = useId();
  const unitHintId = `${id ?? `qty-${hintReactId}`}-unit`;
  const stepPrecision = (String(step).split('.')[1] ?? '').length;

  const [isFocused, setIsFocused] = useState(false);
  const [draftText, setDraftText] = useState<string>(() => String(value));
  const [draftInvalid, setDraftInvalid] = useState(false);

  useEffect(() => {
    if (isFocused) {
      return;
    }
    setDraftText(String(value));
    setDraftInvalid(false);
  }, [value, isFocused]);

  function roundPrecision(candidate: number): number {
    return stepPrecision > 0 ? Number(candidate.toFixed(stepPrecision)) : candidate;
  }

  function isWithinBounds(candidate: number): boolean {
    if (candidate < min) {
      return false;
    }
    if (max !== undefined && candidate > max) {
      return false;
    }
    return true;
  }

  function clamp(candidate: number): number {
    let next = roundPrecision(candidate);
    if (next < min) {
      next = min;
    }
    if (max !== undefined && next > max) {
      next = max;
    }
    return next;
  }

  function parseDraftNumber(raw: string): number | null {
    const trimmed = raw.trim();
    if (!trimmed || !/^-?\d+(?:\.\d+)?$/.test(trimmed)) {
      return null;
    }
    const num = Number(trimmed);
    return Number.isFinite(num) ? num : null;
  }

  function applyStep(delta: number): void {
    const base = parseDraftNumber(draftText) ?? value;
    const next = clamp(base + delta);
    setDraftText(String(next));
    setDraftInvalid(false);
    onChange(next);
  }

  function commitDraft(rawDraft: string): void {
    const parsed = parseDraftNumber(rawDraft);
    const next = parsed !== null ? clamp(parsed) : clamp(value);
    setDraftText(String(next));
    setDraftInvalid(false);
    if (next !== value) {
      onChange(next);
    }
  }

  const effectiveNumeric = parseDraftNumber(draftText) ?? value;
  const canDecrease = !disabled && effectiveNumeric > min;
  const canIncrease = !disabled && (max === undefined || effectiveNumeric < max);
  const mergedDescribedBy =
    [ariaDescribedBy, unit ? unitHintId : undefined].filter(Boolean).join(' ') || undefined;
  const effectiveInvalid = Boolean(ariaInvalid) || draftInvalid;

  return (
    <div className={cn('inline-flex items-center gap-1.5', className)}>
      <Button
        variant="outline"
        size="icon"
        disabled={!canDecrease}
        aria-label={decreaseLabel}
        onClick={() => applyStep(-step)}
      >
        <Minus className="h-4 w-4" aria-hidden="true" />
      </Button>

      <div className="relative flex items-center">
        <Input
          id={id}
          type="text"
          inputMode="decimal"
          role="spinbutton"
          aria-valuemin={min}
          aria-valuemax={max}
          aria-valuenow={value}
          value={draftText}
          disabled={disabled}
          required={required}
          aria-label={ariaLabel}
          aria-describedby={mergedDescribedBy}
          aria-invalid={effectiveInvalid ? true : undefined}
          onFocus={() => setIsFocused(true)}
          onChange={(e) => {
            const nextRaw = e.target.value;
            setDraftText(nextRaw);
            const parsed = parseDraftNumber(nextRaw);
            if (parsed === null || !isWithinBounds(parsed)) {
              setDraftInvalid(true);
              return;
            }
            const normalized = roundPrecision(parsed);
            setDraftInvalid(false);
            onChange(normalized);
          }}
          onKeyDown={(e) => {
            if (e.key === 'ArrowUp') {
              e.preventDefault();
              if (canIncrease) {
                applyStep(step);
              }
            } else if (e.key === 'ArrowDown') {
              e.preventDefault();
              if (canDecrease) {
                applyStep(-step);
              }
            } else if (e.key === 'Enter') {
              commitDraft(draftText);
            }
          }}
          onBlur={() => {
            setIsFocused(false);
            commitDraft(draftText);
          }}
          className={cn('w-28 text-right font-mono tabular-nums', unit ? 'pr-11' : undefined)}
        />
        {unit ? (
          <>
            <span
              aria-hidden="true"
              className="pointer-events-none absolute right-3 select-none text-xs font-medium text-muted-foreground"
            >
              {unit}
            </span>
            <span id={unitHintId} className="sr-only">
              Unit: {unit}
            </span>
          </>
        ) : null}
      </div>

      <Button
        variant="outline"
        size="icon"
        disabled={!canIncrease}
        aria-label={increaseLabel}
        onClick={() => applyStep(step)}
      >
        <Plus className="h-4 w-4" aria-hidden="true" />
      </Button>
    </div>
  );
}
