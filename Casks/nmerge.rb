cask "nmerge" do
  os macos: "macOS.zip", linux: "Linux.tar.gz"

  version "0.15"
  sha256 arm:          "d6f6f11195a6bad4143f1468e9e6588969739ee1ba32f4ad0b658dd13a0f0c61",
         intel:        "d6f6f11195a6bad4143f1468e9e6588969739ee1ba32f4ad0b658dd13a0f0c61",
         x86_64_linux: "d31051c9cc4704eb9ce98f3fb71b3e466189a73fc205c588791207ef6cae49dd"

  on_macos do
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
  on_linux do
    depends_on arch: :x86_64

    binary "nmerge-#{version}/nmerge"

    zap trash: "~/.config/nmerge"

    caveats <<~EOS
      nmerge uses the GTK 4 of your Linux distribution, not the one from
      Homebrew. If it does not start, install GTK 4 with the system's package
      manager. It needs glibc 2.39 or newer.
    EOS
  end

  url "https://github.com/gokouten/nmerge/releases/download/v#{version}/nmerge-#{version}-#{os}"
  name "nmerge"
  desc "File and folder comparison and merging tool"
  homepage "https://github.com/gokouten/nmerge"

  livecheck do
    url :url
    strategy :github_latest
  end
end
