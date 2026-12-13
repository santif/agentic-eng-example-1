# Design: UC-005, BR-SHP-002, BR-SHP-003
Feature: Warehouse picking queue of post-cut-off shipments
  As an authenticated warehouse picker preparing outgoing orders
  I need to see awaiting shipments ordered by earliest delivery date with clear weight limits, piece limits, and customer delivery notes.

  Background:
    Given an authenticated picker is viewing the warehouse picking queue

  Rule: Eligible post-cut-off shipments display delivery order, notes, and line picking limits

    Scenario: Queue lists awaiting shipments by earliest delivery date with weighed tolerance limits and delivery notes
      Given two awaiting shipments past cut-off are ready for warehouse picking
      When the picking queue loads
      Then the shipments are listed in ascending delivery date order
      And the customer delivery note is highlighted on the shipment that includes one
      And weighed lines display requested grams alongside the ten percent upper weight limit
      And unit lines display requested piece counts without a weight limit

    Scenario: Empty picking queue displays a clear caught-up message
      Given no awaiting shipments have passed their order cut-off
      When the picking queue loads
      Then an empty queue state informs the picker that no shipments are currently awaiting picking

    Scenario: Temporary shipping outage on the picking queue offers a safe retry
      Given the shipping service is temporarily unavailable when loading the picking queue
      When the picking queue request finishes
      Then a problem alert explains that the shipping service is temporarily unavailable and offers a retry action
