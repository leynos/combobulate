Feature: Checked cardinality of a shape
  A consumer asks how many cells a shape has and gets the exact count or a
  refusal, never a wrapped number.

  Scenario: A scalar has one cell
    Given the shape []
    When the consumer asks for its cardinality
    Then the cardinality is 1

  Scenario: An empty vector has no cells
    Given the shape [0]
    When the consumer asks for its cardinality
    Then the cardinality is 0

  Scenario: A matrix has the product of its extents
    Given the shape [4096, 4096]
    When the consumer asks for its cardinality
    Then the cardinality is 16777216

  Scenario: A zero extent wins over an overflowing prefix
    Given a shape whose first two extents are the largest machine integer
    And whose last extent is 0
    When the consumer asks for its cardinality
    Then the cardinality is 0

  Scenario: A count beyond the machine integer is refused
    Given a shape whose extents are the largest machine integer and 2
    When the consumer asks for its cardinality
    Then the request fails with code "CountTooLarge"

  Scenario: A count beyond the I64 range is refused
    Given the shape [4294967296, 2147483648]
    When the consumer asks for its cardinality
    Then the request fails with code "CountTooLarge"