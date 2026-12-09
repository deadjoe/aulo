import { useContext, useId, useMemo, useState } from "react";
import { coverSvg } from "../lib/cover";
import { chooseCover } from "../lib/covers/recipe";
import { canDrawCovers, coverUrl } from "../lib/covers/render";
import { CoverContext } from "../lib/covers/useCovers";
import { displayTitle, savedCoverUrl, type Song } from "../lib/songs";
import LiveCover from "./LiveCover";

/** How many pixels each size draws, for sharp covers on Retina screens. */
const PIXELS = { sm: 128, md: 192, lg: 640 } as const;

/**
 * A song's cover: its saved picture when it has one, otherwise drawn now from its
 * recipe (see lib/covers). Without WebGL, the simple vector cover (lib/cover.ts).
 * `titled` writes the title on it when Settings › Song titles on covers is on.
 * The large cover of a song (its page) moves; see LiveCover.
 */
export default function CoverArt({
  id,
  style,
  size = "md",
  song,
  titled = false,
}: {
  id: string;
  style: string;
  size?: "sm" | "md" | "lg";
  song?: Song;
  titled?: boolean;
}) {
  const key = useId();
  const covers = useContext(CoverContext);
  const planned = song ? covers.recipes.get(song.id) : undefined;
  const saved = song ? savedCoverUrl(song, size !== "lg") : null;
  const [broken, setBroken] = useState<string | null>(null);
  const useSaved = saved !== null && broken !== saved;
  const recipe = useMemo(
    () => planned ?? chooseCover(id, style, []),
    [planned, id, style],
  );
  const drawn = useMemo(
    () => (useSaved ? null : coverUrl(recipe, PIXELS[size])),
    [useSaved, recipe, size],
  );
  const moving = size === "lg" && !!song && canDrawCovers();
  const title =
    titled && covers.titles && song ? displayTitle(song.request) : null;
  return (
    <span className={`cover cover-${size}`} aria-hidden="true">
      {useSaved ? (
        <img
          src={saved}
          alt=""
          draggable={false}
          onError={() => setBroken(saved)}
        />
      ) : drawn ? (
        <img src={drawn} alt="" draggable={false} />
      ) : (
        <span
          className="cover-vector"
          // Markup built only from numbers derived from the id and style; see coverSvg.
          dangerouslySetInnerHTML={{ __html: coverSvg(id, style, key) }}
        />
      )}
      {moving && song && (
        <LiveCover
          recipe={recipe}
          songId={song.id}
          live={song.state === "completed" && !!song.audioPath}
        />
      )}
      {title && <span className="cover-title">{title}</span>}
    </span>
  );
}
