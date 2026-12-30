function createScreenViewer() {
  const panel = byId("screen-view");
  const stage = byId("screen-stage");
  const image = byId("screen-image");
  const toggle = byId("screen-toggle");
  const pan = byId("screen-pan");
  const levels = [1, 1.25, 1.5, 2, 2.5, 3, 4];
  const controlInterval = 100;
  const tapSlop = 6;
  let level = 0;
  let centerX = 0.5;
  let centerY = 0.5;
  let frameUrl = "";
  let width = 0;
  let height = 0;
  let fps = 0;
  let panMode = false;
  let inputMode = "";
  let pointer = null;
  let wheelTimer = null;
  let wheelDelta = 0;
  let lastControlAt = -Infinity;

  function live() {
    return view?.link === "secured" && view.screen?.allowed && view.screen.status === "live";
  }

  function active() {
    return live() && !panel.hidden && width > 0;
  }

  function controlling() {
    return active() && view.screen.can_control && !panMode;
  }

  function cancelInput() {
    pointer = null;
    clearTimeout(wheelTimer);
    wheelTimer = null;
    wheelDelta = 0;
  }

  function windowMode(button, setter, changed) {
    let applied = performance.getEntriesByType("navigation")[0]?.type === "reload" ? null : false;
    let desired = false;
    async function set(enabled) {
      desired = enabled;
      if (button.disabled || applied === desired) return;
      button.disabled = true;
      try {
        while (applied !== desired) {
          const next = desired;
          await window.__TAURI__.window.getCurrentWindow()[setter](next);
          applied = next;
          button.setAttribute("aria-pressed", String(applied));
          changed?.(applied);
        }
      } catch (error) {
        applied ??= false;
        desired = applied;
        report(String(error));
      } finally {
        button.disabled = false;
      }
    }
    button.onclick = () => set(!desired);
    return set;
  }

  const full = byId("screen-fullscreen");
  const setFullscreen = windowMode(full, "setFullscreen", (enabled) => {
    document.body.classList.toggle("screen-fullscreen", enabled);
    byId("screen-fullscreen-icon").setAttribute("href", enabled ? "#i-restore" : "#i-fullscreen");
    full.title = enabled ? "Exit full screen (Esc)" : "Full screen (F11)";
    full.setAttribute("aria-label", enabled ? "Exit full screen" : "Full screen");
  });
  const setPinned = windowMode(byId("screen-pin"), "setAlwaysOnTop");

  function leaveViewer() {
    cancelInput();
    setFullscreen(false);
    setPinned(false);
  }

  function resetZoom() {
    level = 0;
    centerX = centerY = 0.5;
    panMode = false;
  }

  function layout() {
    if (!active()) return;
    const w = stage.clientWidth;
    const h = stage.clientHeight;
    if (!w || !h) return;
    const scale = Math.min(w / width, h / height) * levels[level];
    const scaledWidth = width * scale;
    const scaledHeight = height * scale;
    const insetX = Math.min(0.5, w / (2 * scaledWidth));
    const insetY = Math.min(0.5, h / (2 * scaledHeight));
    centerX = Math.max(insetX, Math.min(1 - insetX, centerX));
    centerY = Math.max(insetY, Math.min(1 - insetY, centerY));
    image.style.width = scaledWidth + "px";
    image.style.height = scaledHeight + "px";
    const x = (0.5 - centerX) * scaledWidth;
    const y = (0.5 - centerY) * scaledHeight;
    image.style.transform = `translate(${x}px, ${y}px)`;
  }

  function zoom(next, anchor) {
    if (!active() || next < 0 || next >= levels.length || next === level) return;
    cancelInput();
    if (anchor) {
      const ratio = levels[level] / levels[next];
      centerX = anchor.x + (centerX - anchor.x) * ratio;
      centerY = anchor.y + (centerY - anchor.y) * ratio;
    }
    level = next;
    if (!level) resetZoom();
    renderTools();
    layout();
  }

  function renderTools() {
    const control = controlling();
    const mode = byId("screen-mode");
    const nextMode = control ? "pointer" : panMode ? "hand" : "eye";
    if (inputMode !== nextMode) {
      cancelInput();
      inputMode = nextMode;
      byId("screen-mode-label").textContent = control ? "Control on" : panMode ? "Pan only" : "View only";
      byId("screen-mode-icon").setAttribute("href", "#i-" + inputMode);
    }
    mode.classList.toggle("control", control);
    image.classList.toggle("controllable", control);
    image.classList.toggle("pannable", !control && level > 0);
    byId("screen-out").disabled = level === 0;
    byId("screen-in").disabled = level === levels.length - 1;
    byId("screen-fit").textContent = Math.round(100 * levels[level]) + "%";
    pan.hidden = !view.screen.can_control;
    pan.disabled = level === 0;
    pan.title = level === 0 ? "Zoom in to pan" : "Drag to move the view without swiping on the phone";
    pan.setAttribute("aria-pressed", String(panMode));
    byId("screen-nav").hidden = !control;
    const hint = byId("screen-control-hint");
    hint.hidden = control;
    hint.textContent = panMode
      ? "Drag to move the view. Turn off Pan to control your phone."
      : level > 0
        ? "Drag to move the view."
        : "For control, enable Allow screen control and Accessibility on your phone.";
  }

  function updateMeta() {
    const meta = byId("screen-meta");
    const value = [fps ? `${fps} fps` : "Live", `${width}×${height}`].join(" · ");
    if (meta.textContent !== value) meta.textContent = value;
  }

  function clearFrame() {
    if (frameUrl) {
      image.removeAttribute("src");
      URL.revokeObjectURL(frameUrl);
      frameUrl = "";
    }
    width = height = fps = 0;
    resetZoom();
  }

  function render() {
    const screen = view.screen ?? {};
    const linked = view.link === "secured";
    const waiting = linked && screen.status === "waiting_approval";
    if (!live()) clearFrame();
    if (!active()) leaveViewer();
    if (!screen.can_control) panMode = false;
    const ready = live() && width > 0;
    image.hidden = !ready;
    byId("screen-empty").hidden = ready;
    byId("screen-window").hidden = !ready;
    byId("screen-bar").hidden = !ready;
    byId("screen-mode").hidden = !ready;
    const running = live() || waiting;
    toggle.textContent = running ? "Stop" : "Start";
    toggle.className = running ? "danger" : "primary";
    toggle.disabled = !running && (!linked || !screen.available || !screen.allowed);
    if (ready) {
      renderTools();
      updateMeta();
      return;
    }

    byId("screen-meta").textContent = waiting ? "Waiting for approval" : "";
    let title = "Phone screen";
    let text;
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
    } else if (live()) {
      title = "Starting stream…";
      text = "Waiting for the first frame from your phone.";
    } else {
      text = "Click Start to ask your phone to share its screen for this session.";
    }
    byId("screen-title").textContent = title;
    byId("screen-text").textContent = text;
  }

  function frame(payload) {
    if (!live()) return;
    const binary = atob(payload.data);
    const bytes = new Uint8Array(binary.length);
    for (let index = 0; index < binary.length; index += 1) bytes[index] = binary.charCodeAt(index);
    const nextUrl = URL.createObjectURL(new Blob([bytes], { type: "image/jpeg" }));
    image.src = nextUrl;
    if (frameUrl) URL.revokeObjectURL(frameUrl);
    frameUrl = nextUrl;
    fps = payload.fps ?? 0;
  }

  image.onload = () => {
    if (!live() || !frameUrl) return;
    if (width !== image.naturalWidth || height !== image.naturalHeight) {
      cancelInput();
      if ((width > height) !== (image.naturalWidth > image.naturalHeight)) resetZoom();
      width = image.naturalWidth;
      height = image.naturalHeight;
      render();
      layout();
    } else {
      updateMeta();
    }
  };
  image.onerror = () => {
    if (!frameUrl) return;
    clearFrame();
    render();
  };

  function point(event) {
    const stageBox = stage.getBoundingClientRect();
    if (
      event.clientX < stageBox.left || event.clientX > stageBox.right ||
      event.clientY < stageBox.top || event.clientY > stageBox.bottom
    ) return null;
    const box = image.getBoundingClientRect();
    if (!box.width || !box.height) return null;
    const x = (event.clientX - box.left) / box.width;
    const y = (event.clientY - box.top) / box.height;
    return x >= 0 && x <= 1 && y >= 0 && y <= 1 ? { x, y } : null;
  }

  function send(control) {
    if (!controlling()) return;
    const now = performance.now();
    if (now - lastControlAt < controlInterval) return;
    lastControlAt = now;
    command("screen_control", { control });
  }

  image.onpointerdown = (event) => {
    if (!active() || event.button !== 0 || pointer) return;
    const start = point(event);
    if (!start || (!controlling() && !level)) return;
    pointer = {
      id: event.pointerId, start, x: event.clientX, y: event.clientY,
      centerX, centerY, local: !controlling(), at: performance.now(),
    };
    image.setPointerCapture(event.pointerId);
  };
  image.onpointermove = (event) => {
    if (!pointer?.local || pointer.id !== event.pointerId) return;
    const box = image.getBoundingClientRect();
    centerX = pointer.centerX - (event.clientX - pointer.x) / box.width;
    centerY = pointer.centerY - (event.clientY - pointer.y) / box.height;
    layout();
  };
  image.onpointerup = (event) => {
    const down = pointer;
    if (!down || down.id !== event.pointerId) return;
    pointer = null;
    if (down.local || !controlling()) return;
    const up = point(event);
    if (!up) return;
    if (Math.hypot(event.clientX - down.x, event.clientY - down.y) < tapSlop) {
      send({ action: "tap", ...down.start });
    } else {
      send({
        action: "swipe", x1: down.start.x, y1: down.start.y, x2: up.x, y2: up.y,
        duration_ms: Math.min(2000, Math.max(1, Math.round(performance.now() - down.at))),
      });
    }
  };
  image.onlostpointercapture = image.onpointercancel = (event) => {
    if (pointer?.id === event.pointerId) pointer = null;
  };

  stage.addEventListener("wheel", (event) => {
    if (!active()) return;
    if (event.ctrlKey) {
      event.preventDefault();
      zoom(level - Math.sign(event.deltaY), point(event));
      return;
    }
    const anchor = point(event);
    if (!anchor) return;
    event.preventDefault();
    if (!controlling()) {
      if (level) {
        const box = image.getBoundingClientRect();
        centerX += event.deltaX / box.width;
        centerY += event.deltaY / box.height;
        layout();
      }
      return;
    }
    wheelDelta += event.deltaY;
    if (wheelTimer) return;
    wheelTimer = setTimeout(() => {
      const delta = wheelDelta;
      wheelDelta = 0;
      wheelTimer = null;
      if (Math.abs(delta) < 1) return;
      const distance = Math.min(0.35, Math.max(0.08, Math.abs(delta) / 900));
      const offset = -Math.sign(delta) * distance / 2;
      const y1 = Math.max(0, Math.min(1, anchor.y - offset));
      const y2 = Math.max(0, Math.min(1, anchor.y + offset));
      send({ action: "swipe", x1: anchor.x, y1, x2: anchor.x, y2, duration_ms: 140 });
    }, controlInterval);
  }, { passive: false });

  toggle.onclick = () => {
    const status = view.screen?.status;
    if (status === "live" || status === "waiting_approval") {
      leaveViewer();
      command("screen_stop");
    } else command("screen_start");
  };
  for (const action of ["back", "home", "recents"]) {
    byId("screen-" + action).onclick = () => send({ action });
  }
  byId("screen-in").onclick = () => zoom(level + 1);
  byId("screen-out").onclick = () => zoom(level - 1);
  byId("screen-fit").onclick = () => zoom(0);
  pan.onclick = () => {
    panMode = !panMode;
    renderTools();
  };
  document.addEventListener("keydown", (event) => {
    if (!active()) return;
    if (event.key === "F11") {
      event.preventDefault();
      if (!event.repeat) full.click();
    } else if (event.key === "Escape") {
      setFullscreen(false);
    } else if (event.ctrlKey && ["+", "=", "-", "0"].includes(event.key)) {
      event.preventDefault();
      zoom(event.key === "0" ? 0 : level + (event.key === "-" ? -1 : 1));
    }
  });
  window.addEventListener("blur", cancelInput);
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) leaveViewer();
  });
  new ResizeObserver(() => {
    cancelInput();
    layout();
  }).observe(stage);
  return { render, frame };
}
