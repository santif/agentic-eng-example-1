CREATE SCHEMA IF NOT EXISTS shipping;

CREATE TABLE shipping.shipments (
    order_number TEXT PRIMARY KEY,
    version INTEGER NOT NULL,
    stage TEXT NOT NULL CHECK (stage IN (
        'awaiting-picking', 'picked', 'unfulfillable',
        'dispatched', 'delivered', 'delivery-failed', 'cancelled'
    )),
    delivery_date DATE NOT NULL,
    order_cut_off TIMESTAMPTZ NOT NULL,
    recipient_name TEXT NOT NULL,
    street_and_number TEXT NOT NULL,
    city TEXT NOT NULL,
    postcode TEXT NOT NULL,
    picked_at TIMESTAMPTZ,
    carrier_id TEXT,
    tracking_number TEXT UNIQUE,
    handed_over_at TIMESTAMPTZ,
    dispatch_recorded_at TIMESTAMPTZ,
    delivered_at TIMESTAMPTZ,
    failure_reason TEXT CHECK (failure_reason IN ('recipient-absent', 'parcel-damaged', 'parcel-lost')),
    cancelled_at TIMESTAMPTZ,
    CONSTRAINT shipments_picked_fields_chk CHECK (
        (stage IN ('picked', 'unfulfillable', 'dispatched', 'delivered', 'delivery-failed') AND picked_at IS NOT NULL)
        OR (stage = 'awaiting-picking' AND picked_at IS NULL)
        OR (stage = 'cancelled')
    ),
    CONSTRAINT shipments_dispatched_fields_chk CHECK (
        (stage IN ('dispatched', 'delivered', 'delivery-failed'))
        = (carrier_id IS NOT NULL AND tracking_number IS NOT NULL
            AND handed_over_at IS NOT NULL AND dispatch_recorded_at IS NOT NULL)
        AND (carrier_id IS NULL) = (tracking_number IS NULL)
        AND (carrier_id IS NULL) = (handed_over_at IS NULL)
        AND (carrier_id IS NULL) = (dispatch_recorded_at IS NULL)
    ),
    CONSTRAINT shipments_delivered_fields_chk CHECK (
        (stage = 'delivered') = (delivered_at IS NOT NULL)
    ),
    CONSTRAINT shipments_failed_fields_chk CHECK (
        (stage = 'delivery-failed') = (failure_reason IS NOT NULL)
    ),
    CONSTRAINT shipments_cancelled_fields_chk CHECK (
        (stage = 'cancelled') = (cancelled_at IS NOT NULL)
    )
);

CREATE INDEX shipping_picking_list_idx
    ON shipping.shipments (delivery_date ASC, order_number ASC)
    WHERE stage = 'awaiting-picking';

CREATE TABLE shipping.shipment_lines (
    order_number TEXT NOT NULL REFERENCES shipping.shipments(order_number) ON DELETE CASCADE,
    position INTEGER NOT NULL CHECK (position >= 1),
    product_code TEXT NOT NULL,
    product_name TEXT NOT NULL,
    requested_grams INTEGER CHECK (requested_grams >= 0),
    requested_pieces INTEGER CHECK (requested_pieces >= 0),
    picked_grams INTEGER CHECK (picked_grams >= 0),
    picked_pieces INTEGER CHECK (picked_pieces >= 0),
    PRIMARY KEY (order_number, position),
    UNIQUE (order_number, product_code),
    CONSTRAINT shipment_lines_requested_sum_chk CHECK (
        (requested_grams IS NOT NULL) <> (requested_pieces IS NOT NULL)
    ),
    CONSTRAINT shipment_lines_picked_sum_chk CHECK (
        NOT (picked_grams IS NOT NULL AND picked_pieces IS NOT NULL)
        AND (picked_grams IS NULL OR requested_grams IS NOT NULL)
        AND (picked_pieces IS NULL OR requested_pieces IS NOT NULL)
    )
);

CREATE TABLE shipping.escalations (
    kind TEXT NOT NULL CHECK (kind IN ('cancelled-after-handover', 'collected-after-cancellation')),
    order_number TEXT NOT NULL,
    carrier_id TEXT NOT NULL,
    tracking_number TEXT NOT NULL,
    handed_over_at TIMESTAMPTZ NOT NULL,
    recorded_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (kind, order_number)
);

CREATE TABLE shipping.requests (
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

CREATE TABLE shipping.handled_events (
    event_id TEXT PRIMARY KEY,
    handled_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE shipping.outbox (
    position BIGSERIAL PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    topic TEXT NOT NULL,
    key TEXT NOT NULL,
    payload TEXT NOT NULL,
    recorded_at TIMESTAMPTZ NOT NULL,
    published_at TIMESTAMPTZ
);

CREATE INDEX shipping_outbox_unpublished_idx
    ON shipping.outbox (position)
    WHERE published_at IS NULL;
