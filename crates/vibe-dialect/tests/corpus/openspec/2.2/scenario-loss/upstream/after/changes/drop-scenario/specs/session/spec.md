## MODIFIED Requirements

### Requirement: Idle timeout

The system SHALL end a session after 15 minutes without activity.

#### Scenario: Session ends when idle

- **WHEN** no request arrives for 15 minutes
- **THEN** the session is closed
