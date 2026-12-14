# Design: UC-012, UC-013, BR-ORD-001, BR-ORD-025, BR-GEN-001
Feature: Update product prices and manage offer availability
  As an authenticated merchandiser
  I want to update product prices and withdraw or return products to offer
  So that future orders reflect current pricing and assortment decisions.

  Background:
    Given an authenticated merchandiser is viewing the catalogue administration workspace

  Rule: Merchandisers can update the positive price of any registered product regardless of offer status

    Scenario: Merchandiser updates the price of an on-offer product
      Given product "PEAR-CONF" is listed on offer at price "2.01 / kg"
      When the merchandiser updates the price of "PEAR-CONF" to "2.49"
      Then a confirmation notice announces the updated price for "PEAR-CONF"
      And the catalogue row for "PEAR-CONF" displays price "2.49 / kg"

    Scenario: Setting a product price to zero is refused while preserving the current price
      Given product "PEAR-CONF" is listed on offer at price "2.01 / kg"
      When the merchandiser attempts to update the price of "PEAR-CONF" to "0.00"
      Then a refusal alert inside the update price dialog states that the product price must be at least one cent
      When the merchandiser cancels the update price dialog
      Then the catalogue row for "PEAR-CONF" displays price "2.01 / kg"
      And no confirmation notice is displayed
      And keyboard focus returns to the price action for "PEAR-CONF"

    Scenario: Entering a malformed decimal price shows a validation alert without overwriting the current price
      Given product "PEAR-CONF" is listed on offer at price "2.01 / kg"
      When the merchandiser enters an invalid decimal price "2,45" in the update price dialog for "PEAR-CONF" and attempts to save
      Then a validation alert inside the update price dialog requests a valid decimal price using a dot separator
      When the merchandiser cancels the update price dialog
      Then the catalogue row for "PEAR-CONF" displays price "2.01 / kg"
      And no confirmation notice is displayed
      And keyboard focus returns to the price action for "PEAR-CONF"

  Rule: Merchandisers can withdraw products from offer and return withdrawn products to offer

    Scenario: Merchandiser withdraws an on-offer product from the customer catalogue
      Given product "APPL-GALA" is listed in status "On offer"
      When the merchandiser withdraws "APPL-GALA" from offer and confirms the change
      Then a confirmation notice announces that "APPL-GALA" is now withdrawn
      And the catalogue row for "APPL-GALA" displays offer status "Withdrawn"

    Scenario: Merchandiser updates the price of a withdrawn product and returns it to offer
      Given product "BERRY-RASP" is listed in status "Withdrawn"
      When the merchandiser updates the price of "BERRY-RASP" to "4.95" and returns "BERRY-RASP" to offer
      Then the catalogue row for "BERRY-RASP" displays offer status "On offer" and price "4.95 / unit"
