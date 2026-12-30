// J.A.I.'s app on the TV: a frame around the page his PC serves. It looks for him where he was last, says when he doesn't
// answer, and brings him back by itself when his PC is there again. (For TVs since 2017: no newer JavaScript than theirs.)
(function () {
  "use strict";
  var places = "__PLACES__", pass = "__PASS__", him = document.getElementById("him"), why = document.getElementById("why");
  var german = /^de/i.test(navigator.language), at = 0, tries = 0, until = 0;
  function seek() {
    document.body.className = ""; tries++;
    // (His PC may have another address by now, or a name in this network.)
    if (tries > 1) at = (at + 1) % places.length;
    why.textContent = tries < 3 ? "" : german ? "Sein PC antwortet nicht. Ist er an?" : "His PC doesn't answer. Is it on?";
    until = Date.now() + Math.min(20000, 5000 + tries * 2000);
    him.src = places[at] + "/tv?pass=" + pass + "&t=" + Date.now();
  }
  function rest() { him.src = "about:blank"; document.body.className = ""; until = Infinity; }
  // Back on the remote, or "come back to the PC": the TV shows what it did before. The app only steps aside, so that the
  // next press has it there at once.
  function leave() { rest(); try { tizen.application.getCurrentApplication().hide(); } catch (e) {} }
  window.addEventListener("message", function (e) {
    var said = e.data && e.data.jai;
    if (e.source !== him.contentWindow || !said) return;
    if (said === "here") { if (!document.body.className) { document.body.className = "here"; him.focus(); him.contentWindow.focus(); } tries = 0; until = Date.now() + 15000; }
    else if (said === "lost") { tries = 0; until = Date.now() + 1500; }
    else if (said === "leave") leave();
  });
  document.addEventListener("keydown", function (e) { if (e.keyCode === 10009) leave(); else if (until === Infinity) seek(); });
  document.addEventListener("visibilitychange", function () { if (document.hidden) rest(); else { tries = 0; seek(); } });
  setInterval(function () { if (!document.hidden && Date.now() > until) seek(); }, 500);
  // (No screen saver over him.)
  try { webapis.appcommon.setScreenSaver(webapis.appcommon.AppCommonScreenSaverState.SCREEN_SAVER_OFF); } catch (e) {}
  seek();
})();
