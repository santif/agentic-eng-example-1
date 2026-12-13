# Design: UC-009, BR-ORD-021, BR-GEN-001
Feature: Request a partial line refund on a delivered order
  As an authenticated customer who received a damaged, poor-quality, or wrong item
  I want to select an eligible charged line and an explicit refund reason within 48 hours of delivery
  So that I receive an immediate partial refund reference for the line's finalized amount

  Background:
    Given the customer is signed in to the storefront

  Rule: Line refund dialog requires an explicit refund reason without preselection and restores trigger focus on cancel

    Scenario: Refund reason starts unselected, blocks submission when omitted, and cancelling restores trigger focus
      Given the signed-in customer is viewing a delivered order within the 48-hour refund window
      When the customer opens Request line refund and submits without selecting a refund reason
      Then an inline refund reason validation message requires selecting a refund reason before submitting
      When the customer cancels the Request line refund dialog
      Then the Request line refund dialog closes without granting a refund
      And keyboard focus returns to the Request line refund button

  Rule: Eligible delivered lines within 48 hours grant a line refund while expired windows or already-refunded lines are refused

    Scenario: Customer requests a partial line refund with an explicit reason within the 48-hour post-delivery window
      Given the signed-in customer is viewing a delivered order within 48 hours of delivery with a charged unrefunded Olive oil line
      When the customer opens Request line refund, selects the Olive oil line and reason "Damaged item", and submits the refund request
      Then a confirmation notice announces the granted refund reference and finalized line refund amount
      And the order detail refund list includes the newly granted Olive oil line refund with keyboard focus kept inside the orders workspace

    Scenario: Requesting a line refund after the 48-hour post-delivery window has closed displays the valid refund window without a retry button
      Given the signed-in customer opened a delivered order before the 48-hour refund window elapsed and shop time has since passed 48 hours after delivery
      When the customer opens Request line refund, selects an unrefunded charged line and reason "Poor quality", and submits the refund request
      Then a refusal alert displays the valid 48-hour post-delivery refund window timestamps with no Retry action offered
