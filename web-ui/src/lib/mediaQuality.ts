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
