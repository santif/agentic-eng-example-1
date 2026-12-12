# Design: UC-101, BR-CAT-001
Feature: Generic workspace record management
  Background:
    Given the workspace shell is initialized

  Scenario: Load active records from golden sample
    Given the "/api/records" endpoint returns golden sample "http/records-list.json"
    When the operator loads the records view
    Then 2 records are displayed

  Scenario: Display refusal details when creation is rejected
    Given the "/api/records" mutation refuses with "submission-invalid" using sample "http/refusal-submission-invalid.json"
    When the operator submits an invalid draft
    Then refusal code "submission-invalid" with 1 violation is reported

  Scenario Outline: Filter records by status tag
    Given the "/api/records" endpoint returns golden sample "http/records-list.json"
    When the operator filters by status "<status>"
    Then <count> matching record row is shown

    Examples:
      | status   | count |
      | active   | 1     |
      | archived | 1     |

  # no-http: pure client-side blank input guard before form submission
  @no-http
  Scenario: Prevent submission when required title is blank
    When the operator leaves the title blank
    Then local validation message "Title is required" is shown without network traffic
