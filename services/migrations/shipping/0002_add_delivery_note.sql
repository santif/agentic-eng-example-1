ALTER TABLE shipping.shipments
    ADD COLUMN delivery_note TEXT,
    ADD CONSTRAINT shipments_delivery_note_chk CHECK (
        delivery_note IS NULL
        OR (
            char_length(delivery_note) BETWEEN 1 AND 200
            AND left(delivery_note, 1) <> ' '
            AND right(delivery_note, 1) <> ' '
            AND delivery_note !~ '[\u0001-\u001F\u007F\u0080-\u009F]'
        )
    );
