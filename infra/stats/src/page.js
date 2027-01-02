// The stats page's HTML and styles; src/app.js fills in its words (src/text.js) and
// draws it from /api/summary.
// Colors follow Aulo's own dark palette. The two data colors (orange, blue) pass the
// dataviz palette check on the card surface #1a1d19: lightness band, chroma, color
// vision deficiency separation and 3:1 contrast.

export const PAGE = `<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex, nofollow">
<title>Aulo · Usage</title>
<style>
:root {
  color-scheme: dark;
  --page: #121411;
  --card: #1a1d19;
  --raised: #232721;
  --line: #2b302a;
  --axis: #474c45;
  --text: #f3f1ea;
  --soft: #c9ccc2;
  --muted: #8f9489;
  --accent: #f2b89c;
  --series-1: #e76624;
  --series-2: #338ced;
  --good: #53c556;
  --bad: #eb6263;
}
* { box-sizing: border-box; margin: 0; }
body {
  background: var(--page);
  color: var(--text);
  font: 14px/1.5 system-ui, -apple-system, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif;
  padding: 32px clamp(16px, 4vw, 48px) 64px;
}
header.top {
  display: flex; flex-wrap: wrap; gap: 16px; align-items: flex-end;
  justify-content: space-between; margin-bottom: 28px;
}
h1 { font-size: 26px; font-weight: 700; letter-spacing: -0.01em; }
h1 span { color: var(--accent); }
h1 span.plain { color: var(--text); }
.sub { color: var(--muted); font-size: 13px; margin-top: 4px; max-width: 640px; }
.controls { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
.periods { display: flex; gap: 4px; background: var(--card); padding: 4px; border-radius: 999px; }
.controls > button, .controls > a {
  border: 0; background: var(--card); color: var(--soft); font: inherit; font-size: 13px;
  padding: 10px 14px; border-radius: 999px; cursor: pointer; text-decoration: none;
}
.controls > button:hover, .controls > a:hover { background: var(--raised); color: var(--text); }
.periods button {
  border: 0; background: none; color: var(--soft); font: inherit; font-size: 13px;
  padding: 6px 14px; border-radius: 999px; cursor: pointer;
}
.periods button:hover { background: var(--raised); }
.periods button[aria-pressed="true"] { background: var(--accent); color: #2a1c16; font-weight: 600; }
h2 { font-size: 15px; font-weight: 650; margin: 36px 0 12px; }
h2 small { color: var(--muted); font-weight: 400; font-size: 13px; margin-left: 8px; }
.tiles { display: grid; grid-template-columns: repeat(auto-fit, minmax(160px, 1fr)); gap: 12px; }
.tile { background: var(--card); border-radius: 18px; padding: 16px 18px; }
.tile .label { color: var(--soft); font-size: 13px; }
.tile .value { font-size: 32px; font-weight: 700; letter-spacing: -0.02em; margin-top: 2px; }
.tile .note { color: var(--muted); font-size: 12px; margin-top: 2px; }
.grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: 12px; }
.card { background: var(--card); border-radius: 18px; padding: 16px 18px 14px; min-width: 0; }
.card.wide { grid-column: 1 / -1; }
.card h3 { font-size: 14px; font-weight: 600; }
.card .help { color: var(--muted); font-size: 12px; margin: 2px 0 12px; }
.legend { display: flex; gap: 16px; font-size: 12px; color: var(--soft); margin-bottom: 6px; }
.legend i { display: inline-block; width: 10px; height: 10px; border-radius: 3px; margin-right: 6px; vertical-align: -1px; }
svg { display: block; width: 100%; overflow: visible; }
svg text { fill: var(--muted); font-size: 11px; font-variant-numeric: tabular-nums; }
.bars { display: grid; gap: 10px; }
.bar {
  display: grid; grid-template-columns: 1fr auto; grid-template-areas: "name num" "track track";
  column-gap: 10px; row-gap: 4px; align-items: baseline; font-size: 13px;
}
.bar .name { grid-area: name; color: var(--soft); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.bar .num { grid-area: num; }
.bar .track { grid-area: track; height: 8px; border-radius: 4px; background: var(--raised); overflow: hidden; }
.bar .fill { height: 100%; border-radius: 4px; background: var(--series-1); min-width: 2px; }
.bar .num { color: var(--text); font-variant-numeric: tabular-nums; text-align: right; }
.bar .num span { color: var(--muted); margin-left: 6px; }
.empty { color: var(--muted); font-size: 13px; padding: 8px 0; }
table { width: 100%; border-collapse: collapse; font-size: 13px; font-variant-numeric: tabular-nums; }
th { text-align: left; color: var(--muted); font-weight: 500; padding: 6px 8px; border-bottom: 1px solid var(--line); }
td { padding: 7px 8px; border-bottom: 1px solid var(--line); color: var(--soft); }
td.n, th.n { text-align: right; }
td .warn { color: var(--bad); }
details.data { margin-top: 10px; font-size: 12px; color: var(--muted); }
details.data summary { cursor: pointer; }
details.data table { margin-top: 8px; }
.tip {
  position: fixed; pointer-events: none; z-index: 10; background: #0b0c0a; color: var(--text);
  border: 1px solid var(--line); border-radius: 10px; padding: 8px 10px; font-size: 12px;
  box-shadow: 0 8px 24px rgba(0,0,0,.4); display: none; white-space: nowrap;
}
.tip b { display: block; margin-bottom: 2px; }
.tip i { display: inline-block; width: 8px; height: 8px; border-radius: 2px; margin-right: 6px; }
.status { color: var(--muted); padding: 40px 0; }
.foot { color: var(--muted); font-size: 12px; margin-top: 40px; max-width: 760px; }
main { max-width: 1400px; }
header.top { max-width: 1400px; }
</style>
</head>
<body>
<header class="top">
  <div>
    <h1><span>Aulo</span> <span id="title" class="plain"></span></h1>
    <p class="sub" id="intro"></p>
  </div>
  <div class="controls">
    <div class="periods" role="group">
      <button data-days="7"></button>
      <button data-days="30"></button>
      <button data-days="90"></button>
      <button data-days="365"></button>
    </div>
    <button id="lang" type="button"></button>
    <a id="export" href="/api/summary?days=30&amp;download=1"></a>
  </div>
</header>
<main id="main"><p class="status">…</p></main>
<div class="tip" id="tip" role="tooltip"></div>
<script src="/app.js"></script>
</body>
</html>
`;
