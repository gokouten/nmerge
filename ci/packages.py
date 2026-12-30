#!/usr/bin/env python3
"""Write the Homebrew cask, the Chocolatey package and its feed for one version.

    python3 ci/packages.py 0.15 folder-with-the-release-zips

The zips must be the exact files attached to the GitHub release v<version>.
"""
import argparse
import hashlib
import json
import shutil
import zipfile
from pathlib import Path

REPO = "gokouten/nmerge"
RAW = f"https://raw.githubusercontent.com/{REPO}/main"
ROOT = Path(__file__).resolve().parent.parent
ABOUT = "WinMerge-style file and folder comparison and merging"

CASK = '''cask "nmerge" do
  os macos: "macOS.zip", linux: "Linux.tar.gz"

  version "{version}"
  sha256 arm:          "{mac}",
         intel:        "{mac}",
         x86_64_linux: "{linux}"

  on_macos do
    app "nmerge.app"
    binary "#{{appdir}}/nmerge.app/Contents/MacOS/nmerge"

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

    binary "nmerge-#{{version}}/nmerge"

    zap trash: "~/.config/nmerge"

    caveats <<~EOS
      nmerge uses the GTK 4 of your Linux distribution, not the one from
      Homebrew. If it does not start, install GTK 4 with the system's package
      manager. It needs glibc 2.39 or newer.
    EOS
  end

  url "{download}/v#{{version}}/nmerge-#{{version}}-#{{os}}"
  name "nmerge"
  desc "File and folder comparison and merging tool"
  homepage "https://github.com/{repo}"

  livecheck do
    url :url
    strategy :github_latest
  end
end
'''

NUSPEC = '''<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://schemas.microsoft.com/packaging/2015/06/nuspec.xsd">
  <metadata>
    <id>nmerge</id>
    <version>{full}</version>
    <title>nmerge</title>
    <authors>gokouten</authors>
    <owners>gokouten</owners>
    <projectUrl>https://github.com/{repo}</projectUrl>
    <packageSourceUrl>https://github.com/{repo}/tree/main/choco</packageSourceUrl>
    <projectSourceUrl>https://github.com/{repo}</projectSourceUrl>
    <docsUrl>https://github.com/{repo}#readme</docsUrl>
    <bugTrackerUrl>https://github.com/{repo}/issues</bugTrackerUrl>
    <iconUrl>{raw}/assets/icon.png</iconUrl>
    <releaseNotes>https://github.com/{repo}/releases/tag/v{version}</releaseNotes>
    <requireLicenseAcceptance>false</requireLicenseAcceptance>
    <tags>nmerge diff merge compare folder-compare winmerge</tags>
    <summary>{about}</summary>
    <description>nmerge compares and merges two or three files or folders side by side: text, tables, images, binary files and web pages. Its command line follows WinMerge.

Run `nmerge left right` in a terminal, or start nmerge from the Start menu. 64-bit Windows only.</description>
  </metadata>
  <files>
    <file src="tools\\**" target="tools" />
  </files>
</package>
'''

INSTALL = '''$ErrorActionPreference = 'Stop'

$tools = Split-Path -Parent $MyInvocation.MyCommand.Definition

# A folder left by an earlier version would get its own command.
Get-ChildItem $tools -Directory -Filter 'nmerge-*' | Remove-Item -Recurse -Force

Install-ChocolateyZipPackage `
    -PackageName $env:ChocolateyPackageName `
    -UnzipLocation $tools `
    -Url64bit '{download}/v{version}/nmerge-{version}-Windows.zip' `
    -Checksum64 '{win}' `
    -ChecksumType64 'sha256'

$exe = Join-Path $tools 'nmerge-{version}\\nmerge.exe'
# A window program: the command returns at once instead of waiting for it to close.
New-Item "$exe.gui" -ItemType File -Force | Out-Null

$menu = Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'nmerge.lnk'
Install-ChocolateyShortcut -ShortcutFilePath $menu -TargetPath $exe
'''

UNINSTALL = '''$ErrorActionPreference = 'Stop'

$menu = Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'nmerge.lnk'
if (Test-Path $menu) { Remove-Item $menu -Force }
'''

RELS = '''<?xml version="1.0" encoding="utf-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="http://schemas.microsoft.com/packaging/2010/07/manifest" Target="/nmerge.nuspec" Id="R1" /></Relationships>
'''
TYPES = '''<?xml version="1.0" encoding="utf-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml" /><Default Extension="nuspec" ContentType="application/octet" /><Default Extension="ps1" ContentType="application/octet" /></Types>
'''


def sha256(file):
    return hashlib.sha256(file.read_bytes()).hexdigest()


def write(path, text):
    path = ROOT / path
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8", newline="\n")


def feed(at, full):
    """A NuGet v3 feed made of plain files, so that `choco` can read it straight from the repository."""
    package = f"nmerge.{full}.nupkg"
    folder = ROOT / "choco/feed"
    shutil.rmtree(folder, ignore_errors=True)
    flat = folder / "flat/nmerge"
    (flat / full).mkdir(parents=True)
    nuspec = (ROOT / "choco/nmerge.nuspec").read_text(encoding="utf-8")
    with zipfile.ZipFile(flat / full / package, "w", zipfile.ZIP_DEFLATED) as z:
        for name, text in [
            ("_rels/.rels", RELS),
            ("[Content_Types].xml", TYPES),
            ("nmerge.nuspec", nuspec),
            ("tools/chocolateyinstall.ps1", (ROOT / "choco/tools/chocolateyinstall.ps1").read_text(encoding="utf-8")),
            ("tools/chocolateyuninstall.ps1", (ROOT / "choco/tools/chocolateyuninstall.ps1").read_text(encoding="utf-8")),
        ]:
            z.writestr(zipfile.ZipInfo(name, (2026, 1, 1, 0, 0, 0)), text)
    write(f"choco/feed/flat/nmerge/{full}/nmerge.nuspec", nuspec)

    entry = {
        "@id": f"{at}/registration/nmerge/{full}.json#entry",
        "@type": "PackageDetails",
        "id": "nmerge",
        "version": full,
        "authors": "gokouten",
        "description": ABOUT,
        "summary": ABOUT,
        "projectUrl": f"https://github.com/{REPO}",
        "tags": ["nmerge", "diff", "merge"],
        "listed": True,
        "published": "2026-01-01T00:00:00Z",
        "packageContent": f"{at}/flat/nmerge/{full}/{package}",
        "dependencyGroups": [],
    }
    leaf = {
        "@id": f"{at}/registration/nmerge/{full}.json",
        "@type": "Package",
        "catalogEntry": entry,
        "packageContent": entry["packageContent"],
        "registration": f"{at}/registration/nmerge/index.json",
    }
    page = {
        "@id": f"{at}/registration/nmerge/index.json#page",
        "@type": "catalog:CatalogPage",
        "count": 1,
        "lower": full,
        "upper": full,
        "items": [leaf],
    }
    resources = [
        ("PackageBaseAddress/3.0.0", "flat/"),
        # Chocolatey knows only the types that end in these versions.
        ("RegistrationsBaseUrl/3.4.0", "registration/"),
        ("SearchQueryService/3.4.0", "search.json"),
    ]
    for name, data in {
        "index.json": {"version": "3.0.0", "resources": [{"@id": f"{at}/{p}", "@type": t} for t, p in resources]},
        "flat/nmerge/index.json": {"versions": [full]},
        "registration/nmerge/index.json": {"count": 1, "items": [page]},
        f"registration/nmerge/{full}.json": leaf,
        # A plain file cannot look at the question, and must not answer "nmerge" to every search.
        "search.json": {"totalHits": 0, "data": []},
    }.items():
        write(f"choco/feed/{name}", json.dumps(data, indent=2) + "\n")


def main():
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument("version")
    ask.add_argument("folder", type=Path)
    # For trying the packages before the release exists.
    ask.add_argument("--download", default=f"https://github.com/{REPO}/releases/download")
    ask.add_argument("--feed", default=f"{RAW}/choco/feed")
    a = ask.parse_args()
    parts = a.version.split(".")
    full = ".".join(parts + ["0"] * (3 - len(parts)))
    values = dict(
        version=a.version, full=full, repo=REPO, raw=RAW, about=ABOUT, download=a.download,
        mac=sha256(a.folder / f"nmerge-{a.version}-macOS.zip"),
        linux=sha256(a.folder / f"nmerge-{a.version}-Linux.tar.gz"),
        win=sha256(a.folder / f"nmerge-{a.version}-Windows.zip"),
    )
    write("Casks/nmerge.rb", CASK.format(**values))
    write("choco/nmerge.nuspec", NUSPEC.format(**values))
    write("choco/tools/chocolateyinstall.ps1", INSTALL.format(**values))
    write("choco/tools/chocolateyuninstall.ps1", UNINSTALL)
    feed(a.feed, full)


if __name__ == "__main__":
    main()
