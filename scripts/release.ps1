# Builds the Windows installer and publishes it as a GitHub release.
# Installed copies of AionBooks pick the new version up automatically.
#
# Before running: bump the version (`npm version 1.3.0 --no-git-tag-version`,
# which also updates the website), write what's new in release-notes/<version>.md,
# commit and push, and make sure you're signed in with `gh auth login`.

$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
$repo = 'TheGreatAion/aion-books'

$gh = Get-Command gh -ErrorAction SilentlyContinue
$ghPath = if ($gh) { $gh.Source } else { 'C:\Program Files\GitHub CLI\gh.exe' }
if (-not (Test-Path $ghPath)) { throw 'GitHub CLI (gh) not found. Install it with: winget install GitHub.cli' }

$token = & $ghPath auth token
if (-not $token) { throw 'Not signed in to GitHub. Run: gh auth login' }

$version = (Get-Content package.json -Raw | ConvertFrom-Json).version
$tag = "v$version"

# A release goes out with its notes or not at all: they're what people read
# before they update.
$notes = "release-notes/$version.md"
if (-not (Test-Path $notes) -or -not (Get-Content $notes -Raw).Trim()) {
  throw "No release notes - write what's new in $notes first"
}
if ((Get-Content $notes -Raw -Encoding UTF8).Contains([char]0x2014)) { throw "$notes has an em dash - use a comma, colon or parentheses" }

# A release that's out stays as it is: installed copies compare version numbers,
# so new files under the same number would never reach them. (gh reports "release
# not found" on stderr, which Windows PowerShell would otherwise treat as fatal
# under 'Stop'.)
$ErrorActionPreference = 'Continue'
& $ghPath release view $tag --repo $repo *> $null
$exists = $LASTEXITCODE -eq 0
$ErrorActionPreference = 'Stop'
if ($exists) { throw "$tag is already on GitHub - bump the version first" }

# Never publish a build that fails its tests: installed copies update themselves.
Write-Host "Running tests before releasing $tag ..."
npm test
if ($LASTEXITCODE -ne 0) { throw "Tests failed - not releasing $tag" }

Write-Host "Building AionBooks $tag ..."
npm run dist:tauri
if ($LASTEXITCODE -ne 0) { throw "Build failed - not releasing $tag" }
$out = 'src-tauri/target/release/bundle/nsis'
$files = "$out/AionBooks-Setup-$version.exe", "$out/latest.yml"

# The release is made from its tag, so tag the current commit and push the tag
# first (skipped if it's already there).
$git = Get-Command git -ErrorAction SilentlyContinue
$gitPath = if ($git) { $git.Source } else { 'C:\Program Files\Git\cmd\git.exe' }
& $gitPath fetch --tags --quiet origin
if (-not (& $gitPath tag --list $tag)) {
  & $gitPath tag $tag
  & $gitPath push origin $tag
  if ($LASTEXITCODE -ne 0) { throw "Couldn't push tag $tag" }
}

# gh keeps the release a draft until both files are up, so installed copies never
# find a release they can't update from.
Write-Host "Publishing AionBooks $tag ..."
& $ghPath release create $tag $files --repo $repo --verify-tag --title "AionBooks $version" --notes-file $notes
if ($LASTEXITCODE -ne 0) { throw "Couldn't publish $tag" }
Write-Host "Done: AionBooks $tag is out: https://github.com/$repo/releases/tag/$tag" -ForegroundColor Green
