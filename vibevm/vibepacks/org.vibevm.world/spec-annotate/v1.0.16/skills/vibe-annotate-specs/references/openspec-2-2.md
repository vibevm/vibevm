# OpenSpec 2.2: preserve the names used by the delta patcher

Edit the capability in `openspec/specs/**` or the requested change in `openspec/changes/**`. Keep the distinction between baseline `## Requirements` and the change's existing delta operations. Never add `{#...}` to `### Requirement: <Name>` or `#### Scenario: <Name>`, or rename either as part of annotation. The OpenSpec CLI and delta patcher use those names as identities.

**Before** (baseline):

```md
## Purpose
Keep shared terminals safe by limiting how long an idle session remains usable.

## Requirements
### Requirement: Idle sessions
The system SHALL expire an idle session after 15 minutes. A background poll MUST NOT reset the timer.

#### Scenario: No activity
- **WHEN** a session has been idle for 15 minutes
- **THEN** the session expires

## Timing notes
The interval is measured against a monotonic clock.
```

**After** (same headings and same obligations):

```md
## Purpose
@status:spec/done

Keep shared terminals safe by limiting how long an idle session remains usable.

## Requirements
### Requirement: Idle sessions
@status:spec/done

@fact:SESSION-IDLE-TIMEOUT The system SHALL expire an idle session after 15 minutes. @spec/done

@fact:SESSION-POLL-EXCLUSION A background poll MUST NOT reset the timer. @spec/done

#### Scenario: No activity
@status:spec/done

- **WHEN** a session has been idle for 15 minutes
- **THEN** the session expires

## Timing notes {#TIMING-NOTES kind=design label="area:sessions"}

@fact:SESSION-CLOCK The interval is measured against a monotonic clock. @spec/done
```

Use brace attributes **only on extra non-structural H2 sections** like Timing notes. Put owner metadata directly below `## Purpose`, `### Requirement:` or `#### Scenario:` (also allowed on an extra H2), before prose or scenario steps. A real `@relates:<verb> spec://...#...` belongs in the same leading lines as `@status:<stage>/<state>`.

Keep at least 50 prose characters in Purpose **excluding** metadata. Keep `SHALL` or `MUST` in the requirement body; metadata cannot satisfy the modal check. Preserve scenario steps and archived IDs when checking for collisions. Run `vibe dialect check` against the authored source before refreshing mirrors.
