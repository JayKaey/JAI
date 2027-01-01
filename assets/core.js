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
  // (Deep, accent and hot of his own yellow, and of the theme he wears.)
  var HIS = [[1, .54, 0], [1, .83, 0], [1, .94, .62]], hues = HIS, program, corners, order, textures, spots, card, mine, up = false, crew = [], told = {}, count = { shown: 0, behind: 0, all: 0, cost: 0 };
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
    card = light(); told.glow = [card ? 1 : 0];
  }
  // His glow, made by the graphics card out of the bare map the lines filled: blurred and coloured to the last step as `Bloom::image` of
  // `src/holo.rs` does it, which cost a TV's processor half of a picture's time. Null where the card can't draw into half floats: then
  // the core goes on doing it itself.
  function light() {
    if (!window.WebGL2RenderingContext || !(gl instanceof WebGL2RenderingContext) || !(gl.getExtension("EXT_color_buffer_float") || gl.getExtension("EXT_color_buffer_half_float"))) return null;
    var rooms = {}, none = gl.createVertexArray(), head = "#version 300 es\nprecision highp float;precision highp int;precision highp sampler2D;uniform sampler2D map;out vec4 o;float at(ivec2 p){ivec2 s=textureSize(map,0);return p.x<0||p.y<0||p.x>=s.x||p.y>=s.y?0.:texelFetch(map,p,0).r;}";
    function made(text) {
      var p = gl.createProgram(), all = {};
      [[gl.VERTEX_SHADER, "#version 300 es\nvoid main(){gl_Position=vec4(vec2((gl_VertexID<<1)&2,gl_VertexID&2)*2.-1.,0.,1.);}"], [gl.FRAGMENT_SHADER, head + text]].forEach(function (a) { var s = gl.createShader(a[0]); gl.shaderSource(s, a[1]); gl.compileShader(s); gl.attachShader(p, s); });
      gl.linkProgram(p); if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw 0;
      ["map", "way", "reach", "wide", "deep", "accent", "hot"].forEach(function (n) { all[n] = gl.getUniformLocation(p, n); }); all.p = p; return all;
    }
    function room(inner, format, type, w, h, soft, drawn) {
      var t = gl.createTexture(), f = null; gl.bindTexture(gl.TEXTURE_2D, t);
      [[gl.TEXTURE_MIN_FILTER, soft ? gl.LINEAR : gl.NEAREST], [gl.TEXTURE_MAG_FILTER, soft ? gl.LINEAR : gl.NEAREST], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]].forEach(function (a) { gl.texParameteri(gl.TEXTURE_2D, a[0], a[1]); });
      gl.texImage2D(gl.TEXTURE_2D, 0, inner, w, h, 0, format, type, null);
      if (drawn) { f = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, f); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t, 0); if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) throw 0; }
      return { t: t, f: f, w: w, h: h };
    }
    function rooms_of(id, w, h) {
      var r = rooms[id], half = [w + 1 >> 1, h + 1 >> 1]; if (r && r.out.w === w && r.out.h === h) return r;
      if (r) Object.keys(r).forEach(function (k) { gl.deleteTexture(r[k].t); if (r[k].f) gl.deleteFramebuffer(r[k].f); });
      return rooms[id] = { energy: room(gl.R32F, gl.RED, gl.FLOAT, w, h), rows: room(gl.R16F, gl.RED, gl.HALF_FLOAT, w, h, false, true), near: room(gl.R16F, gl.RED, gl.HALF_FLOAT, half[0], half[1], true, true), far: room(gl.R16F, gl.RED, gl.HALF_FLOAT, half[0], half[1], true, true), out: room(gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, w, h, true, true) };
    }
    var blur, tone, seen = new Uint8Array(4);
    try {
      // (`reach`: below nought a map of half the cells, nought the tight glow's 1 2 3 2 1, else a box of so many cells to each side.)
      blur = made("uniform ivec2 way;uniform int reach;void main(){ivec2 p=ivec2(gl_FragCoord.xy);float sum=0.;if(reach<0){p*=2;sum=(at(p)+at(p+ivec2(1,0))+at(p+ivec2(0,1))+at(p+ivec2(1,1)))/4.;}else if(reach==0){for(int k=-2;k<=2;k++)sum+=at(p+way*k)*float(3-abs(k));sum/=9.;}else{for(int k=-reach;k<=reach;k++)sum+=at(p+way*k);sum/=float(2*reach+1);}o=vec4(sum,0.,0.,1.);}");
      tone = made("uniform sampler2D wide;uniform vec3 deep,accent,hot;void main(){ivec2 p=ivec2(gl_FragCoord.xy);float e=0.;for(int k=-2;k<=2;k++)e+=at(p+ivec2(0,k))*float(3-abs(k));e=e/9.*1.15+texture(wide,gl_FragCoord.xy*.5/vec2(textureSize(wide,0))).r*2.6;float x=1.-exp(-(floor(min(e*256.,1791.))+.5)/256.);vec3 c=mix(mix(deep,accent,smoothstep(.04,.5,x)),hot*.5+.5,smoothstep(.55,1.,x))*x;o=vec4(floor(c*255.)/255.,0.);}");
      rooms_of("", 8, 8);
      // (Tried once on a map whose colour is known: a card that gets it wrong is not trusted with him.)
      glow("", 8, 8, new Float32Array(64).fill(.25), HIS); gl.bindFramebuffer(gl.FRAMEBUFFER, rooms[""].out.f); gl.readPixels(4, 4, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, seen);
      if ([126, 104, 0].some(function (v, i) { return Math.abs(v - seen[i]) > 6; })) throw 0;
    } catch (e) { glow = null; }
    gl.bindFramebuffer(gl.FRAMEBUFFER, null); gl.bindVertexArray(null); gl.activeTexture(gl.TEXTURE0); gl.enable(gl.BLEND); gl.useProgram(program);
    return glow;
    function spread(r) { return r * (r + 1) / 3; }
    function glow(id, w, h, energy, colours) {
      var r = rooms_of(id, w, h), from, to, left = (3 * spread(Math.max(Math.floor(Math.max(w, h) / 26), 3)) - .9) / 4, pass, reach;
      function step(of, into, x, y, reach) {
        gl.bindFramebuffer(gl.FRAMEBUFFER, into.f); gl.viewport(0, 0, into.w, into.h); gl.bindTexture(gl.TEXTURE_2D, of.t);
        gl.uniform2i(blur.way, x, y); gl.uniform1i(blur.reach, reach); gl.drawArrays(gl.TRIANGLES, 0, 3);
      }
      gl.bindVertexArray(none); gl.disable(gl.BLEND); gl.bindTexture(gl.TEXTURE_2D, r.energy.t);
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, w, h, gl.RED, gl.FLOAT, energy);
      gl.useProgram(blur.p); step(r.energy, r.rows, 1, 0, 0); step(r.energy, r.near, 0, 0, -1);
      for (pass = 3, from = r.near, to = r.far; pass; pass--) {
        for (reach = 0; spread(reach + 1) <= left / pass + .34 * spread(1); reach++);
        left -= spread(reach); if (reach) { step(from, to, 1, 0, reach); step(to, from, 0, 1, reach); }
      }
      gl.useProgram(tone.p); gl.bindFramebuffer(gl.FRAMEBUFFER, r.out.f); gl.viewport(0, 0, w, h);
      gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, from.t); gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, r.rows.t);
      gl.uniform1i(tone.wide, 1); ["deep", "accent", "hot"].forEach(function (n, k) { gl.uniform3fv(tone[n], (colours || hues)[k]); }); gl.drawArrays(gl.TRIANGLES, 0, 3);
      gl.bindFramebuffer(gl.FRAMEBUFFER, null); gl.bindVertexArray(null); gl.enable(gl.BLEND); gl.useProgram(program);
      textures[id] = r.out.t;
    }
  }
  function hex(c) { return parseInt(String(c || "#000000").slice(1), 16) || 0; }
  function clear() { gl.viewport(0, 0, canvas.width, canvas.height); gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT); }
  // One picture onto the graphics card. `unseen`: of one that comes too late only what is new in its textures.
  function show(p, whose, unseen) {
    var all = p.all, t = p.table, i, k = 0, id, pixels, old;
    for (i = 0; i < p.pictures; i++, k += 7) {
      id = whose + ":" + t[k]; old = textures[id];
      // (A glow's bare map. Of a picture nobody sees none is made: the next one of his brings a whole new one.)
      if (t[k + 5] & 2) { if (!unseen) card(id, t[k + 3], t[k + 4], new Float32Array(all, t[k + 6], t[k + 3] * t[k + 4])); continue; }
      pixels = new Uint8Array(all, t[k + 6], t[k + 3] * t[k + 4] * 4);
      if (!old) {
        old = textures[id] = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, old);
        [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]].forEach(function (p) { gl.texParameteri(gl.TEXTURE_2D, p[0], p[1]); });
      } else gl.bindTexture(gl.TEXTURE_2D, old);
      if (t[k + 5]) gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, t[k + 3], t[k + 4], 0, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
      else gl.texSubImage2D(gl.TEXTURE_2D, 0, t[k + 1], t[k + 2], t[k + 3], t[k + 4], gl.RGBA, gl.UNSIGNED_BYTE, pixels);
    }
    if (unseen) return;
    clear(); gl.uniform2f(spots, p.w, p.h);
    for (i = 0; i < p.meshes; i++, k += 5) {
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
      ["glow", "look", "state", "mind"].forEach(function (k) { if (o.told[k]) his[k].apply(null, o.told[k]); });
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
    look: function (c, complex) {
      var rgb = [c.deep, c.accent].map(function (c) { var n = hex(c); return [n >> 16 & 255, n >> 8 & 255, n & 255]; });
      hues = rgb.concat([rgb[1].map(function (v) { return Math.round(v + (255 - v) * .62); })]).map(function (c) { return c.map(function (v) { return v / 255; }); });
      told.look = [hex(c.accent), hex(c.deep), hex(c.ink), hex(c.void), hex(c.alert), complex ? 1 : 0, Math.floor(Math.random() * 4294967295)];
    },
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
    pace: function () { var c = count; count = { shown: 0, behind: 0, all: 0, cost: 0 }; return { hands: crew.length, card: card ? 1 : 0, shown: c.shown, behind: c.behind, cost: c.all ? Math.round(c.cost / c.all * 10) / 10 : 0 }; },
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
