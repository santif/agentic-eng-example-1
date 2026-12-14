# Design: UC-003, BR-ORD-018, BR-GEN-001
Feature: Cancel an unpaid or confirmed order before cut-off
  As an authenticated customer whose plans changed before the 20:00 Shop-time cut-off
  I want to cancel my awaiting-payment or confirmed order at zero charge
  So that unpaid orders close cleanly and authorized holds are released without fulfillment

  Background:
    Given the customer is signed in to the storefront

  Rule: Cancelling the confirmation dialog leaves the order untouched and restores focus

    Scenario: Dismissing the Cancel order confirmation dialog keeps the order active and restores trigger focus
      Given the signed-in customer has a cancellable confirmed order before cut-off in My Orders
      When the customer opens Cancel order for that order
      Then the Cancel order confirmation dialog is displayed for that order
      When the customer activates Keep order
      Then the Cancel order dialog closes with the order still in confirmed stage
      And keyboard focus returns to the Cancel order button

  Rule: Pre-cut-off cancellation succeeds at €0.00 charge while post-cut-off or finalized orders are refused

    Scenario: Customer cancels a confirmed order before cut-off at €0.00 charge
      Given the signed-in customer has a cancellable confirmed order before cut-off in My Orders
      When the customer opens Cancel order for that order and confirms cancellation
      Then the order transitions to cancelled stage with customer request reason and €0.00 charged
      And keyboard focus moves to an interactive control within the customer orders workspace

    Scenario: Attempting to cancel an order after cut-off has passed is refused without a retry button
      Given the signed-in customer opened a confirmed order before cut-off and shop time has since reached the order cut-off
      When the customer confirms cancellation in the Cancel order dialog
      Then a refusal alert explains that the order cut-off has already passed with no Retry action offered
