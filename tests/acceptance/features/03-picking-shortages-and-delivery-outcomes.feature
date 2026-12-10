# Design: UC-006, UC-007, UC-008, BR-SHP-007, BR-ORD-019, BR-ORD-020, BR-BIL-007
Feature: Warehouse shortages and delivery outcomes
  As a customer
  I want an unfulfillable order cancelled at no cost and lost or damaged parcels refunded in full.

  Scenario: All-zero warehouse picking cancels the order and releases the hold
    Given Ada has a confirmed order ready for picking after cut-off
    When the picker reports zero quantity available for every item
    Then the shipment is marked unfulfillable
    And the order is cancelled automatically with the payment authorization voided

  Scenario: Parcel lost in transit grants a full automatic delivery refund
    Given Ada's picked and charged order has been handed over to the carrier
    When the carrier reports delivery failed because the parcel was lost
    Then the order is marked undelivered
    And a full delivery refund equal to the captured total is granted and paid automatically

  Scenario: Recipient absent at delivery does not trigger an automatic refund
    Given Ada's picked and charged order has been handed over to the carrier
    When the carrier reports delivery failed because the recipient was absent
    Then the order is marked undelivered with no refund granted
