const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const byId = (id) => document.getElementById(id);

function report(message) {
  byId("problem").textContent = message ?? "";
  byId("problem").hidden = !message;
}

function item(notification) {
  const row = document.createElement("li");
  const source = document.createElement("small");
  const title = document.createElement("strong");
  const text = document.createElement("div");
  source.textContent = notification.app;
  title.textContent = notification.title;
  text.textContent = notification.text;
  row.append(source, title, text);
  return row;
}

function render(view) {
  report(view.problem);
  byId("update").hidden = !view.update;
  byId("update-text").textContent = view.update ? `Tether ${view.update} is available.` : "";
  byId("setup").hidden = view.set_up;
  byId("running").hidden = !view.set_up;
  byId("status").textContent = view.status;
  byId("pairing").hidden = !view.qr;
  byId("qr").src = view.qr ? `data:image/svg+xml,${encodeURIComponent(view.qr)}` : "";
  byId("empty").hidden = view.notifications.length > 0 || Boolean(view.qr);
  byId("notifications").replaceChildren(...view.notifications.map(item));
}

byId("setup-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const button = event.submitter;
  button.disabled = true;
  report();
  try {
    await invoke("set_up", { setup: byId("setup-string").value });
    byId("setup-string").value = "";
  } catch (error) {
    report(String(error));
  } finally {
    button.disabled = false;
  }
});

byId("unpair").addEventListener("click", async () => {
  if (!confirm("Unpair this PC? The phone will need to scan a new code.")) return;
  try {
    await invoke("unpair", { withoutRelay: false });
  } catch (error) {
    if (confirm(`The relay could not be told: ${error}\n\nForget the pairing on this PC anyway?`)) {
      await invoke("unpair", { withoutRelay: true });
    }
  }
});

byId("update-install").addEventListener("click", async (event) => {
  const button = event.currentTarget;
  button.disabled = true;
  report();
  try {
    await invoke("install_update");
  } catch (error) {
    report(String(error));
  } finally {
    button.disabled = false;
  }
});

listen("state", (event) => render(event.payload));
invoke("view").then(render);
