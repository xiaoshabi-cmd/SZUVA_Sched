param(
    [switch]$Check,
    [switch]$NoOpen
)

$ErrorActionPreference = "Stop"
Set-Location -LiteralPath $PSScriptRoot
if ($Check) {
    Write-Output "STARTUP_CHECK_OK"
    exit 0
}
$bundled = Join-Path $env:USERPROFILE ".cache\codex-runtimes\codex-primary-runtime\dependencies\python\python.exe"
$appArgs = @("app.py")
if (-not $NoOpen) { $appArgs += "--open" }
if (Test-Path -LiteralPath $bundled) {
    & $bundled @appArgs
    exit $LASTEXITCODE
}
$python = Get-Command python -ErrorAction SilentlyContinue
if ($python) {
    & $python.Source @appArgs
    exit $LASTEXITCODE
}
$py = Get-Command py -ErrorAction SilentlyContinue
if ($py) {
    & $py.Source -3 @appArgs
    exit $LASTEXITCODE
}
Write-Host "Python 3.10 or newer was not found." -ForegroundColor Red
Read-Host "Press Enter to exit"
exit 1
