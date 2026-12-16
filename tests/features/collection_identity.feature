Feature: Constructing and proving a rank-one I64 view

  A consumer builds a typed I64 view within a limit and reads it through the
  identity operation. A refused request publishes nothing.

  Scenario: A four-cell view is admitted at its own limit
    Given the cells [7, -3, 7, 0] and the limit 4
    When the consumer admits the cells and applies identity
    Then the view holds 4 cells
    And the second cell is -3

  Scenario: An empty view is admitted at a zero limit
    Given the cells [] and the limit 0
    When the consumer admits the cells and applies identity
    Then the view holds 0 cells
    And the view is empty

  Scenario: A view longer than its limit is refused
    Given the cells [7, -3, 7, 0] and the limit 3
    When the consumer asks for an admission
    Then the request is refused by the limit
    And no view is published
