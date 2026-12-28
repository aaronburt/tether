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

let view = null;
let section = "home";
let failure = "";
let dismissed = "";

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

function element(name, className, text) {
  const node = document.createElement(name);
  node.className = className;
  node.textContent = text;
  return node;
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

function show() {
  const screen = !view.set_up ? "setup" : section === "settings" ? "settings" : view.qr ? "pairing" : "notifications-view";
  for (const id of ["setup", "notifications-view", "pairing", "settings"]) byId(id).hidden = id !== screen;
  byId("sidebar").hidden = !view.set_up;
  for (const [id, current] of [["nav-home", section === "home"], ["nav-settings", section === "settings"]]) {
    if (current) byId(id).setAttribute("aria-current", "page");
    else byId(id).removeAttribute("aria-current");
  }
}

function render(next) {
  view = next;
  if (!view.set_up) section = "home";
  showProblem();
  byId("update").hidden = !view.update;
  byId("update-text").textContent = view.update ? `Tether ${view.update} is available.` : "";

  byId("nav-home-label").textContent = view.qr ? "Pair your phone" : "Notifications";
  byId("nav-home-icon").setAttribute("href", view.qr ? "#i-phone" : "#i-bell");
  byId("dot").dataset.link = view.link;
  byId("status").textContent = STATUS[view.link];
  byId("detail").textContent = detail();
  byId("detail").title = detail();

  const source = view.qr ? `data:image/svg+xml,${encodeURIComponent(view.qr)}` : "";
  if (byId("qr").getAttribute("src") !== source) byId("qr").setAttribute("src", source);
  byId("pairing-waits").hidden = view.link === "waiting" || view.link === "secured";

  byId("empty").hidden = view.notifications.length > 0;
  byId("notifications").replaceChildren(...view.notifications.map(item));

  byId("phone-title").textContent = view.paired ? "Your phone is paired" : "No phone paired yet";
  byId("phone-text").textContent = view.paired
    ? "Unpair to stop receiving its notifications."
    : "Unpair to start again with a new setup string.";
  byId("relay-state").textContent = relayState();
  byId("relay").textContent = view.relay ?? "";
  byId("version").textContent = `Tether ${view.version}`;
  show();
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

function open(next) {
  section = next;
  show();
}

byId("nav-home").addEventListener("click", () => open("home"));
byId("nav-settings").addEventListener("click", () => open("settings"));
byId("avatar").addEventListener("click", () => open("settings"));
byId("unpair").addEventListener("click", unpair);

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

listen("state", (event) => render(event.payload));
invoke("view").then(render);
