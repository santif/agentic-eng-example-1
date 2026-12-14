# Design: UC-014, UC-016, ADR-0013, ADR-0014, FR-GEN-001
Feature: Customer storefront authentication, navigation, and atelier theme shell
  As a retail customer shopping at The Shop
  I want an authenticated editorial storefront with persistent light and dark atelier themes and clear navigation between the catalogue and my orders
  So that I can browse produce, manage my basket, and inspect my personal orders securely

  Rule: Only authenticated customer accounts can enter the storefront workspace

    Scenario: Unauthenticated visitor sees the customer storefront sign-in screen
      Given the visitor has no active customer storefront session
      When the visitor opens the customer storefront
      Then the customer storefront sign-in heading is displayed
      And Single Sign-On and customer token sign-in options are available without error banners

    Scenario: Non-customer credential is refused with a clear customer role message
      Given the visitor opens the customer storefront sign-in screen
      When the visitor submits a merchandiser credential on the customer storefront
      Then a sign-in refusal alert explains that the customer role is required
      And the storefront workspace remains unauthenticated

    Scenario: Invalid customer credential is refused on storefront sign-in
      Given the visitor opens the customer storefront sign-in screen
      When the visitor submits an invalid customer token
      Then a sign-in refusal alert explains that authentication could not be verified
      And the storefront workspace remains on the sign-in screen

  Rule: Authenticated customers navigate sections, persist atelier themes across reload, and revoke sessions

    Scenario: Customer signs in and navigates between the fresh produce catalogue and customer orders
      Given the visitor opens the customer storefront sign-in screen
      When the customer signs in with a valid customer credential
      Then the authenticated customer badge displays the customer role and identity
      And the fresh produce catalogue workspace is displayed
      When the customer navigates to My Orders
      Then the customer orders explorer workspace is displayed
      When the customer navigates to Catalogue & Basket
      Then the fresh produce catalogue workspace is displayed

    Scenario: Selected atelier dark and light theme persists across a storefront page reload
      Given an authenticated customer is viewing the storefront in the light atelier theme
      When the customer switches the storefront to the dark atelier theme
      Then the storefront renders in the dark atelier theme
      When the customer reloads the storefront page
      Then the storefront remains in the dark atelier theme after reload
      When the customer switches the storefront to the light atelier theme
      Then the storefront renders in the light atelier theme
      When the customer reloads the storefront page
      Then the storefront remains in the light atelier theme after reload

    Scenario: Signed-in customer signs out and revokes the active storefront session
      Given an authenticated customer is viewing the storefront workspace
      When the customer activates Sign out
      Then the storefront returns to the customer sign-in screen
      And protected customer orders are no longer shown
