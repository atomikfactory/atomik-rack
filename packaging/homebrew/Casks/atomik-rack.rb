# Written by scripts/release/store-manifests.sh: do not edit by hand.
cask "atomik-rack" do
  version "0.5.0"
  sha256 "a27d2d98275fb81ccf5c35ee127f02c223ca9b70cc9194a865e23f82d366e15c"

  url "https://github.com/atomikfactory/atomik-rack/releases/download/v#{version}/atomik-rack-v#{version}-macos-universal.dmg"
  name "Atomik Rack"
  desc "Modular digital audio workstation"
  homepage "https://atomikcircus.com/atomik-rack/"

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
