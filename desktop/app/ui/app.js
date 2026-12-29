const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const byId = (id) => document.getElementById(id);

const STATUS = {
  connecting: "Connecting",
  waiting: "Waiting for phone",
  secured: "Connected",
  offline: "Offline",
  refused: "Refused",
};

const CALL_KIND = {
  incoming: "Incoming",
  outgoing: "Outgoing",
  missed: "Missed",
  rejected: "Rejected",
  blocked: "Blocked",
  voicemail: "Voicemail",
  other: "Other",
};

const CALL_ICON = {
  incoming: "#i-call-incoming",
  outgoing: "#i-call-outgoing",
  missed: "#i-call-missed",
  rejected: "#i-close",
  blocked: "#i-call-blocked",
  voicemail: "#i-call-voicemail",
  other: "#i-call",
};

let view = null;
let section = "home";
let lastSection = "home";
let failure = "";
let dismissed = "";
let map = null;
let screenUrl = "";
let screenFps = 0;
let screenPointer = null;
let wheelTimer = null;
let wheelDelta = 0;
let wheelAnchor = null;
let lastControlAt = 0;

const CONTROL_INTERVAL_MS = 100;
const TAP_SLOP_PX = 6;

function report(message) {
  failure = message ?? "";
  dismissed = "";
  showProblem();
}

function showProblem() {
  const message = failure || view?.problem || "";
  byId("problem-text").textContent = message;
  byId("problem").hidden = !message || message === dismissed;
}

function tint(app) {
  let sum = 0;
  for (const letter of app) sum = (sum + letter.codePointAt(0)) % 5;
  return sum;
}

function when(milliseconds) {
  const date = new Date(milliseconds);
  if (Number.isNaN(date.getTime())) return "";
  const time = date.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  if (date.toDateString() === new Date().toDateString()) return time;
  return `${date.toLocaleDateString([], { day: "numeric", month: "short" })}, ${time}`;
}

function callDuration(seconds) {
  if (!Number.isFinite(seconds) || seconds <= 0) return "";
  const total = Math.floor(seconds);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const secs = total % 60;
  const pad = (value) => String(value).padStart(2, "0");
  return hours > 0 ? `${hours}:${pad(minutes)}:${pad(secs)}` : `${minutes}:${pad(secs)}`;
}

function element(name, className, text) {
  const node = document.createElement(name);
  node.className = className;
  node.textContent = text;
  return node;
}

function svgIcon(href, size) {
  const namespace = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(namespace, "svg");
  svg.setAttribute("width", String(size));
  svg.setAttribute("height", String(size));
  svg.setAttribute("aria-hidden", "true");
  const use = document.createElementNS(namespace, "use");
  use.setAttribute("href", href);
  svg.append(use);
  return svg;
}

function picture(app) {
  const icon = Object.hasOwn(view.icons, app) ? view.icons[app] : "";
  if (!icon) return element("span", `initial tint-${tint(app)}`, [...app][0]?.toUpperCase() ?? "?");
  const image = element("img", "logo", "");
  image.src = icon;
  image.alt = "";
  return image;
}

function item(notification) {
  const row = document.createElement("li");
  const initial = picture(notification.app);
  initial.setAttribute("aria-hidden", "true");
  const meta = element("div", "meta", "");
  if (notification.title) meta.append(element("strong", "", notification.title));
  meta.append(
    element("span", "app", notification.app),
    element("time", "", when(notification.time)),
  );
  const body = document.createElement("div");
  body.append(meta, element("div", "text", notification.text));
  row.append(initial, body);
  return row;
}

function callItem(call) {
  const row = document.createElement("li");
  const kind = Object.hasOwn(CALL_KIND, call.kind) ? call.kind : "other";
  const badge = element("span", `call-badge kind-${kind}`, "");
  badge.setAttribute("aria-hidden", "true");
  badge.append(svgIcon(CALL_ICON[kind], 18));
  const meta = element("div", "meta", "");
  meta.append(
    element("strong", "", call.name || call.number || "Unknown number"),
    element("span", `app${kind === "missed" ? " missed" : ""}`, CALL_KIND[kind]),
    element("time", "", when(call.time)),
  );
  const length = callDuration(call.duration);
  if (length) meta.append(element("span", "duration", length));
  const body = document.createElement("div");
  body.append(meta);
  if (call.name && call.number) body.append(element("div", "call-number", call.number));
  row.append(badge, body);
  return row;
}

function detail() {
  if (view.link === "secured") return "End-to-end encrypted";
  if (view.link === "waiting") return view.paired ? "Your phone isn't connected" : "No phone paired yet";
  if (view.link === "connecting") return "Reaching your relay";
  return view.detail;
}

function relayState() {
  if (view.link === "secured" || view.link === "waiting") return "Connected to your relay";
  if (view.link === "connecting") return "Connecting to your relay";
  if (view.link === "refused") return "Your relay refused this PC";
  return "Can't reach your relay";
}

function showFind() {
  const { find } = view;
  const linked = view.link === "secured";
  map ??= createMap(byId("map"));
  map.show(find.fix);
  byId("zoom").hidden = !find.fix;
  byId("attribution").hidden = !find.fix;

  let title = "Your phone's last location";
  let text = find.fix ? `${when(find.fix.time)}, within ${find.fix.accuracy} m.` : "";
  if (!find.fix) {
    title = "No location yet";
    if (!linked) text = "Connect your phone to find it.";
    else if (!find.can_locate) text = "Turn on Share location on your phone to see it on the map.";
    else text = "Your phone only sends its location when you ask.";
  }
  if (find.locating) text = "Asking your phone…";
  else if (find.location_failed) text = `Your phone couldn't get its location.${find.fix ? ` Showing ${when(find.fix.time)}.` : ""}`;
  byId("find-title").textContent = title;
  byId("find-text").textContent = text;

  const ring = byId("ring");
  ring.textContent = find.ringing ? "Stop ringing" : "Ring phone";
  ring.disabled = !linked || !(find.can_ring || find.ringing);
  const locate = byId("locate");
  locate.textContent = find.locating ? "Locating" : "Update location";
  locate.disabled = !linked || !find.can_locate || find.locating;
  byId("center").disabled = !find.fix;

  let note = "";
  if (find.ringing) note = "Ringing. It stops by itself after a minute.";
  else if (linked && !find.can_ring) note = "Turn on Ring this phone on your phone to ring it from here.";
  byId("ring-note").textContent = note;
  byId("ring-note").hidden = !note;
}

async function command(name, args) {
  report();
  try {
    await invoke(name, args);
  } catch (error) {
    report(String(error));
  }
}

function show() {
  const onFind = section === "find" && !view.qr;
  const onCalls = section === "calls" && !view.qr;
  const onScreen = section === "screen" && !view.qr;
  const onSettings = section === "settings";
  const screen = !view.set_up
    ? "setup"
    : onSettings
      ? "settings"
      : view.qr
        ? "pairing"
        : onCalls
          ? "calls-view"
          : onFind
            ? "find-view"
            : onScreen
              ? "screen-view"
              : "notifications-view";
  for (const id of [
    "setup",
    "notifications-view",
    "calls-view",
    "find-view",
    "screen-view",
    "pairing",
    "settings",
  ]) {
    byId(id).hidden = id !== screen;
  }
  byId("sidebar").hidden = !view.set_up;
  byId("nav-calls").hidden = Boolean(view.qr);
  byId("nav-find").hidden = Boolean(view.qr);
  byId("nav-screen").hidden = Boolean(view.qr);
  byId("nav-screen-live").hidden = view.screen?.status !== "live";
  for (const [id, current] of [
    ["nav-home", !onSettings && !onCalls && !onFind && !onScreen],
    ["nav-find", onFind],
    ["nav-calls", onCalls],
    ["nav-screen", onScreen],
    ["avatar", onSettings],
  ]) {
    if (current) byId(id).setAttribute("aria-current", "page");
    else byId(id).removeAttribute("aria-current");
  }
  byId("avatar").parentElement.classList.toggle("current", onSettings);
  if (screen === "find-view") showFind();
  if (screen === "screen-view") showScreen();
}

function luminance(color) {
  const [red, green, blue] = [1, 3, 5].map((start) => {
    const part = parseInt(color.slice(start, start + 2), 16) / 255;
    return part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
}

function paint(colors) {
  const avatar = byId("avatar");
  if (colors.length === 0) {
    avatar.style.background = "";
    delete avatar.dataset.glyph;
    return;
  }
  const stops =
    colors.length === 1 ? [colors[0], `color-mix(in srgb, ${colors[0]} 65%, black)`] : colors;
  avatar.style.background = `linear-gradient(135deg, ${stops.join(", ")})`;
  const middle =
    colors.length === 2
      ? (luminance(colors[0]) + luminance(colors[1])) / 2
      : luminance(colors[colors.length === 3 ? 1 : 0]);
  avatar.dataset.glyph = middle > 0.18 ? "dark" : "light";
}

function render(next) {
  view = next;
  if (!view.set_up) {
    section = "home";
    lastSection = "home";
  } else if (view.qr && (section !== "settings" || lastSection !== "home")) {
    if (section !== "settings") section = "home";
    lastSection = "home";
  }
  showProblem();
  byId("update").hidden = !view.update;
  byId("update-text").textContent = view.update ? `Tether ${view.update} is available.` : "";
  if (view.update && byId("update-status").textContent === "You're up to date.") {
    byId("update-status").hidden = true;
    byId("update-status").textContent = "";
  }

  byId("nav-home-label").textContent = view.qr ? "Pair your phone" : "Notifications";
  byId("nav-home-icon").setAttribute("href", view.qr ? "#i-phone" : "#i-bell");
  byId("dot").dataset.link = view.link;
  byId("status").textContent = STATUS[view.link];
  paint(view.colors);
  byId("detail").textContent = detail();
  byId("detail").title = detail();

  const source = view.qr ? `data:image/svg+xml,${encodeURIComponent(view.qr)}` : "";
  if (byId("qr").getAttribute("src") !== source) byId("qr").setAttribute("src", source);
  byId("pairing-waits").hidden = view.link === "waiting" || view.link === "secured";

  const clear = byId("clear-notifications");
  clear.disabled = !view.can_clear || !view.notifications.length;
  clear.title = view.can_clear
    ? "Clear mirrored notifications on this PC and your phone"
    : "Connect a phone with an updated version of Tether to clear notifications";
  byId("empty").hidden = view.notifications.length > 0;
  byId("notifications").replaceChildren(...view.notifications.map(item));

  byId("calls-empty").hidden = view.calls.length > 0;
  byId("calls").replaceChildren(...view.calls.map(callItem));

  byId("phone-title").textContent = view.paired ? "Your phone is paired" : "No phone paired yet";
  byId("phone-text").textContent = view.paired
    ? "Unpair to stop receiving its notifications."
    : "Unpair to start again with a new setup string.";
  byId("relay-state").textContent = relayState();
  byId("relay").textContent = view.relay ?? "";
  byId("relay-warning").hidden = !(view.relay ?? "").toLowerCase().startsWith("ws://");
  byId("mute-popups").checked = Boolean(view.muted);
  byId("autostart").checked = Boolean(view.autostart);
  showDnd();
  showScreen();
  byId("version").textContent = `Tether ${view.version}`;
  show();
}

function clearScreenFrame() {
  if (screenUrl) {
    URL.revokeObjectURL(screenUrl);
    screenUrl = "";
  }
  screenFps = 0;
  screenPointer = null;
  if (wheelTimer) {
    clearTimeout(wheelTimer);
    wheelTimer = null;
  }
  wheelDelta = 0;
  wheelAnchor = null;
  const img = byId("screen-image");
  img.removeAttribute("src");
  img.hidden = true;
}

function showScreen() {
  const screen = view?.screen ?? {
    available: false,
    allowed: false,
    status: "idle",
    can_control: false,
    width: 0,
    height: 0,
    fps: 0,
  };
  const linked = view?.link === "secured";
  const live = linked && screen.allowed && screen.status === "live";
  const waiting = linked && screen.status === "waiting_approval";
  const controllable = live && Boolean(screen.can_control);
  if (!live) clearScreenFrame();

  const img = byId("screen-image");
  img.classList.toggle("controllable", controllable);
  const hasFrame = live && Boolean(screenUrl);
  img.hidden = !hasFrame;
  byId("screen-empty").hidden = hasFrame;

  const meta = byId("screen-meta");
  if (live) {
    const fps = screenFps || screen.fps || 0;
    const size = screen.width && screen.height ? `${screen.width}×${screen.height}` : "";
    meta.textContent = [fps ? `${fps} fps` : "Live", size].filter(Boolean).join(" · ");
  } else if (waiting) {
    meta.textContent = "Waiting for approval";
  } else {
    meta.textContent = "";
  }

  const toggle = byId("screen-toggle");
  if (live || waiting) {
    toggle.textContent = "Stop";
    toggle.className = "danger";
    toggle.disabled = !linked;
  } else {
    toggle.textContent = "Start";
    toggle.className = "primary";
    toggle.disabled = !linked || !screen.available || !screen.allowed;
  }

  let title = "Phone screen";
  let text = "";
  if (!linked) text = "Connect your phone to share its screen.";
  else if (!screen.available) text = "Update Tether on your phone to share its screen.";
  else if (!screen.allowed) text = "Turn on Allow screen sharing on your phone.";
  else if (waiting) {
    title = "Approve on your phone";
    text = "Tap Share on the notification to start streaming.";
  } else if (screen.status === "denied") {
    title = "Request declined";
    text = "Screen sharing was declined on your phone. Try again when ready.";
  } else if (screen.status === "unavailable") {
    title = "Screen unavailable";
    text = "Another desktop may already be watching, or capture isn't available.";
  } else if (live) {
    title = "Starting stream…";
    text = "Waiting for the first frame from your phone.";
  } else {
    text = "Click Start to ask your phone to share its screen for this session.";
  }
  byId("screen-title").textContent = title;
  byId("screen-text").textContent = text;
  byId("screen-control-hint").hidden = !live || controllable;
  byId("screen-nav").hidden = !controllable;
}

function handleScreenFrame(payload) {
  if (!view || view.link !== "secured" || !view.screen?.allowed || view.screen.status !== "live") {
    return;
  }
  const binary = atob(payload.data);
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1) bytes[index] = binary.charCodeAt(index);
  const nextUrl = URL.createObjectURL(new Blob([bytes], { type: "image/jpeg" }));
  const img = byId("screen-image");
  img.src = nextUrl;
  if (screenUrl) URL.revokeObjectURL(screenUrl);
  screenUrl = nextUrl;
  screenFps = payload.fps ?? 0;
  view.screen.width = payload.width;
  view.screen.height = payload.height;
  showScreen();
}

function contentRect(img) {
  const rect = img.getBoundingClientRect();
  const natW = img.naturalWidth || view?.screen?.width || 0;
  const natH = img.naturalHeight || view?.screen?.height || 0;
  if (!rect.width || !rect.height || !natW || !natH) return null;
  const scale = Math.min(rect.width / natW, rect.height / natH);
  const width = natW * scale;
  const height = natH * scale;
  return {
    left: rect.left + (rect.width - width) / 2,
    top: rect.top + (rect.height - height) / 2,
    width,
    height,
  };
}

function normalizedPoint(event) {
  const box = contentRect(byId("screen-image"));
  if (!box) return null;
  if (
    event.clientX < box.left ||
    event.clientX > box.left + box.width ||
    event.clientY < box.top ||
    event.clientY > box.top + box.height
  ) {
    return null;
  }
  return {
    x: (event.clientX - box.left) / box.width,
    y: (event.clientY - box.top) / box.height,
  };
}

function canControlScreen() {
  return (
    view?.link === "secured" &&
    view.screen?.allowed &&
    view.screen?.status === "live" &&
    Boolean(view.screen?.can_control)
  );
}

function sendScreenControl(control) {
  if (!canControlScreen()) return;
  const now = performance.now();
  if (now - lastControlAt < CONTROL_INTERVAL_MS) return;
  lastControlAt = now;
  command("screen_control", { control });
}

function showDnd() {
  const { dnd } = view;
  const linked = view.link === "secured";
  const toggle = byId("dnd-toggle");
  const status = byId("dnd-status");
  toggle.checked = Boolean(dnd.on);
  toggle.disabled = !linked || !dnd.available || (dnd.on && !dnd.can_turn_off);
  if (!linked) status.textContent = "Connect your phone to control Do not disturb.";
  else if (!dnd.available) status.textContent = "Turn on Do not disturb access on your phone";
  else if (dnd.on && !dnd.can_turn_off) {
    status.textContent = "On (turned on on your phone — can't be turned off from here)";
  } else status.textContent = dnd.on ? "On" : "Off";
}

function ask(title, text, action) {
  const dialog = byId("confirm");
  byId("confirm-title").textContent = title;
  byId("confirm-text").textContent = text;
  byId("confirm-ok").textContent = action;
  dialog.returnValue = "cancel";
  dialog.showModal();
  return new Promise((resolve) => {
    dialog.addEventListener("close", () => resolve(dialog.returnValue === "ok"), { once: true });
  });
}

async function busy(button, label, work) {
  const before = button.textContent;
  button.disabled = true;
  button.textContent = label;
  report();
  try {
    await work();
  } catch (error) {
    report(String(error));
  } finally {
    button.disabled = false;
    button.textContent = before;
  }
}

async function unpair() {
  const sure = await ask(
    "Unpair this PC?",
    "Notifications stop arriving. To pair again, your phone has to scan a new code.",
    "Unpair",
  );
  if (!sure) return;
  await busy(byId("unpair"), "Unpairing", async () => {
    try {
      await invoke("unpair", { withoutRelay: false });
    } catch (error) {
      const forget = await ask(
        "The relay could not be told",
        `${error}. You can still forget the pairing on this PC.`,
        "Forget anyway",
      );
      if (forget) await invoke("unpair", { withoutRelay: true });
    }
  });
}

async function checkForUpdates() {
  const status = byId("update-status");
  status.hidden = true;
  status.textContent = "";
  await busy(byId("check-updates"), "Checking", async () => {
    const version = await invoke("check_for_updates");
    status.textContent = version
      ? `Tether ${version} is available.`
      : "You're up to date.";
    status.hidden = false;
  });
}

function open(next) {
  if (next !== "settings") lastSection = next;
  section = next;
  show();
}

byId("nav-home").addEventListener("click", () => open("home"));
byId("nav-calls").addEventListener("click", () => open("calls"));
byId("nav-find").addEventListener("click", () => {
  open("find");
  const { find } = view;
  if (view.link === "secured" && find.can_locate && !find.locating) command("locate_phone");
});
byId("nav-screen").addEventListener("click", () => open("screen"));
byId("screen-toggle").addEventListener("click", () => {
  const status = view?.screen?.status;
  if (status === "live" || status === "waiting_approval") command("screen_stop");
  else command("screen_start");
});
byId("screen-back").addEventListener("click", () => sendScreenControl({ action: "back" }));
byId("screen-home").addEventListener("click", () => sendScreenControl({ action: "home" }));
byId("screen-recents").addEventListener("click", () => sendScreenControl({ action: "recents" }));
byId("screen-image").addEventListener("pointerdown", (event) => {
  if (!canControlScreen() || event.button !== 0) return;
  const point = normalizedPoint(event);
  if (!point) return;
  screenPointer = {
    id: event.pointerId,
    x: point.x,
    y: point.y,
    clientX: event.clientX,
    clientY: event.clientY,
    at: performance.now(),
  };
  event.currentTarget.setPointerCapture(event.pointerId);
});
byId("screen-image").addEventListener("pointerup", (event) => {
  const down = screenPointer;
  screenPointer = null;
  if (!down || down.id !== event.pointerId || !canControlScreen()) return;
  const moved = Math.hypot(event.clientX - down.clientX, event.clientY - down.clientY);
  if (moved < TAP_SLOP_PX) {
    sendScreenControl({ action: "tap", x: down.x, y: down.y });
    return;
  }
  const up = normalizedPoint(event);
  if (!up) return;
  const duration_ms = Math.min(2000, Math.max(1, Math.round(performance.now() - down.at)));
  sendScreenControl({
    action: "swipe",
    x1: down.x,
    y1: down.y,
    x2: up.x,
    y2: up.y,
    duration_ms,
  });
});
byId("screen-image").addEventListener("pointercancel", () => {
  screenPointer = null;
});
byId("screen-image").addEventListener(
  "wheel",
  (event) => {
    if (!canControlScreen()) return;
    const point = normalizedPoint(event);
    if (!point) return;
    event.preventDefault();
    wheelDelta += event.deltaY;
    wheelAnchor ??= point;
    if (wheelTimer) return;
    wheelTimer = setTimeout(() => {
      const delta = wheelDelta;
      const anchor = wheelAnchor;
      wheelDelta = 0;
      wheelAnchor = null;
      wheelTimer = null;
      if (!anchor || Math.abs(delta) < 1) return;
      const distance = Math.min(0.35, Math.max(0.08, Math.abs(delta) / 900));
      const direction = delta > 0 ? -1 : 1;
      const y1 = Math.min(1, Math.max(0, anchor.y - (direction * distance) / 2));
      const y2 = Math.min(1, Math.max(0, anchor.y + (direction * distance) / 2));
      if (y1 === y2) return;
      sendScreenControl({
        action: "swipe",
        x1: anchor.x,
        y1,
        x2: anchor.x,
        y2,
        duration_ms: 140,
      });
    }, CONTROL_INTERVAL_MS);
  },
  { passive: false },
);
byId("ring").addEventListener("click", () => command("ring_phone", { ring: !view.find.ringing }));
byId("locate").addEventListener("click", () => command("locate_phone"));
byId("center").addEventListener("click", () => map?.recenter());
byId("zoom-in").addEventListener("click", () => map?.zoomBy(1));
byId("zoom-out").addEventListener("click", () => map?.zoomBy(-1));
byId("avatar").addEventListener("click", () => {
  open(section === "settings" ? (view?.qr ? "home" : lastSection) : "settings");
});
byId("clear-notifications").addEventListener("click", async () => {
  report();
  try {
    await invoke("clear_notifications");
  } catch (error) {
    report(String(error));
  }
});
byId("unpair").addEventListener("click", unpair);
byId("check-updates").addEventListener("click", checkForUpdates);
for (const control of document.querySelectorAll('input[type="checkbox"][switch]')) {
  if (!("switch" in HTMLInputElement.prototype)) control.setAttribute("role", "switch");
}
byId("mute-popups").addEventListener("change", async (event) => {
  const toggle = event.currentTarget;
  const next = toggle.checked;
  toggle.disabled = true;
  report();
  try {
    await invoke("set_muted", { muted: next });
  } catch (error) {
    toggle.checked = Boolean(view?.muted);
    report(String(error));
  } finally {
    toggle.disabled = false;
  }
});
byId("dnd-toggle").addEventListener("change", async (event) => {
  const toggle = event.currentTarget;
  const next = toggle.checked;
  toggle.disabled = true;
  report();
  try {
    await invoke("set_dnd", { on: next });
  } catch (error) {
    toggle.checked = Boolean(view?.dnd?.on);
    report(String(error));
  } finally {
    if (view) showDnd();
  }
});
byId("autostart").addEventListener("change", async (event) => {
  const toggle = event.currentTarget;
  const next = toggle.checked;
  toggle.disabled = true;
  report();
  try {
    await invoke("set_autostart", { enabled: next });
  } catch (error) {
    toggle.checked = Boolean(view?.autostart);
    report(String(error));
  } finally {
    toggle.disabled = false;
  }
});

byId("problem-dismiss").addEventListener("click", () => {
  dismissed = byId("problem-text").textContent;
  failure = "";
  byId("problem").hidden = true;
});

byId("setup-form").addEventListener("submit", (event) => {
  event.preventDefault();
  busy(byId("setup-submit"), "Connecting", async () => {
    await invoke("set_up", { setup: byId("setup-string").value });
    byId("setup-string").value = "";
  });
});

byId("update-install").addEventListener("click", (event) => {
  busy(event.currentTarget, "Updating", () => invoke("install_update"));
});

document.addEventListener("contextmenu", (event) => {
  if (!event.target.closest("textarea") && String(getSelection()) === "") event.preventDefault();
});

listen("screen-frame", (event) => handleScreenFrame(event.payload));
listen("state", (event) => render(event.payload))
  .then(() => invoke("view"))
  .then(render)
  .then(() => invoke("refresh_notifications"));
