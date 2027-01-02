// The stats page's script, sent as /app.js. `main` runs in the browser with the page's
// words (src/text.js) as its argument: it must not use anything else from this module,
// and is sent as its own source text. It draws /api/summary (src/summary.js).
import { TEXT } from "./text.js";

/* eslint-disable no-var */
function main(TEXT) {
  "use strict";
  var SERIES = ["var(--series-1)", "var(--series-2)"];
  var main = document.getElementById("main");
  var tip = document.getElementById("tip");
  var KEY = "aulo-stats-lang";
  var lang = "zh";
  try {
    lang = localStorage.getItem(KEY) === "en" ? "en" : "zh";
  } catch (e) {
    lang = "zh";
  }
  var T = TEXT[lang];
  var nf = new Intl.NumberFormat(lang === "zh" ? "zh-CN" : "en");
  var regions = null;
  function setRegions() {
    try {
      regions = new Intl.DisplayNames([lang === "zh" ? "zh-CN" : "en"], {
        type: "region",
      });
    } catch (e) {
      regions = null;
    }
  }
  setRegions();

  function el(tag, attrs, children) {
    var node = document.createElement(tag);
    if (attrs) {
      Object.keys(attrs).forEach(function (k) {
        if (k === "text") node.textContent = attrs[k];
        else node.setAttribute(k, attrs[k]);
      });
    }
    (children || []).forEach(function (c) {
      if (c) node.appendChild(c);
    });
    return node;
  }
  function svg(tag, attrs) {
    var node = document.createElementNS("http://www.w3.org/2000/svg", tag);
    Object.keys(attrs || {}).forEach(function (k) {
      node.setAttribute(k, attrs[k]);
    });
    return node;
  }
  /** A code's words, or the code itself when there are none. */
  function value(group, key) {
    if (key === "other") return T.ui.other;
    var words = T.values[group];
    return (words && words[key]) || key;
  }
  function country(code) {
    if (code === "XX") return T.ui.unknown;
    try {
      return (regions && regions.of(code)) || code;
    } catch (e) {
      return code;
    }
  }
  /** "Apple M1 Max · Mac" from "macos|Apple M1 Max". */
  function computer(key) {
    var p = key.split("|");
    return (
      (p[1] === "other" ? T.ui.other : p[1]) + " · " + value("platform", p[0])
    );
  }
  function num(n) {
    return n === null || n === undefined ? "–" : nf.format(n);
  }
  function percent(n) {
    return n === null || n === undefined ? "–" : nf.format(n) + "%";
  }
  function shortDay(day) {
    var d = new Date(day + "T00:00:00Z");
    return d.toLocaleDateString(lang === "zh" ? "zh-CN" : "en", {
      month: "short",
      day: "numeric",
      timeZone: "UTC",
    });
  }
  function span(from, to) {
    return from === to ? shortDay(from) : shortDay(from) + " – " + shortDay(to);
  }

  function showTip(event, title, lines) {
    tip.textContent = "";
    tip.appendChild(el("b", { text: title }));
    lines.forEach(function (line) {
      var row = el("div");
      if (line.color) {
        var dot = el("i");
        dot.style.background = line.color;
        row.appendChild(dot);
      }
      row.appendChild(document.createTextNode(line.text));
      tip.appendChild(row);
    });
    tip.style.display = "block";
    var x = Math.min(
      event.clientX + 14,
      window.innerWidth - tip.offsetWidth - 8,
    );
    var y = Math.max(8, event.clientY - tip.offsetHeight - 12);
    tip.style.left = x + "px";
    tip.style.top = y + "px";
  }
  function hideTip() {
    tip.style.display = "none";
  }

  function niceMax(v) {
    if (v <= 4) return 4;
    var p = Math.pow(10, Math.floor(Math.log10(v)));
    var steps = [1, 2, 2.5, 5, 10];
    for (var i = 0; i < steps.length; i++)
      if (steps[i] * p >= v) return steps[i] * p;
    return 10 * p;
  }

  function legend(names) {
    return el(
      "div",
      { class: "legend" },
      names.map(function (name, i) {
        var dot = el("i");
        dot.style.background = SERIES[i];
        var item = el("span");
        item.appendChild(dot);
        item.appendChild(document.createTextNode(name));
        return item;
      }),
    );
  }

  function dataTable(days, series) {
    var head = el(
      "tr",
      null,
      [el("th", { text: T.ui.day })].concat(
        series.map(function (s) {
          return el("th", { class: "n", text: s.name });
        }),
      ),
    );
    var rows = days.map(function (day, i) {
      return el(
        "tr",
        null,
        [el("td", { text: day })].concat(
          series.map(function (s) {
            return el("td", { class: "n", text: nf.format(s.values[i]) });
          }),
        ),
      );
    });
    return el("details", { class: "data" }, [
      el("summary", { text: T.ui.showTable }),
      el("table", null, [el("thead", null, [head]), el("tbody", null, rows)]),
    ]);
  }

  // Drawn at the card's own width, so text keeps its size; drawn again on resize.
  var W = 760;
  var H = 240;
  var PAD = { l: 40, r: 76, t: 10, b: 24 };

  function frame(days, max) {
    var g = svg("svg", { viewBox: "0 0 " + W + " " + H, role: "img" });
    var iw = W - PAD.l - PAD.r;
    var ih = H - PAD.t - PAD.b;
    for (var k = 0; k <= 4; k++) {
      var y = PAD.t + ih - (ih * k) / 4;
      g.appendChild(
        svg("line", {
          x1: PAD.l,
          x2: PAD.l + iw,
          y1: y,
          y2: y,
          stroke: k === 0 ? "var(--axis)" : "var(--line)",
          "stroke-width": 1,
        }),
      );
      var t = svg("text", { x: PAD.l - 8, y: y + 4, "text-anchor": "end" });
      t.textContent = nf.format((max * k) / 4);
      g.appendChild(t);
    }
    var every = Math.ceil(days.length / 7);
    days.forEach(function (day, i) {
      if (i % every && i !== days.length - 1) return;
      var x =
        PAD.l + (days.length === 1 ? iw / 2 : (iw * i) / (days.length - 1));
      var t = svg("text", { x: x, y: H - 6, "text-anchor": "middle" });
      t.textContent = shortDay(day);
      g.appendChild(t);
    });
    return { g: g, iw: iw, ih: ih };
  }

  /** Lines for *series*; *extra* shows only in the tooltip and the table. */
  function lineChart(days, series, extra) {
    extra = extra || [];
    var max = niceMax(
      Math.max.apply(
        null,
        series.map(function (s) {
          return Math.max.apply(null, s.values.concat([0]));
        }),
      ),
    );
    var f = frame(days, max);
    var xs = function (i) {
      return (
        PAD.l + (days.length === 1 ? f.iw / 2 : (f.iw * i) / (days.length - 1))
      );
    };
    var ys = function (v) {
      return PAD.t + f.ih - (f.ih * v) / max;
    };
    var ends = [];
    series.forEach(function (s, si) {
      var d = s.values
        .map(function (v, i) {
          return (i ? "L" : "M") + xs(i).toFixed(1) + " " + ys(v).toFixed(1);
        })
        .join(" ");
      f.g.appendChild(
        svg("path", {
          d: d,
          fill: "none",
          stroke: SERIES[si],
          "stroke-width": 2,
          "stroke-linejoin": "round",
          "stroke-linecap": "round",
        }),
      );
      ends.push({ y: ys(s.values[s.values.length - 1]), name: s.name, si: si });
    });
    // Names at the line ends, kept apart.
    ends.sort(function (a, b) {
      return a.y - b.y;
    });
    for (var k = 1; k < ends.length; k++) {
      if (ends[k].y - ends[k - 1].y < 14) ends[k].y = ends[k - 1].y + 14;
    }
    // Not below the axis (equal lines at 0): moved up instead.
    var bottom = PAD.t + f.ih;
    for (var j = ends.length - 1; j >= 0; j--) {
      var limit = j === ends.length - 1 ? bottom : ends[j + 1].y - 14;
      if (ends[j].y > limit) ends[j].y = limit;
    }
    ends.forEach(function (e) {
      var t = svg("text", { x: PAD.l + f.iw + 8, y: e.y + 4 });
      t.style.fill = "var(--soft)";
      t.textContent = e.name;
      f.g.appendChild(t);
    });
    var cross = svg("line", {
      y1: PAD.t,
      y2: PAD.t + f.ih,
      stroke: "var(--axis)",
      "stroke-width": 1,
      visibility: "hidden",
    });
    f.g.appendChild(cross);
    var dots = series.map(function (s, si) {
      var c = svg("circle", {
        r: 4,
        fill: SERIES[si],
        stroke: "var(--card)",
        "stroke-width": 2,
        visibility: "hidden",
      });
      f.g.appendChild(c);
      return c;
    });
    var hit = svg("rect", {
      x: PAD.l,
      y: PAD.t,
      width: f.iw,
      height: f.ih,
      fill: "transparent",
    });
    hit.addEventListener("mousemove", function (event) {
      var box = f.g.getBoundingClientRect();
      var px = ((event.clientX - box.left) / box.width) * W;
      var i = Math.round(((px - PAD.l) / f.iw) * (days.length - 1));
      i = Math.max(0, Math.min(days.length - 1, i));
      cross.setAttribute("x1", xs(i));
      cross.setAttribute("x2", xs(i));
      cross.setAttribute("visibility", "visible");
      dots.forEach(function (c, si) {
        c.setAttribute("cx", xs(i));
        c.setAttribute("cy", ys(series[si].values[i]));
        c.setAttribute("visibility", "visible");
      });
      showTip(
        event,
        shortDay(days[i]),
        series
          .map(function (s, si) {
            return {
              color: SERIES[si],
              text: s.name + ": " + nf.format(s.values[i]),
            };
          })
          .concat(
            extra.map(function (s) {
              return { text: s.name + ": " + nf.format(s.values[i]) };
            }),
          ),
      );
    });
    hit.addEventListener("mouseleave", function () {
      cross.setAttribute("visibility", "hidden");
      dots.forEach(function (c) {
        c.setAttribute("visibility", "hidden");
      });
      hideTip();
    });
    f.g.appendChild(hit);
    return el("div", null, [
      legend(
        series.map(function (s) {
          return s.name;
        }),
      ),
      f.g,
      dataTable(days, series.concat(extra)),
    ]);
  }

  function stackedBars(days, series) {
    var totals = days.map(function (_, i) {
      return series.reduce(function (s, x) {
        return s + x.values[i];
      }, 0);
    });
    var max = niceMax(Math.max.apply(null, totals.concat([0])));
    var f = frame(days, max);
    var slot = f.iw / days.length;
    var bw = Math.max(2, Math.min(28, slot - 2));
    days.forEach(function (day, i) {
      var x = PAD.l + slot * i + (slot - bw) / 2;
      var base = PAD.t + f.ih;
      series.forEach(function (s, si) {
        var v = s.values[i];
        if (!v) return;
        var h = (f.ih * v) / max;
        // A 2px gap between segments, in the card's color.
        f.g.appendChild(
          svg("rect", {
            x: x,
            y: base - h,
            width: bw,
            height: Math.max(1, h - (si ? 2 : 0)),
            rx: Math.min(4, bw / 2),
            fill: SERIES[si],
          }),
        );
        base -= h;
      });
      var hit = svg("rect", {
        x: PAD.l + slot * i,
        y: PAD.t,
        width: slot,
        height: f.ih,
        fill: "transparent",
      });
      hit.addEventListener("mousemove", function (event) {
        showTip(
          event,
          shortDay(day),
          series.map(function (s, si) {
            return {
              color: SERIES[si],
              text: s.name + ": " + nf.format(s.values[i]),
            };
          }),
        );
      });
      hit.addEventListener("mouseleave", hideTip);
      f.g.appendChild(hit);
    });
    return el("div", null, [
      legend(
        series.map(function (s) {
          return s.name;
        }),
      ),
      f.g,
      dataTable(days, series),
    ]);
  }

  function card(key, body, wide, title) {
    return el("section", { class: wide ? "card wide" : "card" }, [
      el("h3", { text: title || T.labels[key] || key }),
      T.defs[key] ? el("p", { class: "help", text: T.defs[key] }) : null,
      body,
    ]);
  }

  /** Bars for summary items: *amount* is "perDay" or "count". */
  function bars(items, amount, name, most) {
    most = most || 8;
    var list = items.slice(0, most).map(function (item) {
      return {
        name: name(item.key),
        amount: item[amount],
        percent: item.percent,
      };
    });
    var rest = items.slice(most);
    if (rest.length) {
      list.push({
        name: T.ui.other,
        amount:
          Math.round(
            rest.reduce(function (s, i) {
              return s + i[amount];
            }, 0) * 10,
          ) / 10,
        percent:
          Math.round(
            rest.reduce(function (s, i) {
              return s + (i.percent || 0);
            }, 0) * 10,
          ) / 10,
      });
    }
    if (!list.length) return el("p", { class: "empty", text: T.ui.empty });
    var top = list.reduce(function (m, e) {
      return Math.max(m, e.amount);
    }, 0);
    return el(
      "div",
      { class: "bars" },
      list.map(function (e) {
        var fill = el("div", { class: "fill" });
        fill.style.width = Math.max(1, top ? (e.amount / top) * 100 : 0) + "%";
        var n = el("div", {
          class: "num",
          text:
            num(e.amount) + (amount === "perDay" ? " / " + T.ui.perDay : ""),
        });
        n.appendChild(el("span", { text: percent(e.percent) }));
        return el("div", { class: "bar" }, [
          el("div", { class: "name", text: e.name, title: e.name }),
          el("div", { class: "track" }, [fill]),
          n,
        ]);
      }),
    );
  }

  function tile(key, shown, note) {
    return el("div", { class: "tile", title: T.defs[key] || "" }, [
      el("div", { class: "label", text: T.labels[key] }),
      el("div", { class: "value", text: shown }),
      note ? el("div", { class: "note", text: note }) : null,
    ]);
  }

  function songsTable(rows) {
    if (!rows.length) return el("p", { class: "empty", text: T.ui.empty });
    var c = T.ui.columns;
    return el("table", null, [
      el("thead", null, [
        el("tr", null, [
          el("th", { text: c.computer }),
          el("th", { class: "n", text: c.finished }),
          el("th", { class: "n", text: c.failed }),
          el("th", { class: "n", text: c.failureRate }),
          el("th", { text: c.pace }),
        ]),
      ]),
      el(
        "tbody",
        null,
        rows.slice(0, 20).map(function (r) {
          var rateText = el("span", { text: percent(r.failurePercent) });
          if (r.failurePercent >= 20 && r.failed >= 3)
            rateText.className = "warn";
          return el("tr", null, [
            el("td", { text: computer(r.computer) }),
            el("td", { class: "n", text: num(r.finished) }),
            el("td", { class: "n", text: num(r.failed) }),
            el("td", { class: "n" }, [rateText]),
            el("td", {
              text: r.usualPace
                ? value("pace", r.usualPace) + " " + T.values.paceUnit
                : "–",
            }),
          ]);
        }),
      ),
    ]);
  }

  function section(key) {
    return el("h2", null, [
      document.createTextNode(T.ui.sections[key]),
      T.ui.sectionNotes[key]
        ? el("small", { text: T.ui.sectionNotes[key] })
        : null,
    ]);
  }

  function render(data) {
    W = Math.max(320, Math.round(main.clientWidth - 36));
    var h = data.headline;
    var days = data.daily.map(function (d) {
      return d.day;
    });
    var col = function (field) {
      return data.daily.map(function (d) {
        return d[field];
      });
    };
    main.textContent = "";

    main.appendChild(section("headline"));
    main.appendChild(
      el("div", { class: "tiles" }, [
        tile(
          "inUseYesterday",
          num(h.inUseYesterday.value),
          shortDay(h.inUseYesterday.day),
        ),
        tile(
          "inUseAverage",
          num(h.inUseAverage.value),
          data.period.fullDays
            ? span(h.inUseAverage.from, h.inUseAverage.to)
            : T.ui.empty,
        ),
        tile("inUseThisWeek", num(h.inUseThisWeek.value), T.ui.weekSoFar),
        tile(
          "inUseLastWeek",
          num(h.inUseLastWeek.value),
          span(h.inUseLastWeek.from, h.inUseLastWeek.to),
        ),
        tile("inUseThisMonth", num(h.inUseThisMonth.value), T.ui.monthSoFar),
        tile(
          "inUseLastMonth",
          num(h.inUseLastMonth.value),
          span(h.inUseLastMonth.from, h.inUseLastMonth.to),
        ),
        tile(
          "newInstalls",
          num(h.newInstalls.value),
          span(h.newInstalls.from, h.newInstalls.to),
        ),
        tile(
          "sharingYesterday",
          num(h.sharingYesterday.value),
          h.sharingYesterday.percentOfInUse === null
            ? shortDay(h.sharingYesterday.day)
            : percent(h.sharingYesterday.percentOfInUse) + " " + T.ui.ofInUse,
        ),
        tile(
          "songsFinished",
          num(h.songsFinished.value),
          span(h.songsFinished.from, h.songsFinished.to),
        ),
        tile(
          "successRate",
          percent(h.successRate.value),
          num(h.successRate.finished) +
            " / " +
            num(h.successRate.finished + h.successRate.failed) +
            " " +
            T.ui.songs,
        ),
      ]),
    );

    main.appendChild(section("overTime"));
    var s = T.ui.series;
    main.appendChild(
      el("div", { class: "grid" }, [
        card(
          "inUseDaily",
          lineChart(
            days,
            [
              { name: s.inUse, values: col("inUse") },
              { name: s.sharing, values: col("sharing") },
            ],
            [{ name: s.newInstalls, values: col("newInstalls") }],
          ),
          true,
        ),
        card(
          "songsDaily",
          stackedBars(days, [
            { name: s.finished, values: col("songsFinished") },
            { name: s.failed, values: col("songsFailed") },
          ]),
          true,
        ),
      ]),
    );

    var by = data.inUseBy;
    main.appendChild(section("whoUses"));
    main.appendChild(
      el("div", { class: "grid" }, [
        card(
          "version",
          bars(by.version.items, "perDay", function (v) {
            return "Aulo " + v;
          }),
        ),
        card("country", bars(by.country.items, "perDay", country, 10)),
        card(
          "platform",
          bars(by.platform.items, "perDay", function (k) {
            return value("platform", k);
          }),
        ),
        card(
          "channel",
          bars(by.channel.items, "perDay", function (k) {
            return value("channel", k);
          }),
        ),
      ]),
    );

    var sb = data.sharingBy;
    main.appendChild(section("computers"));
    main.appendChild(
      el("div", { class: "grid" }, [
        card("hardware", bars(sb.hardware.items, "perDay", computer, 10)),
        card(
          "memory",
          bars(sb.memory.items, "perDay", function (k) {
            var p = k.split("|");
            return value("platform", p[0]) + " · " + p[1] + " GB";
          }),
        ),
        card(
          "gpuMemory",
          bars(sb.gpuMemory.items, "perDay", function (k) {
            return k + " GB";
          }),
        ),
        card(
          "os",
          bars(sb.os.items, "perDay", function (k) {
            return k === "other" ? T.ui.other : k;
          }),
        ),
      ]),
    );

    main.appendChild(section("gettingStarted"));
    main.appendChild(
      el("div", { class: "grid" }, [
        card(
          "plan",
          bars(sb.plan.items, "perDay", function (k) {
            return value("plan", k);
          }),
        ),
        card(
          "canCreate",
          bars(sb.canCreate.items, "perDay", function (k) {
            return value("canCreate", k);
          }),
        ),
        card(
          "models",
          bars(sb.models.items, "perDay", function (k) {
            return value("models", k);
          }),
        ),
        card(
          "autoUpdate",
          bars(sb.autoUpdate.items, "perDay", function (k) {
            return value("autoUpdate", k);
          }),
        ),
      ]),
    );

    main.appendChild(section("installs"));
    main.appendChild(
      el("div", { class: "grid" }, [
        card(
          "newByPlatform",
          bars(data.newInstallsBy.platform.items, "count", function (k) {
            return value("platform", k);
          }),
        ),
        card(
          "newByCountry",
          bars(data.newInstallsBy.country.items, "count", country, 10),
        ),
      ]),
    );

    var songs = data.songs;
    main.appendChild(section("songs"));
    main.appendChild(
      el("div", { class: "grid" }, [
        card("byComputer", songsTable(songs.byComputer), true),
        card(
          "failures",
          bars(songs.failures.items, "count", function (k) {
            return value("failure", k);
          }),
        ),
        card(
          "minutes",
          bars(
            songs.minutes.items.slice().sort(function (a, b) {
              return Number(a.key) - Number(b.key);
            }),
            "count",
            function (k) {
              return value("minutes", k);
            },
            6,
          ),
        ),
        card(
          "actions",
          bars(data.actions.items, "count", function (k) {
            return value("count", k);
          }),
        ),
        card(
          "instrumentalShare",
          bars(
            [
              { key: "i", count: songs.instrumental },
              {
                key: "v",
                count: Math.max(0, songs.finished - songs.instrumental),
              },
            ]
              .filter(function (i) {
                return i.count > 0;
              })
              .map(function (i) {
                i.percent = songs.finished
                  ? Math.round((i.count / songs.finished) * 1000) / 10
                  : null;
                return i;
              }),
            "count",
            function (k) {
              return k === "i" ? T.ui.instrumental : T.ui.withVocals;
            },
          ),
        ),
      ]),
    );

    main.appendChild(
      el("p", {
        class: "foot",
        text:
          T.defs.copy +
          " " +
          T.ui.olderVersions +
          " " +
          num(data.olderVersionChecks) +
          ".",
      }),
    );
  }

  var shown = null;
  var days = 30;
  var resizing = null;
  window.addEventListener("resize", function () {
    clearTimeout(resizing);
    resizing = setTimeout(function () {
      if (shown) render(shown);
    }, 150);
  });

  var buttons = Array.prototype.slice.call(
    document.querySelectorAll(".periods button"),
  );
  var langButton = document.getElementById("lang");
  var exportLink = document.getElementById("export");

  /** The words outside the numbers: title, intro, buttons. */
  function chrome() {
    document.documentElement.lang = lang === "zh" ? "zh-CN" : "en";
    document.getElementById("title").textContent = T.ui.title;
    document.getElementById("intro").textContent = T.ui.intro;
    document
      .querySelector(".periods")
      .setAttribute("aria-label", T.ui.periodLabel);
    buttons.forEach(function (b) {
      b.textContent = T.ui.periods[b.dataset.days];
      b.setAttribute("aria-pressed", String(Number(b.dataset.days) === days));
    });
    langButton.textContent = T.ui.lang;
    exportLink.textContent = T.ui.exportJson;
    exportLink.setAttribute(
      "href",
      "/api/summary?days=" + days + "&download=1",
    );
  }

  function load() {
    chrome();
    if (!shown)
      main.replaceChildren(el("p", { class: "status", text: T.ui.loading }));
    fetch("/api/summary?days=" + days, { credentials: "same-origin" })
      .then(function (r) {
        if (!r.ok) throw new Error(T.ui.failed + " (" + r.status + ").");
        return r.json();
      })
      .then(function (data) {
        shown = data;
        render(data);
      })
      .catch(function (error) {
        main.textContent = "";
        main.appendChild(el("p", { class: "status", text: error.message }));
      });
  }
  buttons.forEach(function (b) {
    b.addEventListener("click", function () {
      days = Number(b.dataset.days);
      load();
    });
  });
  langButton.addEventListener("click", function () {
    lang = lang === "zh" ? "en" : "zh";
    T = TEXT[lang];
    nf = new Intl.NumberFormat(lang === "zh" ? "zh-CN" : "en");
    setRegions();
    try {
      localStorage.setItem(KEY, lang);
    } catch (e) {
      /* The choice lasts only while the page is open. */
    }
    chrome();
    if (shown) render(shown);
  });
  load();
}

export const APP = "(" + main.toString() + ")(" + JSON.stringify(TEXT) + ");\n";
/** For tests. */
export { main };
