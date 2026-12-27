# Builds the program that people download, in target/package:
#   stoep-writer-<version>-windows-x64.zip and its SHA-256 checksum.
# GitHub runs this same script for releases (.github/workflows/build.yml).
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$out = Join-Path $root 'target\package'
$triple = 'x86_64-pc-windows-msvc'
$version = [regex]::Match((Get-Content "$root\Cargo.toml" -Raw), '(?m)^version = "(.+?)"').Groups[1].Value
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$sysroot = rustc --print sysroot

# The same source and tools should always give the same program.
$env:CARGO_ENCODED_RUSTFLAGS = @(
    '-Ctarget-feature=+crt-static'          # Needs no Visual C++ runtime.
    '-Clink-arg=/Brepro'                    # No build time inside.
    "--remap-path-prefix=$cargoHome=cargo"  # No folder names from this computer.
    "--remap-path-prefix=$sysroot=rust"
    "--remap-path-prefix=$root=stoep-writer"
) -join [char]0x1f
$env:CARGO_INCREMENTAL = '0'
cargo build --release --locked --package stoep-writer --target $triple --target-dir "$out\build" --manifest-path "$root\Cargo.toml"
if ($LASTEXITCODE) { throw 'The build failed.' }

$name = "stoep-writer-$version-windows-x64"
$folder = Join-Path $out $name
Remove-Item $folder, "$out\$name.zip*" -Recurse -Force -ErrorAction SilentlyContinue
$null = New-Item -ItemType Directory $folder
Copy-Item "$out\build\$triple\release\stoep-writer.exe", "$root\LICENSE.md", "$root\THIRD_PARTY_LICENCES.txt" $folder
Compress-Archive $folder "$out\$name.zip"
$hash = (Get-FileHash "$out\$name.zip").Hash.ToLower()
"$hash  $name.zip" | Set-Content "$out\$name.zip.sha256" -Encoding ascii
"program  $((Get-FileHash "$folder\stoep-writer.exe").Hash.ToLower())"
"zip      $hash"
