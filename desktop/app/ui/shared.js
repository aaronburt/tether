const seenShared = new Set();

const SHARE_STATUS = {
  received: "From your phone",
  sending: "Sending…",
  delivered: "Sent to your phone",
  failed: "Not confirmed by your phone",
};

function sharedRow(item) {
  const row = element("li", "", "");
  const body = element("div", "message", "");
  const meta = element("div", "meta", "");
  const status = Object.hasOwn(SHARE_STATUS, item.status) ? item.status : "failed";
  meta.append(
    element("span", `app${status === "failed" ? " missed" : ""}`, SHARE_STATUS[status]),
    element("time", "", when(item.time)),
  );
  body.append(meta, element("div", "shared-text", item.text));
  row.append(body);
  if (!view.preferences.privacy) {
    const actions = element("div", "shared-actions", "");
    if (item.link) {
      actions.append(actionButton("Open in browser", "open", () => command("open_shared_link", { id: item.id })));
    }
    actions.append(actionButton("Copy", "copy", async () => {
      report();
      try {
        await navigator.clipboard.writeText(item.text);
      } catch (error) {
        report("Could not copy that. " + String(error));
      }
    }));
    row.append(actions);
  }
  return row;
}

function shareHint() {
  const { sharing } = view;
  if (view.link !== "secured") return "Connect your phone to send to it.";
  if (!sharing.available) return "Update Tether on your phone to send to it.";
  if (!sharing.receive) return "Turn on Receive links and text on your phone.";
  return "Ctrl+Enter sends.";
}

function renderShared() {
  const { sharing } = view;
  const open = !byId("shared-view").hidden;
  const incoming = sharing.items.filter((item) => item.status === "received");
  if (open && document.hasFocus()) {
    for (const item of incoming) seenShared.add(item.id);
  }
  const unread = incoming.filter((item) => !seenShared.has(item.id)).length;
  byId("shared-new").hidden = unread === 0;
  byId("shared-new").textContent = String(unread);
  byId("share-send").disabled = view.link !== "secured" || !sharing.available || !sharing.receive;
  byId("share-hint").textContent = shareHint();
  byId("shared-empty").hidden = sharing.items.length > 0;
  const rows = JSON.stringify([sharing.items, view.preferences.privacy]);
  const list = byId("shared");
  if (list.dataset.rows !== rows) {
    list.dataset.rows = rows;
    list.replaceChildren(...sharing.items.map(sharedRow));
  }
}

async function sendShared() {
  const field = byId("share-text");
  if (byId("share-send").disabled || !field.value.trim()) return;
  report();
  try {
    await invoke("send_text", { text: field.value });
    field.value = "";
  } catch (error) {
    report(String(error));
  }
}

function setupShared() {
  byId("share-form").addEventListener("submit", (event) => {
    event.preventDefault();
    sendShared();
  });
  byId("share-text").addEventListener("keydown", (event) => {
    if (!event.ctrlKey || event.key !== "Enter") return;
    event.preventDefault();
    sendShared();
  });
  window.addEventListener("focus", () => view && renderShared());
}
