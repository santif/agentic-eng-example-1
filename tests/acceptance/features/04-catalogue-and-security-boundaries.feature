# Design: BR-GEN-001, BR-GEN-002, UC-010, UC-011, UC-012, UC-013, ADR-0005
Feature: Catalogue management and customer privacy boundaries
  As a shop operator and as a customer
  I want catalogue changes to apply only to future orders and each customer's orders to remain private.

  Scenario: Withdrawn products cannot be ordered and price updates preserve prior agreed prices
    Given a merchandiser registers olive oil at 8.00 and later raises its price to 8.90
    When the merchandiser withdraws olive oil from offer
    Then new orders requesting olive oil are refused
    When the merchandiser puts olive oil back on offer
    Then new orders are accepted at 8.90

  Scenario: Customers can only view and act on their own orders
    Given Ada has placed an order
    When another customer tries to view or cancel Ada's order
    Then the shop refuses the request without revealing that the order exists

  Scenario: Retrying the same request is safe while reusing a key for a different request is refused
    Given Ada submits a new order with a request identifier
    When Ada repeats the exact same request with the same identifier
    Then the shop returns the original order without creating a duplicate
    When Ada submits a different order reusing that same identifier
    Then the shop refuses the conflicting request
