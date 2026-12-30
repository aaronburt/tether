function createPhotos() {
  const panel = byId("photos-view");
  const grid = byId("photo-grid");
  const image = byId("photo-image");
  const save = byId("photo-save");
  let status = { connected: false, available: false, revision: -1 };
  let items = [];
  let listed = null;
  let shownPhoto = "";
  let loadingPhoto = "";
  let saved = "";

  function hidden() {
    return Boolean(view?.preferences.privacy);
  }

  function open() {
    return hidden() ? null : status.open;
  }

  async function list() {
    const key = `${status.revision} ${hidden()}`;
    if (listed === key) return;
    listed = key;
    items = await invoke("photo_list");
    grid.replaceChildren(...items.map(tile));
    render();
  }

  function tile(photo) {
    const row = document.createElement("li");
    const button = element("button", "", "");
    button.type = "button";
    const taken = when(photo.time);
    button.title = taken;
    button.setAttribute("aria-label", `Open photo from ${taken}`);
    const thumbnail = document.createElement("img");
    thumbnail.src = photo.thumbnail;
    thumbnail.alt = "";
    button.append(thumbnail);
    button.addEventListener("click", () => {
      saved = "";
      command("photo_open", { id: photo.id });
    });
    row.append(button);
    return row;
  }

  async function show(id) {
    if (shownPhoto === id || loadingPhoto === id) return;
    loadingPhoto = id;
    try {
      const source = await invoke("photo_data", { id });
      if (open()?.id !== id) return;
      image.src = source;
      shownPhoto = id;
      render();
    } catch (error) {
      report(String(error));
    } finally {
      loadingPhoto = "";
    }
  }

  function message() {
    if (hidden()) return ["Photos are hidden", "Turn off privacy mode to see them."];
    if (!status.connected || view.link !== "secured") {
      return ["Phone not connected", "Connect your phone to see its recent photos."];
    }
    if (!status.available) {
      return ["Photo sharing is off", "Turn on Share recent photos in Tether on your phone."];
    }
    if (items.length) return null;
    if (status.failed) return ["Your phone didn't respond", "Try refreshing."];
    if (status.loading || status.stale) return ["Loading photos", ""];
    return ["No photos", "There are no pictures on your phone to show."];
  }

  function render() {
    if (panel.hidden) return;
    if (status.stale && !status.loading && !hidden()) command("photos_refresh");
    list().catch((error) => report(String(error)));
    const viewing = open();
    const empty = viewing ? null : message();
    byId("photo-empty").hidden = !empty;
    byId("photo-title").textContent = empty?.[0] ?? "";
    byId("photo-text").textContent = empty?.[1] ?? "";
    byId("photo-scroll").hidden = Boolean(viewing) || Boolean(empty);
    byId("photo-viewer").hidden = !viewing;
    byId("photo-back").hidden = !viewing;
    save.hidden = !viewing;
    byId("photos-refresh").hidden = Boolean(viewing);
    byId("photos-refresh").disabled = !status.available || status.loading || hidden();

    if (!viewing || viewing.id !== shownPhoto) {
      image.removeAttribute("src");
      shownPhoto = "";
    }
    if (viewing?.ready) show(viewing.id);
    const ready = Boolean(viewing) && viewing.id === shownPhoto;
    image.hidden = !ready;
    save.disabled = !ready;
    let note = saved;
    if (viewing?.failed) note = "Your phone couldn't send this photo. Go back and try again.";
    else if (viewing && !ready) {
      const percent = viewing.total ? Math.floor((viewing.received * 100) / viewing.total) : 0;
      note = `Getting the full photo… ${percent}%`;
    }
    byId("photo-note").textContent = viewing ? note : "";
  }

  function apply(next) {
    status = next;
    render();
  }

  byId("photos-refresh").addEventListener("click", () => command("photos_refresh"));
  byId("photo-back").addEventListener("click", () => {
    saved = "";
    command("photo_close");
  });
  save.addEventListener("click", async () => {
    const id = open()?.id;
    if (!id) return;
    save.disabled = true;
    report();
    try {
      const path = await invoke("photo_save", { id });
      saved = `Saved to ${path}`;
    } catch (error) {
      report(String(error));
    }
    render();
  });
  listen("photos", (event) => apply(event.payload))
    .then(() => invoke("photo_status"))
    .then(apply);

  return { render };
}
