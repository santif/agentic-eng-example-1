export class ContractAntiDriftError extends Error {
  public constructor(message: string) {
    super(message);
    this.name = 'ContractAntiDriftError';
  }
}

export class BrowserVerificationIntegrityError extends Error {
  public constructor(message: string) {
    super(message);
    this.name = 'BrowserVerificationIntegrityError';
  }
}

export class PhaseBoundaryViolationError extends Error {
  public constructor(message: string) {
    super(message);
    this.name = 'PhaseBoundaryViolationError';
  }
}

export class StepBlockedError extends Error {
  public constructor(message: string) {
    super(message);
    this.name = 'StepBlockedError';
  }
}

export class StepInconclusiveError extends Error {
  public constructor(message: string) {
    super(message);
    this.name = 'StepInconclusiveError';
  }
}
