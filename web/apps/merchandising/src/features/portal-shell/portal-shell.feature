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

    Scenario: Merchandiser signs in, toggles dark and light theme, and signs out
      Given an unauthenticated visitor is on the merchandising sign-in screen
      When the visitor signs in with a valid merchandiser operator credential
      Then the authenticated header displays the merchandiser identity and role
      And the catalogue administration workspace is displayed

    Scenario: Signed-in merchandiser revokes the active session
      Given an authenticated merchandiser is viewing the catalogue administration workspace
      When the merchandiser activates sign out
      Then the merchandising sign-in screen is restored
      And reloading the portal keeps the visitor signed out
