CREATE SCHEMA IF NOT EXISTS notifications;

CREATE TABLE notifications.recipients (
    order_number TEXT PRIMARY KEY,
    version INTEGER NOT NULL,
    standing TEXT NOT NULL CHECK (standing IN ('unknown', 'active', 'of-cancelled-order')),
    email_address TEXT,
    order_cut_off TIMESTAMPTZ,
    CONSTRAINT recipients_standing_fields_chk CHECK (
        (standing <> 'unknown') = (email_address IS NOT NULL AND order_cut_off IS NOT NULL)
        AND (email_address IS NULL) = (order_cut_off IS NULL)
    )
);

CREATE TABLE notifications.waiting_news (
    order_number TEXT NOT NULL REFERENCES notifications.recipients(order_number) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position >= 1),
    news TEXT NOT NULL CHECK (news IN (
        'payment-declined', 'payment-refunded', 'shipment-dispatched', 'shipment-delivered'
    )),
    event_id TEXT NOT NULL,
    reason TEXT,
    declined_at TIMESTAMPTZ,
    amount_cents BIGINT CHECK (amount_cents >= 0),
    carrier_id TEXT,
    tracking_number TEXT,
    delivered_at TIMESTAMPTZ,
    occurred_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (order_number, position),
    CONSTRAINT waiting_news_declined_chk CHECK (
        (news = 'payment-declined') = (reason IS NOT NULL AND declined_at IS NOT NULL)
        AND (reason IS NULL) = (declined_at IS NULL)
    ),
    CONSTRAINT waiting_news_refunded_chk CHECK (
        (news = 'payment-refunded') = (amount_cents IS NOT NULL)
    ),
    CONSTRAINT waiting_news_dispatched_chk CHECK (
        (news = 'shipment-dispatched') = (carrier_id IS NOT NULL AND tracking_number IS NOT NULL)
        AND (carrier_id IS NULL) = (tracking_number IS NULL)
    ),
    CONSTRAINT waiting_news_delivered_chk CHECK (
        (news = 'shipment-delivered') = (delivered_at IS NOT NULL)
    )
);

CREATE TABLE notifications.emails (
    position BIGSERIAL PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    order_number TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN (
        'awaiting-payment', 'attempt-declined', 'confirmed', 'cancelled',
        'total-finalized', 'dispatched', 'delivered', 'undelivered', 'refunded'
    )),
    event_id TEXT,
    recipient TEXT NOT NULL,
    subject TEXT NOT NULL,
    body TEXT NOT NULL,
    recorded_at TIMESTAMPTZ NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    next_attempt_at TIMESTAMPTZ NOT NULL,
    last_attempt_at TIMESTAMPTZ,
    last_failure TEXT,
    last_failure_kind TEXT CHECK (last_failure_kind IN ('transient', 'permanent')),
    delivered_at TIMESTAMPTZ,
    given_up_at TIMESTAMPTZ,
    CONSTRAINT emails_terminal_exclusive_chk CHECK (
        NOT (delivered_at IS NOT NULL AND given_up_at IS NOT NULL)
    ),
    CONSTRAINT emails_failure_pair_chk CHECK (
        (last_failure IS NULL) = (last_failure_kind IS NULL)
    ),
    CONSTRAINT emails_given_up_failure_chk CHECK (
        given_up_at IS NULL OR last_failure IS NOT NULL
    )
);

CREATE INDEX notifications_emails_pending_idx
    ON notifications.emails (position ASC)
    WHERE delivered_at IS NULL AND given_up_at IS NULL;

CREATE TABLE notifications.handled_events (
    event_id TEXT PRIMARY KEY,
    handled_at TIMESTAMPTZ NOT NULL
);
