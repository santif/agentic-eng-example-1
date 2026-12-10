CREATE SCHEMA IF NOT EXISTS billing;

CREATE TABLE billing.payments (
    order_number TEXT PRIMARY KEY,
    version INTEGER NOT NULL,
    stage TEXT NOT NULL CHECK (stage IN (
        'open', 'awaiting-reply', 'authorized', 'capturing', 'capture-failed',
        'voiding', 'void-failed', 'captured', 'lapsed', 'closed', 'voided'
    )),
    customer_id TEXT NOT NULL,
    maximum_total_cents BIGINT NOT NULL CHECK (maximum_total_cents >= 0),
    order_cut_off TIMESTAMPTZ NOT NULL,
    cancellation_pending BOOLEAN,
    final_total_cents BIGINT CHECK (final_total_cents >= 0),
    captured_cents BIGINT CHECK (captured_cents >= 0),
    unsettled BOOLEAN NOT NULL,
    CONSTRAINT payments_awaiting_reply_chk CHECK (
        (stage = 'awaiting-reply') = (cancellation_pending IS NOT NULL)
    ),
    CONSTRAINT payments_capturing_fields_chk CHECK (
        (stage IN ('capturing', 'capture-failed')) = (final_total_cents IS NOT NULL)
    ),
    CONSTRAINT payments_captured_fields_chk CHECK (
        (stage = 'captured') = (captured_cents IS NOT NULL)
    ),
    CONSTRAINT payments_unsettled_stage_chk CHECK (
        (stage IN ('awaiting-reply', 'capturing', 'voiding') AND unsettled = TRUE)
        OR (stage IN ('open', 'authorized', 'capture-failed', 'void-failed', 'lapsed', 'closed', 'voided') AND unsettled = FALSE)
        OR (stage = 'captured')
    )
);

CREATE INDEX billing_payments_unsettled_idx
    ON billing.payments (order_number)
    WHERE unsettled = TRUE;

CREATE INDEX billing_payments_open_cutoff_idx
    ON billing.payments (order_cut_off)
    WHERE stage = 'open';

CREATE TABLE billing.payment_attempts (
    order_number TEXT NOT NULL REFERENCES billing.payments(order_number) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position >= 1),
    identifier TEXT NOT NULL UNIQUE,
    payment_method TEXT NOT NULL,
    amount_cents BIGINT NOT NULL CHECK (amount_cents >= 0),
    initiated_at TIMESTAMPTZ NOT NULL,
    valid_until TIMESTAMPTZ NOT NULL,
    stage TEXT NOT NULL CHECK (stage IN ('awaiting-reply', 'authorized', 'declined')),
    authorized_at TIMESTAMPTZ,
    decline_reason TEXT,
    declined_at TIMESTAMPTZ,
    PRIMARY KEY (order_number, position),
    CONSTRAINT payment_attempts_authorized_chk CHECK (
        (stage = 'authorized') = (authorized_at IS NOT NULL)
    ),
    CONSTRAINT payment_attempts_declined_chk CHECK (
        (stage = 'declined') = (decline_reason IS NOT NULL AND declined_at IS NOT NULL)
        AND (decline_reason IS NULL) = (declined_at IS NULL)
    ),
    CONSTRAINT payment_attempts_valid_until_chk CHECK (valid_until >= initiated_at)
);

CREATE UNIQUE INDEX payment_attempts_active_unique_idx
    ON billing.payment_attempts (order_number)
    WHERE stage <> 'declined';

CREATE TABLE billing.refunds (
    order_number TEXT NOT NULL REFERENCES billing.payments(order_number) ON DELETE CASCADE,
    reference TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('held', 'pending', 'paid', 'failed')),
    position INTEGER NOT NULL CHECK (position >= 1),
    amount_cents BIGINT NOT NULL CHECK (amount_cents >= 0),
    PRIMARY KEY (order_number, reference),
    UNIQUE (order_number, state, position)
);

CREATE TABLE billing.escalations (
    id BIGSERIAL PRIMARY KEY,
    kind TEXT NOT NULL CHECK (kind IN (
        'cancelled-after-capture',
        'capture-above-authorization',
        'refund-above-capture',
        'refund-on-uncaptured-payment',
        'provider-instruction-failed',
        'provider-instruction-conflict'
    )),
    order_number TEXT NOT NULL,
    final_total_cents BIGINT,
    authorized_cents BIGINT,
    refund_reference TEXT,
    refund_cents BIGINT,
    captured_cents BIGINT,
    instruction_identifier TEXT,
    detail TEXT,
    recorded_at TIMESTAMPTZ NOT NULL
);

CREATE UNIQUE INDEX billing_escalations_order_unique_idx
    ON billing.escalations (kind, order_number)
    WHERE refund_reference IS NULL;

CREATE UNIQUE INDEX billing_escalations_refund_unique_idx
    ON billing.escalations (kind, refund_reference)
    WHERE refund_reference IS NOT NULL;

CREATE TABLE billing.requests (
    requester TEXT NOT NULL,
    identifier TEXT NOT NULL,
    kind TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    subject TEXT NOT NULL,
    outcome TEXT NOT NULL,
    reference TEXT,
    recorded_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (requester, identifier)
);

CREATE TABLE billing.handled_events (
    event_id TEXT PRIMARY KEY,
    handled_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE billing.outbox (
    position BIGSERIAL PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    topic TEXT NOT NULL,
    key TEXT NOT NULL,
    payload TEXT NOT NULL,
    recorded_at TIMESTAMPTZ NOT NULL,
    published_at TIMESTAMPTZ
);

CREATE INDEX billing_outbox_unpublished_idx
    ON billing.outbox (position)
    WHERE published_at IS NULL;
