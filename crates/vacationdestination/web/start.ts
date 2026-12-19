// The page's start (web/index.html, docs/web.md): loads the module, whose
// start (src/web.rs) does the rest, and shows on the page why when it
// doesn't load. tools/build-web.sh compiles this into start.js beside the
// page and the wasm-bindgen glue.
import init from "./vacationdestination.js";

init().catch((e: unknown) => {
  const s = document.getElementById("status");
  if (!s) throw e;
  s.textContent = String(e);
  s.className = "error";
  s.style.display = "";
});
