# Design: UC-001, BR-ORD-002, BR-ORD-003, BR-ORD-004, BR-ORD-005, BR-ORD-006, BR-ORD-007, BR-ORD-008, BR-ORD-009, BR-ORD-010, BR-ORD-011, BR-ORD-012, BR-ORD-013, BR-ORD-014, BR-ORD-015, BR-ORD-022, BR-ORD-026, BR-ORD-027, BR-GEN-001
Feature: Compose shopping basket and place a delivery order
  As an authenticated customer checking out at The Shop
  I want live merchandise, delivery fee, and maximum weight-tolerance pricing alongside strict quantity, address, delivery date, and delivery note validation
  So that my placed order locks agreed prices before the 20:00 Shop-time cut-off and transitions smoothly to payment authorization

  Background:
    Given the customer is signed in to the storefront
    And the shop catalogue offers weighed Conference pears, weighed Gala apples, and unit Olive oil

  Rule: Basket quantities and pricing enforce selling-method measures, largest-remainder allocation, delivery fee threshold, and +10% weighed tolerance

    Scenario: Adding an existing product combines into a single line and displays live line amounts, standard delivery fee, and +10% maximum authorization total
      Given the customer adds 500 grams of Conference pears, 500 grams of Gala apples, and 1 piece of Olive oil to the basket
      When the customer adds 1 more piece of Olive oil from the catalogue
      Then the basket keeps a single Olive oil line for 2 pieces alongside the two weighed fruit lines
      And the checkout summary displays the allocated line amounts, merchandise subtotal, standard delivery fee, estimated total, and higher maximum authorization total

    Scenario: Orders reaching the free-delivery merchandise threshold waive the standard delivery fee
      Given the customer adds 5 pieces of Olive oil exceeding the free-delivery merchandise threshold
      When the customer inspects the checkout pricing summary
      Then the delivery fee is shown as €0.00 with estimated and maximum totals equal to the merchandise subtotal

    Scenario: Malformed decimal or negative basket quantity drafts block placement locally without silent truncation
      Given the customer adds 500 grams of Conference pears and 2 pieces of Olive oil to the basket
      When the customer enters "500." grams for Conference pears and attempts to place the order
      Then an inline digits-only quantity validation message highlights the Conference pears line without submitting the order

  Rule: Checkout enforces minimum order value, complete delivery address, verbatim delivery note rules, pre-cut-off delivery date, and on-offer availability

    Scenario: Basket below the €15.00 minimum merchandise value is refused showing estimated subtotal versus required minimum
      Given the customer adds only 500 grams of Conference pears below the €15.00 minimum merchandise value
      And the customer fills a valid future delivery date and complete delivery address
      When the customer submits the order
      Then a refusal alert displays the estimated merchandise total alongside the €15.00 required minimum while preserving the basket

    Scenario: Blank delivery address fields and leading-space delivery notes are rejected without silent trimming while preserving drafts
      Given the customer has a valid basket above the minimum order value with a future delivery date
      When the customer leaves the postcode blank, enters a delivery note starting with a leading space, and submits the order
      Then validation alerts highlight the postcode and delivery note fields while keeping the untrimmed note draft intact

    Scenario: Delivery date whose 20:00 Shop-time cut-off has already passed is refused while preserving checkout inputs
      Given the customer has a valid basket above the minimum order value and enters a complete delivery address
      When the customer selects a past delivery date whose 20:00 Shop-time cut-off has already elapsed and submits the order
      Then a refusal alert explains that the order cut-off has passed for that delivery date while preserving the customer address and basket lines

    Scenario: Basket item withdrawn from offer before order submission is refused while preserving checkout inputs
      Given the customer adds 5 pieces of Olive oil to the basket and enters a valid future delivery date and complete delivery address
      And Olive oil is no longer on offer in the shop catalogue
      When the customer submits the order
      Then a refusal alert explains that Olive oil is no longer on offer while preserving the customer address and basket lines

    Scenario: Placing a valid order with an optional delivery note records the order and focuses the payment authorization action
      Given the customer adds 500 grams of Conference pears, 500 grams of Gala apples, and 2 pieces of Olive oil to the basket
      And the customer enters a valid future delivery date, complete delivery address, and delivery note "Leave by the back gate"
      When the customer places the order
      Then the newly placed order summary displays the assigned order number, delivery note, estimated total, maximum authorization total, and order cut-off
      And keyboard focus moves to the Authorize payment action for the newly placed order
