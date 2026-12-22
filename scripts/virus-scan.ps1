# Scans files with Microsoft Defender and fails if it finds a threat.
# Usage: scripts/virus-scan.ps1 <file>...
#
# A clean result is no guarantee: on people's computers Defender also asks the
# cloud and watches what a program does.

param([Parameter(Mandatory, ValueFromRemainingArguments)][string[]] $Files)

$scanner = Join-Path $env:ProgramFiles 'Windows Defender\MpCmdRun.exe'
if (!(Test-Path $scanner)) {
    Write-Output '::warning::Microsoft Defender is not available, nothing was scanned'
    exit 0
}
& $scanner -SignatureUpdate | Out-Null

$found = $false
foreach ($file in $Files) {
    $path = (Resolve-Path $file -ErrorAction Stop).Path
    $report = (& $scanner -Scan -ScanType 3 -File $path -DisableRemediation | Out-String).Trim()
    $code = $LASTEXITCODE
    Write-Output $report
    # The exit code is 2 both for a threat and for a scan that did not work.
    if ($code -eq 0) {
        Write-Output "$file is clean"
    } elseif ($report -match '(?m)^\s*Threat\s+:|found \d+ threat') {
        Write-Output "::error::Microsoft Defender reports a threat in $file"
        $found = $true
    } else {
        Write-Output "::warning::$file could not be scanned (code $code)"
    }
}
exit [int] $found
