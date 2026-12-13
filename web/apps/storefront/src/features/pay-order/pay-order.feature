# Design: UC-002, BR-BIL-001, BR-BIL-002, BR-ORD-017, BR-GEN-001
Feature: Authorize payment for an awaiting-payment order
  As an authenticated customer with an unpaid order before cut-off
  I want to authorize my order's maximum total and recover cleanly if a card is declined
  So that my order is confirmed for warehouse fulfillment before the 20:00 Shop-time cut-off

  Background:
    Given the customer is signed in to the storefront

  Rule: Payment authorization requires a non-blank payment method and restores trigger focus on cancel

    Scenario: Blank payment method blocks submission locally and cancelling restores focus to the payment trigger
      Given the customer has an awaiting-payment order open in My Orders
      When the customer opens Authorize payment and submits with a blank payment method
      Then an inline payment method validation message explains that a payment method identifier is required
      When the customer cancels the Authorize payment dialog
      Then the payment authorization dialog closes without confirming the order
      And keyboard focus returns to the Authorize payment button for that order

  Rule: Declined attempts allow retrying with another payment method while authorized attempts confirm the order

    Scenario: Declined payment attempt displays the provider decline reason and succeeds when retried with another payment method
      Given the customer has an awaiting-payment order before cut-off and payment method "pm-decline" is configured to decline for insufficient funds while "pm-ok" is configured to authorize
      When the customer submits payment method "pm-decline" in the Authorize payment dialog
      Then a payment decline alert inside the dialog displays the "insufficient funds" decline reason
      When the customer changes the payment method to "pm-ok" and submits the payment attempt again
      Then the order transitions to confirmed with authorized payment status for the full maximum total
      And keyboard focus lands on an interactive control within the customer orders workspace

    Scenario: Payment attempt after the order cut-off has elapsed is refused without a retry button
      Given the customer opened an awaiting-payment order before cut-off and shop time has since reached the order cut-off
      When the customer submits payment method "pm-ok" in the Authorize payment dialog
      Then a refusal alert explains that payment authorization is closed with no Retry action offered
