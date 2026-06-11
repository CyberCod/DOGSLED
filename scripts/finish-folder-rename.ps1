# Run after opening Dogsled from X:\PROJECTS\DOGSLED (not KENNEL).
# Removes the old KENNEL folder once nothing has it open.

$old = "X:\PROJECTS\KENNEL"
$new = "X:\PROJECTS\DOGSLED"

if (-not (Test-Path $new)) {
    Write-Error "Expected $new — open the DOGSLED folder in your editor first."
    exit 1
}

if (-not (Test-Path $old)) {
    Write-Host "KENNEL folder already removed. Nothing to do."
    exit 0
}

try {
    Remove-Item -LiteralPath $old -Recurse -Force -ErrorAction Stop
    Write-Host "Removed $old"
} catch {
    Write-Error @"
Could not remove $old — a program still has files open (likely Cursor on the old workspace).

1. File → Open Folder → $new
2. Close any other terminals/editors using KENNEL
3. Run this script again
"@
    exit 1
}
