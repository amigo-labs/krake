# AGENTS.md — Krake

Instructions for every coding agent working in this repository (Claude Code reads them through `CLAUDE.md`, which only imports this file).

**Krake** is a modular download manager in Rust with TypeScript plugins, a web UI and a Tauri desktop app. The goal is the best download tool there is: faster than JDownloader, lighter than pyLoad, with HTTP, Usenet, HLS and DASH built in.

---

## Architecture

Three binaries share one core: `krake-server` (the daemon: REST, WebSocket, embedded web UI; the Docker image wraps it), `krake` (the CLI, a direct downloader of its own) and `krake-plugin-host` (the child process both start to run plugin JavaScript; it lies next to them, override `KRAKE_PLUGIN_HOST_BIN`). The desktop app (`tauri/`) embeds the server through `crates/server/src/embedded.rs`.

| Path | What to know |
| ---- | ------------ |
| `crates/core` | Coordinator, queue, protocols, post-processing, storage. No web or plugin types |
| `crates/plugin-runtime` | Loader, host API, registry, sandbox. The executor is described in `docs/architecture.md` |
| `crates/plugin-guest` | QuickJS as WebAssembly. Not a workspace member (see Gotchas) |
| `crates/server/src/desktop/` | Desktop-app logic without Tauri, so it is tested without a window |
| `packages/ui/src/theme/` | Generated in amigo-labs/website, never edited here |
| `plugins/types/krake.d.ts` | The host API's types; `docs/plugin-api.md` is its reference |
| `locales/` | Strings of core and CLI; the web UI has its own in `web-ui/src/lib/i18n.ts` |
| `wrangler.jsonc`, `redirect/` | Only redirect the old marketing site to amigo-labs.dev |

Versions come from `release-please`; `scripts/version-consistency.mjs` keeps Cargo, `package.json`, Tauri and the manifest equal. The Rust toolchain is pinned in `rust-toolchain.toml`, the CI workflows and `docker/Dockerfile`: bump all three together.

---

## Core-Features

What the names in `crates/core` do not tell:

- **Queue & Scheduler** — priority order, one limit for concurrent downloads. Pause and resume work per download; the API has bulk calls, there is no pause per package.
- **HTTP** — a file is split into chunks when the server accepts ranges. A chunk folder is reused only for the same size and chunk count, and the result is checked by its total size, not by a hash. The final name appears only when the file is complete.
- **HLS / DASH** — a plugin selects them with `protocol: "hls" | "dash"` in its `DownloadInfo`. Encrypted and byte-range HLS playlists are refused, DASH takes the first period, and audio and video tracks are not merged.
- **Usenet** — the segments of a job run one after the other over one connection, whatever the server's connection count says.
- **Bandwidth** — the global limit and the schedules act on the HTTP backend only. `http_limit` and `usenet_limit` are in the config but not evaluated.
- **Post-processing** — `tar.gz` needs the external `tar`, PAR2 the external `par2`; RAR, 7z and ZIP are unpacked in-process. The volumes of a split RAR are unpacked as a set in a Usenet job only.
- **Containers** — DLC import reads the plain form (Base64 of XML) and rejects encrypted files with a clear error; export writes the same plain form. CCF and RSDF are stubs in the core, helpers for them are in the plugin SDK.
- BitTorrent is not implemented.

---

## Plugin-System

A plugin is one TypeScript file, transpiled with SWC at load time, that assigns its object to `module.exports`. The reference is `docs/plugin-api.md` (**Plugin-Interface**, `DownloadInfo`, **Host-API**, limits, publishing) with the types in `plugins/types/krake.d.ts`; the SDK for larger plugins is `plugin-sdk/`. A change to the host API touches all of them.

- Every callback and every `krake.*` call is synchronous: no `async`, no `await`.
- File name, size and waiting time are fields of the returned `DownloadInfo`, not calls.
- The global `amigo` and the type `AmigoPlugin` are deprecated aliases from before the rename. They stay, so that old plugins keep running.

### Plugin Registry & Updates

`plugins/` in this repository is the source of the public registry (Entscheidung 17). The index is signed, every artifact is checked against its checksum in it; an update that widens a plugin's domains needs the user's confirmation. A changed plugin must raise its `version` (CI job `registry-check`).

### Sandboxing

Plugin code gets no direct network, file or process access. The daemon enforces the domain allowlist (per request and per redirect hop), the SSRF checks, the request budget and the storage quota; the WebAssembly instance enforces memory and time. The numbers are in `SandboxLimits` (`crates/plugin-runtime/src/sandbox.rs`), the layers in `docs/architecture.md`, the reasons in Entscheidung 14. A call that hits a limit fails alone. Loading a plugin with a known `id` replaces the old one; there is no file watcher, so restart the server after editing one by hand or iterate with `krake plugins test`.

---

## REST API

The routes are the `.route(…)` calls in `crates/server/src/api.rs` and the modules it merges, all under `/api/v1/`. Outside that prefix:

- `POST /jsonrpc` and `/{username}/jsonrpc` speak NZBGet's JSON-RPC (`nzbget_api.rs`), for Sofarr, Sonarr and Radarr.
- Click'n'Load listens on its own port, 127.0.0.1:9666, and never in the desktop app.

`GET` / `PUT /config` never contains the admin login; that is `PUT /account`. `POST /setup/complete` answers 410 once the setup is done. DLC export exists only in the CLI.

---

## CLI

`krake --help` and `crates/cli/src/main.rs` list the commands. The trap is which data they work on:

- `krake <URL>` and `krake get` download directly, without a queue.
- `krake add`, `list`, `pause`, `queue`, … open `krake.db` in the **working directory**, not the running or the paired server.
- Only `krake login` and `krake plugins install | search | update` talk to a paired server.

---

## Coding-Konventionen

- **Language**: code, comments, commit messages and docs are in English. The German parts of this file stay as they are.
- **Errors**: `thiserror` in libraries, `anyhow` only in binaries.
- **Async**: I/O is async, no `block_on` in the core.
- **Lints**: clippy with `-D warnings`; a lint is silenced only with `#[expect(.., reason = ..)]`.
- **Tests**: unit tests inline, integration tests in `crates/*/tests/` (`tests/README.md`).
- **Git**: Conventional Commits; `feat` and `fix` start a release.

---

## Wichtige Design-Entscheidungen

1. **Monorepo** bis Plugin-API stabil (1.0), dann Plugins auslagern
2. **Svelte** statt React — kleinere Bundles für Tauri
3. **QuickJS + TypeScript** statt Rune/WASM/Lua — bessere DX, SWC-Transpilation, sandboxed
4. **SQLite** — embedded, kein externer Service
5. **Axum** — leichtgewichtig, Tokio-nativ
6. **reqwest** — Ergonomie, Cookie-Handling
7. **Single Binary** — Web-UI eingebettet via rust-embed
8. **Plugin-Sandbox** — kein direkter Netzwerk/FS-Zugriff
9. **DLC Import/Export** — Kompatibilität mit bestehendem Ökosystem
10. **Click'n'Load** auf Port 9666 — Browser-Extension Ökosystem nutzen
11. **Eigenes Extractor-Crate** — YouTube, HLS, DASH als Built-in Extractors
12. **i18n** — JSON-basierte Locale-Dateien (en, de)
13. **Eine Akzentfarbe** — die Web-UI nutzt nur die Markenfarbe Limette `#9be22d` (`docs/site/project.yml`), keine wählbaren Paletten: die Farbe gehört zur Marke, nicht zu den Einstellungen
14. **Plugin-Isolation durch WebAssembly** — QuickJS läuft als Wasm-Modul (`wasm32-unknown-unknown`, ohne WASI) in `wasmtime` innerhalb von `krake-plugin-host`, statt einer OS-Sandbox pro Plattform (Landlock/seccomp, AppContainer, `sandbox_init`): ein Mechanismus für Windows, macOS und Linux, in CI testbar, und ein Speicherfehler in QuickJS bleibt im Wasm-Speicher. Der eigene Prozess bleibt als zweite Schicht; es gibt keinen nativen Ausweichweg. Neue Abhängigkeit `wasmtime`; der Build braucht `clang` mit Wasm-Target. Specs: `docs/specs/plugin-wasm-guest.md`, `docs/specs/plugin-wasm-sandbox.md` (#79)
15. **Update-Wahl beim ersten Start** — die Desktop-App fragt beim ersten Start, wie Updates laufen: automatisch installieren (Standard und Empfehlung), nur benachrichtigen (jede neue Version einmal ankündigen) oder nie prüfen; geändert wird die Wahl im About-Bereich der Settings-Seite, der Version und alle Update-Optionen zeigt. Gleich in amigo-pincel und amigo-blinzel. Eine Frage beim ersten Start statt einer Installer-Seite, weil sie auf jeder Plattform gleich funktioniert. Spec: `docs/specs/desktop-app.md` (AC-25 bis AC-35)
16. **Gemeinsames amigo-Thema** — die Web-UI übernimmt das Thema aller amigo-Apps aus amigo-labs/website (`theme/`, generiert nach `packages/ui/src/theme/`, per Site-data-Workflow geprüft): Flächen, Text, Statusfarben, Schrift, Radien und Schatten sind in allen Apps gleich, nur der Akzent ist die Markenfarbe der App (Entscheidung 13 bleibt). „Corporate Neon“ entfällt: kein Glow, keine Scanlines, keine Intensitätsstufen. Dunkel ist Standard, Hell und System sind wählbar. Eine Quelle in der Website, aus der schon Markenfarben und App-Icons kommen, hält die Apps beieinander; generierte Dateien plus CI-Prüfung brauchen keine Paket-Registry. Spec: `docs/specs/amigo-theme.md`
17. **Plugin-Registry auf Cloudflare (Workers, nur statische Assets)** — die Registry liegt unter `https://krake-registry.amigo-labs.dev`: ein GitHub-Actions-Job auf `main` baut aus `plugins/` das Index mit der echten Plugin-Runtime, signiert es mit dem Update-Schlüssel (`AMIGO_UPDATE_SIGNING_KEY`, derselbe wie für Core-Updates) und committet Index, Signatur und versionierte Plugin-Quellen auf den Branch `registry`, den der Cloudflare-Worker `amigo-krake` (Workers Builds, `wrangler.jsonc` im Branch, keine Worker-Logik) ohne Build ausliefert. Der Schlüssel verlässt GitHub nie, der Branch behält jede veröffentlichte Version, damit ein gecachtes Index nie ins Leere zeigt; ein Schlüssel statt zwei ist die Wahl des Maintainers. Spec: `docs/specs/plugin-registry.md`
18. **Login optional für private Netze** — `server.auth_mode` (`always` Standard, `private`, `never`; Env `KRAKE_AUTH_MODE`, Settings ▸ Security): `private` lässt Anfragen aus privaten Adressbereichen ohne Login zu (wie Sonarr „Disabled for Local Addresses“), `never` nur bei Bind auf Loopback. Ohne Login gilt die Ausnahme nur bei lokalem Host-Namen und gleichem Ursprung (`Origin`, `Sec-Fetch-Site`: kein CSRF, kein DNS-Rebinding), und weitergeleitete Anfragen zählen nur mit `trust_proxy`, nur von einem privaten Peer und nur mit dem ersten öffentlichen Eintrag von hinten — sonst sähe hinter einem Proxy auf demselben Host jede Internet-Anfrage wie Loopback aus. Feste private Bereiche statt einer Liste ist die Wahl des Nutzers. Spec: `docs/specs/local-auth-bypass.md`
19. **Medien-Optionen für Plugins** — `resolve(url, options)` bekommt ein optionales zweites Argument `{ maxResolution, audioOnly }` (Qualität aus der globalen Einstellung oder pro Hinzufügen gewählt); ein Plugin erklärt die Unterstützung über ein optionales Feld im exportierten Objekt. Additiv innerhalb von `HOST_API_VERSION` 1, alte Plugins laufen unverändert. Neutral benannt statt YouTube-spezifisch, damit auch andere Video-Plugins sie nutzen; Auflösungen über 720p (getrennte Spuren, Zusammenfügen per ffmpeg) folgen in `youtube-merge`. Spec: `docs/specs/youtube-quality.md`

---

## Design System

The web UI uses the shared amigo theme with one accent, the brand lime (Entscheidungen 13 and 16). The design system is `.impeccable.md`; read it before changing the UI. The rules that a review checks:

- Colours, radii, shadows and fonts are tokens of `packages/ui/src/tokens.css`, which maps Krake's names onto the generated `--am-*` ones. No raw colours, and no neon: no glow, no scanlines.
- Dark is the default, Light and System are the user's choice; both palettes meet WCAG AA, and `prefers-reduced-motion` is respected.
- `pnpm --filter @amigo-labs/krake-ui check` and `node scripts/ui-lint.mjs` check it.

---

## Gotchas

Pitfalls that code and git history don't show. Short entries; `/spec-build` adds to this list when a loop surprised it.

- **The build needs `clang` with a WebAssembly target and the Rust target `wasm32-unknown-unknown`.** `crates/plugin-runtime/build.rs` builds `crates/plugin-guest` (QuickJS as Wasm) with a nested `cargo` and embeds it precompiled. The guest is not a workspace member: `cargo fmt --all`, clippy and `cargo test --workspace` do not see it; run `cargo fmt` inside `crates/plugin-guest`, and it has its own `Cargo.lock`. Apple's clang has no Wasm target (`brew install llvm`, then `CC_wasm32_unknown_unknown`).
- **A Wasm instance outliving its `WasmEngine` still needs the deadline ticker.** Instances hold the ticker alive themselves; a test that creates the engine as a temporary once hung forever in `while (true) {}` because nothing advanced the epoch.
- **`pkill -f <test name>` kills the shell that runs it**, because the pattern is in its own command line. Stop a hung test binary by PID.
- **The build needs `protoc`.** `cargo build` / `clippy` fail in `pssh-box`'s build script without it (`apt-get install protobuf-compiler`); CI installs it.
- **`vite dev` hides what the server enforces.** It sets no CSP header and proxies `/api`, so a blocked font or script only shows against the real server (`cargo run -p krake-server`). A debug server reads `web-ui/dist` from disk: rebuild the UI, no server restart.
- **The server refuses downloads from private addresses**, loopback included (`crates/server/src/net_guard.rs`, no setting; it checks the submitted URL, not redirects or what a plugin returns). A local test server therefore cannot feed running downloads into a served UI; tests reach the coordinator directly (`crates/core/tests/download_lifecycle_tests.rs`). For a UI run with live transfers use a public URL, or a throwaway binary built with the guard argument flipped — never committed.
- **Login is rate-limited** (10 attempts per window, `crates/server/src/login.rs`). A browser script that logs in once per state or width locks itself out and then times out waiting for the list: log in once and reuse the cookies.
- **Progress lives in memory until a transfer ends.** Bytes and speed of a running download are not in SQLite; REST handlers overlay them with `Coordinator::overlay_live_progress`. A new endpoint that returns download rows needs the same call.
- **`target/` fills the disk.** Every test build leaves a test executable in `target/debug/deps`; after a few full gate runs they reach 15+ GB and links fail with "No space left on device" or a linker `Bus error`. Delete `target/debug/incremental` and the test executables in `target/debug/deps` (files with the execute bit, not `.rlib`/`.rmeta`/`.d`/`.so`) — only while no cargo command runs, or a parallel build loses its incremental files mid-compile.
- **Web UI component tests mount in `happy-dom`** (`// @vitest-environment happy-dom`, Svelte's browser runtime via `resolve.conditions` in `web-ui/vitest.config.ts`). Its Web Animations never finish, so a component with a transition keeps closed dialogs in the DOM: stub `Element.prototype.animate` and wait with `vi.waitFor`, never a fixed delay (see `web-ui/test/settingsSecurity.dom.test.ts`). Pure rendering checks can use `svelte/server` in the node environment instead.
- **happy-dom cannot drive a Svelte `bind:value` on `<select>`.** Svelte reads the chosen option through `:checked`, which happy-dom does not match for options, so a test sees the first option. Use `value` + `onchange` in the component, and dispatch `change` with `{ bubbles: true }` in tests: Svelte delegates the event, a non-bubbling one never arrives.
- **The i18n key test only sees literal keys.** `web-ui/test/i18nKeys.test.ts` matches `tr($locale, "key"`; a key chosen inside the call (`tr($locale, a ? "x" : "y")`) is never checked, and a missing German entry silently falls back to English. Write `a ? tr($locale, "x") : tr($locale, "y")`.
- **`DownloadEvent` is the WebSocket wire format.** It is serialized as is (fields next to `type`); `web-ui/src/lib/wsEvents.ts` parses exactly that. `crates/core/tests/event_wire_format.rs` and `web-ui/test/wsEvents.test.ts` pin the same payloads: change both sides together.
- **`unrar` reads past a buffer at every volume change.** Its callback copies 2048 wide characters from a shorter string, and in a debug build Rust's precondition check aborts the process now and then. A test that unpacks a real multi-volume RAR is therefore flaky; test the selection of the volumes instead (`a_split_rar_is_one_archive_and_goes_as_a_whole`).

---

## Spec workflow profile

The project facts the shared spec skills (`spec`, `spec-build`, `spec-check`, `spec-extract`, `spec-fix`, `qa`) look up by these keys.

- **Design spec** — there is no single design spec: the architecture is this file (Architecture, Core-Features, Plugin-System, REST API, CLI) plus `docs/architecture.md` and `docs/plugin-api.md` (authoritative plugin API). Feature specs live in `docs/specs/`; the older ones there (bold `**Status**` header instead of front matter) predate this workflow and are converted to the template when they are next revised.
- **Decisions** — a new numbered entry with its reason under "Wichtige Design-Entscheidungen" in this file; details in `docs/architecture.md`.
- **Code map** — `crates/core` (coordinator, chunk manager, bandwidth, queue, retry, post-processing, `protocol/` http / hls / dash / usenet, DLC container, storage, config, updater), `crates/extractors` (YouTube, media in any page), `crates/plugin-runtime` (QuickJS engine, host API `krake.*`, IPC, the `krake-plugin-host` process, loader, registry, sandbox, SWC transpiler), `crates/server` (REST `api.rs`, `ws.rs`, Click'n'Load, NZBGet JSON-RPC, webhooks, update API), `crates/cli`, `web-ui/` (Svelte pages, components, `lib/api.ts`, stores), `packages/ui` (design tokens), `plugin-sdk/`, `plugins/` (+ `plugins/types/krake.d.ts`), `locales/`, `tauri/`. Integration tests per crate: `tests/README.md`.
- **Spec questions** — Which surfaces: core / protocol, plugin API (`krake.*`, `krake.d.ts`, `HOST_API_VERSION`), REST / WebSocket API, CLI, web UI, desktop, Docker? Which protocols (HTTP, Usenet, HLS, DASH)? Does persistent state change (SQLite schema, config TOML) and how is it migrated? Does the plugin sandbox or its permissions change? Strings in both languages (`web-ui/src/lib/i18n.ts`, `locales/`)? Front matter: `surfaces: [core | plugin-api | rest | cli | web-ui | desktop | docker, …]`.
- **AC subject** — "Krake …" (or the surface: "The server …", "The CLI …").
- **Performance AC example** — "A queue of 1 000 downloads loads from SQLite in under 200 ms (integration test under `crates/core/tests/`, release build)".
- **Tests** — Rust unit tests inline, integration tests in `crates/*/tests/` (`tests/README.md`), plugin spec files `plugins/**/plugin.spec.ts` through `crates/plugin-runtime/tests/spec_runner.rs`, web UI unit tests (`pnpm --filter @amigo-labs/krake-web-ui test`), plugin SDK tests (`pnpm --filter @amigo-labs/krake-plugin-sdk test`). Red run: `cargo test -p <crate> <test_name>` (crates `krake-core`, `krake-extractors`, `krake-plugin-runtime`, `krake-server`, `krake-cli`), or the package's `test` script with the file. Tests use local test servers, never real hosters. Manual only for what cannot be automated (visual design, a real hoster or Usenet provider).
- **CI-only checks** — the release-build guard (pinned signing keys), clippy of the desktop app (`--features tauri`), the registry check on PRs (a changed plugin raises its version), the updater release scripts, `cargo audit`, `pnpm audit`, the Docker build, the release builds and the site-data check.
- **Build check** — `mkdir -p web-ui/dist && cargo check --workspace --locked` (needs `protoc`, like CI).
- **Conventions** — "Coding-Konventionen" above (English only, `thiserror` in libraries and `anyhow` only in binaries, async I/O without `block_on` in the core, TypeScript strict, Tailwind v4); lints are silenced only with `#[expect(.., reason = ..)]`, never `#[allow]` (workspace lint `allow_attributes`); UI follows the design system (`.impeccable.md`, summary in "Design System"); user-visible strings in English and German (web UI: `web-ui/src/lib/i18n.ts`; core and CLI: `locales/`); plugin code never gets direct network, filesystem or process access.
- **Stopping points** — a new dependency (`Cargo.toml`, `package.json`), a change of the plugin host API (`HOST_API_VERSION`, `krake.d.ts`, `docs/plugin-api.md`), a SQLite schema change, a widened plugin sandbox, new `unsafe`, a test that would have to be disabled, an architectural decision not yet under "Wichtige Design-Entscheidungen", an AC that turns out wrong.
- **Sizing** — one spec and its pull request stay reviewable: about one M task (3–6 files, ~400 changed lines); a bigger feature is split into several specs.
- **Commits** — Conventional Commits (release-please: `feat` and `fix` start a release), one concept per commit, scopes `core`, `extractors`, `plugin-runtime`, `server`, `cli`, `web-ui`, `ui`, `sdk`, `plugins`, `tauri`, `docker`, `spec`. Example: `feat(core): resume DASH downloads per segment (AC-02, AC-03)`.
- **Improve** — for `/improve`. Serve the UI: `pnpm build:web-ui`, then `KRAKE_CONFIG_DIR=<scratch>/cfg KRAKE_SETUP_USER=admin KRAKE_SETUP_PASSWORD=<4+ chars> cargo run -p krake-server` from a scratch working directory (downloads land in `./downloads`), URL `http://127.0.0.1:1516/`; a builder's worktree is served with `pnpm exec vite dev --port <p> --strictPort` in its `web-ui/`, which proxies `/api` to that server. Playwright is not a dependency of this repository: `sweep.mjs --pkg <dir>` needs a folder whose `package.json` resolves the preinstalled `playwright`. Project checks: `node scripts/ui-lint.mjs` (hard bans, inline-style budget that only ratchets down; `--update` locks an improvement in), `pnpm --filter @amigo-labs/krake-ui check` (contrast pairs, theme aliases, primitives compile), `pnpm --filter @amigo-labs/krake-web-ui check`, `test` and `build`. Covering tests: `web-ui/test/*.test.ts` (grep for the target's helpers in `web-ui/src/lib/`); there is no browser suite. Stress setups live in the run's scratch folder: log in once and reuse the session cookie, set `localStorage` `locale` (`en` / `de`) and `theme`, seed downloads through `POST /api/v1/downloads` (see Gotchas for local test servers). Builder constraints: only the tokens of `packages/ui/src/tokens.css` (the shared amigo theme, one accent, no raw colours, no glow), primitives from `packages/ui`, classes in `<style>` blocks rather than new `style=` attributes, every string through `tr()` with both languages in `web-ui/src/lib/i18n.ts`, keep the row classes `.dl-item`, `.dl-open`, `.dl-check`, `.dl-meta` and every accessible name, do not regress `docs/specs/ui-review-2026-07.md`.
- **Branches** — changes reach `main` through PRs; feature branch `feat/<spec-name>`.

<!-- amigo-skills:begin spec-workflow -->
<!-- Managed by .agents/sync.mjs from amigo-labs/skills (agents-md/). Edit it there, not here. -->

## Spec-driven workflow

A feature starts as a feature spec `docs/specs/<name>.md` with testable acceptance criteria, is implemented with tests, and is then accepted independently. The skills for this read the **spec workflow profile** of this file for everything specific to this repository.

The skills are in `.agents/skills/`, mirrored to `.claude/skills/` for Claude Code. The shared ones and this section are vendored from [amigo-labs/skills](https://github.com/amigo-labs/skills): change them there and run `node .agents/sync.mjs`, not here. An agent that cannot invoke skills by name reads `.agents/skills/<name>/SKILL.md`; one without a session-start hook lists the open specs with `node .agents/skills/qa/scripts/open-specs.mjs`.

| Kind of spec | Status | Owns |
| ---- | ------ | ---- |
| Design spec (named in the profile) | `status: draft`, no acceptance criteria | Architecture, data model, the decisions |
| Feature spec `docs/specs/<name>.md` | `status: todo` / `implemented`, `## Acceptance criteria` | One feature: what it does, how we prove it |

A feature spec builds on the design spec and never contradicts it. An architectural decision it needs (crate or package boundary, file format, new dependency, public API shape) is recorded where the profile's **Decisions** says, in the same commit as the spec. The spec index (**Spec index**, default `docs/specs/README.md`) holds order, dependencies, done and the backlog.

### Triage

| Input | Approach |
| ----- | -------- |
| New feature or changed behavior | `spec` before any code. If the user says "just do it", implement directly. |
| Request touches an existing feature spec | `spec` in revision mode, never a second spec |
| Unclear whether small change or feature | One question: "Capture as spec" / "Implement directly" |
| Bug fix | `spec-fix`: regression test that is red before the fix; revise the spec if specified behavior changes |
| Refactoring, tooling, docs, questions | Directly, no spec |
| "Carry on", "build X", "implement the spec" | `spec-build <name>` |
| "Is X done?", acceptance after manual implementation | `spec-check <name>`; only it sets `status: implemented` |
| Document existing behavior | `spec-extract <area>` |

### Keeping knowledge

Project knowledge goes into the repository, not into an agent's private memory, which stays on one machine:

- **Pitfalls** that neither code nor git history shows → `## Gotchas` in this file, or in an `AGENTS.md` in the folder they are about (with a `CLAUDE.md` containing `@AGENTS.md` next to it), which agents load only when they work there.
- **Architecture decisions** → where the profile's **Decisions** says; feature-local ones with their reason → `## Decisions` of the feature spec.
- **Progress of a feature** → `## Evidence` of the feature spec; there is no separate status file.

### Quality gates

`.agents/gates.json` lists the commands: `stop` (seconds, after a turn that changed code), `fast` (before every commit) and `full` (mirrors CI). Claude Code hooks run the first two; other agents run `node .agents/skills/qa/scripts/gates.mjs fast` before committing.

- Finish a coding task with the `qa` skill (`full`) and report its result.
- Fix the cause of a red gate. No new suppressions (`suppressions` in `.agents/gates.json`) and no weakened, skipped or ignored tests, because either hides the defect from every later run; a justified suppression is added by the user.
- `.agents/gates.json`, `.agents/skills/qa/scripts/`, `.claude/settings.json` and `.claude/hooks/` change only on the user's explicit request; so do `STOP_GATE=off` and `COMMIT_GATE=off`, which switch the hooks off.

<!-- amigo-skills:end spec-workflow -->
