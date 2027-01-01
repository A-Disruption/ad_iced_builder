# Records the pictures in the README again. Takes about three minutes.
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$env:OUT = Join-Path ([IO.Path]::GetTempPath()) 'ad_iced_builder_showcase'
New-Item -ItemType Directory -Force $env:OUT | Out-Null

cargo build --release --manifest-path "$here/encoder/Cargo.toml"
$target = (cargo metadata --no-deps --format-version 1 --manifest-path "$here/encoder/Cargo.toml" | ConvertFrom-Json).target_directory
$env:ENCODER = (Get-ChildItem "$target/release/gifenc*" | Where-Object Extension -in '.exe', '' | Select-Object -First 1).FullName

# In this order: each goes on from the project that the one before it made.
Push-Location "$here/.."
try {
    foreach ($script in Get-ChildItem "$here/scripts/*.txt" | Sort-Object Name) {
        $env:SCRIPT = $script.FullName
        cargo test -q showcase::showcase -- --ignored
        if ($LASTEXITCODE) { throw "$($script.Name) did not work" }
        Move-Item -Force (Join-Path $env:OUT "$($script.BaseName).gif") $here
    }
} finally { Pop-Location }
