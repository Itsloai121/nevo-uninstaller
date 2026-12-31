# Builds the finished app into "NEVO Uninstaller\". Needs Rust, and Python with app\requirements.txt in .venv.
#   -Zip   makes the download instead: build\release\NEVO-Uninstaller-<version>-x64.zip and its checksum.
param([switch]$Zip)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$before = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location $root
try {
    # Rust writes the folder names of the PC it ran on into the program. This leaves the user's name out.
    $env:CARGO_ENCODED_RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=~"
    Push-Location engine
    cargo build --release --bins
    if ($LASTEXITCODE) { throw 'The engine did not build.' }
    Pop-Location

    & .venv\Scripts\python.exe -m PyInstaller app\main.py --name 'NEVO Uninstaller' --noconfirm --clean --log-level WARN `
        --windowed --onedir --distpath build\dist --workpath build\work --specpath build `
        --icon "$root\app\assets\nevo.ico" --version-file "$root\tools\version.txt" `
        --add-data "$root\app\ui;ui" --add-data "$root\app\assets\nevo.ico;." --add-binary "$root\engine\target\release\nevo-engine.exe;." `
        --exclude-module tkinter --exclude-module unittest --exclude-module pydoc --exclude-module sqlite3 --exclude-module setuptools --exclude-module websocket
    if ($LASTEXITCODE) { throw 'The window did not build.' }
    $new = "$root\build\dist\NEVO Uninstaller"
    Copy-Item tools\nevo.exe.config "$new\NEVO Uninstaller.exe.config"
    & .venv\Scripts\python.exe tools\licenses.py "$new\THIRD-PARTY-LICENSES.txt"
    if ($LASTEXITCODE) { throw 'The licenses could not be collected.' }

    if ($Zip) {
        if (Test-Path LICENSE) { Copy-Item LICENSE "$new\LICENSE.txt" }
        $version = (Select-String -Path app\nevo\app.py -Pattern '^VERSION = "(.+)"').Matches[0].Groups[1].Value
        $file = "$root\build\release\NEVO-Uninstaller-$version-x64.zip"
        [void](New-Item -ItemType Directory -Force (Split-Path $file))
        if (Test-Path $file) { Remove-Item $file }
        Compress-Archive -Path $new -DestinationPath $file
        $sum = (Get-FileHash $file -Algorithm SHA256).Hash
        'Ready: {0} ({1:N1} MB)' -f $file, ((Get-Item $file).Length / 1MB)
        "SHA-256: $sum"
        return
    }

    # The old version goes only when the new one is complete. It fails here, and stays as it was, while NEVO is open.
    $app = Join-Path $root 'NEVO Uninstaller'
    if (Test-Path $app) { Rename-Item $app 'NEVO Uninstaller.old' }
    Move-Item $new $app
    if (Test-Path "$app.old") { Remove-Item "$app.old" -Recurse -Force }
    $size = (Get-ChildItem $app -Recurse -File | Measure-Object Length -Sum).Sum / 1MB
    'Ready: {0}\NEVO Uninstaller.exe ({1:N0} MB)' -f $app, $size
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $before
    Set-Location $root
    Pop-Location
}
