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

const POWER = {
  charging: "Charging",
  full: "Full",
  on_battery: "On battery",
  not_charging: "Not charging",
  unknown: "Unknown",
};

const NETWORK = {
  wifi: "Wi-Fi",
  mobile: "Mobile",
  ethernet: "Ethernet",
  vpn: "VPN",
  other: "Other",
  unknown: "Unknown",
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
const viewer = createScreenViewer();
const photos = createPhotos();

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

function callItem(call) {
  const row = document.createElement("li");
  const kind = Object.hasOwn(CALL_KIND, call.kind) ? call.kind : "other";
  const badge = element("span", `call-badge kind-${kind}`, "");
  badge.setAttribute("aria-hidden", "true");
  badge.append(svgIcon(CALL_ICON[kind], 18));
  const meta = element("div", "meta", "");
  meta.append(
    element("strong", "", view.preferences.privacy ? "Caller hidden" : call.name || call.number || "Unknown number"),
    element("span", `app${kind === "missed" ? " missed" : ""}`, CALL_KIND[kind]),
    element("time", "", when(call.time)),
  );
  const length = callDuration(call.duration);
  if (length) meta.append(element("span", "duration", length));
  const body = document.createElement("div");
  body.append(meta);
  if (!view.preferences.privacy && call.name && call.number) body.append(element("div", "call-number", call.number));
  row.append(badge, body);
  return row;
}

function detail() {
  if (view.link === "secured") return "End-to-end encrypted";
  if (view.link === "waiting") return view.paired ? "Your phone isn't connected" : "No phone paired yet";
  if (view.link === "connecting") return "Reaching your relay";
  return view.detail;
}

function showMedia() {
  const media = view.paired && view.link === "secured" && !view.preferences.privacy ? view.media : null;
  byId("media").hidden = !media;
  const title = media?.title || media?.app || "";
  byId("track-title").textContent = title;
  const subtitle = [media?.artist, media?.title && media.app].filter(Boolean).join(" · ");
  byId("track-artist").textContent = subtitle;
  byId("media").title = [title, subtitle].filter(Boolean).join(" · ");
  const art = byId("artwork");
  art.hidden = !media?.artwork;
  if (!media?.artwork) art.removeAttribute("src");
  else {
    const src = "data:image/png;base64," + media.artwork;
    if (art.getAttribute("src") !== src) art.src = src;
  }
  const playback = byId("playback");
  playback.dataset.action = media?.playing ? "pause" : "play";
  playback.setAttribute("aria-label", media?.playing ? "Pause" : "Play");
  byId("playback-icon").setAttribute("href", "#i-" + playback.dataset.action);
  for (const button of document.querySelectorAll("#media button")) {
    button.disabled = !media?.actions.includes(button.dataset.action);
    button.title = button.getAttribute("aria-label");
  }
}

byId("artwork").addEventListener("error", (event) => { event.target.hidden = true; });
byId("media").addEventListener("click", (event) => {
  const button = event.target.closest("button");
  if (!button || button.disabled || !view.media || byId("media").hidden) return;
  command("media_control", { session: view.media.session, action: button.dataset.action });
});

function showPhoneStatus() {
  const phone = view.paired && view.link === "secured" ? view.phone_status : null;
  const connection = STATUS[view.link] + " · " + detail();
  const level = phone?.battery;
  const power = POWER[phone?.power] ?? POWER.unknown;
  const network = NETWORK[phone?.network] ?? NETWORK.unknown;
  const percent = level == null ? "—" : level + "%";
  const summary = phone
    ? [
        phone.name,
        connection,
        level == null ? "Battery unknown" : percent,
        power === POWER.unknown ? "Power unknown" : power,
        network === NETWORK.unknown ? "Network unknown" : network,
      ].join(" · ")
    : connection;

  byId("dot").dataset.link = view.link;
  byId("status").textContent = phone?.name ?? STATUS[view.link];
  byId("status").title = phone?.name ?? "";
  byId("detail").textContent = phone ? "Connected · Encrypted" : detail();
  byId("detail").title = detail();
  byId("avatar").title = summary;
  byId("avatar").setAttribute("aria-description", summary);
  paint(view.colors);

  byId("phone-readings").hidden = !phone;
  byId("phone-readings").title = phone ? summary : "";
  byId("battery-level").textContent = phone ? percent : "";
  byId("battery-fill").setAttribute("width", (level ?? 0) * 13 / 100);
  byId("battery").classList.toggle("charging", phone?.power === "charging" || phone?.power === "full");
  byId("battery").classList.toggle("low", level != null && level <= 20);
  byId("power-state").textContent = phone ? power : "";
  byId("network-type").textContent = phone ? network : "";
  const icon = phone?.network === "wifi" || phone?.network === "mobile" ? phone.network : "network";
  byId("network-icon").setAttribute("href", "#i-" + icon);
}

let uptimeStart = null;
let uptimeTimer = null;

function showUptime() {
  const elapsed = (performance.now() - uptimeStart) / 1000;
  byId("phone-uptime").textContent = uptimeStart == null ? "—" : callDuration(elapsed) || "0:00";
}

function showLatency() {
  const ms = view.relay_latency_ms;
  byId("relay-latency").textContent = ms == null ? "—" : ms === 0 ? "<1 ms" : ms + " ms";
}

function showDiagnostics() {
  const connected = view.link === "secured";
  showLatency();
  showUptime();
  if (connected && uptimeTimer == null) uptimeTimer = setInterval(showUptime, 1000);
  const last = byId("last-sync");
  last.textContent = view.last_sync ? when(view.last_sync) : "None yet";
  last.title = view.last_sync ? new Date(view.last_sync).toLocaleString() : "";

  const access = byId("notification-access");
  const states = {
    syncing: "Checking notification access…",
    synced: "Notification access confirmed at last sync.",
    unavailable: "Open Tether on your phone and check notification access.",
    timed_out: "Your phone didn't respond. Try refreshing notifications.",
    unsupported: "Update Tether on your phone to check notification access.",
  };
  access.textContent = connected ? states[view.sync] : "Connect your phone to check access.";
  access.classList.toggle("warning", connected && ["unavailable", "timed_out"].includes(view.sync));
  byId("check-access").disabled = !connected || ["syncing", "unsupported"].includes(view.sync);
  const unavailable = [
    !view.find.can_locate && "location",
    !view.dnd.available && "Do not disturb",
    !view.incoming?.available && "call control",
    !view.screen?.allowed && "screen sharing",
  ].filter(Boolean);
  byId("phone-access").textContent = connected && unavailable.length
    ? "Off or unavailable on your phone — " + unavailable.join(", ") + "."
    : "";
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
  const onShared = section === "shared" && !view.qr;
  const onPhotos = section === "photos" && !view.qr;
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
              : onShared
                ? "shared-view"
              : onPhotos
                ? "photos-view"
                : "notifications-view";
  for (const id of [
    "setup",
    "notifications-view",
    "calls-view",
    "find-view",
    "screen-view",
    "shared-view",
    "photos-view",
    "pairing",
    "settings",
  ]) {
    byId(id).hidden = id !== screen;
  }
  byId("sidebar").hidden = !view.set_up;
  byId("nav-calls").hidden = Boolean(view.qr);
  byId("nav-find").hidden = Boolean(view.qr);
  byId("nav-screen").hidden = Boolean(view.qr);
  byId("nav-shared").hidden = Boolean(view.qr);
  byId("nav-photos").hidden = Boolean(view.qr);
  byId("nav-screen-live").hidden = view.screen?.status !== "live";
  for (const [id, current] of [
    ["nav-home", !onSettings && !onCalls && !onFind && !onScreen && !onPhotos && !onShared],
    ["nav-shared", onShared],
    ["nav-photos", onPhotos],
    ["nav-find", onFind],
    ["nav-calls", onCalls],
    ["nav-screen", onScreen],
    ["nav-settings", onSettings],
    ["avatar", onSettings],
  ]) {
    if (current) byId(id).setAttribute("aria-current", "page");
    else byId(id).removeAttribute("aria-current");
  }
  byId("avatar").parentElement.classList.toggle("current", onSettings);
  updateBadges();
  if (screen === "find-view") showFind();
  if (screen !== "settings" || view.link !== "secured") {
    clearInterval(uptimeTimer);
    uptimeTimer = null;
  }
  if (screen === "settings") showDiagnostics();
  viewer.render();
  renderShared();
  photos.render();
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
  uptimeStart = view.link === "secured" && view.uptime_ms != null ? performance.now() - view.uptime_ms : null;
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
  byId("nav-home-filled").setAttribute("href", view.qr ? "#i-phone-fill" : "#i-bell-fill");
  showPhoneStatus();
  showMedia();

  const source = view.qr ? `data:image/svg+xml,${encodeURIComponent(view.qr)}` : "";
  if (byId("qr").getAttribute("src") !== source) byId("qr").setAttribute("src", source);
  byId("pairing-waits").hidden = view.link === "waiting" || view.link === "secured";

  for (const button of document.querySelectorAll(".nav button:not(#collapse)")) {
    const label = button.querySelector("span").textContent;
    button.title = label;
    button.setAttribute("aria-label", label);
  }
  byId("connection-detail").textContent = detail();
  renderInbox();

  byId("phone-title").textContent = view.paired ? "Your phone is paired" : "No phone paired yet";
  byId("phone-text").textContent = view.paired
    ? "Unpair to stop receiving its notifications."
    : "Unpair to start again with a new setup key.";
  byId("relay-state").textContent = relayState();
  byId("relay").textContent = view.relay ?? "";
  byId("relay-warning").hidden = !(view.relay ?? "").toLowerCase().startsWith("ws://");
  byId("mute-popups").checked = Boolean(view.preferences.muted);
  showPhoneAlerts();
  byId("pause-note").hidden = !view.paused;
  byId("autostart").checked = Boolean(view.autostart);
  showDnd();
  showIncoming();
  byId("version").textContent = `Tether ${view.version}`;
  show();
}

function showPhoneAlerts() {
  const alerts = view.preferences.alerts;
  byId("alert-low").checked = Boolean(alerts?.low);
  byId("alert-charged").checked = Boolean(alerts?.charged);
  byId("alert-full").checked = Boolean(alerts?.full);
  byId("disconnect-delay").value = String(alerts?.disconnect_minutes ?? 0);
  byId("alerts-muted").hidden = !view.preferences.muted && !view.paused;
}

function showIncoming() {
  const call = view.link === "secured" ? view.incoming?.incoming : null;
  byId("incoming").hidden = !call;
  if (!call) return;
  byId("incoming-title").textContent = call.silenced ? "Ringer silenced" : "Incoming call";
  byId("incoming-caller").textContent = [call.name, call.number].filter(Boolean).join(", ") || "Unknown caller";
  byId("incoming-silence").hidden = !call.can_silence || call.silenced;
  byId("incoming-decline").hidden = !call.can_decline;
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
    "Notifications stop arriving. To pair again, you need a new setup key from your relay.",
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
byId("nav-shared").addEventListener("click", () => open("shared"));
setupShared();
byId("nav-photos").addEventListener("click", () => {
  open("photos");
  command("photos_refresh");
});
byId("ring").addEventListener("click", () => command("ring_phone", { ring: !view.find.ringing }));
byId("locate").addEventListener("click", () => command("locate_phone"));
byId("center").addEventListener("click", () => map?.recenter());
byId("zoom-in").addEventListener("click", () => map?.zoomBy(1));
byId("zoom-out").addEventListener("click", () => map?.zoomBy(-1));
byId("avatar").addEventListener("click", () => {
  open(section === "settings" ? (view?.qr ? "home" : lastSection) : "settings");
});
byId("nav-settings").addEventListener("click", () => open("settings"));
setupInbox();
byId("unpair").addEventListener("click", unpair);
byId("check-updates").addEventListener("click", checkForUpdates);
for (const control of document.querySelectorAll('input[type="checkbox"][switch]')) {
  if (!("switch" in HTMLInputElement.prototype)) control.setAttribute("role", "switch");
}
byId("privacy").addEventListener("click", async () => {
  const button = byId("privacy");
  button.disabled = true;
  try {
    await command("set_privacy", { enabled: !view.preferences.privacy });
  } finally {
    button.disabled = false;
  }
});
byId("phone-alerts").addEventListener("change", async () => {
  const controls = document.querySelectorAll("#phone-alerts input, #phone-alerts select");
  const alerts = {
    low: byId("alert-low").checked,
    charged: byId("alert-charged").checked,
    full: byId("alert-full").checked,
    disconnect_minutes: Number(byId("disconnect-delay").value),
  };
  for (const control of controls) control.disabled = true;
  report();
  try {
    await invoke("set_phone_alerts", { alerts });
  } catch (error) {
    showPhoneAlerts();
    report(String(error));
  } finally {
    for (const control of controls) control.disabled = false;
  }
});
byId("mute-popups").addEventListener("change", async (event) => {
  const toggle = event.currentTarget;
  const next = toggle.checked;
  toggle.disabled = true;
  report();
  try {
    await invoke("set_muted", { muted: next });
  } catch (error) {
    toggle.checked = Boolean(view?.preferences.muted);
    report(String(error));
  } finally {
    toggle.disabled = false;
  }
});
for (const action of ["silence", "decline"]) {
  byId(`incoming-${action}`).addEventListener("click", () => {
    const call = view.incoming?.incoming?.call;
    if (call) command("call_control", { call, action });
  });
}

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
    await invoke("set_up", { code: byId("setup-key").value });
    byId("setup-key").value = "";
  });
});

byId("update-install").addEventListener("click", (event) => {
  busy(event.currentTarget, "Updating", () => invoke("install_update"));
});

document.addEventListener("contextmenu", (event) => {
  if (!event.target.closest("textarea, input") && String(getSelection()) === "") event.preventDefault();
});

listen("screen-frame", (event) => viewer.frame(event.payload));
listen("reply-result", (event) => finishReply(event.payload));
byId("check-access").addEventListener("click", () => command("refresh_notifications"));
listen("relay-latency", (event) => {
  if (view?.link !== "secured" && view?.link !== "waiting") return;
  view.relay_latency_ms = event.payload;
  showLatency();
});
listen("state", (event) => render(event.payload))
  .then(() => invoke("view"))
  .then(render)
  .then(() => command("refresh_notifications"));
