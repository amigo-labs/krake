// @vitest-environment happy-dom
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { flushSync, mount, unmount } from "svelte";

// Spec youtube-quality: the quality setting (AC-02) and the add dialog's
// quality selector (AC-13, AC-14).

const api = vi.hoisted(() => ({
  suggestPlugins: vi.fn(),
  checkMediaOptions: vi.fn(),
  getConfig: vi.fn(),
  addBatch: vi.fn(),
}));
vi.mock("../src/lib/api", async (orig) => ({ ...(await orig<object>()), ...api }));

import AddPanel from "../src/components/AddPanel.svelte";
import SettingsDownloads from "../src/components/settings/SettingsDownloads.svelte";
import { locale } from "../src/lib/i18n";
import { toasts } from "../src/lib/toast";
import type { AppConfig } from "../src/lib/api";

let app: ReturnType<typeof mount> | null = null;

beforeEach(() => {
  locale.set("en");
  toasts.set([]);
  for (const fn of Object.values(api)) fn.mockReset();
  api.suggestPlugins.mockResolvedValue([]);
  api.addBatch.mockResolvedValue({ ids: ["1"], errors: [] });
});

afterEach(() => {
  if (app) unmount(app);
  app = null;
  document.body.innerHTML = "";
});

const selector = () => document.querySelector<HTMLSelectElement>('select[name="quality"]');

/** Choose `value` the way a user does: the option becomes the selected one. */
function choose(select: HTMLSelectElement, value: string) {
  for (const option of select.options) option.selected = option.value === value;
  select.dispatchEvent(new Event("change", { bubbles: true }));
  flushSync();
}

function openPanel(text: string) {
  app = mount(AddPanel, { target: document.body });
  flushSync();
  const field = document.querySelector("textarea")!;
  field.value = text;
  field.dispatchEvent(new Event("input"));
  flushSync();
}

function submit() {
  const button = [...document.querySelectorAll("button")].find(
    (b) => b.textContent?.trim() === "Add Download",
  )!;
  button.click();
}

describe("add dialog quality selector", () => {
  it("AC-13 shows the selector, preselected with the global setting, for links of a supporting plugin", async () => {
    api.getConfig.mockResolvedValue({ media: { quality: "480p" } });
    api.checkMediaOptions.mockResolvedValue(true);
    openPanel("https://www.youtube.com/watch?v=aaaaaaaaaaa");

    await vi.waitFor(() => {
      flushSync();
      expect(selector()).not.toBeNull();
      expect(selector()!.value).toBe("480p");
    });
    expect(api.checkMediaOptions).toHaveBeenCalledWith(["https://www.youtube.com/watch?v=aaaaaaaaaaa"]);
    const labels = [...selector()!.options].map((o) => o.textContent?.trim());
    expect(labels).toEqual(["Best", "720p", "480p", "360p", "Audio only"]);
  });

  it("AC-13 shows no selector when no link's plugin supports the options", async () => {
    api.getConfig.mockResolvedValue({ media: { quality: "480p" } });
    api.checkMediaOptions.mockResolvedValue(false);
    openPanel("https://example.com/file.zip");
    await vi.waitFor(() => expect(api.checkMediaOptions).toHaveBeenCalled());
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
    expect(selector()).toBeNull();
  });

  it("AC-14 sends the chosen quality for every link of the add", async () => {
    api.getConfig.mockResolvedValue({ media: { quality: "best" } });
    api.checkMediaOptions.mockResolvedValue(true);
    openPanel("https://www.youtube.com/watch?v=aaaaaaaaaaa\nhttps://example.com/file.zip");
    await vi.waitFor(() => {
      flushSync();
      expect(selector()).not.toBeNull();
    });
    choose(selector()!, "audio");

    submit();
    await vi.waitFor(() => expect(api.addBatch).toHaveBeenCalled());
    expect(api.addBatch).toHaveBeenCalledWith(
      ["https://www.youtube.com/watch?v=aaaaaaaaaaa", "https://example.com/file.zip"],
      "audio",
    );
  });

  it("AC-14 sends no quality while the selector is hidden", async () => {
    api.getConfig.mockResolvedValue({ media: { quality: "360p" } });
    api.checkMediaOptions.mockResolvedValue(false);
    openPanel("https://example.com/file.zip");
    await vi.waitFor(() => expect(api.checkMediaOptions).toHaveBeenCalled());
    submit();
    await vi.waitFor(() => expect(api.addBatch).toHaveBeenCalled());
    expect(api.addBatch).toHaveBeenCalledWith(["https://example.com/file.zip"]);
  });
});

describe("add dialog with a long list", () => {
  it("AC-13 asks in parts of at most 1 000 links and shows the selector for a link in a later part", async () => {
    api.getConfig.mockResolvedValue({ media: { quality: "best" } });
    // The server refuses more than 1 000 links per lookup.
    api.checkMediaOptions.mockImplementation(async (urls: string[]) => {
      if (urls.length > 1000) throw new Error("400");
      return urls.some((u) => new URL(u).hostname === "www.youtube.com");
    });
    const links = Array.from({ length: 1500 }, (_, i) => `https://example.com/f/${i}`);
    links.push("https://www.youtube.com/watch?v=aaaaaaaaaaa");
    openPanel(links.join("\n"));

    await vi.waitFor(() => {
      flushSync();
      expect(selector()).not.toBeNull();
    });
    for (const [urls] of api.checkMediaOptions.mock.calls) expect(urls.length).toBeLessThanOrEqual(1000);
  });
});

describe("add dialog without the global setting", () => {
  it("AC-07 sends no quality when the setting could not be read and nothing was chosen", async () => {
    api.getConfig.mockRejectedValue(new Error("offline"));
    api.checkMediaOptions.mockResolvedValue(true);
    openPanel("https://www.youtube.com/watch?v=aaaaaaaaaaa");
    await vi.waitFor(() => {
      flushSync();
      expect(selector()).not.toBeNull();
    });
    submit();
    await vi.waitFor(() => expect(api.addBatch).toHaveBeenCalled());
    expect(api.addBatch).toHaveBeenCalledWith(["https://www.youtube.com/watch?v=aaaaaaaaaaa"]);
  });
});

describe("quality setting", () => {
  it("AC-02 edits the global quality under Settings > Downloads", () => {
    const config = {
      download_dir: "d",
      max_concurrent_downloads: 3,
      bandwidth: { global_limit: 0 },
      retry: { max_retries: 3, base_delay_secs: 1, max_delay_secs: 60 },
      media: { quality: "720p" },
    } as unknown as AppConfig;
    const onsave = vi.fn();
    app = mount(SettingsDownloads, { target: document.body, props: { config, onsave } });
    flushSync();

    const select = document.querySelector<HTMLSelectElement>('select[name="media-quality"]')!;
    expect(select.value).toBe("720p");
    choose(select, "audio");
    expect((config.media as { quality: string }).quality).toBe("audio");
  });

  it("AC-15 names the setting and the values in German", () => {
    locale.set("de");
    const config = {
      download_dir: "d",
      max_concurrent_downloads: 3,
      bandwidth: { global_limit: 0 },
      retry: { max_retries: 3, base_delay_secs: 1, max_delay_secs: 60 },
      media: { quality: "best" },
    } as unknown as AppConfig;
    app = mount(SettingsDownloads, { target: document.body, props: { config, onsave: vi.fn() } });
    flushSync();
    const select = document.querySelector<HTMLSelectElement>('select[name="media-quality"]')!;
    expect([...select.options].map((o) => o.textContent?.trim())).toEqual([
      "Beste",
      "720p",
      "480p",
      "360p",
      "Nur Audio",
    ]);
    expect(document.body.textContent).toContain("Videoqualität");
  });
});
