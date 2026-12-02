# Feature Specification: Sign in

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Sign in with a password (Priority: P1)

A registered user signs in with an email address and a password.

**Acceptance Scenarios**:

1. **Given** a registered user, **When** they enter the right password, **Then** they are signed in.
2. **Given** a registered user, **When** they enter a wrong password, **Then** they see an error.

---

### User Story 2 - Stay signed in (Priority: P2)

A returning user stays signed in on a trusted device.

**Acceptance Scenarios**:

1. **Given** a user who chose "Remember me", **When** they return the next day, **Then** they are still signed in.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: System MUST check the password against the stored hash.
- **FR-002**: System MUST keep a remembered session for at most 30 days.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: 95% of sign-ins finish within 2 seconds.
