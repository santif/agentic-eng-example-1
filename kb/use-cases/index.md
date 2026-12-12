# Use Cases

- [UC-001 Place an order](uc-001-place-an-order.md) - Customer submits products, quantities, delivery date, and address and receives the order number, agreed prices, estimated line amounts, delivery fee, totals, and cut-off.
- [UC-002 Pay for an order](uc-002-pay-for-an-order.md) - Customer authorizes the maximum total on a nominated payment method.
- [UC-003 Cancel an order](uc-003-cancel-an-order.md) - Customer cancels an order strictly prior to its cut-off at 0.00 charge.
- [UC-004 Lapse an open payment](uc-004-lapse-an-unpaid-payment.md) - At or after order cut-off, Billing lapses open payments whose attempts are settled, triggering order cancellation.
- [UC-005 View the picking list](uc-005-view-the-picking-list.md) - Picker retrieves awaiting-picking shipments whose cut-off has passed, sorted by delivery date.
- [UC-006 Pick a shipment](uc-006-pick-a-shipment.md) - Picker submits a complete picking result at or after cut-off, initiating final total calculation and capture.
- [UC-007 Dispatch a shipment](uc-007-dispatch-a-shipment.md) - Carrier confirms collection of a picked shipment under a unique permanent tracking number and physical handover timestamp.
- [UC-008 Report a delivery outcome](uc-008-report-a-delivery-outcome.md) - Dispatching carrier records delivery or permanent delivery failure for a dispatched shipment.
- [UC-009 Request a line refund](uc-009-request-a-line-refund.md) - Customer obtains an automated refund grant for an eligible delivered order line within 48 hours of delivery.
- [UC-010 Track an order](uc-010-track-an-order.md) - Customer retrieves the consolidated order, line, total, payment, shipment, refund, and event history view.
- [UC-011 Add a product](uc-011-add-a-product.md) - Merchandiser adds a product with unique product code, product name, permanent selling method, and positive initial price.
- [UC-012 Set a product price](uc-012-set-a-product-price.md) - Merchandiser updates the current positive product price of an existing product for future orders.
- [UC-013 Change product offer status](uc-013-change-product-offer-status.md) - Merchandiser sets an existing product to on offer or withdrawn for future orders.
- [UC-014 Browse the offered catalogue](uc-014-browse-the-offered-catalogue.md) - Customer browses on-offer catalogue products with optional text search, selling-method filter, deterministic sorting, and cursor pagination.
- [UC-015 List catalogue products](uc-015-list-catalogue-products.md) - Merchandiser lists full-catalogue products across on-offer and withdrawn statuses with optional search, filters, deterministic sorting, and cursor pagination.
- [UC-016 List customer orders](uc-016-list-customer-orders.md) - Customer lists summaries of their own orders with optional order-number search, stage filter, deterministic sorting, and cursor pagination.
- [UC-017 List carrier shipments](uc-017-list-carrier-shipments.md) - Carrier lists picked shipments available for collection and post-dispatch shipments assigned to that carrier with optional search, filters, deterministic sorting, and cursor pagination.
