# notifications Specification

## Purpose

Notifications tell a user what happened in their account since the last visit.

## Requirements

### Requirement: Daily digest

The system SHALL send a daily digest of the account activity to every user.

#### Scenario: Digest is sent

- **WHEN** a day ends
- **THEN** the user receives one digest
