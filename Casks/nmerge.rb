cask "nmerge" do
  version "0.15"
  sha256 "d6f6f11195a6bad4143f1468e9e6588969739ee1ba32f4ad0b658dd13a0f0c61"

  url "https://github.com/gokouten/nmerge/releases/download/v#{version}/nmerge-#{version}-macOS.zip"
  name "nmerge"
  desc "File and folder comparison and merging tool"
  homepage "https://github.com/gokouten/nmerge"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on :macos

  app "nmerge.app"
  binary "#{appdir}/nmerge.app/Contents/MacOS/nmerge"

  zap trash: "~/Library/Application Support/nmerge"

  caveats <<~EOS
    nmerge is not signed with an Apple developer certificate, so macOS blocks
    the first launch. Open it once, then go to
      System Settings > Privacy & Security
    and click "Open Anyway".
  EOS
end
