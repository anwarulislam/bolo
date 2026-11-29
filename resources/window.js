// The Rust controller owns the model and renders each page. Only local UI events cross this bridge.
const send = (action) => window.webkit.messageHandlers.bolo.postMessage(action);
let lastPage;
let requestedRecorder = false;
function placeRecorder() {
  const popup = document.querySelector(".recorder-pop:not([hidden])");
  if (!popup) return;
  const anchor = document.querySelector(".recorder").getBoundingClientRect();
  const width = popup.offsetWidth, height = popup.offsetHeight;
  const center = anchor.left + anchor.width / 2;
  const left = Math.max(10, Math.min(innerWidth - width - 10, center - width / 2));
  const below = anchor.top - height - 9 < 10;
  popup.classList.toggle("below", below);
  popup.style.left = left + "px";
  popup.style.top = Math.max(8, Math.min(innerHeight - height - 8,
    below ? anchor.bottom + 9 : anchor.top - height - 9)) + "px";
  popup.style.setProperty("--tip", Math.max(15, Math.min(width - 15, center - left)) + "px");
}
window.addEventListener("resize", placeRecorder);
document.addEventListener("scroll", placeRecorder, true);
function render(body, page, theme, accent) {
  const root = document.documentElement;
  root.dataset.theme = theme;
  root.dataset.accent = accent;
  const oldScroll = document.querySelector("main")?.scrollTop || 0;
  const focused = document.activeElement?.dataset.action;
  const openDetails = [
    ...document.querySelectorAll("details[open] summary"),
  ].map((el) => el.textContent);
  const expanded = [...document.querySelectorAll(".entry.expanded")].map(
    (el) => el.id
  );
  const wasRecording = !!document.querySelector(".recorder-pop:not([hidden])");
  document.body.innerHTML = body;
  const studio = document.querySelector(".setup");
  voiceprint(studio?.querySelector(".sculpture"), Number(studio?.dataset.step));
  if (studio && page !== lastPage) {
    studio.querySelector(".setup-content").classList.add("setup-enter");
    studio.querySelector(".sculpture").classList.add("setup-enter");
    if (lastPage !== undefined) {
      const heading = studio.querySelector("h1");
      heading.tabIndex = -1;
      heading.focus({ preventScroll: true });
    }
  }
  if (page === lastPage) {
    for (const el of document.querySelectorAll("details"))
      el.open = openDetails.includes(el.firstElementChild.textContent);
    for (const id of expanded)
      document.getElementById(id)?.classList.add("expanded");
    if (focused)
      document
        .querySelector('[data-action="' + CSS.escape(focused) + '"]')
        ?.focus({ preventScroll: true });
    const main = document.querySelector("main");
    if (main) main.scrollTop = oldScroll;
  }
  const popup = document.querySelector(".recorder-pop");
  const field = document.querySelector(".key-field");
  if (popup && requestedRecorder) {
    document.body.append(popup);
    popup.hidden = false;
    field.parentElement.classList.add("open");
    field.setAttribute("aria-expanded", "true");
    if (!wasRecording) field.scrollIntoView({ block: "nearest" });
    placeRecorder();
    if (!wasRecording || focused === "end-capture") popup.querySelector("button").focus({ preventScroll: true });
  } else {
    popup?.remove();
    if (wasRecording) {
      requestedRecorder = false;
      if (page === lastPage) field?.focus({ preventScroll: true });
    }
  }
  lastPage = page;
  for (const el of document.querySelectorAll(".entry")) {
    const text = el.querySelector(".transcript");
    const more = el.querySelector(".expand");
    more.hidden =
      !el.classList.contains("expanded") &&
      text.scrollHeight <= text.clientHeight + 1;
    more.textContent = el.classList.contains("expanded")
      ? "Show less"
      : "Show more";
  }
}
function meter(time, level) {
  for (const el of document.querySelectorAll(".live-time"))
    el.textContent = time;
  for (const el of document.querySelectorAll(".live-meter"))
    el.style.setProperty("--level", level);
}
document.addEventListener("click", (event) => {
  const popup = document.querySelector(".recorder-pop:not([hidden])");
  const button = event.target.closest("button");
  if (popup && !popup.contains(event.target)) {
    send("end-capture");
    if (button?.dataset.action === "capture") return;
  }
  if (button?.dataset.action === "capture") requestedRecorder = true;
  if (!button || button.disabled) return;
  if (button.classList.contains("expand")) {
    button.textContent = button.closest(".entry").classList.toggle("expanded")
      ? "Show less"
      : "Show more";
  } else if (button.dataset.action) send(button.dataset.action);
});
document.addEventListener("keydown", (event) => {
  const recorder = document.querySelector(".recorder-pop:not([hidden])");
  if (recorder) {
    if (event.key === "Tab") {
      event.preventDefault();
      recorder.querySelector("button").focus();
    } else if (event.key === "Escape") {
      event.preventDefault();
      send("end-capture");
    }
    return;
  }
  if (event.repeat || event.metaKey || event.ctrlKey || event.altKey) return;
  if (
    event.key === "Escape" &&
    document.querySelector('footer [data-action="back"]')
  )
    send("back");
  if (
    event.key === "Enter" &&
    (event.target === document.body || event.target.matches(".setup h1"))
  )
    document.querySelector("footer .primary")?.click();
});
document.addEventListener("dragover", (e) => e.preventDefault());
document.addEventListener("drop", (e) => e.preventDefault());
send("ready");
function copied(action) {
  requestAnimationFrame(() => {
    const button = document.querySelector(
      '[data-action="' + CSS.escape(action) + '"]'
    );
    if (!button) return;
    const icon = button.innerHTML;
    button.textContent = "✓";
    button.setAttribute("aria-label", "Copied");
    setTimeout(() => {
      button.innerHTML = icon;
      button.setAttribute("aria-label", "Copy transcript");
    }, 1500);
  });
}
