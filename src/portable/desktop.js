// The focused webview delivers every modifier edge, including short right-side taps.
const heldModifiers = new Set();
function recordKey(event) {
  if (!document.querySelector(".recorder-pop:not([hidden])")) {
    heldModifiers.clear();
    return;
  }
  if (!event.metaKey && !event.ctrlKey && !event.altKey &&
      (event.code === "Tab" || (!event.shiftKey && ["Space", "Enter"].includes(event.code)))) return;
  event.preventDefault();
  event.stopImmediatePropagation();
  if (event.repeat) return;
  // WebKitGTK reports Super as OSLeft/OSRight. WebView2 reports MetaLeft/MetaRight.
  const code = event.code.replace(/^OS(Left|Right)$/, "Meta$1");
  if (/^(Control|Alt|Shift|Meta)(Left|Right)$/.test(code)) {
    if (event.type === "keydown") heldModifiers.add(code);
    else heldModifiers.delete(code);
    window.ipc.postMessage("modifiers:" + [...heldModifiers].join(","));
    return;
  }
  if (event.type !== "keydown") return;
  if (event.code === "Escape") return window.ipc.postMessage("end-capture");
  const mods = (event.ctrlKey ? 4096 : 0) | (event.altKey ? 2048 : 0) |
               (event.shiftKey ? 512 : 0) | (event.metaKey ? 256 : 0);
  window.ipc.postMessage("chord:" + mods + ":" + event.code);
}
document.addEventListener("keydown", recordKey, true);
document.addEventListener("keyup", recordKey, true);
window.addEventListener("blur", () => heldModifiers.clear());

document.addEventListener("click", event => {
  const cmd = event.target.closest("button")?.dataset.action;
  if (cmd === "capture") heldModifiers.clear();
  if (cmd !== "clear" && !cmd?.startsWith("delete:")) return;
  if (!confirm(cmd === "clear" ? "Delete all transcripts?" : "Delete this transcript?")) {
    event.stopImmediatePropagation();
    event.preventDefault();
  }
}, true);
