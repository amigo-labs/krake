// @vitest-environment happy-dom
import { describe, it, expect, afterEach } from "vitest";
import { flushSync, mount, unmount } from "svelte";
import DownloadItem from "../src/components/download/DownloadItem.svelte";
import { locale } from "../src/lib/i18n";
import type { Download } from "../src/lib/stores";

// The trash button in the list deletes on the second press. The armed state
// used to show only as a pressed icon, so the first press looked like it did
// nothing; it now reads "Sure?" in the button itself, as in the detail panel.

const download: Download = {
  id: "d1",
  url: "https://example.com/file.bin",
  protocol: "http",
  filename: "file.bin",
  filesize: null,
  status: "failed",
  priority: 0,
  bytes_downloaded: 0,
  speed: 0,
  error: null,
  created_at: "2026-12-14 09:00:00",
};

let app: ReturnType<typeof mount> | null = null;

afterEach(() => {
  if (app) unmount(app);
  app = null;
});

const deleteButton = () =>
  [...document.querySelectorAll("button")].find((b) =>
    b.getAttribute("aria-label")?.includes("file.bin") && /delete/i.test(b.getAttribute("aria-label")!),
  )!;

describe.each(["card", "row"] as const)("delete confirmation (%s)", (variant) => {
  it("shows a visible 'Sure?' after the first press and keeps the focus on it", () => {
    locale.set("en");
    document.body.innerHTML = "";
    app = mount(DownloadItem, { target: document.body, props: { download, variant } });
    flushSync();

    const trash = deleteButton();
    expect(trash.textContent?.trim()).toBe("");
    trash.focus();
    trash.click();
    flushSync();

    const armed = deleteButton();
    expect(armed.textContent?.trim()).toBe("Sure?");
    expect(armed.getAttribute("aria-label")).toBe("Press again to delete file.bin");
    expect(document.activeElement).toBe(armed);
  });
});
