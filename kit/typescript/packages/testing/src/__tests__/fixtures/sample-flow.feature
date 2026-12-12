# Design: UC-101, BR-CAT-001
Feature: Generic workspace entry management
  Free-form feature summary line before any background or scenario.

  Background:
    Given the workspace shell is initialized

  Rule: Synchronized HTTP operations
    Background:
      Given the synchronization context is active

    Scenario: Load active entries from golden sample with DataTable and DocString
      Optional scenario description line before first step.
      Given the '/api/entries' endpoint returns golden sample "http/entries-list.json"
        | header\|pipe | line\nbreak | slash\\char |
      When the operator loads the entries view with notes:
        """
        First note line
        ```
        Fenced block inside docstring stays intact
        ```
        """
      Then 2 entries are displayed

    Scenario: Display refusal details when creation is rejected
      Given the "/api/entries" mutation refuses with "submission-invalid" using sample "http/refusal-submission-invalid.json"
      When the operator submits an invalid draft
      Then refusal code "submission-invalid" with 1 violation is reported

    Scenario Outline: Filter entries by status tag across multiple Examples blocks
      Given the "/api/entries" endpoint returns golden sample "http/entries-list.json"
      When the operator filters by status "<status>" expecting table:
        | expected_status | expected_count |
        | <status>        | <count>        |
      Then <count> matching entry row is shown

      @primary-batch
      Examples:
        | status | count |
        | active | 1     |

      @secondary-batch
      Examples:
        | status   | count |
        | archived | 1     |

  Rule: Local input guards
    # no-http: pure client-side blank input guard before form submission
    @no-http
    Scenario: Prevent submission when required title is blank
      When the operator leaves the title blank
      Then local validation message 'Title is required' is shown without network traffic
