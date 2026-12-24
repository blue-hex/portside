export function detectPlatform(userAgent) {
  if (/Android|iPhone|iPad|CrOS/.test(userAgent)) return null;
  if (/Macintosh/.test(userAgent)) return "macos";
  if (/Windows/.test(userAgent)) return "windows";
  if (/Linux/.test(userAgent)) return "linux";
  return null;
}

// In each list the first match is the one offered as the main download.
const KINDS = {
  macos: [[/\.dmg$/, ".dmg"]],
  windows: [[/-setup\.exe$/, ".exe installer"], [/\.msi$/, ".msi"]],
  linux: [[/\.AppImage$/, ".AppImage"], [/\.deb$/, ".deb"], [/\.rpm$/, ".rpm"]],
};

export function groupAssets(assets) {
  const trusted = assets.filter((a) => a.browser_download_url.startsWith("https://github.com/"));
  return Object.fromEntries(
    Object.entries(KINDS).map(([platform, kinds]) => [
      platform,
      kinds.flatMap(([pattern, label]) =>
        trusted
          .filter((a) => pattern.test(a.name))
          .map((a) => ({ label, name: a.name, url: a.browser_download_url, size: a.size })),
      ),
    ]),
  );
}
