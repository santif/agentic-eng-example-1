# Design: UC-008, BR-SHP-011, BR-SHP-013, BR-SHP-014
Feature: Report terminal delivery or permanent delivery failure outcomes
  As the dispatching carrier completing last-mile delivery of a parcel
  I need to record a single terminal outcome — delivered with a UTC timestamp or permanent failure with a closed reason — while keeping carrier authority refusals distinct from session security token renewals.

  Background:
    Given an authenticated carrier is viewing the carrier shipments workspace

  Rule: Dispatching carriers record either delivered or failed terminal outcomes

    Scenario: Carrier records a successful delivery with a UTC delivery timestamp
      Given a dispatched shipment assigned to the carrier is open for outcome reporting
      When the carrier selects outcome delivered, enters UTC delivery time "2026-03-04T11:20:00Z", and confirms
      Then the delivery outcome dialog closes
      And a confirmation notice announces that the shipment was marked delivered
      And the shipment row displays stage delivered with delivery time "2026-03-04T11:20:00Z"

    Scenario: Carrier records a permanent delivery failure with a closed failure reason
      Given a dispatched shipment assigned to the carrier is open for outcome reporting
      When the carrier selects outcome failed, chooses failure reason "Parcel damaged", and confirms
      Then the delivery outcome dialog closes
      And a confirmation notice announces the recorded delivery failure

  Rule: Non-UTC delivery times are caught locally and dispatching-carrier authority refusals stay distinct from session token renewals

    Scenario: Non-UTC delivery timestamp blocks submission locally and cancelling restores focus
      Given a dispatched shipment is open in the delivery outcome dialog
      When the carrier enters non-UTC delivery timestamp "2026-03-04T11:20:00+01:00" and attempts to confirm
      Then an inline validation message requires whole-second UTC format without truncating "2026-03-04T11:20:00+01:00"
      And no confirmation notice is displayed
      When the carrier cancels the delivery outcome dialog
      Then the dispatched shipment remains unchanged in the shipment table
      And no confirmation notice is displayed
      And keyboard focus returns to the record outcome action for that order

    Scenario: Out-of-bounds delivery timestamp refusal displays the valid handover-to-now window
      Given a dispatched shipment is open in the delivery outcome dialog
      When the carrier submits a UTC delivery timestamp earlier than the physical handover time
      Then a refusal alert inside the delivery outcome dialog states the earliest and latest allowed UTC delivery times
      And no confirmation notice is displayed

    Scenario: Non-dispatching carrier refusal displays a clear authority alert without refreshing session security tokens
      Given a shipment dispatched by another carrier is open in the delivery outcome dialog with a synchronized session for a non-dispatching carrier
      When the carrier confirms a delivery outcome report in the delivery outcome dialog
      Then a refusal alert inside the delivery outcome dialog explains that only the dispatching carrier is authorized to report the delivery outcome
      And no confirmation notice is displayed
      When the carrier cancels the delivery outcome dialog
      Then the carrier remains signed in with no confirmation notice displayed
      And keyboard focus returns to the record outcome action for that order
