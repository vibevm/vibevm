# Feature Specification: Export

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: System MUST export a report as CSV or as PDF.
  A PDF report MUST carry page numbers.

  The export MUST finish within 10 seconds. [refines spec://org.acme/reports/openspec/export#Report_formats]
- **FR-002**: System MUST name the file after the report.
The name holds no spaces.
