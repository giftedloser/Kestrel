# Prints the user guide, the quick setup cards and the Amazon Signage Stick sheet
# from their HTML sources to PDF with headless Microsoft Edge.
#
#   docs\guide\build.ps1
#
# Writes docs\Kestrel User Guide.pdf, docs\quick-setup\<card>.pdf and
# docs\Kestrel on the Amazon Signage Stick.pdf. Screenshots live in docs\guide\images.
$ErrorActionPreference = "Stop"
$here = $PSScriptRoot
$docs = Split-Path $here
$edge = @("${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe", "$env:ProgramFiles\Microsoft\Edge\Application\msedge.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $edge) { throw "Microsoft Edge was not found." }

function Out-Pdf([string]$html, [string]$pdf) {
    $url = "file:///" + ($html -replace "\\", "/" -replace " ", "%20")
    $profile = Join-Path ([IO.Path]::GetTempPath()) ("kestrel-guide-" + [guid]::NewGuid())
    & $edge --headless=new --disable-gpu --no-pdf-header-footer --user-data-dir="$profile" --virtual-time-budget=4000 --print-to-pdf="$pdf" $url 2>$null | Out-Null
    Remove-Item -Recurse -Force $profile -ErrorAction SilentlyContinue
    if (-not (Test-Path $pdf)) { throw "No PDF written for $html" }
    "{0}  {1:N0} KB" -f $pdf, ((Get-Item $pdf).Length / 1KB)
}

Out-Pdf (Join-Path $here "guide.html") (Join-Path $docs "Kestrel User Guide.pdf")
Out-Pdf (Join-Path $here "amazon-signage-stick.html") (Join-Path $docs "Kestrel on the Amazon Signage Stick.pdf")
New-Item -ItemType Directory -Force (Join-Path $docs "quick-setup") | Out-Null
Get-ChildItem (Join-Path $here "quick-setup") -Filter *.html | ForEach-Object {
    Out-Pdf $_.FullName (Join-Path $docs ("quick-setup\" + $_.BaseName + ".pdf"))
}
