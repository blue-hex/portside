# Portside

What's running on your machine right now?

Portside lives in your tray or menu bar and lists your local servers by the
project they came from. Open one, stop it, or start it again.

- Named after the project folder, not a process ID
- Flags dev servers that have been running for a day or more
- Stops familiar dev servers in one click, and asks first for databases,
  other people's processes and programs it does not recognise
- Desktop apps that happen to listen on a port are tucked under "Other apps"

"Portside" is a working name.

## Download

See [blue-hex.github.io/portside](https://blue-hex.github.io/portside/).

## Run from source

Needs Rust 1.95 or later. On Linux, first install `libwebkit2gtk-4.1-dev`,
`libayatana-appindicator3-dev` and `librsvg2-dev`.

```sh
cargo run -p portside
```

To build an installer: `cargo install tauri-cli --version "^2" --locked`, then
`cargo tauri build`.

## Platform limits

- **Linux:** the tray icon cannot be clicked to open the window; choose
  "Show Portside" from its menu. GNOME also needs the AppIndicator extension to
  show tray icons at all.
- **Windows:** there is no gentle stop signal, so Stop ends a server at once.
- **Other users:** on macOS and Linux, servers run by other users or root may
  not appear.
- **Restart:** some programs rewrite their own command line, so Portside cannot
  run them again and says so.
- **Workers on Linux:** servers that rename their worker processes, such as
  nginx or gunicorn, may be listed by a worker rather than the main process.
- **Unsigned builds:** macOS and Windows warn before opening them.

Windows and Linux builds are new and have had little testing.

## Privacy

No account, no telemetry, no network calls. The environment of a stopped server
is kept in memory so it can be restarted, and is gone when Portside quits.

## License

MIT or Apache-2.0, at your option.
