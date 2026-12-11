# Native VibeVM Markdown

Start the document with `# Title {#root}`. Give nested decision-owning headings explicit IDs. Choose a `kind` from `req`, `prop`, `design`, `principle`, `scenario` or `guide`; `key` names the unit and `label="area:topic"` classifies it. Reuse existing keys and labels where appropriate. A heading identifies the owner; facts within it identify separate decisions.

**Before** (both rules have been agreed):

```md
# Sessions
## Idle sessions
A session expires after 15 minutes without activity. Background polls do not count as activity.
```

**After** (the relation assumes the indicated target exists in this project):

```md
# Sessions {#root}

## Idle sessions {#IDLE-POLICY kind=req key="idle-policy" label="area:sessions"}
@status:spec/done
@relates:refines spec://org.example/auth/common/POLICY#SESSION-LIFETIME

@fact:SESSION-IDLE-TIMEOUT A session expires after 15 minutes without activity. @spec/done

@fact:SESSION-POLL-EXCLUSION Background polls do not count as activity. @spec/done
```

Place `@status:<stage>/<state>` and `@relates:<verb> spec://...#...` as leading lines immediately below their owner, before body prose. Use only a relation the author means, a verb supported by the project, and a real target address; otherwise omit it. Run `vibe spec fmt --check <file.md>` on the authored document.
