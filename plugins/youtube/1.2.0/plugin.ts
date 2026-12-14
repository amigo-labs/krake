/// <reference path="../../types/krake.d.ts" />

function extractVideoId(url: string): string | null {
    let m = krake.regexMatch("[?&]v=([a-zA-Z0-9_-]{11})", url);
    if (m) return m;
    m = krake.regexMatch("youtu\\.be/([a-zA-Z0-9_-]{11})", url);
    if (m) return m;
    m = krake.regexMatch("/(?:embed|shorts|v)/([a-zA-Z0-9_-]{11})", url);
    return m;
}

// YouTube's player API occasionally returns HTML (e.g. consent pages or
// region-blocked stub responses) on the JSON endpoint. Surface that as a
// plugin-level error rather than a raw SyntaxError from JSON.parse.
function parseApiJson(body: string, label: string): any {
    try {
        return JSON.parse(body);
    } catch (e) {
        throw new Error("YouTube " + label + " returned invalid JSON: " + (e as Error).message);
    }
}

// --- Stream selection (docs/specs/youtube-quality.md) ---

interface Picked {
    url: string;
    size: number | null;
    mime: string;
    ext: string;
    label: string;
}

function mimeOf(fmt: any): string {
    return String(fmt.mimeType || "").split(";")[0].trim();
}

function sizeOf(fmt: any): number | null {
    return fmt.contentLength ? parseInt(fmt.contentLength) : null;
}

function bitrateOf(fmt: any): number {
    return typeof fmt.bitrate === "number" ? fmt.bitrate : 0;
}

/** The number before the "p" of the quality label ("720p60" = 720), else
 *  the shorter edge; null when the format names neither. */
function resolutionOf(fmt: any): number | null {
    const label = krake.regexMatch("^(\\d+)p", String(fmt.qualityLabel || ""));
    if (label) return parseInt(label);
    if (fmt.width && fmt.height) return Math.min(fmt.width, fmt.height);
    return null;
}

/** The format with picture and sound for `maxResolution`: the highest at or
 *  below it, else the lowest above it; ties go to the higher bitrate. */
function pickVideo(formats: any[], maxResolution: number | null): Picked {
    const candidates = formats
        .filter((f) => f.url && mimeOf(f).indexOf("video/") === 0 && resolutionOf(f) !== null)
        .map((f) => ({ fmt: f, res: resolutionOf(f) as number }));
    if (candidates.length === 0) {
        throw new Error("YouTube offers no format with sound for this video");
    }
    const better = (a: { fmt: any; res: number }, b: { fmt: any; res: number }) =>
        a.res !== b.res ? a.res > b.res : bitrateOf(a.fmt) > bitrateOf(b.fmt);
    const within = candidates.filter((c) => maxResolution === null || c.res <= maxResolution);
    let chosen: { fmt: any; res: number };
    if (within.length > 0) {
        chosen = within.reduce((best, c) => (better(c, best) ? c : best));
    } else {
        const lowest = Math.min(...candidates.map((c) => c.res));
        chosen = candidates
            .filter((c) => c.res === lowest)
            .reduce((best, c) => (bitrateOf(c.fmt) > bitrateOf(best.fmt) ? c : best));
    }
    const mime = mimeOf(chosen.fmt);
    return {
        url: chosen.fmt.url,
        size: sizeOf(chosen.fmt),
        mime: mime,
        ext: mime.indexOf("webm") >= 0 ? "webm" : "mp4",
        label: chosen.fmt.qualityLabel || chosen.res + "p",
    };
}

/** The audio-only stream with the highest bitrate, of the original track
 *  when YouTube marks one. */
function pickAudio(adaptive: any[]): Picked {
    let streams = adaptive.filter((f) => f.url && (mimeOf(f) === "audio/mp4" || mimeOf(f) === "audio/webm"));
    const original = streams.filter((f) => f.audioTrack && f.audioTrack.audioIsDefault === true);
    if (original.length > 0) streams = original;
    if (streams.length === 0) {
        throw new Error("YouTube offers no audio-only stream for this video");
    }
    const chosen = streams.reduce((best, f) => (bitrateOf(f) > bitrateOf(best) ? f : best));
    const mime = mimeOf(chosen);
    return {
        url: chosen.url,
        size: sizeOf(chosen),
        mime: mime,
        ext: mime === "audio/mp4" ? "m4a" : "webm",
        label: "audio " + Math.round(bitrateOf(chosen) / 1000) + " kbit/s",
    };
}

module.exports = {
    id: "youtube",
    name: "YouTube",
    version: "1.2.0",
    apiVersion: 1,
    permissions: { domains: ["www.youtube.com"] },
    mediaOptions: true,
    description: "Download videos from YouTube",
    author: "amigo-labs",
    urlPattern: "https?://(www\\.)?(youtube\\.com/(watch|shorts|embed)|youtu\\.be/)",

    resolve(url: string, options?: MediaOptions): DownloadPackage {
        const videoId = extractVideoId(url);
        if (!videoId) throw new Error("Could not extract video ID from URL");

        krake.logInfo("Resolving YouTube video: " + videoId);

        const body = JSON.stringify({
            videoId: videoId,
            context: {
                client: {
                    clientName: "ANDROID_VR",
                    clientVersion: "1.65.10",
                    deviceMake: "Oculus",
                    deviceModel: "Quest 3",
                    androidSdkVersion: 32,
                    osName: "Android",
                    osVersion: "12L",
                    hl: "en",
                    gl: "US",
                },
            },
        });

        const resp = krake.httpPost(
            "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
            body,
            "application/json"
        );

        if (resp.status !== 200) {
            throw new Error("YouTube API returned status " + resp.status);
        }

        const data = parseApiJson(resp.body, "youtubei/v1/player");

        // YouTube says why a video cannot be played (private, removed, age
        // or bot check, region). Report that instead of a missing title.
        const status = krake.traverse(data, "playabilityStatus.status") as string | null;
        const reason = krake.traverse(data, "playabilityStatus.reason") as string | null;
        const formats = krake.traverse(data, "streamingData.formats") as any[] | null;
        const adaptive = krake.traverse(data, "streamingData.adaptiveFormats") as any[] | null;
        krake.logInfo(
            "Player answer: status " + (status || "none") +
            (reason ? " (" + reason + ")" : "") +
            ", " + (formats ? formats.length : 0) + " combined and " +
            (adaptive ? adaptive.length : 0) + " adaptive formats"
        );
        if (status && status !== "OK") {
            throw new Error("YouTube refused the video: " + (reason || status));
        }

        const title = krake.traverse(data, "videoDetails.title") as string | null;
        if (!title) throw new Error("YouTube sent no video details");

        const download = options && options.audioOnly
            ? pickAudio(adaptive || [])
            : pickVideo(formats || [], options ? options.maxResolution : null);

        krake.logInfo("Selected: " + download.label + " (" + download.mime + ")");
        const filename = krake.sanitizeFilename(title) + "." + download.ext;

        return {
            name: title,
            downloads: [{
                url: download.url,
                filename: filename,
                filesize: download.size,
                chunks_supported: false,
                max_chunks: null,
                headers: null,
                cookies: null,
                wait_seconds: null,
                mirrors: [],
            }],
        };
    },

    checkOnline(url: string): "online" | "offline" | "unknown" {
        const videoId = extractVideoId(url);
        if (!videoId) return "unknown";

        // Percent-encode the nested watch URL so its own `?v=…` query does not
        // merge into the outer oembed query (which would bind `&format=json` to
        // the wrong URL). YouTube tolerates the un-encoded form, but it is
        // still a malformed URL.
        const watchUrl = encodeURIComponent("https://www.youtube.com/watch?v=" + videoId);
        const resp = krake.httpGet(
            "https://www.youtube.com/oembed?url=" + watchUrl + "&format=json"
        );

        if (resp.status === 200) return "online";
        if (resp.status === 404 || resp.status === 401) return "offline";
        return "unknown";
    },
} satisfies KrakePlugin;
