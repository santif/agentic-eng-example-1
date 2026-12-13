# Design: UC-017, BR-SHP-016, BR-SHP-017, BR-GEN-003, BR-GEN-004
Feature: Carrier shipment explorer with search, stage and date filters, sorting, and cursor pagination
  As an authenticated carrier organizing daily parcel collections and deliveries
  I need to browse picked shipments ready for collection and post-dispatch parcels assigned to my carrier account with search, stage and delivery-date filtering, sorting, and cursor pagination.

  Background:
    Given an authenticated carrier is viewing the carrier shipments workspace

  Rule: Carrier-visible shipments display full addresses, notes, tracking details, and stage actions

    Scenario: Carrier browses picked, dispatched, delivered, and failed shipments with full delivery addresses and notes
      Given carrier-visible shipments exist across picked, dispatched, delivered, and failed delivery stages
      When the carrier shipment list loads
      Then each row displays the order number, stage badge, scheduled delivery date, recipient address, postcode, and line count
      And shipments with customer delivery notes highlight the note text
      And picked shipments offer a dispatch action while dispatched shipments offer a delivery outcome action

    Scenario: Empty carrier workspace explains when no picked or assigned shipments exist
      Given no picked shipments and no carrier-assigned post-dispatch shipments exist
      When the carrier shipment list loads
      Then an empty shipment state informs the carrier that no shipments are currently available

    Scenario: Unmatched postcode search displays a filtered empty state and clearing filters restores the list
      Given carrier-visible shipments exist in the workspace
      When the carrier searches shipments for a postcode matching zero parcels
      Then an empty filtered results message is displayed with an option to clear active filters
      When the carrier clears active filters
      Then the carrier-visible shipments are listed again

  Rule: Search, stage and delivery-date filters, sort order, and page size narrow shipments and reset cursor pagination

    Scenario: Filtering by picked stage narrows the list to parcels awaiting collection
      Given carrier-visible shipments exist across picked and post-dispatch stages
      When the carrier filters shipments by stage "Picked (ready)"
      Then only picked shipments awaiting collection are displayed

    Scenario: Filtering by scheduled delivery date and sorting by ascending order number updates the shipment order
      Given carrier-visible shipments exist across multiple scheduled delivery dates
      When the carrier changes the shipment sort order to ascending order number
      Then the listed shipments appear ordered lexicographically by ascending order number
      When the carrier filters shipments by scheduled delivery date "2026-03-06"
      Then only shipments scheduled for "2026-03-06" are displayed

    Scenario: Navigating forward and backward across cursor pages preserves consistent ordering
      Given carrier-visible shipments span two cursor pages
      When the carrier advances to the next page
      Then the second page of shipments is displayed and previous-page navigation is enabled
      When the carrier returns to the previous page
      Then the first page of shipments is displayed again

    Scenario: Changing the shipment stage filter from the second page resets pagination to the first page
      Given carrier-visible shipments span two cursor pages
      When the carrier advances to the next page
      And filters shipments by stage "Dispatched"
      Then the shipment list resets to the first page and displays matching dispatched shipments

    Scenario: Stale continuation cursor offers a one-step return to the first page
      Given the active continuation cursor no longer matches the server query criteria
      When the shipment page request finishes
      Then a problem alert explains that the pagination cursor is no longer valid and offers returning to the first page
      When the carrier activates returning to the first page
      Then the first page of carrier shipments loads cleanly
