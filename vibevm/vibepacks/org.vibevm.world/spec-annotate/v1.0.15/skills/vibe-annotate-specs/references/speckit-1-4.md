# SpecKit 1.4: keep each fact with its owner

Edit the selected feature under `specs/**` or the project's constitution at .specify/memory/constitution.md. Preserve the exact structure of `### User Story N - ... (Priority: Pn)`, acceptance scenarios, `- **FR-001**:`, `- **SC-001**:` and `## Core Principles` and its principle headings. Leave other edition-owned headings (including Edge Cases, Key Entities and Assumptions) intact. Do not assign new IDs to these structures or reuse their derived IDs for facts.

**Before** (excerpt from `spec.md`):

````md
### User Story 1 - Read session errors (Priority: P1)
A client needs to distinguish an expired session from other errors.

**Acceptance Scenarios**:
1. **Given** an expired session, **When** a client requests profile data, **Then** the API returns HTTP 401.

## Requirements
### Functional Requirements
- **FR-001**: The API MUST return HTTP 401 for an expired session. The response body MUST be:
  ```json
  {"error":"session_expired"}
  ```

## Timing notes
The server uses a monotonic clock.
````

**After** (the JSON is part of FR-001, not a document-level illustration):

````md
### User Story 1 - Read session errors (Priority: P1)
@status:spec/done

A client needs to distinguish an expired session from other errors.

**Acceptance Scenarios**:
1. **Given** an expired session, **When** a client requests profile data, **Then** the API returns HTTP 401.

## Requirements
### Functional Requirements
- **FR-001**: @status:spec/done

  @fact:SESSION-EXPIRED-STATUS The API MUST return HTTP 401 for an expired session. @spec/done

  @fact/code:SESSION-EXPIRED-BODY The response body MUST be: @spec/done
  ```json
  {"error":"session_expired"}
  ```

## Timing notes {#TIMING-NOTES kind=design key="timing" label="area:sessions"}
@status:spec/done

@fact:SESSION-CLOCK The server uses a monotonic clock. @spec/done
````

Give every **non-structural H2–H6** in `spec.md`, `constitution.md`, `plan.md`, `tasks.md`, `data-model.md`, `research.md`, `quickstart.md` and `contracts/*.md` a stable `{#ID kind=... key="..." label="..."}`. For the constitution, preserve the structural principles, but annotate an extra governance heading just as you would Timing notes.

For a section, place `@status:` and any applicable `@relates:<verb> spec://...#...` immediately below the heading, before prose.

For `- **FR-NNN**: <text>` and `- **SC-NNN**: <text>`, never end the bullet at the colon: SpecKit reports `item-near-miss`. Put `@status:<stage>/<state>`, a single-claim `@fact:`, or the requirement text immediately after `: ` on the bullet line. Keep `MUST` or `SHALL` in functional requirement prose. Indent every continuation by at least two spaces, including `@relates:`, `@fact:`, `@fact/code:`, and every line of a code block from opening fence to closing fence.
