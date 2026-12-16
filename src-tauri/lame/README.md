# LAME 4.0

`libmp3lame/`, `include/`, `COPYING` and `LICENSE` are unmodified files from the official
[LAME 4.0 release](https://downloads.sourceforge.net/project/lame/lame/4.0/lame-4.0.tar.gz)
(SHA-256 `3df5124d5ad3a98312ffd7ba6a9b36230e4f8a3e66d3ce0f425e336c32d216eb`). Files Aulo does not
build (decoder interface, assembly, build scripts) are left out. `config.h` is Aulo's.

Most of LAME is under the GNU Library General Public License, version 2 or later (`COPYING`);
`gain_analysis.c` and `.h` are under the GNU Lesser General Public License, version 2.1 or later
(`COPYING.LGPL-2.1`, the text from gnu.org, which LAME's release leaves out). Aulo distributes the
library under version 2.1. To keep it replaceable, `build.rs` compiles it into a library of its own, which ships in the app as
`lame/libmp3lame.dylib` or `lame/mp3lame.dll`, and `src/lame.rs` loads it when an MP3 is made.
Any build of LAME with the same interface works in its place.
