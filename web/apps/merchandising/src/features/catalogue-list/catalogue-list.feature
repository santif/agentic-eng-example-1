# Design: UC-015, BR-ORD-029, BR-GEN-003, BR-GEN-004
Feature: Full catalogue listing, filtering, sorting, and cursor pagination
  As an authenticated merchandiser
  I want to search, filter, sort, and page through both on-offer and withdrawn products
  So that I can audit prices and offer availability across the entire Shop catalogue.

  Background:
    Given an authenticated merchandiser is viewing the catalogue administration workspace

  Rule: Merchandisers can inspect both on-offer and withdrawn products with exact decimal prices

    Scenario: Full catalogue lists on-offer and withdrawn products with permanent selling methods
      Given the catalogue contains both weighed and unit products across on-offer and withdrawn states
      When the merchandiser views the default catalogue table
      Then products appear sorted by ascending product name
      And each row displays its product code, product name, selling method, offer status, and exact decimal price

    Scenario: Empty catalogue or unmatched search displays an actionable empty state
      Given the catalogue contains registered products
      When the merchandiser searches the catalogue for a term matching zero products
      Then an empty catalogue message is displayed with an option to clear active filters

  Rule: Search, filters, sort order, and page size narrow the catalogue and reset pagination to the first page

    Scenario: Filtering by withdrawn offer status and unit selling method narrows visible rows
      Given the catalogue contains weighed and unit products across on-offer and withdrawn states
      When the merchandiser filters by offer status "Withdrawn" and selling method "Unit"
      Then only withdrawn unit products are listed in the catalogue table

    Scenario: Sorting by descending price orders higher-priced products first with code tie-breaking
      Given the catalogue contains products at distinct and tied prices
      When the merchandiser changes the catalogue sort order to "Price: high to low"
      Then the listed products appear ordered from highest price to lowest price

    Scenario: Cursor pagination advances to the next page and returns to the first page
      Given the catalogue contains more products than the selected page size
      When the merchandiser navigates to the next catalogue page
      Then the subsequent slice of catalogue products is displayed
      When the merchandiser returns to the first catalogue page
      Then the initial slice of catalogue products is restored

    Scenario: Changing a catalogue filter from a later page resets pagination to the first page
      Given the catalogue contains more products than the selected page size across on-offer and withdrawn states
      When the merchandiser navigates to the next catalogue page
      And filters by offer status "Withdrawn"
      Then the first page of matching withdrawn products is displayed
