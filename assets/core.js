// His core in a browser, as it is on the PC: `core.wasm` is the HUD's own drawing (the crate `web/`), and this gives what it
// draws to the graphics card. JaiCore(canvas, address of core.wasm, then, hands): `then` gets the core, or null where the
// browser can't do it (TVs before 2018). `hands`: that many workers reckon him, each a picture in turn, where one core of a
// processor can't do sixty a second (a TV's). They draw ahead: a picture is made for a moment, and shown when it has come.
function JaiCore(canvas, address, then, hands) {
  "use strict";
  var how = { alpha: true, premultipliedAlpha: true, antialias: false, depth: false, stencil: false, powerPreference: "high-performance" };
  var gl = canvas.getContext("webgl2", how), wide = !!gl;
  if (!gl) { gl = canvas.getContext("webgl", how); wide = gl && gl.getExtension("OES_element_index_uint"); }
  if (!wide || !window.WebAssembly || !window.fetch) return then(null);
  var program, corners, order, textures, spots, mine, up = false, crew = [], told = {}, count = { shown: 0, behind: 0, all: 0, cost: 0 };
  function shader(kind, text) { var s = gl.createShader(kind); gl.shaderSource(s, text); gl.compileShader(s); gl.attachShader(program, s); }
  function set_up() {
    program = gl.createProgram(); corners = gl.createBuffer(); order = gl.createBuffer(); textures = {};
    shader(gl.VERTEX_SHADER, "uniform vec2 size;attribute vec2 at;attribute vec2 of;attribute vec4 colour;varying vec4 light;varying vec2 where;void main(){gl_Position=vec4(2.*at.x/size.x-1.,1.-2.*at.y/size.y,0.,1.);light=colour;where=of;}");
    shader(gl.FRAGMENT_SHADER, "precision mediump float;uniform sampler2D picture;varying vec4 light;varying vec2 where;void main(){gl_FragColor=light*texture2D(picture,where);}");
    gl.linkProgram(program); gl.useProgram(program); spots = gl.getUniformLocation(program, "size");
    gl.bindBuffer(gl.ARRAY_BUFFER, corners); gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, order);
    [["at", 2, gl.FLOAT, false, 0], ["of", 2, gl.FLOAT, false, 8], ["colour", 4, gl.UNSIGNED_BYTE, true, 16]].forEach(function (a) {
      var n = gl.getAttribLocation(program, a[0]); gl.enableVertexAttribArray(n); gl.vertexAttribPointer(n, a[1], a[2], a[3], 20, a[4]);
    });
    gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA); gl.disable(gl.CULL_FACE); gl.disable(gl.DEPTH_TEST);
  }
  function hex(c) { return parseInt(String(c || "#000000").slice(1), 16) || 0; }
  function clear() { gl.viewport(0, 0, canvas.width, canvas.height); gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT); }
  // One picture onto the graphics card. `unseen`: of one that comes too late only what is new in its textures.
  function show(p, whose, unseen) {
    var all = p.all, t = p.table, i, k = 0, id, pixels, old;
    if (!unseen) { clear(); gl.uniform2f(spots, p.w, p.h); }
    for (i = 0; i < p.pictures; i++, k += 7) {
      pixels = new Uint8Array(all, t[k + 6], t[k + 3] * t[k + 4] * 4); id = whose + ":" + t[k]; old = textures[id];
      if (!old) {
        old = textures[id] = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, old);
        [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]].forEach(function (p) { gl.texParameteri(gl.TEXTURE_2D, p[0], p[1]); });
      } else gl.bindTexture(gl.TEXTURE_2D, old);
      if (t[k + 5]) gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, t[k + 3], t[k + 4], 0, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
      else gl.texSubImage2D(gl.TEXTURE_2D, 0, t[k + 1], t[k + 2], t[k + 3], t[k + 4], gl.RGBA, gl.UNSIGNED_BYTE, pixels);
    }
    for (i = 0; i < p.meshes && !unseen; i++, k += 5) {
      gl.bindTexture(gl.TEXTURE_2D, textures[whose + ":" + t[k]] || null);
      gl.bufferData(gl.ARRAY_BUFFER, new Uint8Array(all, t[k + 1], t[k + 2] * 20), gl.STREAM_DRAW);
      gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint32Array(all, t[k + 3], t[k + 4]), gl.STREAM_DRAW);
      gl.drawElements(gl.TRIANGLES, t[k + 4], gl.UNSIGNED_INT, 0);
    }
  }
  // What reckons him, on the page itself or in a worker: `o` holds what he was told since, the time that went by and, where this
  // one is to draw it, the picture's numbers.
  function mind(his) {
    return function (o) {
      var heard = o.told.hear, at, n;
      ["look", "state", "mind"].forEach(function (k) { if (o.told[k]) his[k].apply(null, o.told[k]); });
      if (heard) { at = his.sound(heard[0].length); new Float32Array(his.memory.buffer, at, heard[0].length).set(heard[0]); his.hear(heard[1], heard[2], heard[3]); }
      if (!o.at) return his.skip(o.dt, o.day);
      n = his.frame.apply(null, [o.dt].concat(o.at, o.day));
      return { w: o.at[0], h: o.at[1], pictures: n >>> 16, meshes: n & 65535, all: his.memory.buffer, table: new Uint32Array(his.memory.buffer, his.table(), (n >>> 16) * 7 + (n & 65535) * 5) };
    };
  }
  // One of the `hands`: it answers with the picture in one piece of memory, which it gets back.
  function hand() {
    var reckon;
    onmessage = function (e) {
      var o = e.data, began = performance.now(), p, t, k, i, size = 0, parts = [], from;
      if (o instanceof WebAssembly.Module) return WebAssembly.instantiate(o, {}).then(function (his) { if (!his.exports.skip) throw 0; reckon = mind(his.exports); postMessage(0); }).catch(function () { postMessage(1); });
      p = reckon(o); if (!p) return;
      from = p.all; t = p.table = p.table.slice();
      for (i = k = 0; i < p.pictures; i++, k += 7) parts.push([k + 6, t[k + 3] * t[k + 4] * 4]);
      for (i = 0; i < p.meshes; i++, k += 5) parts.push([k + 1, t[k + 2] * 20], [k + 3, t[k + 4] * 4]);
      parts.forEach(function (a) { size += a[1]; });
      p.all = o.back && o.back.byteLength >= size ? o.back : new ArrayBuffer(size + (size >> 2) & ~3); size = 0;
      parts.forEach(function (a) { new Uint8Array(p.all, size, a[1]).set(new Uint8Array(from, t[a[0]], a[1])); t[a[0]] = size; size += a[1]; });
      p.moment = o.moment; p.cost = performance.now() - began;
      postMessage(p, [p.all]);
    };
  }
  function hire(module) {
    var text = URL.createObjectURL(new Blob(["var mind=" + mind + ";(" + hand + ")()"], { type: "text/javascript" })), all = [], k;
    for (k = 0; k < hands; k++) all.push(new Promise(function (ready, no) {
      var begun = false, w = { me: new Worker(text), open: 0, back: [], name: k }; crew.push(w);
      w.me.onerror = function () { if (!begun) return no(); hands = 0; anew(); }; w.me.onmessage = function (e) {
        if (typeof e.data === "number") return e.data ? no() : ready(begun = true);
        w.open--; count.cost += e.data.cost; count.all++; effort += (e.data.cost - effort) * .1; done[e.data.moment[0]] = [e.data, w];
      };
      w.me.postMessage(module);
    }));
    return Promise.all(all);
  }
  function dismiss() { crew.forEach(function (w) { w.me.terminate(); }); crew = []; up = false; done = {}; next = seen = from = 0; }
  // (`next`: the number of the next picture ordered, `seen`: of the next to be shown; those before `from` are of a time long gone.
  // `beat`: how long the screen shows one thing; `stand`: for how many beats a picture of his stands there. Where one costs much
  // it is two, always: thirty even ones a second move smoothly, forty-five uneven ones tremble. `last`: the moment of the one
  // ordered last, by `clock`, the seconds he has been drawn for.)
  var done = {}, next = 0, seen = 0, from = 0, lately = 0, clock = 0, last = 0, beat = 1 / 60, stand = 2, effort = 20;
  function ordered(dt, at, day) {
    var now = performance.now(), ahead, soon, late, p;
    function free() { return crew.reduce(function (a, b) { return b.open < a.open ? b : a; }); }
    function due(p) { return p && p[0].moment[1] < clock + beat / 2; }
    if (dt < beat * 1.5) beat += (dt - beat) * .02;
    clock += dt; stand = effort > 13 ? 2 : effort < 8 ? 1 : Math.min(2, stand);
    stand = Math.max(stand, Math.ceil(effort / crew.length / beat / 800)); soon = effort / beat / 1000;
    if (now - lately > 500) { from = next; last = clock; }
    lately = now;
    // (Ordered as many beats ahead as one takes and two more. Who fell behind goes on from where there is time enough.)
    for (ahead = Math.round((last - clock) / beat) + stand; ahead <= Math.max(4, soon + 2) && (p = free()).open < 2; ahead += stand) {
      while (ahead < soon) ahead += stand;
      crew.forEach(function (w) { var back = w === p && w.back.pop(); w.me.postMessage({ told: told, dt: clock + ahead * beat - last, day: day + ahead * beat, at: w === p && at, moment: [next, clock + ahead * beat], back: back }, back ? [back] : []); });
      p.open++; next++; told = {}; last = clock + ahead * beat;
    }
    // (Whose moment has come: the newest of them, and of the others only what is new in their textures.)
    while ((p = done[seen]) && (seen < from || due(p))) {
      delete done[seen++]; late = seen <= from || due(done[seen]);
      show(p[0], p[1].name, late); p[1].back.push(p[0].all);
      if (!late) { count.shown++; if (p[0].moment[1] < clock - beat / 2) count.behind++; }
    }
  }
  var core = {
    look: function (c, complex) { told.look = [hex(c.accent), hex(c.deep), hex(c.ink), hex(c.void), hex(c.alert), complex ? 1 : 0, Math.floor(Math.random() * 4294967295)]; },
    // `mood`: 0 nothing, 1 listening, 2 thinking, 3 speaking.
    state: function (mood, asleep, idle, failed) { told.state = [mood, asleep ? 1 : 0, idle ? 1 : 0, failed || told.state && told.state[3] ? 1 : 0]; },
    mind: function (layers, sir) { told.mind = [layers[0], layers[1], layers[2], layers[3], sir || 0]; },
    // His voice at this moment: its samples and how loud he is (0-1).
    hear: function (samples, rate, loud, speaking) { told.hear = [new Float32Array(samples), rate, loud, speaking ? 1 : 0]; },
    // `dt` seconds on: him `radius` large about (x, y) in the canvas's own points, or his voice alone.
    draw: function (dt, scale, x, y, radius, voice_alone, day_secs) {
      if (!up) return;
      var at = [canvas.width / scale, canvas.height / scale, scale, x, y, radius, voice_alone ? 1 : 0], now = told;
      if (crew.length) return ordered(dt, at, day_secs);
      told = {}; show(mine({ told: now, dt: dt, day: day_secs, at: at }), "page"); count.shown++;
    },
    // What the hands did since it was asked last: how many there are, the pictures shown, those that came after their moment,
    // and what one costs.
    pace: function () { var c = count; count = { shown: 0, behind: 0, all: 0, cost: 0 }; return { hands: crew.length, shown: c.shown, behind: c.behind, cost: c.all ? Math.round(c.cost / c.all * 10) / 10 : 0 }; },
    clear: clear
  };
  function start() {
    dismiss();
    return fetch(address).then(function (r) { return r.arrayBuffer(); }).then(function (b) { return WebAssembly.compile(b); }).then(function (module) {
      function alone() { dismiss(); return WebAssembly.instantiate(module, {}).then(function (his) { mine = mind(his.exports); }); }
      set_up();
      return hands && window.Worker ? new Promise(function (ready) { ready(hire(module)); }).catch(alone) : alone();
    }).then(function () { up = true; });
  }
  function anew() { start().then(function () { if (core.again) core.again(); }); }
  // (The browser took the graphics card away and gives it back: all begins anew.)
  canvas.addEventListener("webglcontextlost", function (e) { e.preventDefault(); }, false);
  canvas.addEventListener("webglcontextrestored", anew, false);
  start().then(function () { then(core); }, function () { then(null); });
}
