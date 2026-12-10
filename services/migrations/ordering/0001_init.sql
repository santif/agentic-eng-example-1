CREATE SCHEMA IF NOT EXISTS ordering;

CREATE SEQUENCE IF NOT EXISTS ordering.order_number_seq START WITH 1001 INCREMENT BY 1;
CREATE SEQUENCE IF NOT EXISTS ordering.refund_reference_seq START WITH 1 INCREMENT BY 1;

CREATE TABLE ordering.products (
    code TEXT PRIMARY KEY,
    version INTEGER NOT NULL,
    name TEXT NOT NULL,
    selling_method TEXT NOT NULL CHECK (selling_method IN ('weighed', 'unit')),
    price_cents BIGINT NOT NULL CHECK (price_cents >= 1),
    offer_status TEXT NOT NULL CHECK (offer_status IN ('on-offer', 'withdrawn'))
);

CREATE TABLE ordering.orders (
    order_number TEXT PRIMARY KEY,
    version INTEGER NOT NULL,
    stage TEXT NOT NULL CHECK (stage IN (
        'awaiting-payment', 'confirmed', 'finalized',
        'dispatched', 'delivered', 'undelivered', 'cancelled'
    )),
    customer_id TEXT NOT NULL,
    placed_at TIMESTAMPTZ NOT NULL,
    delivery_date DATE NOT NULL,
    recipient_name TEXT NOT NULL,
    street_and_number TEXT NOT NULL,
    city TEXT NOT NULL,
    postcode TEXT NOT NULL,
    order_cut_off TIMESTAMPTZ NOT NULL,
    delivery_fee_cents BIGINT NOT NULL CHECK (delivery_fee_cents >= 0),
    estimated_merchandise_total_cents BIGINT NOT NULL CHECK (estimated_merchandise_total_cents >= 0),
    estimated_total_cents BIGINT NOT NULL CHECK (estimated_total_cents >= 0),
    maximum_merchandise_total_cents BIGINT NOT NULL CHECK (maximum_merchandise_total_cents >= 0),
    maximum_total_cents BIGINT NOT NULL CHECK (maximum_total_cents >= 0),
    confirmed_at TIMESTAMPTZ,
    final_merchandise_total_cents BIGINT CHECK (final_merchandise_total_cents >= 0),
    final_total_cents BIGINT CHECK (final_total_cents >= 0),
    carrier_id TEXT,
    tracking_number TEXT,
    handed_over_at TIMESTAMPTZ,
    delivered_at TIMESTAMPTZ,
    failure_reason TEXT CHECK (failure_reason IN ('recipient-absent', 'parcel-damaged', 'parcel-lost')),
    cancellation_reason TEXT CHECK (cancellation_reason IN ('customer-request', 'payment-lapsed', 'shipment-unfulfillable')),
    cancelled_at TIMESTAMPTZ,
    latest_decline_reason TEXT,
    authorized_cents BIGINT CHECK (authorized_cents >= 0),
    settlement TEXT CHECK (settlement IN ('captured', 'voided')),
    captured_cents BIGINT CHECK (captured_cents >= 0),
    released_cents BIGINT CHECK (released_cents >= 0),
    CONSTRAINT orders_finalized_fields_chk CHECK (
        (stage IN ('finalized', 'dispatched', 'delivered', 'undelivered'))
        = (final_total_cents IS NOT NULL AND final_merchandise_total_cents IS NOT NULL)
        AND (final_total_cents IS NULL) = (final_merchandise_total_cents IS NULL)
    ),
    CONSTRAINT orders_dispatched_fields_chk CHECK (
        (stage IN ('dispatched', 'delivered', 'undelivered'))
        = (carrier_id IS NOT NULL AND tracking_number IS NOT NULL AND handed_over_at IS NOT NULL)
        AND (carrier_id IS NULL) = (tracking_number IS NULL)
        AND (carrier_id IS NULL) = (handed_over_at IS NULL)
    ),
    CONSTRAINT orders_delivered_fields_chk CHECK (
        (stage = 'delivered') = (delivered_at IS NOT NULL)
    ),
    CONSTRAINT orders_undelivered_fields_chk CHECK (
        (stage = 'undelivered') = (failure_reason IS NOT NULL)
    ),
    CONSTRAINT orders_cancelled_fields_chk CHECK (
        (stage = 'cancelled') = (cancellation_reason IS NOT NULL AND cancelled_at IS NOT NULL)
        AND (cancellation_reason IS NULL) = (cancelled_at IS NULL)
    ),
    CONSTRAINT orders_settlement_fields_chk CHECK (
        ((settlement = 'captured') = (captured_cents IS NOT NULL))
        AND ((settlement IS NOT NULL) = (released_cents IS NOT NULL))
    )
);

CREATE TABLE ordering.order_lines (
    order_number TEXT NOT NULL REFERENCES ordering.orders(order_number) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position >= 1),
    product_code TEXT NOT NULL,
    product_name TEXT NOT NULL,
    requested_grams INTEGER,
    requested_pieces INTEGER,
    agreed_price_cents BIGINT NOT NULL CHECK (agreed_price_cents >= 1),
    estimated_amount_cents BIGINT NOT NULL CHECK (estimated_amount_cents >= 0),
    picked_grams BIGINT CHECK (picked_grams >= 0),
    picked_pieces BIGINT CHECK (picked_pieces >= 0),
    final_amount_cents BIGINT CHECK (final_amount_cents >= 0),
    PRIMARY KEY (order_number, position),
    UNIQUE (order_number, product_code),
    CONSTRAINT order_lines_requested_sum_chk CHECK (
        (requested_grams IS NOT NULL AND requested_pieces IS NULL
            AND requested_grams BETWEEN 50 AND 10000 AND requested_grams % 50 = 0)
        OR (requested_grams IS NULL AND requested_pieces IS NOT NULL
            AND requested_pieces BETWEEN 1 AND 50)
    ),
    CONSTRAINT order_lines_picked_sum_chk CHECK (
        NOT (picked_grams IS NOT NULL AND picked_pieces IS NOT NULL)
        AND (picked_grams IS NULL OR requested_grams IS NOT NULL)
        AND (picked_pieces IS NULL OR requested_pieces IS NOT NULL)
        AND (final_amount_cents IS NOT NULL) = (picked_grams IS NOT NULL OR picked_pieces IS NOT NULL)
    )
);

CREATE TABLE ordering.refunds (
    reference TEXT PRIMARY KEY,
    order_number TEXT NOT NULL REFERENCES ordering.orders(order_number) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position >= 1),
    amount_cents BIGINT NOT NULL CHECK (amount_cents >= 1),
    cause TEXT NOT NULL CHECK (cause IN ('delivery-refund', 'line-refund')),
    product_code TEXT,
    reason TEXT CHECK (reason IN ('damaged', 'poor-quality', 'wrong-product')),
    granted_at TIMESTAMPTZ NOT NULL,
    paid_at TIMESTAMPTZ,
    UNIQUE (order_number, position),
    CONSTRAINT refunds_cause_fields_chk CHECK (
        (cause = 'delivery-refund' AND product_code IS NULL AND reason IS NULL)
        OR (cause = 'line-refund' AND product_code IS NOT NULL AND reason IS NOT NULL)
    )
);

CREATE UNIQUE INDEX refunds_line_unique_idx
    ON ordering.refunds (order_number, product_code)
    WHERE cause = 'line-refund';

CREATE UNIQUE INDEX refunds_delivery_unique_idx
    ON ordering.refunds (order_number)
    WHERE cause = 'delivery-refund';

CREATE TABLE ordering.order_history (
    order_number TEXT NOT NULL REFERENCES ordering.orders(order_number) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position >= 1),
    event TEXT NOT NULL,
    occurred_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (order_number, position)
);

CREATE TABLE ordering.requests (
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

CREATE TABLE ordering.handled_events (
    event_id TEXT PRIMARY KEY,
    handled_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE ordering.outbox (
    position BIGSERIAL PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    topic TEXT NOT NULL,
    key TEXT NOT NULL,
    payload TEXT NOT NULL,
    recorded_at TIMESTAMPTZ NOT NULL,
    published_at TIMESTAMPTZ
);

CREATE INDEX ordering_outbox_unpublished_idx
    ON ordering.outbox (position)
    WHERE published_at IS NULL;
