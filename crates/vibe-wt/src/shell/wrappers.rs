//! Literal shell adapters.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

pub(super) fn registration(shell: super::ShellKind, cmd: &str) -> String {
    registration_with_bin(shell, cmd, "vwt")
}

pub(super) fn registration_with_bin(shell: super::ShellKind, cmd: &str, bin: &str) -> String {
    use super::ShellKind::*;
    match shell {
        Bash => {
            format!(
                r#"_{cmd}_complete() {{
    local candidate
    COMPREPLY=()
    while IFS= read -r candidate; do printf -v candidate %q "$candidate"; COMPREPLY+=("$candidate"); done < <(command {bin} internal complete --shell bash --index "$((COMP_CWORD-1))" -- "${{COMP_WORDS[@]:1}}")
}}
complete -F _{cmd}_complete {cmd}
"#
            )
        }
        Zsh => {
            format!(
                r#"_{cmd}_complete() {{
    local -a candidates
    candidates=("${{(@f)$(command {bin} internal complete --shell zsh --index "$((CURRENT-2))" -- "${{words[@]:1}}")}}")
    compadd -- "${{candidates[@]}}"
}}
(( $+functions[compdef] )) && compdef _{cmd}_complete {cmd}
"#
            )
        }
        Fish => {
            format!(
                r#"function __{cmd}_complete
    set -l words (commandline -opc)
    set -e words[1]
    command {bin} internal complete --shell fish --index (count $words) -- $words (commandline -ct)
end
complete -c {cmd} -f -a '(__{cmd}_complete)'
"#
            )
        }
        Pwsh => {
            format!(
                r#"Register-ArgumentCompleter -Native -CommandName {cmd} -ScriptBlock {{
    param($wordToComplete, $commandAst, $cursorPosition)
    $tokens = @($commandAst.CommandElements | Select-Object -Skip 1 | Where-Object {{ $_.Extent.StartOffset -lt $cursorPosition }} | ForEach-Object {{ if ($_ -is [System.Management.Automation.Language.StringConstantExpressionAst]) {{ $_.Value }} else {{ $_.Extent.Text }} }})
    $index = $tokens.Count
    if ($wordToComplete -and $index -gt 0) {{ $index--; $tokens[$index] = $wordToComplete }}
    $app = (Get-Command '{bin}' -CommandType Application | Select-Object -First 1).Source
    & $app internal complete --shell pwsh --index $index -- @tokens | ForEach-Object {{
        $literal = "'" + [System.Management.Automation.Language.CodeGeneration]::EscapeSingleQuotedStringContent($_) + "'"
        [System.Management.Automation.CompletionResult]::new($literal, $_, 'ParameterValue', $_)
    }}
}}
"#
            )
        }
    }
}

#[allow(dead_code)]
pub(super) fn render_bash(cmd: &str) -> String {
    render_bash_with_bin(cmd, "vwt")
}

pub(super) fn render_bash_with_bin(cmd: &str, bin: &str) -> String {
    format!(
        r#"{cmd}() {{
    if [[ -n "${{COMPLETE:-}}" ]]; then
        command {bin} "$@"
        return $?
    fi
    local __vwt_cd_file __vwt_exit __vwt_cd_target
    __vwt_cd_file="$(mktemp "${{TMPDIR:-/tmp}}/vwt-cd.XXXXXX")" || return 1
    local __vwt_common
    if __vwt_common="$(command git rev-parse --path-format=absolute --git-common-dir 2>/dev/null)"; then
        __vwt_session_common="$__vwt_common"
    elif [[ -d "$PWD" ]]; then
        unset __vwt_session_common
    fi
    VWT_REPO_ROOT="${{VWT_REPO_ROOT:-${{__vwt_session_common:-}}}}" VWT_DIRECTIVE_CD_FILE="$__vwt_cd_file" VWT_SHELL_CWD="$PWD" command {bin} "$@"
    __vwt_exit=$?
    if [[ -s "$__vwt_cd_file" ]]; then
        IFS= read -r __vwt_cd_target < "$__vwt_cd_file"
        if [[ -n "$__vwt_cd_target" ]]; then
            builtin cd -- "$__vwt_cd_target" || {{ rm -f -- "$__vwt_cd_file"; return 1; }}
        fi
    fi
    rm -f -- "$__vwt_cd_file"
    return $__vwt_exit
}}
"#
    )
}

#[allow(dead_code)]
pub(super) fn render_zsh(cmd: &str) -> String {
    render_zsh_with_bin(cmd, "vwt")
}

pub(super) fn render_zsh_with_bin(cmd: &str, bin: &str) -> String {
    format!(
        r#"{cmd}() {{
    if [[ -n "${{COMPLETE:-}}" ]]; then
        command {bin} "$@"
        return $?
    fi
    local __vwt_cd_file __vwt_exit __vwt_cd_target
    __vwt_cd_file="$(mktemp "${{TMPDIR:-/tmp}}/vwt-cd.XXXXXX")" || return 1
    local __vwt_common
    if __vwt_common="$(command git rev-parse --path-format=absolute --git-common-dir 2>/dev/null)"; then
        __vwt_session_common="$__vwt_common"
    elif [[ -d "$PWD" ]]; then
        unset __vwt_session_common
    fi
    VWT_REPO_ROOT="${{VWT_REPO_ROOT:-${{__vwt_session_common:-}}}}" VWT_DIRECTIVE_CD_FILE="$__vwt_cd_file" VWT_SHELL_CWD="$PWD" command {bin} "$@"
    __vwt_exit=$?
    if [[ -s "$__vwt_cd_file" ]]; then
        IFS= read -r __vwt_cd_target < "$__vwt_cd_file"
        if [[ -n "$__vwt_cd_target" ]]; then
            builtin cd -- "$__vwt_cd_target" || {{ rm -f -- "$__vwt_cd_file"; return 1; }}
        fi
    fi
    rm -f -- "$__vwt_cd_file"
    return $__vwt_exit
}}
"#
    )
}

pub(super) fn render_fish(cmd: &str) -> String {
    render_fish_with_bin(cmd, "vwt")
}

pub(super) fn render_fish_with_bin(cmd: &str, bin: &str) -> String {
    format!(
        r#"function {cmd}
    if set -q COMPLETE; and test -n "$COMPLETE"
        command {bin} $argv
        return $status
    end
    set -l __vwt_cd_file (mktemp (set -q TMPDIR; and echo "$TMPDIR"; or echo "/tmp")"/vwt-cd.XXXXXX")
    or return 1
    set -l common (command git rev-parse --path-format=absolute --git-common-dir 2>/dev/null)
    if test $status -eq 0
        set -g __vwt_session_common "$common"
    else if test -d "$PWD"
        set -e __vwt_session_common
    end
    set -l hint "$VWT_REPO_ROOT"
    test -n "$hint"; or set hint "$__vwt_session_common"
    VWT_REPO_ROOT="$hint" VWT_DIRECTIVE_CD_FILE="$__vwt_cd_file" VWT_SHELL_CWD="$PWD" command {bin} $argv
    set -l __vwt_exit $status
    if test -s "$__vwt_cd_file"
        set -l __vwt_cd_target (head -n 1 -- "$__vwt_cd_file")
        if test -n "$__vwt_cd_target"
            builtin cd -- "$__vwt_cd_target"
            or begin
                rm -f -- "$__vwt_cd_file"
                return 1
            end
        end
    end
    rm -f -- "$__vwt_cd_file"
    return $__vwt_exit
end
"#
    )
}

#[allow(dead_code)]
pub(super) fn render_pwsh(cmd: &str) -> String {
    render_pwsh_with_bin(cmd, "vwt")
}

pub(super) fn render_pwsh_with_bin(cmd: &str, bin: &str) -> String {
    format!(
        r#"function {cmd} {{
    $vwtBin = (Get-Command -Name '{bin}' -CommandType Application | Select-Object -First 1).Source
    if ($env:COMPLETE) {{
        & $vwtBin @args
        return
    }}
    $cdFile = [System.IO.Path]::GetTempFileName()
    $prevCdFile = $env:VWT_DIRECTIVE_CD_FILE
    $prevRoot = $env:VWT_REPO_ROOT
    $prevShellCwd = $env:VWT_SHELL_CWD
    $exitCode = 0
    try {{
        $env:VWT_DIRECTIVE_CD_FILE = $cdFile
        $env:VWT_SHELL_CWD = (Get-Location).ProviderPath
        $common = & git rev-parse --path-format=absolute --git-common-dir 2>$null
        if ($LASTEXITCODE -eq 0) {{ $script:vwtSessionCommon = $common }} elseif (Test-Path -LiteralPath $env:VWT_SHELL_CWD) {{ $script:vwtSessionCommon = $null }}
        if (-not $prevRoot) {{ $env:VWT_REPO_ROOT = $script:vwtSessionCommon }}
        & $vwtBin @args
        $exitCode = $LASTEXITCODE
        if (Test-Path -LiteralPath $cdFile) {{
            $cdTarget = [System.IO.File]::ReadAllText($cdFile).TrimEnd("`r", "`n")
            if ($cdTarget.Length -gt 0) {{
                Set-Location -LiteralPath $cdTarget
                if (-not $? -and $exitCode -eq 0) {{
                    $exitCode = 1
                }}
            }}
        }}
    }} finally {{
        if ($null -eq $prevRoot) {{ Remove-Item Env:VWT_REPO_ROOT -ErrorAction SilentlyContinue }} else {{ $env:VWT_REPO_ROOT = $prevRoot }}
        if ($null -eq $prevCdFile) {{ Remove-Item Env:VWT_DIRECTIVE_CD_FILE -ErrorAction SilentlyContinue }} else {{ $env:VWT_DIRECTIVE_CD_FILE = $prevCdFile }}
        if ($null -eq $prevShellCwd) {{ Remove-Item Env:VWT_SHELL_CWD -ErrorAction SilentlyContinue }} else {{ $env:VWT_SHELL_CWD = $prevShellCwd }}
        Remove-Item -LiteralPath $cdFile -Force -ErrorAction SilentlyContinue
    }}
    $global:LASTEXITCODE = $exitCode
}}
"#
    )
}
