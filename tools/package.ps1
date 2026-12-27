# Builds the program that people download, in target/package:
#   stoep-writer-<version>-windows-x64.zip and its SHA-256 checksum.
# GitHub runs this same script for releases (.github/workflows/build.yml).
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$out = Join-Path $root 'target\package'
$build = Join-Path $root 'target\package-build'  # Nobody runs the program from here, so it is never in use.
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
cargo build --release --locked --package stoep-writer --target $triple --target-dir $build --manifest-path "$root\Cargo.toml"
if ($LASTEXITCODE) { throw 'The build failed.' }

$name = "stoep-writer-$version-windows-x64"
$files = "$root\LICENSE.md", "$root\THIRD_PARTY_LICENCES.txt", "$build\$triple\release\stoep-writer.exe"
$null = New-Item -ItemType Directory $out -Force
Remove-Item "$out\$name.zip*" -Force

# Files carry the time of the commit, so the zip is repeatable too.
Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$time = [DateTimeOffset]::Parse((git -C $root log -1 --format=%cI))
$zip = [IO.Compression.ZipFile]::Open("$out\$name.zip", 'Create')
foreach ($file in $files) {
    $entry = $zip.CreateEntry("$name/$(Split-Path $file -Leaf)")
    $entry.LastWriteTime = $time
    $to = $entry.Open()
    $from = [IO.File]::OpenRead($file)
    $from.CopyTo($to)
    $from.Dispose()
    $to.Dispose()
}
$zip.Dispose()
$hash = (Get-FileHash "$out\$name.zip").Hash.ToLower()
[IO.File]::WriteAllText("$out\$name.zip.sha256", "$hash  $name.zip`n")
"program  $((Get-FileHash $files[-1]).Hash.ToLower())"
"zip      $hash"

# The same files outside the zip, to try out here.
# A copy that is open cannot be replaced, so the new one goes beside it.
for ($n = 1; ; $n++) {
    $folder = Join-Path $out $(if ($n -eq 1) { $name } else { "$name ($n)" })
    $null = New-Item -ItemType Directory $folder -Force
    try { Copy-Item $files $folder -Force; break }
    catch [IO.IOException] { if ($n -ge 9) { throw } }
}
"to try   $folder\stoep-writer.exe"
