#!/bin/sh
# Writes the winget manifests and the Homebrew cask of one published release from its SHA256SUMS.
# Nothing is submitted anywhere: the files are written for the owner to review (docs/RELEASING.md,
# "Stores").
# Usage: store-manifests.sh [--dry-run] [--sums <file>] [--out <dir>] <version>   (repository root)
#   version     X.Y.Z of a published stable release (the stores take no pre-releases)
#   --sums      a SHA256SUMS already on disk (default: downloaded from the release with curl)
#   --out       the folder that gets winget/ and homebrew/ (default: packaging)
#   --dry-run   prints where the sums come from and the files, downloads and writes nothing
set -eu
repo="https://github.com/atomikfactory/atomik-rack"
homepage="https://atomikcircus.com/atomik-rack/"
id="AtomikFactory.AtomikRack"
# Inno Setup names the uninstall key after the AppId of scripts/release/windows/atomik-rack.iss.
product_code="{4EA50DA5-13E0-4797-A4BE-41074BCB5BBE}_is1"
schema="1.28.0"

usage() {
  echo "usage: store-manifests.sh [--dry-run] [--sums <file>] [--out <dir>] <X.Y.Z>" >&2
  exit 1
}

dry=0
sums=""
out="packaging"
version=""
while [ $# -gt 0 ]; do
  case "$1" in
    --dry-run) dry=1 ;;
    --sums) [ $# -ge 2 ] || usage; sums="$2"; shift ;;
    --out) [ $# -ge 2 ] || usage; out="$2"; shift ;;
    -*) usage ;;
    *) [ -z "$version" ] || usage; version="$1" ;;
  esac
  shift
done
printf '%s\n' "$version" | grep -Eqx '[0-9]+\.[0-9]+\.[0-9]+' || {
  echo "error: '$version' is not a stable version (X.Y.Z, no v, no pre-release)" >&2
  exit 1
}

tag="v$version"
setup="atomik-rack-$tag-windows-x86_64-setup.exe"
dmg="atomik-rack-$tag-macos-universal.dmg"
winget="$out/winget"
cask="$out/homebrew/Casks/atomik-rack.rb"

if [ "$dry" = "1" ]; then
  echo "checksums: ${sums:-$repo/releases/download/$tag/SHA256SUMS}"
  echo "assets: $setup, $dmg"
  echo "writes: $winget/$id.yaml"
  echo "writes: $winget/$id.installer.yaml"
  echo "writes: $winget/$id.locale.en-US.yaml"
  echo "writes: $cask"
  exit 0
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
if [ -z "$sums" ]; then
  sums="$work/SHA256SUMS"
  curl -fsSL -o "$sums" "$repo/releases/download/$tag/SHA256SUMS"
fi

# The checksum of exactly one file of SHA256SUMS ("<hex>  <name>").
checksum_of() {
  sum="$(tr -d '\r' < "$sums" | awk -v name="$1" '$2 == name || $2 == "*" name { print $1 }')"
  printf '%s\n' "$sum" | grep -Eqx '[0-9a-f]{64}' || {
    echo "error: no single SHA-256 of $1 in the checksums" >&2
    return 1
  }
  printf '%s\n' "$sum"
}
setup_sum="$(checksum_of "$setup")"
setup_sum="$(printf '%s' "$setup_sum" | tr 'a-f' 'A-F')"
dmg_sum="$(checksum_of "$dmg")"

mkdir -p "$winget" "$(dirname "$cask")"

cat > "$winget/$id.yaml" <<END
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.version.$schema.schema.json
# Written by scripts/release/store-manifests.sh: do not edit by hand.
PackageIdentifier: $id
PackageVersion: $version
DefaultLocale: en-US
ManifestType: version
ManifestVersion: $schema
END

# The programs of 0.5 load VCRUNTIME140.dll, which their installer does not carry. Since 0.6.0 the
# runtime is linked in (smoke.sh checks it), so there is nothing to depend on.
case "$version" in
  0.5.*) dependencies="Dependencies:
  PackageDependencies:
  - PackageIdentifier: Microsoft.VCRedist.2015+.x64
" ;;
  *) dependencies="" ;;
esac
cat > "$winget/$id.installer.yaml" <<END
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.installer.$schema.schema.json
# Written by scripts/release/store-manifests.sh: do not edit by hand.
PackageIdentifier: $id
PackageVersion: $version
Platform:
- Windows.Desktop
MinimumOSVersion: 10.0.0.0
InstallerType: inno
UpgradeBehavior: install
ProductCode: '$product_code'
FileExtensions:
- atomik
${dependencies}Installers:
- Architecture: x64
  Scope: user
  InstallerUrl: $repo/releases/download/$tag/$setup
  InstallerSha256: $setup_sum
  InstallerSwitches:
    Custom: /CURRENTUSER
- Architecture: x64
  Scope: machine
  InstallerUrl: $repo/releases/download/$tag/$setup
  InstallerSha256: $setup_sum
  InstallerSwitches:
    Custom: /ALLUSERS
  ElevationRequirement: elevationRequired
ManifestType: installer
ManifestVersion: $schema
END

cat > "$winget/$id.locale.en-US.yaml" <<END
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.defaultLocale.$schema.schema.json
# Written by scripts/release/store-manifests.sh: do not edit by hand.
PackageIdentifier: $id
PackageVersion: $version
PackageLocale: en-US
Publisher: Atomik Factory
PublisherUrl: https://atomikcircus.com/
PublisherSupportUrl: $repo/issues
PrivacyUrl: $repo#privacy
PackageName: Atomik Rack
PackageUrl: $homepage
License: GPL-3.0-or-later
LicenseUrl: $repo/blob/$tag/LICENSE
ShortDescription: A modular digital audio workstation with a rack of devices you patch and play.
Description: >-
  Instruments and effects sit in a rack that you patch with cables, and a sequencer, a mixer and an
  arrangement turn the rack into songs. It hosts CLAP and VST3 plugins, records audio and MIDI and
  bounces a song to a file.
Moniker: atomik-rack
Tags:
- audio
- daw
- midi
- music
- sequencer
- synthesizer
ReleaseNotesUrl: $repo/releases/tag/$tag
ManifestType: defaultLocale
ManifestVersion: $schema
END

cat > "$cask" <<END
# Written by scripts/release/store-manifests.sh: do not edit by hand.
cask "atomik-rack" do
  version "$version"
  sha256 "$dmg_sum"

  url "$repo/releases/download/v#{version}/atomik-rack-v#{version}-macos-universal.dmg"
  name "Atomik Rack"
  desc "Modular digital audio workstation"
  homepage "$homepage"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on :macos

  app "Atomik Rack.app"

  zap trash: [
    "~/Library/Application Support/Atomik Rack",
    "~/Library/Caches/Atomik Rack",
    "~/Library/Saved Application State/com.atomikfactory.atomik-rack.savedState",
  ]

  caveats <<~EOS
    Atomik Rack is not signed with an Apple Developer ID and is not notarized: Apple has not
    checked it. macOS blocks it the first time you open it. To open it anyway, if you trust this
    project: try to open it, then choose System Settings > Privacy & Security > Open Anyway.
  EOS
end
END

echo "wrote $winget/ and $cask ($version)"
