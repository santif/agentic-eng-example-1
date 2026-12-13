# Design: UC-015, ADR-0013, ADR-0014, FR-GEN-001
Feature: Merchandising portal access and workspace shell
  As a merchandiser administering the Shop catalogue
  and reviewing active and withdrawn products in high density
  I need authenticated access, role enforcement, theme switching, and clean session sign-out.

  Rule: Unauthenticated visitors and unauthorized roles cannot access catalogue administration

    Scenario: Unauthenticated visitor sees the merchandising sign-in screen
      Given an unauthenticated visitor opens the merchandising portal
      When the initial session check finishes
      Then the merchandising sign-in heading and Single Sign-On option are visible
      And the operator access token sign-in form is available
      And no sign-in refusal alert is displayed

    Scenario: Non-merchandiser credential is refused with a clear role message
      Given an unauthenticated visitor is on the merchandising sign-in screen
      When the visitor submits an operator credential belonging to another actor role
      Then a sign-in refusal alert explains that the merchandiser role is required
      And the catalogue administration workspace remains inaccessible

    Scenario: Invalid or expired operator credential is refused on sign-in
      Given an unauthenticated visitor is on the merchandising sign-in screen
      When the visitor submits an invalid operator credential
      Then a sign-in refusal alert explains that the credential could not be verified

  Rule: Authenticated merchandisers can switch color themes and sign out cleanly

    Scenario: Merchandiser signs in and switches between dark and light themes
      Given an unauthenticated visitor is on the merchandising sign-in screen
      When the visitor signs in with a valid merchandiser operator credential
      Then the authenticated header displays the merchandiser identity and role
      And the catalogue administration workspace is displayed
      When the merchandiser switches the workspace theme to dark mode
      Then the workspace is presented in dark mode with an option to switch to light mode
      When the merchandiser switches the workspace theme to light mode
      Then the workspace is presented in light mode with an option to switch to dark mode

    Scenario: Signed-in merchandiser revokes the active session
      Given an authenticated merchandiser is viewing the catalogue administration workspace
      When the merchandiser activates sign out
      Then the merchandising sign-in screen is restored
      When the visitor reloads the merchandising portal
      Then the merchandising sign-in screen remains displayed

  Rule: Expired sessions and out-of-date session security tokens recover cleanly

    Scenario: Expired active session during catalogue filtering returns the merchandiser to sign-in
      Given an authenticated merchandiser is viewing the catalogue administration workspace
      And the active merchandising session has expired on the server
      When the merchandiser filters the product catalogue
      Then the merchandising sign-in screen is restored
      And an alert informs the merchandiser that the session expired and asks to sign in again

    Scenario: Expired active session during a product price update returns the merchandiser to sign-in
      Given an authenticated merchandiser is viewing the catalogue administration workspace
      And the active merchandising session has expired on the server
      When the merchandiser attempts to save a price update for a catalogue product
      Then the merchandising sign-in screen is restored
      And an alert informs the merchandiser that the session expired and asks to sign in again

    Scenario: Out-of-date session security token resynchronizes with a renewed session and succeeds on retry
      Given an authenticated merchandiser is viewing the catalogue administration workspace
      And the active session security token is out of date relative to a renewed merchandiser session
      When the merchandiser attempts to save a price update for a catalogue product
      Then an alert informs the merchandiser that the session security token was refreshed and invites them to retry
      When the merchandiser confirms retrying the price update
      Then a confirmation notice announces the updated product price
