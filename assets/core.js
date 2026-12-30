// His core in a browser, as it is on the PC: `core.wasm` is the HUD's own drawing (the crate `web/`), and this gives what it
// draws to the graphics card. JaiCore(canvas, address of core.wasm, then): `then` gets the core, or null where the browser
// can't do it (TVs before 2018).
function JaiCore(canvas, address, then) {
  "use strict";
  var how = { alpha: true, premultipliedAlpha: true, antialias: false, depth: false, stencil: false, powerPreference: "high-performance" };
  var gl = canvas.getContext("webgl2", how), wide = !!gl;
  if (!gl) { gl = canvas.getContext("webgl", how); wide = gl && gl.getExtension("OES_element_index_uint"); }
  if (!wide || !window.WebAssembly || !window.fetch) return then(null);
  var program, corners, order, textures, his, spots;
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
  var core = {
    look: function (c, complex) { his.look(hex(c.accent), hex(c.deep), hex(c.ink), hex(c.void), hex(c.alert), complex ? 1 : 0, Math.floor(Math.random() * 4294967295)); },
    // `mood`: 0 nothing, 1 listening, 2 thinking, 3 speaking.
    state: function (mood, asleep, idle, failed) { his.state(mood, asleep ? 1 : 0, idle ? 1 : 0, failed ? 1 : 0); },
    mind: function (layers, sir) { his.mind(layers[0], layers[1], layers[2], layers[3], sir || 0); },
    // His voice at this moment: its samples and how loud he is (0-1).
    hear: function (samples, rate, loud, speaking) { var at = his.sound(samples.length); new Float32Array(his.memory.buffer, at, samples.length).set(samples); his.hear(rate, loud, speaking ? 1 : 0); },
    // `dt` seconds on: him `radius` large about (x, y) in the canvas's own points, or his voice alone.
    draw: function (dt, scale, x, y, radius, voice_alone, day_secs) {
      var w = canvas.width / scale, h = canvas.height / scale, n = his.frame(dt, w, h, scale, x, y, radius, voice_alone ? 1 : 0, day_secs), pictures = n >>> 16, meshes = n & 65535, all = his.memory.buffer, t = new Uint32Array(all, his.table(), pictures * 7 + meshes * 5), k = 0, i;
      clear(); gl.uniform2f(spots, w, h);
      for (i = 0; i < pictures; i++, k += 7) {
        var pixels = new Uint8Array(all, t[k + 6], t[k + 3] * t[k + 4] * 4), old = textures[t[k]];
        if (!old) {
          old = textures[t[k]] = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, old);
          [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]].forEach(function (p) { gl.texParameteri(gl.TEXTURE_2D, p[0], p[1]); });
        } else gl.bindTexture(gl.TEXTURE_2D, old);
        if (t[k + 5]) gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, t[k + 3], t[k + 4], 0, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
        else gl.texSubImage2D(gl.TEXTURE_2D, 0, t[k + 1], t[k + 2], t[k + 3], t[k + 4], gl.RGBA, gl.UNSIGNED_BYTE, pixels);
      }
      for (i = 0; i < meshes; i++, k += 5) {
        gl.bindTexture(gl.TEXTURE_2D, textures[t[k]] || null);
        gl.bufferData(gl.ARRAY_BUFFER, new Uint8Array(all, t[k + 1], t[k + 2] * 20), gl.STREAM_DRAW);
        gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint32Array(all, t[k + 3], t[k + 4]), gl.STREAM_DRAW);
        gl.drawElements(gl.TRIANGLES, t[k + 4], gl.UNSIGNED_INT, 0);
      }
    },
    clear: clear
  };
  function start() { return fetch(address).then(function (r) { return r.arrayBuffer(); }).then(function (b) { return WebAssembly.instantiate(b, {}); }).then(function (m) { his = m.instance.exports; set_up(); }); }
  // (The browser took the graphics card away and gives it back: all begins anew.)
  canvas.addEventListener("webglcontextlost", function (e) { e.preventDefault(); }, false);
  canvas.addEventListener("webglcontextrestored", function () { start().then(function () { if (core.again) core.again(); }); }, false);
  start().then(function () { then(core); }, function () { then(null); });
}
