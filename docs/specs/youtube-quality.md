---
status: implemented
created: 2026-12-14
size: M
design: [AGENTS.md "Plugin-System" (Plugin-Interface, Host-API), docs/plugin-api.md (resolve, API versioning), AGENTS.md "REST API" (POST /downloads, POST /downloads/batch, GET/PUT /config), AGENTS.md "Wichtige Design-Entscheidungen" 19]
surfaces: [core, plugin-api, rest, web-ui]
---

# YouTube quality

## Context

A YouTube link added to Krake is resolved by the bundled plugin
`plugins/extractors/youtube`. It always takes the highest-resolution format
that carries picture and sound in one file. YouTube offers such combined
formats only up to 720p, often only 360p; when there is none, the plugin
takes the highest video-only stream, which has no sound. Nothing about this
can be configured, and users who want a smaller file, a fixed resolution or
just the audio have no way to ask for it.

A plugin's `resolve` receives only the URL today: there is no channel for
options from the user to a plugin. Decision 19 adds one, the media options,
as an optional second argument within host API version 1.

Resolutions above 720p exist on YouTube only as separate video and audio
streams that must be merged (muxed) after the download. That needs ffmpeg
and is the follow-up spec `youtube-merge` (backlog in the spec index); this
spec stays within formats that already carry sound.

## Scope

### In scope

- A global quality setting (Settings ▸ Downloads): Best, 720p, 480p, 360p,
  Audio only.
- A per-add override in the add dialog, shown only for links a plugin with
  media-option support handles.
- The media options as an optional second argument of a plugin's `resolve`,
  and a plugin field that declares support for them.
- The REST add endpoints accept a quality for the links of one request.
- The YouTube plugin honours the options and no longer falls back to a
  video stream without sound.

### Out of scope

- Merging separate video and audio streams, and with it 1080p, 1440p and
  2160p — because it needs ffmpeg as an external dependency; that is the
  follow-up spec `youtube-merge`.
- A choice of container (MP4 vs. WebM) — because the user did not ask for
  it; the container follows the chosen stream.
- A `--quality` flag for the CLI — because the user asked for Settings and
  the add dialog; CLI adds use the global setting (AC-07).
- Re-resolving a download on retry, so an expired YouTube stream URL is
  fetched anew — because retry never re-resolves today, for any plugin; it is
  a separate gap.
- Quality options for the built-in HLS and DASH backends — because they are
  not plugins and take no options today.
- Per-plugin settings in general — because only the media options are
  needed now; a general settings API is a larger design.

## Acceptance criteria

### Setting

- [x] AC-01 (always): Krake has a global quality setting with the values
  Best, 720p, 480p, 360p and Audio only; its default is Best. A configuration
  file written before this setting existed loads with Best.
- [x] AC-02 (event): When the user changes the quality under Settings ▸
  Downloads and saves, then `GET /api/v1/config` returns the new value, also
  after a server restart.
- [x] AC-03 (error): If `PUT /api/v1/config` carries a quality value that is
  not exactly one of the five names (`best`, `720p`, `480p`, `360p`,
  `audio`; lower case, as in AC-08), then the server answers 400 and the stored
  configuration is unchanged.

### Plugin API

- [x] AC-04 (always): Every plugin's `resolve` — whether or not it declares
  support (AC-06) — is called with a second argument, the media options of
  this add: `maxResolution` (the shorter edge in pixels
  as in "720p", or `null` for no limit) and `audioOnly` (boolean). Best maps
  to `{ maxResolution: null, audioOnly: false }`, 720p / 480p / 360p to the
  matching `maxResolution`, Audio only to `{ maxResolution: null, audioOnly:
  true }`. `docs/plugin-api.md` and `plugins/types/krake.d.ts` document the
  argument. Where no add is involved, `krake plugins test <plugin.ts> [url]`
  passes Best, and a plugin spec file can give the options per test case.
- [x] AC-05 (always): A plugin that ignores the second argument, or was
  written before it existed, resolves as before: the spec files of every
  bundled plugin except YouTube pass unchanged, and the host API version
  stays 1.
- [x] AC-06 (always): A plugin declares support for the media options with
  the optional field `mediaOptions: true` in its exported object;
  `GET /api/v1/plugins` reports `media_options` for every loaded plugin
  (false when the field is missing or not `true`). The bundled YouTube plugin declares support. The
  declaration only decides whether the add dialog shows the selector
  (AC-13).

### Adding

- [x] AC-07 (event): When a download is added with a quality — through
  `POST /api/v1/downloads` or `POST /api/v1/downloads/batch` — then every
  resolve call that request triggers (its links and the package entries they
  expand to) gets that quality's media options. When a download is added
  without a quality (any add path: REST without the field or with `null`,
  the CLI, Click'n'Load, RSS, DLC import, desktop deep links), every resolve
  call gets the media options of the global setting as it stood when the
  server received the add.
- [x] AC-08 (error): If an add request carries a quality value that is not
  exactly one of the five names (`best`, `720p`, `480p`, `360p`, `audio`;
  lower case — an empty string, other case or a non-string counts as
  invalid), then the server answers 400 and queues none of the request's
  links.

### YouTube plugin

- [x] AC-09 (option): Where the media options carry no limit and `audioOnly`
  is false, the YouTube plugin picks the highest-resolution format that has
  picture and sound (resolution and ties as defined in AC-10).
- [x] AC-10 (option): Where `maxResolution` is set, the YouTube plugin picks
  the highest-resolution format with picture and sound whose resolution does
  not exceed it; if every such format exceeds it, the lowest-resolution one.
  A format's resolution is the number before the `p` in its quality label
  ("720p60" and "720p HDR" count as 720), so a vertical video's "360p"
  counts as 360; a format without such a label counts as the smaller of its
  width and height; a format with neither is not considered. Among formats
  of equal resolution the one with the higher bitrate wins.
- [x] AC-11 (option): Where `audioOnly` is true, the YouTube plugin picks the
  audio-only stream among those of MIME type `audio/mp4` and `audio/webm`:
  of the video's original audio track if YouTube marks one (dubbed and
  descriptive tracks are skipped), and among those the highest bitrate; and the file name ends in `.m4a` for
  `audio/mp4` and `.webm` for `audio/webm`.
- [x] AC-12 (error): If `audioOnly` is true and the video offers no
  `audio/mp4` or `audio/webm` stream, then the resolve fails with the error
  "YouTube offers no audio-only stream for this video", and nothing is
  queued for that link; the other links of the same add are queued as
  usual.
- [x] AC-16 (error): If `audioOnly` is false and the video offers no format
  with picture and sound, then the resolve fails with the error "YouTube
  offers no format with sound for this video", and nothing is queued for
  that link — no silent video-only file; the other links of the same add are
  queued as usual.

### Web UI

- [x] AC-13 (state): While the add dialog holds at least one link whose
  plugin — the enabled plugin the server would resolve it with — supports
  the media options, the
  dialog shows a quality selector preselected with the global setting; while
  it holds none, the selector is not shown.
- [x] AC-14 (event): When the user adds links from the dialog with the
  selector shown, then the add request carries the selected quality for all
  links of that add, also those no supporting plugin handles (they ignore
  it).
- [x] AC-15 (always): The setting's label and help text, the selector's
  label and the five value names (Best, 720p, 480p, 360p, Audio only) exist
  in English and German. The plugin errors of AC-12 and AC-16 stay English,
  like every plugin error today.

## Technical notes

- Configuration: one value, e.g. `[media] quality = "best" | "720p" | "480p"
  | "360p" | "audio"`, so the TOML and the UI share the five names. The
  follow-up spec adds `1080p`, `1440p`, `2160p`.
- REST: an optional `quality` field next to `url` / `urls` with the same five
  names. The server maps it to the plugin's media options.
- Resolution happens at add time (`Coordinator::add_download_all` →
  `resolve_url` → resolver → loader → IPC → plugin host), so the options can
  travel with the call and need not be stored with the download.
- Testing AC-07 without real hosters: a test plugin that returns the options
  it received in its result (e.g. in the file name) shows what each add path
  passed.
- AC-13 needs the server's answer to "which plugin would resolve this link"
  (the resolver's order, so generic-http never wins over YouTube); a
  client-side `urlPattern` match would disagree with the server.
- Plugin tests: `plugins/extractors/youtube/plugin.spec.ts` through
  `crates/plugin-runtime/tests/spec_runner.rs`, against a local test server
  serving a recorded player answer; never the real YouTube.

## Edge cases

| Scenario | Expected behavior |
| -------- | ----------------- |
| Best chosen, the video offers combined formats only up to 360p | 360p with sound (AC-09) |
| 480p chosen, combined formats are 360p and 720p | 360p (AC-10) |
| 360p chosen, the only combined format is 720p | 720p, the lowest available (AC-10) |
| Vertical video (Short), combined format labelled "360p" at 360×640 | counts as 360 (AC-10) |
| Video offers no combined format at all, video quality chosen | resolve fails, "no format with sound" (AC-16); `youtube-merge` lifts this |
| The same YouTube link added twice, with the same or different qualities | duplicate handling is unchanged by this spec: whether the second add is a new download depends only on the resolved stream URL, exactly as for any re-added link today |
| Plugin disabled or removed between showing the selector and submitting | the links are resolved by whatever plugin handles them at add time; a plugin without support ignores the options |
| Plugin host crashes or times out during a resolve with options | the link fails as any resolve failure does today; no retry without options |
| Configuration file without `[media]` or without `quality` | Best (AC-01) |
| Global setting changed while the add dialog is open | the selector keeps its value; the request carries it (AC-14) |
| Audio only, the video has no audio-only stream (e.g. a live stream) | resolve fails with "no audio stream" (AC-12) |
| One add mixes a YouTube link and a link of another hoster, 480p chosen | YouTube link resolved at ≤480p; the other plugin ignores the options (AC-05, AC-14) |
| Global setting changed while downloads are queued | queued downloads keep what they were resolved with; only later adds use the new value (AC-07) |
| Older web UI or script sends no `quality` | global setting (AC-07) |
| Add dialog: the only YouTube link is removed from the text | selector disappears (AC-13) |

## Assumptions

| Assumption | Reason | Risk |
| ---------- | ------ | ---- |
| CLI and other add paths use the global setting | they queue through the same server, which owns the setting; a CLI flag can follow | none beyond a missing flag |
| Options are not stored with the download | resolution happens only at add time; retry never re-resolves | a future re-resolve (out of scope) has to decide which quality to use |
| Audio only takes the highest bitrate regardless of container | the user asked for no container choice | the file may be Opus/WebM, which some players handle worse than AAC/M4A |
| "Best" in this spec means the best format with sound, at most 720p | separate streams need `youtube-merge` | users may expect 1080p+ from "Best" until the follow-up lands |
| The selector applies to the whole add, not per link | a per-link choice in a list of hundreds of links would need a table UI; the user asked for "beim Hinzufügen überschreibbar" | mixed batches need two adds |

## Open questions

<!-- One bullet per open question; empty means: everything settled, spec-build may start -->

## Evidence

| AC    | Test | Status | Commit |
| ----- | ---- | ------ | ------ |
| AC-01 | `ac01_quality_defaults_to_best_also_for_an_old_config_file` (crates/server/tests/media_quality_tests.rs) | verified | e9ab539 |
| AC-02 | `ac02_a_saved_quality_is_returned_and_survives_a_restart`, web UI: "AC-02 edits the global quality under Settings > Downloads" (web-ui/test/mediaQuality.dom.test.ts); (crates/server/tests/media_quality_tests.rs) | verified | b849b9f |
| AC-03 | `ac03_an_unknown_quality_in_the_config_is_refused` (crates/server/tests/media_quality_tests.rs) | verified | b849b9f |
| AC-04 | `resolve_gets_the_media_options_as_second_argument` (crates/plugin-runtime/tests/media_options_tests.rs) | verified | 05b6fd7 |
| AC-05 | `a_plugin_that_ignores_the_options_resolves_as_before` (crates/plugin-runtime/tests/media_options_tests.rs); every bundled plugin spec through `crates/plugin-runtime/tests/spec_runner.rs` | verified | 05b6fd7 |
| AC-06 | `a_plugin_declares_media_option_support`, YouTube: "AC-06: declares support for the media options" (plugin.spec.ts); (crates/plugin-runtime/tests/media_options_tests.rs); `ac06_the_plugin_list_reports_media_option_support` (crates/server/tests/media_quality_tests.rs) | verified | b849b9f |
| AC-07 | `ac07_an_add_with_a_quality_resolves_every_link_with_it`, `ac07_an_add_without_a_quality_uses_the_global_setting_of_that_moment`, `ac07_a_batch_keeps_the_setting_it_was_received_with`, through the real plugin resolver: `ac07_the_plugin_gets_the_quality_of_the_add` (crates/server/tests/media_quality_tests.rs); web UI: "AC-07 sends no quality when the setting could not be read …" (web-ui/test/mediaQuality.dom.test.ts) | verified | e9ab539 |
| AC-08 | `ac08_an_add_with_an_unknown_quality_is_refused_and_queues_nothing` (crates/server/tests/media_quality_tests.rs) | verified | b849b9f |
| AC-09 | "AC-09: Best picks the highest format with sound" (plugins/extractors/youtube/plugin.spec.ts, run by `test_youtube_plugin_spec_passes` in crates/plugin-runtime/tests/spec_runner.rs) | verified | 8b8457e |
| AC-10 | "AC-10: a limit picks …", "AC-10: when every format is above the limit …", "AC-10: resolution is the quality label's number …", "AC-10: equal resolutions …" (plugins/extractors/youtube/plugin.spec.ts, run by `test_youtube_plugin_spec_passes` in crates/plugin-runtime/tests/spec_runner.rs) | verified | 8b8457e |
| AC-11 | "AC-11: audio only picks the audio stream with the highest bitrate", "AC-11: audio only keeps to the original track" (plugins/extractors/youtube/plugin.spec.ts, run by `test_youtube_plugin_spec_passes` in crates/plugin-runtime/tests/spec_runner.rs) | verified | 8b8457e |
| AC-12 | `ac12_ac16_a_failing_link_queues_nothing_and_the_others_are_queued` (crates/server/tests/media_quality_tests.rs); "AC-12: audio only without an audio stream fails" (plugins/extractors/youtube/plugin.spec.ts, run by `test_youtube_plugin_spec_passes` in crates/plugin-runtime/tests/spec_runner.rs) | verified | 8b8457e |
| AC-13 | "AC-13 shows the selector, preselected with the global setting, …", "AC-13 shows no selector …", "AC-13 asks in parts of at most 1 000 links …" (web-ui/test/mediaQuality.dom.test.ts); server side in `ac06_the_plugin_list_reports_media_option_support` (crates/server/tests/media_quality_tests.rs) | verified | 15d3dc8 |
| AC-14 | "AC-14 sends the chosen quality for every link of the add", "AC-14 sends no quality while the selector is hidden" (web-ui/test/mediaQuality.dom.test.ts) | verified | 15d3dc8 |
| AC-15 | "AC-15 names the setting and the values in German" (web-ui/test/mediaQuality.dom.test.ts); every literal key in both languages: web-ui/test/i18nKeys.test.ts | verified | 15d3dc8 |
| AC-16 | `ac12_ac16_a_failing_link_queues_nothing_and_the_others_are_queued` (crates/server/tests/media_quality_tests.rs); "AC-16: no format with sound fails instead of a silent video" (plugins/extractors/youtube/plugin.spec.ts, run by `test_youtube_plugin_spec_passes` in crates/plugin-runtime/tests/spec_runner.rs) | verified | 8b8457e |

## Summary

> Completed: 2026-12-14

- A global quality setting `[media] quality` (Best, 720p, 480p, 360p, Audio only; default Best) under Settings ▸ Downloads, validated on `PUT /api/v1/config`.
- Plugins get the media options `{ maxResolution, audioOnly }` as the second argument of `resolve` within host API 1; `mediaOptions: true` declares support, reported as `media_options` by `GET /api/v1/plugins` and `POST /api/v1/plugins/suggest`.
- `POST /api/v1/downloads` and `/downloads/batch` take an optional `quality`; adds without one use the global setting as it stood when the request arrived.
- The YouTube plugin (1.2.0) picks the best format with sound within the limit, or the original audio track, and fails instead of falling back to a silent video.
- The add dialog shows a quality selector, preselected with the global setting, while a link's plugin supports the options.

## Decisions

- 2026-12-14: Two specs instead of one — quality choice and audio only here,
  merging separate streams with ffmpeg in `youtube-merge`. Reason: the user's
  choice; the first part is useful on its own and needs no new dependency.
- 2026-12-14: Neutral media options (`maxResolution`, `audioOnly`) instead of
  YouTube-specific ones, so other video plugins can use them. Reason: the
  user's choice.
- 2026-12-14: The selector appears only for links a supporting plugin
  handles. Reason: the user's choice.
- 2026-12-14: A missing resolution falls back to the next lower one; when
  every format is above the limit, to the lowest of them, i.e. the one
  nearest the limit. Reason: the user's choice; the limit is a ceiling, so
  the nearest format below it is closest to what was asked, and when nothing
  is below it, the nearest one above it is.
- 2026-12-14: No silent video-only fallback any more (AC-16). Reason: the
  user's choice; a file without sound is noticed only after the download.
- 2026-12-14 (build): An invalid `PUT /api/v1/config` body now answers 400
  instead of axum's 422 for every parse failure, not only the quality: one
  rejection path is simpler than special-casing one field, and 400 is what
  the other config checks answer.
- 2026-12-14 (build): The add dialog learns whether a link's plugin supports
  the options from a new `media_options` flag in the answer of
  `POST /api/v1/plugins/suggest` (list form), which the dialog already calls
  for the same links; the server answers with the plugin it would resolve
  each link with.
- 2026-12-14 (build): "Original track" means the audio formats YouTube
  marks with `audioTrack.audioIsDefault: true`; when no format carries the
  mark (most videos have one track), every audio stream counts. Reason: it is
  the only marker the player answer carries.
- 2026-12-14 (build): The YouTube plugin's version goes to 1.2.0 (new
  behaviour, new export), so installed copies update through the registry.
- 2026-12-14 (build): The add dialog asks the server with a lookup of its
  own (same debounce as the plugin suggestions) instead of sharing the
  suggestion cards' request, so the cards' component stays unchanged; the
  quality select uses `value` + `onchange` rather than `bind:value`, which
  happy-dom cannot drive (it has no `:checked` for options).
- 2026-12-14 (build): Not checked against the real YouTube: this build
  environment gets 403 from YouTube. The selection is proven on recorded
  player answers (AC-09 to AC-12, AC-16).
- 2026-12-14 (build, verification round 1): A batch without a quality now
  reads the global setting once, when the request arrives, instead of once
  per link; a setting saved while a long batch resolves no longer reaches
  its remaining links (AC-07). The add dialog sends no quality when it could
  not read the global setting and the user chose nothing, so the server's
  setting applies instead of an assumed Best.
- 2026-12-14 (build, verification round 1): The test that a failing link
  leaves the other links of a batch queued (AC-12, AC-16) was green at once:
  the batch handler already reported per-link errors; the test only proves
  it.
- 2026-12-14 (build, verification round 2): The add dialog asks whether a
  link's plugin supports the options in parts of at most 1 000 links (the
  limit of `POST /plugins/suggest`), so a longer list still shows the
  selector (AC-13). A server test now goes through the real plugin resolver
  with an echo plugin, so a break between server and plugin shows (AC-07).
- 2026-12-14 (build, verification round 2): Direct downloads without a
  server (`krake <URL>`, `krake get`) resolve with Best: they have no
  server and no global setting. "The CLI" in AC-07 means `krake add`: on a
  paired server it goes through the REST add (global setting); without a
  paired server it queues into a local coordinator that has no plugin
  resolvers, so no resolve and no media options are involved (as before this
  spec).
