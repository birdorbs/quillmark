# Installs qmdocx from a quillmark-docx GitHub Release, on Windows:
#
#   powershell -ExecutionPolicy ByPass -c "irm https://raw.githubusercontent.com/birdorbs/quillmark/main/crates/quillmark-docx-cli/install.ps1 | iex"
#
# QMDOCX_VERSION names a release, as 1.0.0 (default: the newest).
# QMDOCX_INSTALL_DIR is where qmdocx.exe goes (default:
# %LOCALAPPDATA%\Programs\qmdocx), and is added to the user's PATH.

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

$repo = 'birdorbs/quillmark'
$target = 'x86_64-pc-windows-msvc'

$version = $env:QMDOCX_VERSION
if (-not $version) {
    $releases = Invoke-RestMethod -UseBasicParsing "https://api.github.com/repos/$repo/releases?per_page=100"
    $tag = $releases |
        Where-Object { $_.tag_name -match '^quillmark-docx-v\d+\.\d+\.\d+$' } |
        Select-Object -First 1 -ExpandProperty tag_name
    if (-not $tag) { throw 'qmdocx install: found no quillmark-docx release' }
    $version = $tag -replace '^quillmark-docx-v', ''
}

$dir = $env:QMDOCX_INSTALL_DIR
if (-not $dir) { $dir = Join-Path $env:LOCALAPPDATA 'Programs\qmdocx' }
$name = "quillmark-docx-cli-$target-v$version"
$url = "https://github.com/$repo/releases/download/quillmark-docx-v$version/$name.zip"

$tmp = Join-Path ([IO.Path]::GetTempPath()) ([Guid]::NewGuid())
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
    Write-Host "Downloading qmdocx $version for $target"
    $zip = Join-Path $tmp "$name.zip"
    $sum = "$zip.sha256"
    Invoke-WebRequest -UseBasicParsing $url -OutFile $zip
    Invoke-WebRequest -UseBasicParsing "$url.sha256" -OutFile $sum
    $expected = ((Get-Content -Raw $sum).Trim() -split '\s+')[0]
    $actual = (Get-FileHash -Algorithm SHA256 $zip).Hash
    if ($actual -ne $expected) { throw "qmdocx install: $name.zip does not match its checksum" }

    Expand-Archive -Path $zip -DestinationPath $tmp
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    Copy-Item -Force (Join-Path $tmp "$name\qmdocx.exe") (Join-Path $dir 'qmdocx.exe')
}
finally {
    Remove-Item -Recurse -Force $tmp
}

$path = [Environment]::GetEnvironmentVariable('Path', 'User')
if (($path -split ';') -notcontains $dir) {
    [Environment]::SetEnvironmentVariable('Path', (@($path, $dir) | Where-Object { $_ }) -join ';', 'User')
    $env:Path = "$env:Path;$dir"
    Write-Host "Added $dir to your PATH; open a new terminal to run qmdocx there."
}
Write-Host "Installed $(& (Join-Path $dir 'qmdocx.exe') --version) to $dir\qmdocx.exe"
