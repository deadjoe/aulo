// The stats page's script, sent as /app.js. `main` runs in the browser: it must not use
// anything from this module, and is sent as its own source text.

/* eslint-disable no-var */
function main() {
  "use strict";
  var SERIES = ["var(--series-1)", "var(--series-2)"];
  var main = document.getElementById("main");
  var tip = document.getElementById("tip");
  var regions = null;
  try {
    regions = new Intl.DisplayNames(["en"], { type: "region" });
  } catch (e) {
    regions = null;
  }
  var nf = new Intl.NumberFormat("en");

  var LABELS = {
    plan: {
      full: "Can make full-length songs",
      small: "Small context (8 GB card)",
      small_mac: "Mac with less than 16 GB",
      intel_mac: "Intel Mac",
      no_nvidia_card: "No NVIDIA card found",
      small_card: "NVIDIA card under 8 GB",
      old_card: "NVIDIA card too old",
      old_driver: "NVIDIA driver too old",
      other_system: "Other system",
    },
    can_create: {
      ready: "Ready to make songs",
      models: "Waiting for the music models",
      engine: "Engine starting or stuck",
      damaged: "Engine damaged",
      unsupported: "Computer not supported",
      unknown: "Unknown",
    },
    models: {
      verified: "Ready",
      not_started: "Not downloaded",
      downloading: "Downloading",
      paused: "Paused",
      unverified: "Needs checking again",
      failed: "Failed",
      unknown: "Unknown",
    },
    platform: {
      "darwin-aarch64": "Mac",
      "windows-x86_64": "Windows",
      macos: "Mac",
      windows: "Windows",
    },
    minutes: {
      0: "Under 1 min",
      1: "1–2 min",
      2: "2–3 min",
      3: "3–4 min",
      4: "4–5 min",
      5: "5 min or more",
    },
    pace: {
      "<1": "faster than the song",
      "1-2": "1–2 s per second",
      "2-3": "2–3 s per second",
      "3-5": "3–5 s per second",
      "5-8": "5–8 s per second",
      "8+": "8+ s per second",
    },
    failure: {
      lyrics_too_long: "Lyrics too long for this computer",
      out_of_memory: "Ran out of memory",
      graphics_driver: "Graphics driver too old",
      models_damaged: "Music models damaged",
      models_unverified: "Music models need checking",
      engine_damaged: "Engine files missing",
      folder_name: "Models folder name unreadable",
      engine_files: "Engine files not downloaded",
      engine_start: "Engine could not start",
      engine_stopped: "Engine stopped",
      engine_hang: "Engine stopped responding",
      unknown: "Unknown",
      other: "Other",
    },
    count: {
      "export.m4a": "Downloads as M4A",
      "export.mp3": "Downloads as MP3",
      "export.wav": "Downloads as WAV",
      "export.flac": "Downloads as FLAC",
      video: "Videos made",
      "video.lyrics": "Videos with lyrics asked for",
      share: "Shared",
    },
  };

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
  function label(group, key) {
    return (LABELS[group] && LABELS[group][key]) || key;
  }
  function country(code) {
    if (code === "XX") return "Unknown";
    try {
      return (regions && regions.of(code)) || code;
    } catch (e) {
      return code;
    }
  }
  function pct(part, whole) {
    return whole ? Math.round((part / whole) * 100) + "%" : "–";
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

  /** Every day of the period, oldest first. */
  function daysOf(data) {
    var out = [];
    var t = Date.parse(data.from + "T00:00:00Z");
    var end = Date.parse(data.today + "T00:00:00Z");
    for (; t <= end; t += 86400000)
      out.push(new Date(t).toISOString().slice(0, 10));
    return out;
  }

  function index(data) {
    var byDay = {};
    var total = {};
    data.rows.forEach(function (r) {
      var day = r[0];
      var name = r[1];
      var n = r[2];
      (byDay[day] = byDay[day] || {})[name] =
        ((byDay[day] || {})[name] || 0) + n;
      total[name] = (total[name] || 0) + n;
    });
    return { byDay: byDay, total: total };
  }

  /** Counters under *prefix* ("check.version"), summed over the period, largest first. */
  function split(total, prefix) {
    var out = [];
    Object.keys(total).forEach(function (name) {
      if (name.indexOf(prefix + "|") === 0)
        out.push([name.slice(prefix.length + 1), total[name]]);
    });
    return out.sort(function (a, b) {
      return b[1] - a[1];
    });
  }

  function niceMax(v) {
    if (v <= 4) return 4;
    var p = Math.pow(10, Math.floor(Math.log10(v)));
    var steps = [1, 2, 2.5, 5, 10];
    for (var i = 0; i < steps.length; i++)
      if (steps[i] * p >= v) return steps[i] * p;
    return 10 * p;
  }

  function shortDay(day) {
    var d = new Date(day + "T00:00:00Z");
    return d.toLocaleDateString("en", {
      month: "short",
      day: "numeric",
      timeZone: "UTC",
    });
  }

  function card(title, help, body, wide) {
    return el("section", { class: wide ? "card wide" : "card" }, [
      el("h3", { text: title }),
      help ? el("p", { class: "help", text: help }) : null,
      body,
    ]);
  }

  function bars(entries, group, most, nameOf) {
    var list = entries.slice(0, most || 8);
    var rest = entries.slice(most || 8);
    if (rest.length) {
      list.push([
        "Other",
        rest.reduce(function (s, e) {
          return s + e[1];
        }, 0),
      ]);
    }
    if (!list.length)
      return el("p", { class: "empty", text: "Nothing counted yet." });
    var whole = entries.reduce(function (s, e) {
      return s + e[1];
    }, 0);
    var top = list.reduce(function (m, e) {
      return Math.max(m, e[1]);
    }, 0);
    return el(
      "div",
      { class: "bars" },
      list.map(function (e) {
        var name =
          e[0] === "Other"
            ? "Other"
            : nameOf
              ? nameOf(e[0])
              : label(group, e[0]);
        var fill = el("div", { class: "fill" });
        fill.style.width = Math.max(1, (e[1] / top) * 100) + "%";
        var num = el("div", { class: "num", text: nf.format(e[1]) });
        num.appendChild(el("span", { text: pct(e[1], whole) }));
        return el("div", { class: "bar" }, [
          el("div", { class: "name", text: name, title: name }),
          el("div", { class: "track" }, [fill]),
          num,
        ]);
      }),
    );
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
      [el("th", { text: "Day" })].concat(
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
      el("summary", { text: "Show as a table" }),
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

  function lineChart(days, series) {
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
        series.map(function (s, si) {
          return {
            color: SERIES[si],
            text: s.name + ": " + nf.format(s.values[i]),
          };
        }),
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
      dataTable(days, series),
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

  function tile(name, value, note) {
    return el("div", { class: "tile" }, [
      el("div", { class: "label", text: name }),
      el("div", { class: "value", text: value }),
      note ? el("div", { class: "note", text: note }) : null,
    ]);
  }

  function hardwareTable(total) {
    var rows = {};
    function add(prefix, field) {
      split(total, prefix).forEach(function (e) {
        var key = e[0];
        (rows[key] = rows[key] || { finished: 0, failed: 0, pace: {} })[
          field
        ] += e[1];
      });
    }
    add("songs.completed_by", "finished");
    add("songs.failed_by", "failed");
    split(total, "songs.pace").forEach(function (e) {
      var parts = e[0].split("|");
      var key = parts[0] + "|" + parts[1];
      var row = (rows[key] = rows[key] || { finished: 0, failed: 0, pace: {} });
      row.pace[parts[2]] = (row.pace[parts[2]] || 0) + e[1];
    });
    var keys = Object.keys(rows).sort(function (a, b) {
      return (
        rows[b].finished + rows[b].failed - (rows[a].finished + rows[a].failed)
      );
    });
    if (!keys.length)
      return el("p", { class: "empty", text: "No songs counted yet." });
    var body = keys.slice(0, 15).map(function (key) {
      var r = rows[key];
      var parts = key.split("|");
      var usual = Object.keys(r.pace).sort(function (a, b) {
        return r.pace[b] - r.pace[a];
      })[0];
      var rate = r.finished + r.failed ? r.failed / (r.finished + r.failed) : 0;
      var rateCell = el("td", { class: "n" });
      var rateText = el("span", { text: pct(r.failed, r.finished + r.failed) });
      if (rate >= 0.2 && r.failed >= 3) rateText.className = "warn";
      rateCell.appendChild(rateText);
      return el("tr", null, [
        el("td", {
          text:
            (parts[1] === "other" ? "Other " : parts[1]) +
            " · " +
            label("platform", parts[0]),
        }),
        el("td", { class: "n", text: nf.format(r.finished) }),
        el("td", { class: "n", text: nf.format(r.failed) }),
        rateCell,
        el("td", { text: usual ? label("pace", usual) : "–" }),
      ]);
    });
    return el("table", null, [
      el("thead", null, [
        el("tr", null, [
          el("th", { text: "Computer" }),
          el("th", { class: "n", text: "Finished" }),
          el("th", { class: "n", text: "Failed" }),
          el("th", { class: "n", text: "Failure rate" }),
          el("th", { text: "Usual making time" }),
        ]),
      ]),
      el("tbody", null, body),
    ]);
  }

  function render(data) {
    W = Math.max(320, Math.round(main.clientWidth - 36));
    var days = daysOf(data);
    var ix = index(data);
    var t = ix.total;
    var at = function (day, name) {
      return (ix.byDay[day] && ix.byDay[day][name]) || 0;
    };
    var yesterday = days.length > 1 ? days[days.length - 2] : days[0];
    var full = days.slice(0, -1);
    var avgChecks = full.length
      ? Math.round(
          full.reduce(function (s, d) {
            return s + at(d, "check");
          }, 0) / full.length,
        )
      : 0;
    var week = days.slice(-7).reduce(function (s, d) {
      return s + at(d, "report.week");
    }, 0);
    var ended =
      (t["songs.completed"] || 0) +
      (t["songs.failed"] || 0) +
      (t["songs.interrupted"] || 0);

    main.textContent = "";
    main.appendChild(
      el("div", { class: "tiles" }, [
        tile(
          "In use yesterday",
          nf.format(at(yesterday, "check")),
          "copies that checked for updates",
        ),
        tile(
          "In use, daily average",
          nf.format(avgChecks),
          "over the full days of this period",
        ),
        tile(
          "Sharing yesterday",
          nf.format(at(yesterday, "report")),
          "copies that sent usage statistics",
        ),
        tile("Used this week", nf.format(week), "sharing copies, last 7 days"),
        tile(
          "New installs",
          nf.format(t["report.new"] || 0),
          "sharing copies, this period",
        ),
        tile(
          "Songs made",
          nf.format(t["songs.completed"] || 0),
          ended
            ? pct(t["songs.completed"] || 0, ended) +
                " of songs that ended finished"
            : "this period",
        ),
      ]),
    );

    main.appendChild(el("h2", { text: "Over time" }));
    main.appendChild(
      el("div", { class: "grid" }, [
        card(
          "Copies in use each day",
          "Update checks from every Aulo, and reports from the copies that share statistics.",
          lineChart(days, [
            {
              name: "In use",
              values: days.map(function (d) {
                return at(d, "check");
              }),
            },
            {
              name: "Sharing",
              values: days.map(function (d) {
                return at(d, "report");
              }),
            },
          ]),
          true,
        ),
        card(
          "Songs each day",
          "Songs that finished or failed, from sharing copies.",
          stackedBars(days, [
            {
              name: "Finished",
              values: days.map(function (d) {
                return at(d, "songs.completed");
              }),
            },
            {
              name: "Failed",
              values: days.map(function (d) {
                return at(d, "songs.failed");
              }),
            },
          ]),
          true,
        ),
      ]),
    );

    main.appendChild(
      el("h2", null, [
        document.createTextNode("Who uses Aulo"),
        el("small", { text: "update checks this period" }),
      ]),
    );
    main.appendChild(
      el("div", { class: "grid" }, [
        card(
          "Versions",
          null,
          bars(split(t, "check.version"), null, 8, function (v) {
            return "Aulo " + v;
          }),
        ),
        card(
          "Countries",
          null,
          bars(split(t, "check.country"), null, 10, country),
        ),
        card(
          "Mac or Windows",
          null,
          bars(split(t, "check.platform"), "platform"),
        ),
        card(
          "Update channel",
          null,
          bars(split(t, "check.channel"), null, 4, function (c) {
            return c === "beta" ? "Get new versions early" : "Regular";
          }),
        ),
      ]),
    );

    main.appendChild(
      el("h2", null, [
        document.createTextNode("Their computers"),
        el("small", { text: "daily reports this period" }),
      ]),
    );
    main.appendChild(
      el("div", { class: "grid" }, [
        card(
          "Computers",
          "The Mac’s chip or the PC’s graphics card.",
          bars(split(t, "report.hardware"), null, 10, function (k) {
            var p = k.split("|");
            return p[1] + " · " + label("platform", p[0]);
          }),
        ),
        card(
          "Memory",
          "A Mac’s memory; a PC’s own memory.",
          bars(split(t, "report.memory"), null, 8, function (k) {
            var p = k.split("|");
            return label("platform", p[0]) + " · " + p[1] + " GB";
          }),
        ),
        card(
          "Graphics card memory",
          "Windows PCs.",
          bars(split(t, "report.gpu_memory"), null, 8, function (k) {
            return k + " GB";
          }),
        ),
        card("System", null, bars(split(t, "report.os"), null, 8)),
      ]),
    );

    main.appendChild(
      el("h2", null, [
        document.createTextNode("Getting started"),
        el("small", { text: "daily reports this period" }),
      ]),
    );
    main.appendChild(
      el("div", { class: "grid" }, [
        card(
          "Can this computer make songs?",
          "What Aulo decided about the computer.",
          bars(split(t, "report.plan"), "plan"),
        ),
        card(
          "What creating waits on",
          null,
          bars(split(t, "report.can_create"), "can_create"),
        ),
        card("Music models", null, bars(split(t, "report.models"), "models")),
        card(
          "Install updates automatically",
          null,
          bars(split(t, "report.auto_update"), null, 2, function (k) {
            return k === "on" ? "On" : "Off";
          }),
        ),
      ]),
    );

    main.appendChild(
      el("h2", null, [
        document.createTextNode("Songs"),
        el("small", { text: "sharing copies this period" }),
      ]),
    );
    var exports = [];
    Object.keys(t).forEach(function (name) {
      if (name.indexOf("count.") === 0) exports.push([name.slice(6), t[name]]);
    });
    exports.sort(function (a, b) {
      return b[1] - a[1];
    });
    main.appendChild(
      el("div", { class: "grid" }, [
        card(
          "Songs by computer",
          "Failure rates of 20% or more (with at least 3 failures) are marked.",
          hardwareTable(t),
          true,
        ),
        card(
          "Why songs failed",
          "The reason Aulo recorded.",
          bars(split(t, "songs.failure"), "failure", 8),
        ),
        card(
          "Song length",
          "Finished songs.",
          bars(
            split(t, "songs.minutes").sort(function (a, b) {
              return Number(a[0]) - Number(b[0]);
            }),
            "minutes",
            6,
          ),
        ),
        card("Downloads, videos and shares", null, bars(exports, "count", 8)),
        card(
          "Instrumental",
          null,
          bars(
            [
              ["Instrumental", t["songs.instrumental"] || 0],
              [
                "With vocals",
                Math.max(
                  0,
                  (t["songs.completed"] || 0) - (t["songs.instrumental"] || 0),
                ),
              ],
            ].filter(function (e) {
              return e[1] > 0;
            }),
            null,
            2,
          ),
        ),
      ]),
    );
  }

  var shown = null;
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
  function load(days) {
    buttons.forEach(function (b) {
      b.setAttribute("aria-pressed", String(Number(b.dataset.days) === days));
    });
    fetch("/api/counts?days=" + days, { credentials: "same-origin" })
      .then(function (r) {
        if (!r.ok)
          throw new Error("The numbers couldn’t be loaded (" + r.status + ").");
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
      load(Number(b.dataset.days));
    });
  });
  load(30);
}

export const APP = "(" + main.toString() + ")();\n";
/** For tests. */
export { main };
