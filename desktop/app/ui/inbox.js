const collapsedApps = new Set();
const seenNotifications = new Map();
const seenCalls = new Map();
const openedAt = Date.now();
let notificationMatches = [];
let callMatches = [];

function actionButton(label, icon, action) {
  const button = element("button", "icon-button", "");
  button.type = "button";
  button.title = label;
  button.setAttribute("aria-label", label);
  button.append(svgIcon("#i-" + icon, 16));
  button.addEventListener("click", action);
  return button;
}

function dismiss(items) {
  command("clear_notifications", { items: items.map(({ key, time }) => ({ key, time })) });
}

function openAppMenu(name, x, y) {
  const menu = byId("app-menu");
  const muted = view.preferences.apps[name] === "mute";
  byId("menu-name").textContent = name;
  byId("rule-mute").textContent = muted ? "Unmute pop-ups" : "Mute pop-ups";
  function choose(rule) {
    menu.hidePopover();
    command("set_app_rule", { name, rule });
  }
  byId("rule-mute").onclick = () => choose(muted ? null : "mute");
  byId("rule-hide").onclick = () => choose("hide");
  menu.showPopover();
  menu.style.left = Math.max(8, Math.min(x, innerWidth - menu.offsetWidth - 8)) + "px";
  menu.style.top = Math.max(8, Math.min(y, innerHeight - menu.offsetHeight - 8)) + "px";
  byId("rule-mute").focus();
}

function appActions(row, name) {
  row.addEventListener("contextmenu", (event) => {
    if (String(getSelection()) && row.contains(getSelection().anchorNode)) return;
    event.preventDefault();
    openAppMenu(name, event.clientX, event.clientY);
  });
  const more = actionButton("Options for " + name, "more", (event) => {
    const box = event.currentTarget.getBoundingClientRect();
    openAppMenu(name, box.left, box.bottom);
  });
  more.setAttribute("aria-haspopup", "true");
  return more;
}

function renderRules() {
  const rows = Object.entries(view.preferences.apps).map(([name, rule]) => {
    const row = element("div", "row", "");
    const info = element("div", "", "");
    info.append(element("strong", "", name), element("p", "", rule === "hide" ? "Hidden" : "Pop-ups muted"));
    const restore = element("button", "quiet", "Restore");
    restore.setAttribute("aria-label", "Restore " + name);
    restore.onclick = () => command("set_app_rule", { name, rule: null });
    row.append(info, restore);
    return row;
  });
  byId("app-rules").replaceChildren(...rows);
}

function notificationRow(notification, grouped = false) {
  const { app, title, text, time } = notification;
  const row = element("li", "notification", "");
  const meta = element("div", "meta", "");
  if (title && !view.preferences.privacy) meta.append(element("strong", "", title));
  if (!grouped) {
    row.append(picture(app));
    meta.append(element("span", "app", app));
  }
  meta.append(element("time", "", when(time)));
  const body = element("div", "message", "");
  body.append(meta, element("div", "text", view.preferences.privacy ? "Content hidden" : text));
  const clear = actionButton("Dismiss on PC and phone", "close", () => dismiss([notification]));
  clear.disabled = !view.can_clear;
  const actions = element("div", "row-actions", "");
  if (notification.can_reply) {
    actions.append(actionButton("Reply", "reply", () => openReply(notification)));
  }
  actions.append(appActions(row, app), clear);
  const reply = replyRow(notification);
  if (reply) body.append(reply);
  row.append(body, actions);
  return row;
}

function appGroup(items) {
  if (items.length === 1) {
    collapsedApps.delete(items[0].app);
    return notificationRow(items[0]);
  }
  const { app } = items[0];
  const group = element("li", "app-group", "");
  const heading = element("div", "group-heading", "");
  const expand = element("button", "expand", "");
  const list = element("ul", "entries", "");
  list.append(...items.map((item) => notificationRow(item, true)));
  expand.append(
    picture(app),
    element("strong", "", app),
    element("span", "app", String(items.length)),
    svgIcon("#i-chevron", 12),
  );
  function toggle(collapsed) {
    list.hidden = collapsed;
    expand.setAttribute("aria-expanded", String(!collapsed));
  }
  toggle(collapsedApps.has(app));
  expand.onclick = () => {
    if (list.hidden) collapsedApps.delete(app);
    else collapsedApps.add(app);
    toggle(!list.hidden);
    updateBadges();
  };
  const clear = element("button", "clear-group", "Clear group");
  clear.title = "Clear these notifications on PC and phone";
  clear.disabled = !view.can_clear;
  clear.onclick = () => dismiss(items);
  heading.append(expand, appActions(heading, app), clear);
  group.append(heading, list);
  return group;
}

function renderNotifications() {
  const typing = document.activeElement?.closest(".reply") ? document.activeElement : null;
  const query = byId("search").value.trim().toLocaleLowerCase();
  const app = byId("app-filter").value;
  const matches = view.notifications.filter((item) =>
    (!app || item.app === app) &&
    [item.app, item.title, item.text].some((field) => field.toLocaleLowerCase().includes(query)),
  );
  notificationMatches = matches;
  const filtered = Boolean(query || app);
  const clear = byId("clear-notifications");
  clear.disabled = !view.can_clear || !matches.length;
  clear.textContent = filtered ? "Clear results" : "Clear all";
  clear.title = view.can_clear
    ? "Clear these notifications on this PC and your phone"
    : "Connect a phone with an updated version of Tether to clear notifications";
  clear.onclick = () => dismiss(matches);
  byId("empty").hidden = filtered || matches.length > 0;
  byId("no-results").hidden = !filtered || matches.length > 0;
  const grouped = byId("group").getAttribute("aria-pressed") === "true";
  const rows = grouped
    ? Array.from(Map.groupBy(matches, (item) => item.app).values(), appGroup)
    : matches.map((item) => notificationRow(item));
  byId("notifications").replaceChildren(...rows);
  typing?.focus();
  updateBadges();
}

function renderCalls() {
  const query = byId("call-search").value.trim().toLocaleLowerCase();
  const kind = byId("call-filter").value;
  const digits = query.replace(/\D/g, "");
  const matches = view.calls.filter((call) =>
    (!kind || call.kind === kind) &&
    (call.name.toLocaleLowerCase().includes(query) || call.number.includes(query) ||
      (digits && /^[+\d(). -]+$/.test(query) && call.number.replace(/\D/g, "").includes(digits))),
  );
  byId("calls-empty").hidden = Boolean(kind || query) || matches.length > 0;
  byId("no-calls").hidden = !(kind || query) || matches.length > 0;
  callMatches = matches;
  byId("calls").replaceChildren(...matches.map(callItem));
  updateBadges();
}

function updateBadge(id, entries, seen, visible) {
  const keys = new Set(entries.map((item) => item.key));
  for (const key of seen.keys()) {
    if (!keys.has(key)) seen.delete(key);
  }
  if (document.hasFocus() && !document.hidden) {
    for (const item of visible) seen.set(item.key, item.time);
  }
  const unread = entries.filter((item) => seen.get(item.key) !== item.time).length;
  byId(id).hidden = unread === 0;
  byId(id).textContent = String(unread);
}

function updateBadges() {
  if (!view) return;
  const grouped = byId("group").getAttribute("aria-pressed") === "true";
  const visible = byId("notifications-view").hidden ? [] : notificationMatches.filter(
    (item) => !grouped || !collapsedApps.has(item.app),
  );
  updateBadge("unread", view.notifications, seenNotifications, visible);
  const newMissed = (call) => call.kind === "missed" && call.time >= openedAt;
  const shown = byId("calls-view").hidden ? [] : callMatches.filter(newMissed);
  updateBadge("missed", view.calls.filter(newMissed), seenCalls, shown);
}

function showSync() {
  const connected = view.link === "secured";
  const last = view.last_sync ? "Synced " + when(view.last_sync) : "";
  const state = {
    syncing: "Syncing…",
    unsupported: "Update phone app to sync",
    unavailable: "Check phone notification access",
    timed_out: "Sync timed out",
    synced: last,
  };
  const status = byId("sync-status");
  status.textContent = connected ? state[view.sync] : [STATUS[view.link], last].filter(Boolean).join(" · ");
  status.title = connected ? [status.textContent, view.sync !== "synced" && last].filter(Boolean).join(" · ") : detail();
  status.classList.toggle("warning", connected && ["timed_out", "unavailable"].includes(view.sync));
  byId("refresh").disabled = !connected || ["syncing", "unsupported"].includes(view.sync);
}

function renderInbox() {
  showSync();
  const privacy = Boolean(view.preferences.privacy);
  byId("privacy").setAttribute("aria-pressed", String(privacy));
  byId("privacy-on").hidden = !privacy;
  byId("privacy").title = privacy ? "Show message previews, caller details and media" : "Hide message previews, caller details and media";
  for (const id of ["search", "call-search"]) {
    const field = byId(id);
    if (privacy) field.value = "";
    field.disabled = privacy;
    field.dataset.placeholder ??= field.placeholder;
    field.placeholder = privacy ? "Privacy mode on" : field.dataset.placeholder;
    field.title = privacy ? "Search is paused in privacy mode" : field.getAttribute("aria-label") + " (Ctrl+F)";
  }
  if (!view.paired) {
    collapsedApps.clear();
    byId("app-menu").hidePopover();
    for (const id of ["app-filter", "search", "call-filter", "call-search"]) byId(id).value = "";
  }
  const filter = byId("app-filter");
  const selected = view.preferences.apps[filter.value] === "hide" ? "" : filter.value;
  const apps = new Set(view.notifications.map((item) => item.app));
  for (const app of collapsedApps) {
    if (!apps.has(app)) collapsedApps.delete(app);
  }
  if (selected) apps.add(selected);
  const names = [...apps].sort((a, b) => a.localeCompare(b));
  filter.replaceChildren(new Option("All apps", ""), ...names.map((name) => new Option(name, name)));
  filter.value = selected;
  reviewReplies();
  renderNotifications();
  renderCalls();
  renderRules();
}

function setupInbox() {
  for (const [search, filter, reset, renderList] of [
    ["search", "app-filter", "reset-filter", renderNotifications],
    ["call-search", "call-filter", "reset-calls", renderCalls],
  ]) {
    byId(search).oninput = renderList;
    byId(filter).onchange = renderList;
    byId(reset).onclick = () => {
      byId(search).value = "";
      byId(filter).value = "";
      renderList();
      byId(search).focus();
    };
  }
  document.addEventListener("keydown", (event) => {
    if (!view?.paired || !event.ctrlKey || event.key.toLowerCase() !== "f") return;
    if (section !== "home" && section !== "calls") return;
    event.preventDefault();
    const field = byId(section === "calls" ? "call-search" : "search");
    field.focus();
    field.select();
  });
  for (const id of ["group", "compact", "collapse"]) {
    const button = byId(id);
    let enabled = (localStorage.getItem(id) ?? String(id === "group")) === "true";
    function apply() {
      if (id === "collapse") {
        byId("sidebar").classList.toggle("collapsed", enabled);
        button.setAttribute("aria-expanded", String(!enabled));
        button.title = enabled ? "Expand sidebar" : "Collapse sidebar";
        button.setAttribute("aria-label", button.title);
      } else {
        button.setAttribute("aria-pressed", String(enabled));
      }
      if (id === "compact") byId("notifications").classList.toggle("compact", enabled);
    }
    apply();
    button.onclick = () => {
      enabled = !enabled;
      apply();
      if (id === "group") renderNotifications();
      localStorage.setItem(id, String(enabled));
    };
  }
  byId("refresh").onclick = () => command("refresh_notifications");
  window.addEventListener("focus", updateBadges);
  document.addEventListener("visibilitychange", updateBadges);
}
