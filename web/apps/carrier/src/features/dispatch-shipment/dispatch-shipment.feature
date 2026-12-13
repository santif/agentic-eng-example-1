# Design: UC-007, BR-SHP-008, BR-SHP-009, BR-SHP-010, BR-SHP-012, BR-SHP-015
Feature: Dispatch picked shipments with permanent tracking numbers
  As an authenticated carrier collecting a picked parcel at the warehouse dock
  I need to confirm physical handover with a unique permanent tracking number and valid UTC handover timestamp.

  Background:
    Given an authenticated carrier is viewing the carrier shipments workspace

  Rule: Valid collection confirmations bind the permanent tracking number and mark the shipment dispatched

    Scenario: Carrier dispatches a picked shipment with a unique tracking number and UTC handover time
      Given a picked shipment is ready for parcel collection
      When the carrier opens dispatch for the picked shipment, enters tracking number "TRK-1002" and UTC handover time "2026-03-05T08:15:00Z", and confirms
      Then the dispatch dialog closes
      And a confirmation notice announces tracking number "TRK-1002" for the dispatched shipment
      And the shipment row reflects stage dispatched with tracking number "TRK-1002"

  Rule: Blank fields and non-UTC timestamps are caught locally while domain conflicts preserve form input

    Scenario: Blank tracking number blocks dispatch locally and cancelling restores focus to the dispatch trigger
      Given a picked shipment is open in the dispatch dialog
      When the carrier leaves the tracking number blank and attempts to confirm dispatch
      Then an inline validation message requires a tracking number before confirming collection
      And no confirmation notice is displayed
      When the carrier cancels the dispatch dialog
      Then the picked shipment remains awaiting collection in the shipment table
      And no confirmation notice is displayed
      And keyboard focus returns to the dispatch shipment action for that order

    Scenario: Non-UTC handover time blocks dispatch locally without silent truncation
      Given a picked shipment is open in the dispatch dialog
      When the carrier enters non-UTC handover time "2026-03-05T08:15:00+01:00" with tracking number "TRK-1002" and attempts to confirm dispatch
      Then an inline validation message requires whole-second UTC format without altering "2026-03-05T08:15:00+01:00"
      And no confirmation notice is displayed

    Scenario: Duplicate tracking number already assigned to another shipment is refused
      Given a picked shipment is open in the dispatch dialog
      When the carrier submits duplicate tracking number "TRK-1001" and UTC handover time "2026-03-05T08:15:00Z"
      Then a refusal alert inside the dispatch dialog explains that the tracking number is already assigned to another shipment
      And no confirmation notice is displayed
      When the carrier cancels the dispatch dialog
      Then no confirmation notice is displayed
      And keyboard focus returns to the dispatch shipment action for that order

    Scenario: Out-of-bounds handover time refusal displays the valid picking-to-now window
      Given a picked shipment is open in the dispatch dialog
      When the carrier submits tracking number "TRK-1002" with a handover time earlier than the recorded picking time
      Then a refusal alert inside the dispatch dialog states the earliest and latest allowed UTC handover times
      And no confirmation notice is displayed

    Scenario: Concurrent dispatch refusal explains when another carrier already dispatched the shipment
      Given a picked shipment is open in the dispatch dialog
      And another carrier has already dispatched that shipment
      When the carrier submits tracking number "TRK-1002" and UTC handover time "2026-03-05T08:15:00Z" in the dispatch dialog
      Then a refusal alert inside the dispatch dialog explains that the shipment is not in picked stage
      And no confirmation notice is displayed
