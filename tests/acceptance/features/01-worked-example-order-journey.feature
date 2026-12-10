# Design: UC-001, UC-002, UC-005, UC-006, UC-007, UC-008, UC-009, UC-010, UC-011, BR-ORD-012, BR-ORD-015, BR-ORD-016, BR-BIL-004, BR-NTF-003
Feature: End-to-end greengrocer order journey
  As a customer shopping for fresh weighed produce and pantry items
  I want to place an order, authorize up to the weight-tolerance ceiling,
  pay only for what was actually packed, and receive prompt notices and refunds.

  Scenario: Worked-example order with declined first card, partial stock, delivery, and line refund
    Given the greengrocer sells Conference pears at 2.01 per kilogram, Gala apples at 2.01 per kilogram, and olive oil at 8.90 per bottle
    And the current shop time is Monday 2 March 2026 at 10:15 GMT
    When Ada orders 500 grams of Conference pears, 500 grams of Gala apples, and 2 bottles of olive oil for delivery on Wednesday 4 March 2026
    Then the order is accepted with an estimated total of 24.71 including 4.90 delivery fee
    And the maximum authorization ceiling is 24.91
    And the order cut-off is Tuesday 3 March 2026 at 20:00 GMT
    When Ada's first card is declined for insufficient funds
    Then Ada is notified that payment failed and the payment window remains open until Tuesday 20:00 GMT
    When Ada retries with a valid card before cut-off
    Then 24.91 is authorized and the order is confirmed
    When warehouse picking starts on Wednesday morning and packs 540 grams of pears, no apples, and 2 bottles of olive oil
    Then the final order total becomes 23.79, 1.12 of the hold is released, and Ada receives the finalized total notice
    When the carrier collects and delivers the parcel on Wednesday at 11:20 GMT
    And Ada requests a refund for the pears on Thursday morning citing poor quality
    Then a line refund of 1.09 is granted and paid out to Ada
    And Ada's order tracking view reflects every stage, amount, refund, and chronological event
