# Design: UC-006, BR-SHP-002, BR-SHP-003, BR-SHP-004, BR-SHP-005, BR-SHP-006, BR-SHP-007, BR-GEN-001
Feature: Record complete warehouse picking results
  As an authenticated warehouse picker packing an awaiting shipment
  I need to enter integer picked quantities for every shipment line, classify full shortages as unfulfillable, and recover cleanly from domain and transient refusals.

  Background:
    Given an authenticated picker is viewing the warehouse picking queue

  Rule: Valid picking results transition the shipment to picked or unfulfillable

    Scenario: Picker records valid weighed and unit quantities and marks the shipment picked
      Given an awaiting shipment with weighed produce and unit bottles is open for picking
      When the picker enters valid picked quantities within the upper weight and piece limits and confirms
      Then the record picking dialog closes
      And a confirmation notice announces that the shipment is picked and ready for carrier collection
      And the picked shipment no longer appears in the awaiting picking queue

    Scenario: Picker records zero across every line and classifies the shipment as unfulfillable
      Given an awaiting shipment is open for picking
      When the picker sets every line quantity to zero and confirms the picking result
      Then the record picking dialog closes
      And a confirmation notice announces that the shipment was recorded as unfulfillable

  Rule: Malformed drafts are blocked locally while domain and transient refusals preserve picker entries

    Scenario: Fractional quantity draft blocks submission locally and cancelling restores trigger focus
      Given an awaiting shipment is open for picking
      When the picker enters fractional value "2.5" in a weighed line quantity field and attempts to confirm
      Then the invalid line field displays a whole-number validation message without truncating "2.5"
      And no confirmation notice is displayed
      When the picker cancels the record picking dialog
      Then the awaiting shipment remains listed in the picking queue
      And no confirmation notice is displayed
      And keyboard focus returns to the record picking action for that shipment

    Scenario: Negative quantity draft blocks submission locally without clamping to zero
      Given an awaiting shipment is open for picking
      When the picker enters negative value "-5" in a line quantity field and attempts to confirm
      Then the invalid line field displays a whole-number validation message without altering "-5"
      And no confirmation notice is displayed

    Scenario: Accumulated overweight and over-count violations highlight each offending line
      Given an awaiting shipment with weighed produce and unit bottles is open for picking
      When the picker submits a weighed quantity above the upper weight limit alongside a piece count above the requested pieces
      Then a refusal alert inside the record picking dialog lists every violating product line alongside its upper limit
      And no confirmation notice is displayed
      When the picker cancels the record picking dialog
      Then no confirmation notice is displayed
      And keyboard focus returns to the record picking action for that shipment

    Scenario: Cancelled shipment refusal explains warehouse stock return guidance
      Given an awaiting shipment was cancelled moments before the picker submits the result
      When the picker confirms the picking result
      Then a refusal alert inside the record picking dialog explains that the shipment stands in cancelled stage and advises returning gathered produce to stock
      And no confirmation notice is displayed

    Scenario: Transient shipping outage preserves the request identifier for an identical retry
      Given an awaiting shipment is open for picking
      And the shipping service experiences a temporary outage on the first submission attempt
      When the picker submits valid picked quantities
      Then a refusal alert inside the record picking dialog invites the picker to retry safely
      And no confirmation notice is displayed
      When the picker activates retry without changing the quantities
      Then a confirmation notice announces that the shipment is picked and ready for carrier collection
