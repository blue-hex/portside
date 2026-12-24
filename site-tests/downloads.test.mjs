import test from "node:test";
import assert from "node:assert/strict";
import { detectPlatform, groupAssets } from "../site/downloads.js";

const asset = (name) => ({ name, browser_download_url: `https://github.com/x/${name}` });

test("detects desktop platforms and nothing else", () => {
  assert.equal(detectPlatform("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)"), "macos");
  assert.equal(detectPlatform("Mozilla/5.0 (Windows NT 10.0; Win64; x64)"), "windows");
  assert.equal(detectPlatform("Mozilla/5.0 (X11; Linux x86_64)"), "linux");
  assert.equal(detectPlatform("Mozilla/5.0 (Linux; Android 15)"), null);
  assert.equal(detectPlatform("Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)"), null);
  assert.equal(detectPlatform("Mozilla/5.0 (X11; CrOS x86_64)"), null);
});

test("groups release files by platform, preferred installer first", () => {
  const groups = groupAssets([
    asset("Portside_0.1.0_amd64.deb"),
    asset("Portside_0.1.0_x64_en-US.msi"),
    asset("Portside_0.1.0_amd64.AppImage"),
    asset("Portside_0.1.0_x64-setup.exe"),
    asset("Portside_0.1.0_universal.dmg"),
    asset("Portside_universal.app.tar.gz"),
    asset("Portside_0.1.0_amd64.AppImage.sig"),
  ]);
  const names = (p) => groups[p].map((f) => f.label);
  assert.deepEqual(names("macos"), [".dmg"]);
  assert.deepEqual(names("windows"), [".exe installer", ".msi"]);
  assert.deepEqual(names("linux"), [".AppImage", ".deb"]);
});

test("ignores files hosted anywhere but GitHub", () => {
  const groups = groupAssets([{ name: "a.dmg", browser_download_url: "https://evil.example/a.dmg" }]);
  assert.deepEqual(groups.macos, []);
});
