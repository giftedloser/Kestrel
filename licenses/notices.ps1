# Writes the third-party notices that ship with Kestrel Admin and Kestrel Player:
#   admin/src-tauri/notices/THIRD-PARTY-NOTICES.txt
#   player-app/notices/THIRD-PARTY-NOTICES.txt
# Rust crates come from cargo-about (settings in about.toml, layout in about.hbs) and npm packages from
# license-checker-rseidelsohn --production; fonts kept in the app's source take their license from licenses/fonts. Run it from anywhere after `npm ci` in admin and player-app.
# Needs PowerShell 7, cargo-about and Node. The release workflows run it before every build; the copies in
# the repo keep local and CI builds working, since Tauri needs every bundled file to exist.
#Requires -Version 7
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$checker = 'license-checker-rseidelsohn@5.0.1'

$apps = @(
    # Fonts lists the license files (in licenses/fonts) of fonts kept in the app's own source.
    @{ Name = 'Kestrel Admin'; Crate = 'admin/src-tauri'; Npm = 'admin'; Out = 'admin/src-tauri/notices'; Fonts = @('SchibstedGrotesk-OFL.txt') },
    @{ Name = 'Kestrel Player'; Crate = 'player-app'; Npm = 'player-app'; Out = 'player-app/notices'; Fonts = @('SchibstedGrotesk-OFL.txt') }
)

$work = Join-Path ([IO.Path]::GetTempPath()) "kestrel-notices-$PID"
New-Item -ItemType Directory -Force $work | Out-Null
try {
    foreach ($app in $apps) {
        $version = (Get-Content (Join-Path $root "$($app.Npm)/package.json") -Raw | ConvertFrom-Json).version
        $rust = Join-Path $work 'rust.txt'
        $npm = Join-Path $work 'npm.txt'
        Remove-Item $rust, $npm -ErrorAction SilentlyContinue

        & cargo about generate --locked --fail `
            -m (Join-Path $root "$($app.Crate)/Cargo.toml") `
            -c (Join-Path $PSScriptRoot 'about.toml') `
            -o $rust (Join-Path $PSScriptRoot 'about.hbs')
        if ($LASTEXITCODE -ne 0) { throw "cargo about failed for $($app.Name)" }

        if (-not (Test-Path (Join-Path $root "$($app.Npm)/node_modules"))) { throw "Run npm ci in $($app.Npm) first." }
        & npx --yes $checker --production --excludePrivatePackages --start (Join-Path $root $app.Npm) --plainVertical --out $npm
        if ($LASTEXITCODE -ne 0) { throw "license-checker failed for $($app.Name)" }
        $npmText = if ((Test-Path $npm) -and (Get-Item $npm).Length -gt 0) { (Get-Content $npm -Raw).Trim() } else { 'No npm packages ship with this app.' }

        $text = @(
            "Third-party notices for $($app.Name) $version",
            '',
            "$($app.Name) is part of Kestrel, licensed under the Apache License 2.0 (see LICENSE and NOTICE).",
            'It includes the third-party software listed below, each under its own license.',
            '',
            ((Get-Content $rust -Raw).Trim()),
            '',
            '',
            'npm packages',
            '============',
            '',
            $npmText,
            ''
        )
        if ($app.Fonts) {
            $text += @('', 'Fonts', '=====', '')
            foreach ($font in $app.Fonts) {
                $text += @(('-' * 70), ($font -replace '-OFL\.txt$', ''), '', (Get-Content (Join-Path $PSScriptRoot "fonts/$font") -Raw).Trim(), '')
            }
        }
        $text = $text -join "`n"
        $text = $text -replace "`r`n", "`n"
        $outDir = Join-Path $root $app.Out
        New-Item -ItemType Directory -Force $outDir | Out-Null
        [IO.File]::WriteAllText((Join-Path $outDir 'THIRD-PARTY-NOTICES.txt'), $text, [Text.UTF8Encoding]::new($false))
        Write-Host "Wrote $($app.Out)/THIRD-PARTY-NOTICES.txt"
    }
}
finally {
    Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
}
