# Session

## Purpose

Sessions keep a user signed in between requests and end when the user is away.

## Requirements

### Requirement: Idle timeout

The system SHALL end a session after 20 minutes without activity.

#### Scenario: Active session is kept

- **WHEN** a request arrives within 20 minutes
- **THEN** the session stays open

#### Scenario: Session ends when idle

- **WHEN** no request arrives for 20 minutes
- **THEN** the session is closed
