# Design: UC-017, ADR-0013, ADR-0014, FR-GEN-001
Feature: Carrier operations portal access and tactile workspace shell
  As a parcel carrier collecting picked orders and reporting deliveries in the field
  and operating handheld devices across bright outdoor sun and night routes
  I need authenticated carrier access, role enforcement, theme switching, and clean session sign-out.

  Rule: Unauthenticated visitors and unauthorized roles cannot access carrier operations

    Scenario: Unauthenticated visitor sees the carrier operations sign-in screen
      Given an unauthenticated visitor opens the carrier operations portal
      When the initial session check finishes
      Then the carrier operations sign-in heading and Single Sign-On option are visible
      And the operator access token sign-in form is available
      And no sign-in refusal alert is displayed

    Scenario: Non-carrier credential is refused with a clear carrier role message
      Given an unauthenticated visitor is on the carrier operations sign-in screen
      When the visitor submits an operator credential belonging to another actor role
      Then a sign-in refusal alert explains that the carrier role is required
      And the carrier shipments workspace remains inaccessible

    Scenario: Invalid or expired carrier credential is refused on dispatch sign-in
      Given an unauthenticated visitor is on the carrier operations sign-in screen
      When the visitor submits an invalid operator credential
      Then a sign-in refusal alert explains that the credential could not be verified

  Rule: Authenticated carriers can switch color themes and sign out cleanly

    Scenario: Carrier signs in and switches between dark and light tactile themes
      Given an unauthenticated visitor is on the carrier operations sign-in screen
      When the visitor signs in with a valid carrier operator credential
      Then the authenticated header displays the carrier identity and role
      And the carrier shipments workspace is displayed
      When the carrier switches the workspace theme to dark mode
      Then the workspace is presented in dark mode with an option to switch to light mode
      When the carrier switches the workspace theme to light mode
      Then the workspace is presented in light mode with an option to switch to dark mode

    Scenario: Signed-in carrier revokes the active session
      Given an authenticated carrier is viewing the carrier shipments workspace
      When the carrier activates sign out
      Then the carrier operations sign-in screen is restored
      When the visitor reloads the carrier operations portal
      Then the carrier operations sign-in screen remains displayed

  Rule: Expired sessions and out-of-date session security tokens recover cleanly

    Scenario: Expired active session during shipment filtering returns the carrier to sign-in
      Given an authenticated carrier is viewing the carrier shipments workspace
      And the active carrier session has expired on the server
      When the carrier filters the shipment list
      Then the carrier operations sign-in screen is restored
      And an alert informs the carrier that the session expired and asks to sign in again

    Scenario: Expired active session while dispatching a shipment returns the carrier to sign-in
      Given an authenticated carrier is viewing the carrier shipments workspace
      And the active carrier session has expired on the server
      When the carrier submits a dispatch collection confirmation
      Then the carrier operations sign-in screen is restored
      And an alert informs the carrier that the session expired and asks to sign in again

    Scenario: Out-of-date session security token resynchronizes with a renewed carrier session and succeeds on retry
      Given an authenticated carrier is viewing the carrier shipments workspace
      And the active session security token is out of date relative to a renewed carrier session
      When the carrier submits a dispatch collection confirmation
      Then an alert informs the carrier that the session security token was refreshed and invites them to retry
      When the carrier confirms retrying the dispatch collection
      Then a confirmation notice announces the recorded parcel dispatch
