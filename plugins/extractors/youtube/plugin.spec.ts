/// <reference path="../types/krake.d.ts" />

const plugin = module.exports;

test("has required metadata", () => {
    assertEqual(plugin.id, "youtube");
    assertEqual(plugin.name, "YouTube");
    assertNotNull(plugin.version);
    assertNotNull(plugin.urlPattern);
});

test("urlPattern matches youtube URLs", () => {
    const re = new RegExp(plugin.urlPattern);
    assert(re.test("https://www.youtube.com/watch?v=dQw4w9WgXcQ"), "watch URL");
    assert(re.test("https://youtube.com/shorts/abc12345678"), "shorts URL");
    assert(re.test("https://youtu.be/dQw4w9WgXcQ"), "short URL");
    assert(!re.test("https://example.com/video"), "should not match non-youtube");
});

test("has resolve function", () => {
    assertEqual(typeof plugin.resolve, "function");
});

test("has checkOnline function", () => {
    assertEqual(typeof plugin.checkOnline, "function");
});

// --- Offline tests: krake.httpPost is replaced with a recorded answer ---

function withPlayerAnswer(answer: any, run: () => void): void {
    const real = krake.httpPost;
    krake.httpPost = () => ({ status: 200, body: JSON.stringify(answer), headers: {} });
    try {
        run();
    } finally {
        krake.httpPost = real;
    }
}

function resolveError(answer: any): string {
    let message = "";
    withPlayerAnswer(answer, () => {
        try {
            plugin.resolve("https://www.youtube.com/watch?v=nSn8cFxg6_8");
        } catch (e) {
            message = (e as Error).message;
        }
    });
    return message;
}

test("resolve reports YouTube's reason when the video is refused", () => {
    const message = resolveError({
        playabilityStatus: { status: "LOGIN_REQUIRED", reason: "Sign in to confirm you're not a bot" },
    });
    assertEqual(message, "YouTube refused the video: Sign in to confirm you're not a bot");
});

test("resolve reports the status when YouTube gives no reason", () => {
    const message = resolveError({ playabilityStatus: { status: "UNPLAYABLE" } });
    assertEqual(message, "YouTube refused the video: UNPLAYABLE");
});

test("resolve picks the best combined format of a playable video", () => {
    withPlayerAnswer({
        playabilityStatus: { status: "OK" },
        videoDetails: { title: "Clip" },
        streamingData: {
            formats: [
                { url: "https://cdn.test/360", height: 360, qualityLabel: "360p", mimeType: "video/mp4; codecs=x" },
                { url: "https://cdn.test/720", height: 720, qualityLabel: "720p", mimeType: "video/mp4; codecs=x", contentLength: "42" },
            ],
        },
    }, () => {
        const result = plugin.resolve("https://www.youtube.com/watch?v=nSn8cFxg6_8");
        assertEqual(result.name, "Clip");
        assertEqual(result.downloads[0].url, "https://cdn.test/720");
        assertEqual(result.downloads[0].filename, "Clip.mp4");
        assertEqual(result.downloads[0].filesize, 42);
    });
});

// --- Quality selection (docs/specs/youtube-quality.md) ---

const VIDEO = "https://www.youtube.com/watch?v=nSn8cFxg6_8";

function playable(formats: any[], adaptive: any[] = []): any {
    return {
        playabilityStatus: { status: "OK" },
        videoDetails: { title: "Clip" },
        streamingData: { formats: formats, adaptiveFormats: adaptive },
    };
}

function combined(id: string, label: string | null, extra: any = {}): any {
    const f: any = { url: "https://cdn.test/" + id, mimeType: "video/mp4; codecs=x", ...extra };
    if (label) f.qualityLabel = label;
    return f;
}

function picked(answer: any, options: MediaOptions | undefined): DownloadInfo {
    let result: DownloadPackage | null = null;
    withPlayerAnswer(answer, () => {
        result = plugin.resolve(VIDEO, options);
    });
    return result!.downloads[0];
}

function failure(answer: any, options: MediaOptions): string {
    let message = "";
    withPlayerAnswer(answer, () => {
        try {
            plugin.resolve(VIDEO, options);
        } catch (e) {
            message = (e as Error).message;
        }
    });
    return message;
}

const BEST: MediaOptions = { maxResolution: null, audioOnly: false };
const AUDIO: MediaOptions = { maxResolution: null, audioOnly: true };
const cap = (n: number): MediaOptions => ({ maxResolution: n, audioOnly: false });

test("AC-06: declares support for the media options", () => {
    assertEqual(plugin.mediaOptions, true);
});

test("AC-09: Best picks the highest format with sound", () => {
    const formats = [combined("360", "360p"), combined("720", "720p"), combined("480", "480p")];
    assertEqual(picked(playable(formats), BEST).url, "https://cdn.test/720");
    // No options at all (an older host) is Best.
    assertEqual(picked(playable(formats), undefined).url, "https://cdn.test/720");
});

test("AC-10: a limit picks the highest format at or below it", () => {
    const formats = [combined("360", "360p"), combined("720", "720p")];
    assertEqual(picked(playable(formats), cap(480)).url, "https://cdn.test/360");
    assertEqual(picked(playable(formats), cap(720)).url, "https://cdn.test/720");
});

test("AC-10: when every format is above the limit, the lowest one", () => {
    const formats = [combined("1080", "1080p"), combined("720", "720p")];
    assertEqual(picked(playable(formats), cap(360)).url, "https://cdn.test/720");
});

test("AC-10: resolution is the quality label's number, else the shorter edge", () => {
    // A vertical Short: "360p" at 360x640 counts as 360, not 640.
    const vertical = [
        combined("v360", "360p", { width: 360, height: 640 }),
        combined("v720", "720p60", { width: 720, height: 1280 }),
    ];
    assertEqual(picked(playable(vertical), cap(480)).url, "https://cdn.test/v360");
    assertEqual(picked(playable(vertical), cap(720)).url, "https://cdn.test/v720");
    // "720p HDR" counts as 720.
    assertEqual(
        picked(playable([combined("hdr", "720p HDR"), combined("480", "480p")]), cap(720)).url,
        "https://cdn.test/hdr"
    );
    // Without a label: the smaller of width and height.
    const unlabelled = [
        combined("w360", null, { width: 640, height: 360 }),
        combined("w720", null, { width: 1280, height: 720 }),
    ];
    assertEqual(picked(playable(unlabelled), cap(480)).url, "https://cdn.test/w360");
    // Neither label nor size: not considered.
    const unknown = [combined("none", null), combined("360", "360p")];
    assertEqual(picked(playable(unknown), BEST).url, "https://cdn.test/360");
});

test("AC-10: equal resolutions go to the higher bitrate", () => {
    const formats = [
        combined("low", "360p", { bitrate: 300000 }),
        combined("high", "360p", { bitrate: 600000 }),
        combined("mid", "360p", { bitrate: 450000 }),
    ];
    assertEqual(picked(playable(formats), BEST).url, "https://cdn.test/high");
});

function audio(id: string, mime: string, bitrate: number, track: any = null): any {
    const f: any = { url: "https://cdn.test/" + id, mimeType: mime + "; codecs=x", bitrate: bitrate, contentLength: "9" };
    if (track) f.audioTrack = track;
    return f;
}

test("AC-11: audio only picks the audio stream with the highest bitrate", () => {
    const adaptive = [
        { url: "https://cdn.test/video", mimeType: "video/mp4; codecs=x", qualityLabel: "1080p", bitrate: 9000000 },
        audio("m4a", "audio/mp4", 130000),
        audio("opus", "audio/webm", 160000),
    ];
    const dl = picked(playable([combined("360", "360p")], adaptive), AUDIO);
    assertEqual(dl.url, "https://cdn.test/opus");
    assertEqual(dl.filename, "Clip.webm");
    assertEqual(dl.filesize, 9);

    const m4a = picked(playable([], [audio("m4a", "audio/mp4", 130000), audio("other", "audio/ogg", 999999)]), AUDIO);
    assertEqual(m4a.url, "https://cdn.test/m4a");
    assertEqual(m4a.filename, "Clip.m4a");
});

test("AC-11: audio only keeps to the original track", () => {
    const adaptive = [
        audio("dub", "audio/mp4", 250000, { displayName: "German", audioIsDefault: false }),
        audio("orig", "audio/mp4", 130000, { displayName: "English original", audioIsDefault: true }),
        audio("desc", "audio/webm", 300000, { displayName: "English descriptive", audioIsDefault: false }),
    ];
    assertEqual(picked(playable([], adaptive), AUDIO).url, "https://cdn.test/orig");
});

test("AC-12: audio only without an audio stream fails", () => {
    const message = failure(playable([combined("360", "360p")]), AUDIO);
    assertEqual(message, "YouTube offers no audio-only stream for this video");
});

test("AC-16: no format with sound fails instead of a silent video", () => {
    const adaptive = [{ url: "https://cdn.test/video", mimeType: "video/mp4; codecs=x", qualityLabel: "1080p" }];
    assertEqual(failure(playable([], adaptive), BEST), "YouTube offers no format with sound for this video");
    assertEqual(failure(playable([], adaptive), cap(480)), "YouTube offers no format with sound for this video");
});

// --- Integration tests (require network access to YouTube) ---
// These skip automatically when YouTube is unreachable (CI, firewalled envs).

function requireYouTube(): void {
    try {
        const resp = krake.httpGet("https://www.youtube.com/oembed?url=https://www.youtube.com/watch?v=aqz-KE-bpKQ&format=json");
        if (resp.status !== 200) skip("YouTube not reachable (status " + resp.status + ")");
    } catch (e) {
        skip("YouTube not reachable: " + e);
    }
}

test("resolve returns valid DownloadPackage for known video", () => {
    requireYouTube();

    // Big Buck Bunny trailer — Creative Commons, stable URL
    const result = plugin.resolve("https://www.youtube.com/watch?v=aqz-KE-bpKQ");

    assertNotNull(result, "resolve should return a result");
    assertNotNull(result.name, "package should have a name");
    assert(result.name.length > 0, "name should not be empty");

    assertNotNull(result.downloads, "package should have downloads");
    assert(result.downloads.length > 0, "should have at least one download");

    const dl = result.downloads[0];
    assertNotNull(dl.url, "download should have a URL");
    assert(dl.url.indexOf("http") === 0, "URL should start with http");
    assertNotNull(dl.filename, "download should have a filename");
    assert(
        dl.filename.indexOf(".mp4") >= 0 || dl.filename.indexOf(".webm") >= 0,
        "filename should have video extension"
    );
});

test("resolve works with short URL format", () => {
    requireYouTube();

    const result = plugin.resolve("https://youtu.be/aqz-KE-bpKQ");

    assertNotNull(result, "resolve should return a result");
    assert(result.downloads.length > 0, "should have downloads");
    assert(result.downloads[0].url.indexOf("http") === 0, "URL should be valid");
});

test("resolve throws on invalid video ID", () => {
    requireYouTube();

    let threw = false;
    try {
        plugin.resolve("https://www.youtube.com/watch?v=XXXXXXXXXXX");
    } catch (e) {
        threw = true;
    }
    // Invalid/nonexistent video should throw (no streams or playability error)
    assert(threw, "resolve should throw for invalid video ID");
});

test("checkOnline returns online for known video", () => {
    requireYouTube();

    const status = plugin.checkOnline("https://www.youtube.com/watch?v=aqz-KE-bpKQ");
    assertEqual(status, "online", "Big Buck Bunny should be online");
});

test("checkOnline returns offline for nonexistent video", () => {
    requireYouTube();

    const status = plugin.checkOnline("https://www.youtube.com/watch?v=XXXXXXXXXXX");
    // Nonexistent video should be offline or unknown, but not online
    assert(status !== "online", "nonexistent video should not be online");
});
