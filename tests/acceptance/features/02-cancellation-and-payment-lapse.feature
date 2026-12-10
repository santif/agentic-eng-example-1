# Design: UC-003, UC-004, BR-ORD-018, BR-ORD-019, BR-BIL-003, BR-BIL-006, BR-SHP-012, BR-NTF-002
Feature: Order cancellation and unpaid order expiry
  As a customer
  I want to cancel before cut-off at zero cost, and unpaid orders to expire cleanly at cut-off.

  Scenario: Cancelling a confirmed order before cut-off releases the authorization and stops fulfilment
    Given Ada has placed and paid for an order due on Wednesday 4 March 2026
    When Ada cancels the order on Tuesday 3 March 2026 at 19:59 GMT
    Then the order is cancelled at zero charge to Ada
    And the payment authorization hold is voided in full
    And the order does not appear on Wednesday's warehouse picking list
    And Ada receives a cancellation email without later fulfilment emails

  Scenario: Unpaid order expires automatically when shop time reaches cut-off
    Given Ada has placed an order for Wednesday 4 March 2026 without completing payment
    When shop time reaches Tuesday 3 March 2026 at 20:00 GMT
    Then the unpaid payment lapses automatically
    And the order is cancelled due to lapsed payment at zero charge
