import { detectPlatform, groupAssets } from "./downloads.js";

const LATEST = "https://api.github.com/repos/blue-hex/portside/releases/latest";
const NAMES = { macos: "macOS", windows: "Windows", linux: "Linux" };
const $ = (selector) => document.querySelector(selector);

function link(text, url, className) {
  const a = document.createElement("a");
  a.textContent = text;
  a.href = url;
  if (className) a.className = className;
  return a;
}

const megabytes = (bytes) => (bytes ? ` (${(bytes / 1e6).toFixed(1)} MB)` : "");

function show(release) {
  const groups = groupAssets(release.assets);
  for (const [platform, files] of Object.entries(groups)) {
    if (!files.length) continue;
    $(`#${platform} .files`).replaceChildren(
      ...files.map((f) => link(`Download ${f.label}${megabytes(f.size)}`, f.url, "button secondary")),
    );
  }

  const platform = detectPlatform(navigator.userAgent);
  if (!platform) return;
  $(`#${platform}`).classList.add("yours");
  const [best] = groups[platform];
  if (!best) return;
  const primary = $("#primary");
  primary.textContent = `Download for ${NAMES[platform]}`;
  primary.href = best.url;
  $("#version").textContent = `${release.tag_name}, ${best.label}. Free and open source.`;
}

// Without a published release, or if GitHub cannot be reached, the page keeps
// its plain links to the releases page.
try {
  const response = await fetch(LATEST, { headers: { Accept: "application/vnd.github+json" } });
  if (response.ok) show(await response.json());
  else if (response.status === 404) {
    $("#version").textContent = "The first release is not out yet. You can build it from source today.";
    $("#primary").textContent = "Build from source";
    $("#primary").href = "#source";
  }
} catch {
  // Offline or blocked: the static links still work.
}
