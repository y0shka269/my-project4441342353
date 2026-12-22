# Phase 1 — Host process extraction (historical prototype)

> Snapshot from before the native WinUI migration. Some statements below are obsolete; the current state is tracked in `WINDOWS_NATIVE_REMOTE_PLAN.md`.

## Done in this workspace
- Moved the former monolithic Rust entrypoint implementation into `host/src/app.rs`.
- Kept `host/src/main.rs` as the desktop entrypoint wrapper.
- Added `host/src/main.rs` as a headless Host prototype that starts the existing local controller and stays alive without creating the app window.
- Adjusted Discord module references so the shared implementation compiles both as the desktop binary and as the Host binary.

## Not done / known limitations
- This is not the final Host/Client protocol or service installation.
- Desktop keeps its current controller on `127.0.0.1:4173`; the standalone Host prototype binds loopback port `4174` and exposes a read-only `GET /api/host/hello` handshake (`haven-host/v1`). The two processes have separate in-memory state and still share on-disk settings/server folder and Discord credential storage, so concurrent token refresh/session behavior is not yet fully coordinated.
- The Host port is loopback-only. The handshake advertises the current API capabilities, but per-user authorization and a Client-to-Host pairing flow are not implemented. Do not expose port 4174 to the Internet.
- Haven Client still embeds WebView2 and starts its own local controller; native WinUI migration has not begun.
- No public listener, relay, pairing codes, per-user permission model, or Discord role mapper is implemented.
- Installer does not package/register the standalone Host binary. Nothing has been built or run on Windows.

## Validation
- `cargo check --locked` passed on Linux for both Cargo binaries at source version 0.3.23. Warnings include existing unused/dead code and expected unused entrypoints in each binary.
- Windows compilation and execution are unverified; no installer or app was launched.

Next engineering step: define an explicit Host IPC/protocol and separate configuration/state/authorization before wiring a native Client. Then create the WinUI shell without WebView2. Remote pairing/relay must not be exposed until authentication and permissions are implemented.
