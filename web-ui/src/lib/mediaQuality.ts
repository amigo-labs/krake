// The quality setting for video plugins (spec youtube-quality): its names
// are those of the API and the configuration file.

export const MEDIA_QUALITIES = ["best", "720p", "480p", "360p", "audio"] as const;

export type MediaQualityName = (typeof MEDIA_QUALITIES)[number];

/** `value` when it is one of the names, else Best. */
export function mediaQualityOr(value: unknown): MediaQualityName {
  return (MEDIA_QUALITIES as readonly unknown[]).includes(value)
    ? (value as MediaQualityName)
    : "best";
}

/** Most links one `POST /plugins/suggest` may carry; the server refuses more. */
export const MEDIA_LOOKUP_LIMIT = 1000;

/** Whether any of `urls` is handled by a plugin that honours the media
 *  options, asked in parts the server accepts (AC-13). Stops at the first
 *  part that says yes. */
export async function anySupportsMediaOptions(
  urls: string[],
  check: (part: string[]) => Promise<boolean>,
): Promise<boolean> {
  for (let i = 0; i < urls.length; i += MEDIA_LOOKUP_LIMIT) {
    if (await check(urls.slice(i, i + MEDIA_LOOKUP_LIMIT))) return true;
  }
  return false;
}
