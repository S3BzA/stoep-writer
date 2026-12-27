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
$env:CONST_RANDOM_SEED = 'stoep-writer'  # Else a library picks new numbers in every build.
cargo build --release --locked --package stoep-writer --target $triple --target-dir "$out\build" --manifest-path "$root\Cargo.toml"
if ($LASTEXITCODE) { throw 'The build failed.' }

$name = "stoep-writer-$version-windows-x64"
$folder = Join-Path $out $name
Remove-Item $folder, "$out\$name.zip*" -Recurse -Force -ErrorAction SilentlyContinue
$null = New-Item -ItemType Directory $folder
Copy-Item "$out\build\$triple\release\stoep-writer.exe", "$root\LICENSE.md", "$root\THIRD_PARTY_LICENCES.txt" $folder

# Files carry the time of the commit, so the zip is repeatable too.
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$time = [DateTimeOffset]::Parse((git -C $root log -1 --format=%cI))
$zip = [IO.Compression.ZipFile]::Open("$out\$name.zip", 'Create')
foreach ($file in 'LICENSE.md', 'THIRD_PARTY_LICENCES.txt', 'stoep-writer.exe') {
    $entry = $zip.CreateEntry("$name/$file")
    $entry.LastWriteTime = $time
    $to = $entry.Open()
    $from = [IO.File]::OpenRead("$folder\$file")
    $from.CopyTo($to)
    $from.Dispose()
    $to.Dispose()
}
$zip.Dispose()
$hash = (Get-FileHash "$out\$name.zip").Hash.ToLower()
[IO.File]::WriteAllText("$out\$name.zip.sha256", "$hash  $name.zip`n")
"program  $((Get-FileHash "$folder\stoep-writer.exe").Hash.ToLower())"
"zip      $hash"
