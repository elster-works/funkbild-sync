#Requires -Version 7.3
param(
    [switch]$TestOnly,
    [ValidateRange('Positive')][int]$Jobs = 1
)

$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location "$PSScriptRoot/../.."

$metadata = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
$version = $metadata.packages[0].version
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw "Expected a numeric Cargo version, got $version" }
$target = 'x86_64-pc-windows-msvc'
if ((rustc -vV) -notcontains "host: $target") { throw 'Use x64 MSVC Rust' }
$env:CARGO_TARGET_DIR = "$PWD\target"
$stage = New-Item -ItemType Directory -Force target/windows

# Match Funkbild Desktop's verified FFmpeg essentials build.
$ffmpeg = '8.1.2'
$build = "ffmpeg-$ffmpeg-essentials_build"
$archive = "$build.zip"
$zip = "$stage/$archive"
$sha = 'db580001caa24ac104c8cb856cd113a87b0a443f7bdf47d8c12b1d740584a2ec'
if (!(Test-Path $zip) -or (Get-FileHash $zip).Hash -ne $sha) {
    Invoke-WebRequest "https://github.com/GyanD/codexffmpeg/releases/download/$ffmpeg/$archive" -OutFile $zip
}
if ((Get-FileHash $zip).Hash -ne $sha) { throw 'Unexpected FFmpeg archive digest' }
$files = @{ 'bin/ffmpeg.exe' = 'ffmpeg.exe' }
if (!$TestOnly) {
    $files['LICENSE'] = 'ffmpeg-license.txt'
    $files['README.txt'] = 'ffmpeg-readme.txt'
}
$bundle = [IO.Compression.ZipFile]::OpenRead($zip)
try {
    foreach ($file in $files.Keys) {
        [IO.Compression.ZipFileExtensions]::ExtractToFile(
            $bundle.GetEntry("$build/$file"), "$stage/$($files[$file])", $true)
    }
} finally {
    $bundle.Dispose()
}
$env:PATH = "$stage;$env:PATH"
ffmpeg.exe -version
# Link the MSVC runtime into the app. An explicit target keeps these flags off host build tools.
$env:RUSTFLAGS = "$env:RUSTFLAGS -C target-feature=+crt-static"
if ($TestOnly) {
    # Debug assertions enable the headless UI tests.
    cargo test --target $target --locked -j $Jobs
    return
}
cargo test --target $target --release --locked -j $Jobs

# Pass the compiled resources only to the final executable.
$sdk = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots').KitsRoot10
$rc = Get-ChildItem "$sdk\bin\*\x64\rc.exe" | Sort-Object FullName -Descending | Select-Object -First 1
if (!$rc) { throw 'Install the Windows SDK resource compiler' }
(Get-Content -Raw "$PSScriptRoot\app.rc").Replace('APP_VERSION_NUM', ($version.Replace('.', ',') + ',0')).Replace('APP_VERSION', "`"$version`"") |
    Set-Content "$stage\app.rc" -Encoding ascii
& $rc.FullName /nologo /fo "$stage\app.res" "$stage\app.rc"
cargo rustc --target $target --release --locked -j $Jobs --bin funkbild-sync -- -C "link-arg=$stage\app.res"
$exe = Get-Item "target/$target/release/funkbild-sync.exe"
if ($exe.VersionInfo.ProductVersion -ne $version) { throw 'Missing app version resource' }

Copy-Item $exe.FullName $stage -Force
$nsis = "${env:ProgramFiles(x86)}\NSIS\makensis.exe"
& $nsis /WX "/DVERSION=$version" "$PSScriptRoot\installer.nsi"
Get-FileHash "target/Funkbild-Sync-$version-x64-setup.exe"
