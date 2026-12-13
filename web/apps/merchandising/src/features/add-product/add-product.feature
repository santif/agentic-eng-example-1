# Design: UC-011, BR-ORD-001, BR-ORD-023, BR-ORD-024, BR-ORD-025, BR-GEN-001
Feature: Add a new product to the catalogue
  As an authenticated merchandiser
  I want to register a new weighed or unit product with a positive initial price
  So that the product becomes available on offer in the Shop catalogue.

  Background:
    Given an authenticated merchandiser is viewing the catalogue administration workspace

  Rule: Valid products are registered on offer with a permanent selling method and exact cent pricing

    Scenario: Merchandiser adds a new weighed product to the catalogue
      When the merchandiser opens the add product dialog and submits code "PEAR-BOSC", name "Bosc pears", selling method "Weighed", and initial price "3.45"
      Then a confirmation notice announces that product "PEAR-BOSC" was added on offer
      And "PEAR-BOSC" appears in the catalogue table as "On offer" with selling method "Weighed (per kg)" and price "3.45 / kg"

  Rule: Duplicate codes, blank fields, and non-positive prices are refused without altering the catalogue

    Scenario: Adding a product with an already registered product code is refused
      Given product "PEAR-CONF" is already registered in the catalogue
      When the merchandiser opens the add product dialog and submits duplicate code "PEAR-CONF", name "Duplicate pears", selling method "Weighed", and initial price "2.50"
      Then a refusal alert inside the add product dialog states that the product code is already taken
      And no confirmation notice is displayed
      When the merchandiser cancels the add product dialog
      Then the existing "PEAR-CONF" entry in the catalogue remains unchanged
      And no confirmation notice is displayed
      And keyboard focus returns to the add product action

    Scenario: Adding a product with a zero price is refused
      When the merchandiser opens the add product dialog and submits code "ZERO-ITEM", name "Zero priced item", selling method "Unit", and initial price "0.00"
      Then a refusal alert inside the add product dialog states that the product price must be at least one cent
      And no confirmation notice is displayed

    Scenario: Adding a product with a blank product name is refused
      When the merchandiser opens the add product dialog and submits code "BLANK-NAME", a blank product name, selling method "Unit", and initial price "4.20"
      Then a refusal alert inside the add product dialog states that the product name cannot be blank
      And no confirmation notice is displayed
