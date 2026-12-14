# Design: UC-005, ADR-0013, ADR-0014, FR-GEN-001
Feature: Warehouse picking portal access and tactile workspace shell
  As a warehouse picker fulfilling customer orders on a floor terminal
  and working across changing ambient warehouse lighting
  I need authenticated picker access, role enforcement, theme switching, and clean session sign-out.

  Rule: Unauthenticated visitors and unauthorized roles cannot access the picking queue

    Scenario: Unauthenticated visitor sees the warehouse picking sign-in screen
      Given an unauthenticated visitor opens the warehouse picking portal
      When the initial session check finishes
      Then the warehouse picking sign-in heading and Single Sign-On option are visible
      And the operator access token sign-in form is available
      And no sign-in refusal alert is displayed

    Scenario: Non-picker credential is refused with a clear role message
      Given an unauthenticated visitor is on the warehouse picking sign-in screen
      When the visitor submits an operator credential belonging to another actor role
      Then a sign-in refusal alert explains that the picker role is required
      And the warehouse picking queue remains inaccessible

    Scenario: Invalid or expired picker credential is refused on warehouse sign-in
      Given an unauthenticated visitor is on the warehouse picking sign-in screen
      When the visitor submits an invalid operator credential
      Then a sign-in refusal alert explains that the credential could not be verified

  Rule: Authenticated pickers can switch color themes and sign out cleanly

    Scenario: Picker signs in and switches between dark and light tactile themes
      Given an unauthenticated visitor is on the warehouse picking sign-in screen
      When the visitor signs in with a valid picker operator credential
      Then the authenticated header displays the picker identity and role
      And the warehouse picking queue workspace is displayed
      When the picker switches the workspace theme to dark mode
      Then the workspace is presented in dark mode with an option to switch to light mode
      When the picker switches the workspace theme to light mode
      Then the workspace is presented in light mode with an option to switch to dark mode

    Scenario: Signed-in picker revokes the active session
      Given an authenticated picker is viewing the warehouse picking queue
      When the picker activates sign out
      Then the warehouse picking sign-in screen is restored
      When the visitor reloads the warehouse picking portal
      Then the warehouse picking sign-in screen remains displayed

  Rule: Expired sessions and out-of-date session security tokens recover cleanly

    Scenario: Expired active session during queue refresh returns the picker to sign-in
      Given an authenticated picker is viewing the warehouse picking queue
      And the active picker session has expired on the server
      When the picker refreshes the picking queue
      Then the warehouse picking sign-in screen is restored
      And an alert informs the picker that the session expired and asks to sign in again

    Scenario: Expired active session while submitting a picking result returns the picker to sign-in
      Given an authenticated picker is viewing the warehouse picking queue
      And the active picker session has expired on the server
      When the picker submits a picking result for an awaiting order
      Then the warehouse picking sign-in screen is restored
      And an alert informs the picker that the session expired and asks to sign in again

    Scenario: Out-of-date session security token resynchronizes with a renewed picker session and succeeds on retry
      Given an authenticated picker is viewing the warehouse picking queue
      And the active session security token is out of date relative to a renewed picker session
      When the picker submits a picking result for an awaiting order
      Then an alert informs the picker that the session security token was refreshed and invites them to retry
      When the picker confirms retrying the picking result
      Then a confirmation notice announces the recorded picking outcome
