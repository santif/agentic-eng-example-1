# Design: UC-016, UC-010, BR-ORD-016, BR-ORD-030, BR-GEN-002, BR-GEN-003, BR-GEN-004
Feature: List and track personal customer orders
  As an authenticated customer at The Shop
  I want to filter, sort, and paginate my own orders and inspect consolidated picking, payment, shipment, refund, and history details
  So that I have complete visibility into every stage of my deliveries while other customers' orders stay private

  Background:
    Given the customer is signed in to the storefront

  Rule: Customer order explorer lists only the customer's own orders with stage filtering, sorting, and cursor pagination

    Scenario: Customer filters orders by stage, sorts by earliest delivery date, and resets cursor pagination from page 2 to page 1
      Given the signed-in customer has orders across awaiting-payment, confirmed, and delivered stages with page size set to 2
      When the customer advances to page 2 of My Orders
      Then page 2 of My Orders is displayed with the remaining customer order
      When the customer filters My Orders by delivered stage and sorts by earliest delivery date
      Then pagination resets to page 1 showing only the customer's delivered orders

    Scenario: Unmatched order number search shows a filtered empty state and Clear filters restores the customer's order list
      Given the signed-in customer has existing orders in My Orders
      When the customer searches My Orders for "NO-SUCH-ORDER"
      Then a filtered empty orders state explains that no customer orders match the current filters with Clear filters available
      When the customer activates Clear filters
      Then the customer's full order list is displayed again

  Rule: Consolidated order detail exposes finalized quantities, payment settlement, shipment tracking, refunds, timeline, and privacy boundaries

    Scenario: Consolidated delivered order view displays picked quantities, finalized totals, payment capture, carrier tracking, refunds, and chronological history
      Given the signed-in customer has a delivered order with picked weighed and unit lines, a delivery note, captured payment, carrier tracking, and a recorded line refund
      When the customer opens the order details for that delivered order
      Then the detail view displays requested versus picked quantities, finalized total, captured and released payment amounts, carrier tracking details, refund records, and chronological event history

    Scenario: Looking up a non-existent or another customer's order number reports Order not found
      Given another customer owns an order that does not belong to the signed-in customer
      When the signed-in customer looks up that foreign order number in Track order number
      Then an Order not found alert explains that no matching order exists under the customer's account without exposing any order details
