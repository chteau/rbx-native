# Full quality gate: formatting, lints (warnings fatal), tests. Native Windows
# equivalent of check.sh, no PowerShell analogue of Linux's ionice/nice CPU/IO
# priority hint is attempted here; it's a desktop-friendliness nicety on Linux,
# not a correctness requirement, so it's simply left out on this platform.
#
# Untested on a real Windows machine (see README's Platform support table),
# report exactly what breaks rather than silently working around it, the same
# standing invitation the rest of this project's Windows story already makes.
$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")

cargo fmt --all -- --check
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

cargo clippy --workspace --all-targets -- -D warnings
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# A fixed path here would race: two of this script running concurrently (one
# per agent, on separate branches, is routine in this project) would each
# overwrite the other's log between Tee-Object and the final Select-String,
# corrupting the printed total for whichever one loses the race. A per-process
# name avoids that; the `finally` block cleans it up on any exit path.
$logFile = Join-Path ([System.IO.Path]::GetTempPath()) "rbx-native-test.$PID.log"
try {
    # Windows PowerShell 5.1 (the one every Windows install ships) wraps each
    # stderr line of a native command redirected with `2>&1` in an
    # ErrorRecord, and under "Stop" the first one, cargo's "Compiling ...",
    # aborts the script before a single test runs. Only for this step, since
    # the exit code below is what decides failure; the `ForEach-Object` turns
    # the records back into plain lines so the log and the filter see text.
    # PowerShell 7 (`pwsh`, also on Linux and macOS) is unaffected either way.
    $ErrorActionPreference = "Continue"
    cargo test --workspace @args 2>&1 |
        ForEach-Object { "$_" } |
        Tee-Object -FilePath $logFile |
        Select-String -Pattern '^(test result|running|error|warning: unused)'
    $testExitCode = $LASTEXITCODE

    $total = 0
    Select-String -Path $logFile -Pattern '^test result: ok\. (\d+) passed' | ForEach-Object {
        $total += [int]$_.Matches[0].Groups[1].Value
    }
    Write-Output "TOTAL PASSED: $total"
} finally {
    Remove-Item -Path $logFile -ErrorAction SilentlyContinue
}

if ($testExitCode -ne 0) { exit $testExitCode }
