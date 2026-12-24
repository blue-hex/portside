# Portside: design

"Portside" is a working name. Its availability has not been checked.

## Intent

An open-source tray / menu bar app for developers who lose track of local servers. It answers "what's running on my machine right now?" and lets you open, stop or restart it.

## What you see

```
● :3000  web        my-shop       2h    [open] [stop]
● :5173  vite       dashboard     3d !  [open] [stop]
● :5432  postgres   —             6d    [open] [stop]
○ :8080  stopped 4m ago (api)           [restart]
```

## Rules

- An entry is named after the project folder it came from, not its process ID.
- Servers that look forgotten are flagged.
- Stop is one click, but asks first for databases and anything you didn't start.
- Everything stays on the computer: no account, no telemetry, no network calls.
- Runs on macOS, Windows and Linux from the first release.

## Non-goals (first release)

Starting projects that were never running, log viewing, Docker container management, remote machines.

## Platform limits

- **Linux tray:** Tauri gets no click events from the tray icon, so the tray has a menu with "Show Portside". GNOME also needs the AppIndicator extension to show tray icons at all.
- **Windows stop:** there is no gentle stop signal for an arbitrary process, so stop ends it at once. The confirmation says so.
- **Other users' processes:** on macOS and Linux, servers run by other users or root may not appear at all without elevated rights. Where they do appear, details such as the folder may be missing.
- **History:** only servers stopped from Portside appear as stopped.

## Approaches

1. **Tauri 2 (picked).** Rust does the work, the list is a small web page in the system webview. Tray support on all three systems and easy to make polished. Cost: web code for the interface, and a webview dependency on Linux.
2. **egui with tray-icon.** All Rust. Cost: tray and popover window wiring is manual and differs per system, and polish takes more work.
3. **Terminal UI.** Smallest to build. Cost: it is not the menu bar app that was agreed.

## Decisions (builder's calls, open to change)

- Tauri 2 stable, not the 3.0 alpha. Interface in plain HTML, CSS and JavaScript with no bundler.
- License: MIT or Apache-2.0.
- Ports found with the `listeners` crate, process details with `sysinfo`.
- "Forgotten" means running for 24 hours or more.
- "Didn't start" means owned by another user, or not traceable to a project folder.
- One-click stop is only for recognised runtimes and dev tools inside a project; anything else asks, including compiled binaries.
- Desktop apps that listen on a port are listed under "Other apps" and never flagged as forgotten.
- A server made of several processes is one row, and Stop ends them together.
- Restart reruns the same command in the same folder with the same environment. Stopped entries are kept in memory only, until the app quits, so no environment variables are written to disk.
- The list refreshes every 3 seconds while the window is open.
- Open goes to `http://localhost:<port>`, and is hidden for databases.

## Prior art

A quick web search on 2026-12-24 found many similar tools, mostly macOS-only. [efeecllk/localhost](https://awesome.ecosyste.ms/projects/github.com%2Fefeecllk%2Flocalhost) is a close match (Tauri, grouped by project, macOS). [PortKiller](https://mac.softpedia.com/get/Network-Admin/PortKiller.shtml) and [getlocalhost.app](https://mcpservers.org/servers/marcellosso/localhost) reach beyond macOS. Their repositories were not inspected. Portside has to stand out on project awareness, restart, and working equally well on all three systems.
