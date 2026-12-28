# Builds what a release consists of, with the version in crates/windows/Cargo.toml:
#   target/dist/<version>/GoRush-<version>-win-x64.zip    to attach to the GitHub release v<version>
#   target/dist/<version>/winget                          to submit to microsoft/winget-pkgs
# The app looks for files named *-win-x64.zip in the releases, with GoRush.exe at the top (src/update).
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)

$version = [regex]::Match((Get-Content -Raw crates/windows/Cargo.toml), '(?m)^version = "(.+)"').Groups[1].Value
if (-not (Get-Content -Raw crates/windows/res/gorush.rc).Contains("`"ProductVersion`", `"$version`"")) {
    throw "crates/windows/res/gorush.rc has another version than $version"
}
cargo run --quiet -p gorush-app --example third_party -- --check
if ($LASTEXITCODE) { throw 'THIRD-PARTY.txt has to be up to date' }
# Panic messages name source files: without the folders of whoever builds. Cargo adds these flags to
# those in .cargo/config.toml, which RUSTFLAGS would replace.
$folders = [ordered]@{ $HOME = '~'; "$PWD" = '.' }
$flags = $folders.Keys | ForEach-Object { "'--remap-path-prefix=$_=$($folders[$_])'" }
New-Item -ItemType Directory -Force target | Out-Null
$config = "[target.'cfg(all(windows, target_env = `"msvc`"))']`nrustflags = [$($flags -join ', ')]`n"
[IO.File]::WriteAllText("$PWD/target/package.toml", $config)
cargo build --release -p gorush-windows --config target/package.toml
if ($LASTEXITCODE) { throw 'Build failed' }
$exe = [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes("$PWD/target/release/GoRush.exe")).Replace("`0", '')
foreach ($folder in $folders.Keys) {
    foreach ($written in $folder, $folder.Replace('\', '/')) {
        if ($exe.Contains($written, 'OrdinalIgnoreCase')) { throw "GoRush.exe names $written" }
    }
}

$name = "GoRush-$version-win-x64"
$dist = "target/dist/$version"
# Not in $dist, where somebody may be trying the last build
$files = 'target/package'
Remove-Item $files, "$dist/$name.zip", "$dist/winget" -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $files, "$dist/winget" | Out-Null
Copy-Item target/release/GoRush.exe $files
$license = (Get-Content -Raw LICENSE).Trim() + "`n`n`n" + (Get-Content -Raw THIRD-PARTY.txt).Trim()
$readme = (Get-Content -Raw scripts/README.txt).Replace('{version}', $version).Trim() + "`n`n$license`n"
# With a byte order mark and Windows line ends, for any Notepad
$readme = $readme.Replace("`r`n", "`n").Replace("`n", "`r`n")
[IO.File]::WriteAllText("$PWD/$files/README.txt", $readme, [Text.UTF8Encoding]::new($true))
Compress-Archive "$files/*" "$dist/$name.zip"
$hash = (Get-FileHash "$dist/$name.zip").Hash

# Test versions have an identifier of their own in WinGet, the one src/update/mod.rs tells about
$id = if ($version.Contains('-')) { 'vinhhd227.GoRush.Beta' } else { 'vinhhd227.GoRush' }
$repo = 'https://github.com/vinhhd227/go-rush'
$schema = '1.10.0'
$manifests = @{
    "$id.yaml"              = @"
PackageIdentifier: $id
PackageVersion: $version
DefaultLocale: vi-VN
ManifestType: version
ManifestVersion: $schema
"@
    "$id.installer.yaml"    = @"
PackageIdentifier: $id
PackageVersion: $version
Platform:
- Windows.Desktop
MinimumOSVersion: 10.0.17134.0
InstallerType: zip
NestedInstallerType: portable
NestedInstallerFiles:
- RelativeFilePath: GoRush.exe
  PortableCommandAlias: gorush
Installers:
- Architecture: x64
  InstallerUrl: $repo/releases/download/v$version/$name.zip
  InstallerSha256: $hash
ManifestType: installer
ManifestVersion: $schema
"@
    "$id.locale.vi-VN.yaml" = @"
PackageIdentifier: $id
PackageVersion: $version
PackageLocale: vi-VN
Publisher: vinhhd227
PublisherUrl: https://github.com/vinhhd227
PublisherSupportUrl: $repo/issues
PackageName: Gõ Rush$(if ($version.Contains('-')) { ' (Beta)' })
PackageUrl: $repo
License: MIT
LicenseUrl: $repo/blob/main/LICENSE
ShortDescription: Bộ gõ tiếng Việt Telex và VNI, nhẹ, viết bằng Rust
Description: Gõ Rush gõ tiếng Việt bằng Telex hoặc VNI trong mọi ứng dụng, tự trả lại từ tiếng Anh, có gõ tắt và nhớ chế độ Việt/Anh của từng ứng dụng. Sau khi cài, chạy lệnh gorush để mở.
Tags:
- go-tieng-viet
- ime
- input-method
- telex
- vietnamese
- vni
ReleaseNotesUrl: $repo/releases/tag/v$version
ManifestType: defaultLocale
ManifestVersion: $schema
"@
    "$id.locale.en-US.yaml" = @"
PackageIdentifier: $id
PackageVersion: $version
PackageLocale: en-US
ShortDescription: Lightweight Vietnamese input method (Telex, VNI) written in Rust
Description: Types Vietnamese with Telex or VNI in any app, gives back English words typed by mistake, expands shortcuts and remembers the language of each app. After installing, run gorush to start it.
ManifestType: locale
ManifestVersion: $schema
"@
}
foreach ($file in $manifests.Keys) {
    $type = [regex]::Match($manifests[$file], 'ManifestType: (\w+)').Groups[1].Value
    $header = "# yaml-language-server: `$schema=https://aka.ms/winget-manifest.$type.$schema.schema.json"
    Set-Content -Encoding utf8NoBOM "$dist/winget/$file" "$header`n`n$($manifests[$file])"
}
if (Get-Command winget -ErrorAction SilentlyContinue) {
    winget validate --manifest "$dist/winget" --disable-interactivity
    if ($LASTEXITCODE) { throw 'WinGet does not accept the manifest' }
}
"$dist/$name.zip"
"SHA-256 $hash"
