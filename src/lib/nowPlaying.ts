/**
 * Where the player is right now, read straight from the audio element, for things
 * that move with the music every frame (the cover on the song page) without making
 * React re-render on every frame.
 */
export interface NowPlaying {
  id: string | null;
  /** Seconds into the song. */
  time: number;
  playing: boolean;
}

let source: (() => NowPlaying) | null = null;

export function setNowPlaying(read: (() => NowPlaying) | null) {
  source = read;
}

export function nowPlaying(): NowPlaying | null {
  return source ? source() : null;
}
