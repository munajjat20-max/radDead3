# Builds the RadDead test APK on this computer, the same steps as .github/workflows/android.yml.
# Installs what is missing (Java 17, Android SDK and NDK, cargo-ndk, Gradle) the first time.
# Run from the repo folder:   powershell -ExecutionPolicy Bypass -File tools\build_apk.ps1
# With a phone plugged in (USB debugging on) it also installs the APK.

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
Set-Location $repo

$ndkVersion = '27.2.12479018'
$gradleVersion = '8.10.2'
$sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { Join-Path $env:LOCALAPPDATA 'Android\Sdk' }

function Step($text) { Write-Host "`n== $text" -ForegroundColor Cyan }

# --- Java 17 ---
Step 'Java 17'
$javaOk = $false
try { $javaOk = ((& java -version 2>&1) -join ' ') -match 'version "17' } catch {}
if (-not $javaOk) {
    winget install -e --id EclipseAdoptium.Temurin.17.JDK --accept-package-agreements --accept-source-agreements
    $jdk = Get-ChildItem 'C:\Program Files\Eclipse Adoptium' -Directory | Where-Object Name -like 'jdk-17*' | Select-Object -First 1
    if (-not $jdk) { throw 'Java 17 did not install. Install Temurin 17 by hand and run this again.' }
    $env:JAVA_HOME = $jdk.FullName
    $env:PATH = "$($jdk.FullName)\bin;$env:PATH"
}

# --- Android SDK command line tools, platform, build tools, NDK ---
Step 'Android SDK and NDK'
$sdkmanager = Join-Path $sdk 'cmdline-tools\latest\bin\sdkmanager.bat'
if (-not (Test-Path $sdkmanager)) {
    New-Item -ItemType Directory -Force $sdk | Out-Null
    $zip = Join-Path $env:TEMP 'cmdline-tools.zip'
    Invoke-WebRequest 'https://dl.google.com/android/repository/commandlinetools-win-11076708_latest.zip' -OutFile $zip
    $tmp = Join-Path $env:TEMP 'cmdline-tools-unzipped'
    if (Test-Path $tmp) { Remove-Item -Recurse -Force $tmp }
    Expand-Archive $zip $tmp
    New-Item -ItemType Directory -Force (Join-Path $sdk 'cmdline-tools') | Out-Null
    Move-Item (Join-Path $tmp 'cmdline-tools') (Join-Path $sdk 'cmdline-tools\latest')
}
$env:ANDROID_HOME = $sdk
$env:ANDROID_SDK_ROOT = $sdk
(1..60 | ForEach-Object { 'y' }) | & $sdkmanager --licenses | Out-Null
& $sdkmanager 'platform-tools' 'platforms;android-34' 'build-tools;34.0.0' "ndk;$ndkVersion"
$ndk = Join-Path $sdk "ndk\$ndkVersion"
$env:ANDROID_NDK_HOME = $ndk

# --- Rust side ---
Step 'Rust target and cargo-ndk'
rustup target add aarch64-linux-android
if (-not (Get-Command cargo-ndk -ErrorAction SilentlyContinue)) { cargo install cargo-ndk --locked }

Step 'Building the game library (first time takes a while)'
$env:CARGO_PROFILE_RELEASE_STRIP = 'symbols'
$libs = Join-Path $repo 'android\app\src\main\jniLibs'
cargo ndk -t arm64-v8a -o $libs build --release -p zs_game --lib
# Bevy links the shared C++ runtime, so it travels with the library.
Copy-Item (Join-Path $ndk 'toolchains\llvm\prebuilt\windows-x86_64\sysroot\usr\lib\aarch64-linux-android\libc++_shared.so') (Join-Path $libs 'arm64-v8a')

# --- Gradle ---
Step 'Packaging the APK'
$gradleHome = Join-Path $env:LOCALAPPDATA "gradle-$gradleVersion"
if (-not (Test-Path $gradleHome)) {
    $zip = Join-Path $env:TEMP "gradle-$gradleVersion.zip"
    Invoke-WebRequest "https://services.gradle.org/distributions/gradle-$gradleVersion-bin.zip" -OutFile $zip
    Expand-Archive $zip $env:LOCALAPPDATA
}
Set-Location (Join-Path $repo 'android')
& (Join-Path $gradleHome 'bin\gradle.bat') assembleDebug --no-daemon

$apk = Join-Path $repo 'android\app\build\outputs\apk\debug\app-debug.apk'
# Copy it to a folder that is easy to find, outside the repo.
$out = 'C:\Github\Raddead\Apk build radDead'
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item $apk (Join-Path $out 'RadDead.apk') -Force
Write-Host "Copy: $out\RadDead.apk" -ForegroundColor Green
Write-Host "`nAPK: $apk" -ForegroundColor Green
$adb = Join-Path $sdk 'platform-tools\adb.exe'
if ((Test-Path $adb) -and ((& $adb devices) -match "`tdevice")) {
    & $adb install -r $apk
} else {
    Write-Host 'No phone found over USB: copy the APK to the phone and open it.'
}
