Feature: Replaying golden cases through an independent reference

  The replay judges every listed golden case against an evaluator that
  shares no code with the route it measures, and records which route the
  library reported. These scenarios describe what a reader of the report
  relies on: that an executed case names the engine and kernel that ran,
  that a shape disagreement is refused before any kernel is chosen, and
  that a case with no production route is never counted as passing.

  Scenario: An executed case reports the route that ran
    Given the golden case "EX89"
    When the case is replayed on the native sequential route
    Then the reference accepts the route's outcome
    And the report records an executed observation on executor "native.sequential"
    And the report names kernel "combobulate_kernel::elementwise_add::add_i64_into"

  Scenario: A shape disagreement is refused before any kernel is chosen
    Given the golden case "EX94"
    When the case is replayed on the native sequential route
    Then the reference accepts the route's outcome
    And the report records a refused observation on executor "native.sequential"
    And the report names no kernel

  Scenario: A case without a production route is reference only
    Given the golden case "EX21"
    When the case is replayed on the native sequential route
    Then the reference accepts the recorded expectation
    And the report records an unsupported observation
