// Capture only while the user is editing the shortcut in the foreground.
document.addEventListener("keydown", event => {
  if (!document.querySelector('[data-action="end-capture"]')) return;
  event.preventDefault();
  event.stopImmediatePropagation();
  if (event.repeat) return;
  if (event.code === "Escape") return window.ipc.postMessage("end-capture");
  if (/^(Control|Alt|Shift|Meta)(Left|Right)$/.test(event.code)) return;
  const mods = (event.ctrlKey ? 4096 : 0) | (event.altKey ? 2048 : 0) |
               (event.shiftKey ? 512 : 0) | (event.metaKey ? 256 : 0);
  window.ipc.postMessage("chord:" + mods + ":" + event.code);
}, true);

document.addEventListener("click", event => {
  const cmd = event.target.closest("button")?.dataset.action;
  if (cmd !== "clear" && !cmd?.startsWith("delete:")) return;
  if (!confirm(cmd === "clear" ? "Delete all transcripts?" : "Delete this transcript?")) {
    event.stopImmediatePropagation();
    event.preventDefault();
  }
}, true);
