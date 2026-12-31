#!/bin/sh
# Checks store-manifests.sh without the network: the dry run, the refusals, the files written from
# a made-up SHA256SUMS, and that the committed files are what the script writes (not edited by hand).
# Usage: sh scripts/release/store-manifests-test.sh   (repository root)
set -eu
fail() { echo "error: $1" >&2; exit 1; }
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
script=scripts/release/store-manifests.sh
id=AtomikFactory.AtomikRack
a="$(printf 'a%.0s' $(seq 64))"
b="$(printf 'b%.0s' $(seq 64))"
printf '%s  %s\n%s  %s\n' \
  "$a" atomik-rack-v1.2.3-windows-x86_64-setup.exe \
  "$b" atomik-rack-v1.2.3-macos-universal.dmg > "$work/sums"

out="$(sh "$script" --dry-run --out "$work/dry" 1.2.3)"
printf '%s\n' "$out" | grep -qF "releases/download/v1.2.3/SHA256SUMS" || fail "the dry run lacks the checksum URL"
[ ! -e "$work/dry" ] || fail "the dry run wrote files"

for bad in v1.2.3 1.2.3-rc.1 1.2 ""; do
  if sh "$script" --dry-run "$bad" > /dev/null 2>&1; then fail "version '$bad' was accepted"; fi
done

sh "$script" --sums "$work/sums" --out "$work/out" 1.2.3 > /dev/null
installer="$work/out/winget/$id.installer.yaml"
cask="$work/out/homebrew/Casks/atomik-rack.rb"
[ "$(grep -cF "InstallerSha256: $(printf '%s' "$a" | tr a A)" "$installer")" = 2 ] || fail "wrong installer checksum"
grep -qF "releases/download/v1.2.3/atomik-rack-v1.2.3-windows-x86_64-setup.exe" "$installer" || fail "wrong installer URL"
grep -qF "sha256 \"$b\"" "$cask" || fail "wrong cask checksum"
grep -qF 'version "1.2.3"' "$cask" || fail "wrong cask version"
grep -qF 'atomik-rack-v#{version}-macos-universal.dmg' "$cask" || fail "wrong cask URL"
# A cask of ours never removes the quarantine mark: the user sees what macOS says.
if grep -Eq 'quarantine|xattr|spctl' "$cask"; then fail "the cask touches Gatekeeper"; fi
appid="$(sed -n 's/^AppId={{\(.*\)}$/\1/p' scripts/release/windows/atomik-rack.iss)"
grep -qF "ProductCode: '{$appid}_is1'" "$installer" || fail "the ProductCode is not the AppId of the installer"

# Only 0.5 needs the Visual C++ runtime of the system.
if grep -q VCRedist "$installer"; then fail "a version with the runtime linked in depends on it"; fi
sed 's/v1\.2\.3/v0.5.9/' "$work/sums" > "$work/sums05"
sh "$script" --sums "$work/sums05" --out "$work/out05" 0.5.9 > /dev/null
grep -q VCRedist "$work/out05/winget/$id.installer.yaml" || fail "0.5 does not depend on the Visual C++ runtime"

# A missing asset stops the script before it writes anything.
head -n 1 "$work/sums" > "$work/short"
if sh "$script" --sums "$work/short" --out "$work/no" 1.2.3 > /dev/null 2>&1; then
  fail "a missing checksum was accepted"
fi
[ ! -e "$work/no" ] || fail "files were written without every checksum"

# The committed files, written again from the version and the checksums they hold.
version="$(sed -n 's/^PackageVersion: //p' "packaging/winget/$id.yaml")"
win="$(sed -n 's/^ *InstallerSha256: //p' "packaging/winget/$id.installer.yaml" | head -n 1 | tr A-F a-f)"
mac="$(sed -n 's/^ *sha256 "\(.*\)"$/\1/p' packaging/homebrew/Casks/atomik-rack.rb)"
printf '%s  %s\n%s  %s\n' \
  "$win" "atomik-rack-v$version-windows-x86_64-setup.exe" \
  "$mac" "atomik-rack-v$version-macos-universal.dmg" > "$work/committed"
sh "$script" --sums "$work/committed" --out "$work/again" "$version" > /dev/null
for file in "winget/$id.yaml" "winget/$id.installer.yaml" "winget/$id.locale.en-US.yaml" homebrew/Casks/atomik-rack.rb; do
  cmp -s "packaging/$file" "$work/again/$file" || fail "packaging/$file is not what store-manifests.sh writes"
done
echo "store-manifests: ok"
