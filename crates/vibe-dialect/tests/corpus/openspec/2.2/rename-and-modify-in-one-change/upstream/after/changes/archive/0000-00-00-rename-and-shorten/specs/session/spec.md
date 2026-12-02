## RENAMED Requirements

- FROM: `### Requirement: Idle timeout`
- TO: `### Requirement: Session timeout`

## MODIFIED Requirements

### Requirement: Session timeout

The system SHALL end a session after 10 minutes without activity.

#### Scenario: Active session is kept

- **WHEN** a request arrives within 10 minutes
- **THEN** the session stays open

#### Scenario: Session ends when idle

- **WHEN** no request arrives for 10 minutes
- **THEN** the session is closed
