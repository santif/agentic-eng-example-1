# Design: UC-014, BR-ORD-028, BR-ORD-029, BR-GEN-003, BR-GEN-004
Feature: Browse offered fresh produce and pantry catalogue
  As an authenticated customer at The Shop
  I want to search, filter, sort, paginate, and add on-offer weighed and unit products to my basket
  So that I only shop currently offered items with transparent unit and per-kilogram pricing

  Background:
    Given the customer is signed in to the storefront

  Rule: Only products currently on offer are visible to customers

    Scenario: Catalogue lists on-offer weighed and unit products while excluding withdrawn products even on matching search
      Given the shop catalogue has on-offer weighed pears, on-offer unit olive oil, and withdrawn raspberries
      When the customer searches the catalogue for "rasp"
      Then a filtered empty catalogue state explains that no offered products match the search
      And the withdrawn raspberries never appear in the customer catalogue

    Scenario: Empty offered catalogue displays a clear empty storefront message
      Given no products are currently on offer in the shop catalogue
      When the customer views the Catalogue & Basket section
      Then an empty catalogue message explains that no products are currently on offer

  Rule: Customers filter by selling method, sort deterministically, paginate by cursor, and add items to the basket

    Scenario: Typing an unsubmitted search draft does not activate Clear filters until applied, and clearing restores all offered products
      Given the shop catalogue has on-offer Conference pears, Gala apples, and Olive oil
      When the customer types "pear" into the catalogue search box without submitting
      Then Clear filters is not offered while all three offered products remain listed
      When the customer submits the catalogue search
      Then only Conference pears are listed with Clear filters available
      When the customer activates Clear filters
      Then all three offered products are visible again in ascending name order

    Scenario: Filtering by weighed or unit selling method and sorting by ascending price breaks equal prices by product code
      Given the shop catalogue has on-offer Conference pears and Gala apples at the same per-kilogram price alongside unit Olive oil
      When the customer filters the catalogue by weighed products and sorts by ascending price
      Then Gala apples appear before Conference pears by product code tie-breaking
      And unit Olive oil is omitted from the filtered weighed results

    Scenario: Navigating forward and backward across catalogue cursor pages resets cleanly when sort order changes
      Given the shop catalogue has three on-offer products and the page size is set to 2 items per page
      When the customer advances to the second catalogue page
      Then page 2 of the catalogue is displayed with the remaining offered product
      When the customer returns to the previous catalogue page
      Then page 1 of the catalogue is displayed with the first 2 offered products
      When the customer advances to the second catalogue page
      Then page 2 of the catalogue is displayed with the remaining offered product
      When the customer changes the catalogue sort order to descending price
      Then pagination resets to page 1 with the highest-priced product listed first

    Scenario: Customer adds weighed produce in grams and unit pantry items in pieces into the shopping basket
      Given the shop catalogue has on-offer weighed Conference pears and unit Olive oil
      When the customer adds 500 grams of Conference pears and 2 pieces of Olive oil from the catalogue
      Then the shopping basket shows 2 distinct product lines ready for checkout
