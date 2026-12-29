const TILE = 256;
const CLOSEST = 19;
const WIDEST = 2;

function createMap(container) {
  const tiles = new Map();
  const layer = document.createElement("div");
  const accuracy = document.createElement("div");
  const marker = document.createElement("div");
  layer.className = "tiles";
  accuracy.className = "accuracy";
  marker.className = "marker";
  container.append(layer, accuracy, marker);

  let fix = null;
  let zoom = 16;
  let center = null;
  let drag = null;

  function project(latitude, longitude) {
    const size = TILE * 2 ** zoom;
    const radians = (Math.max(-85, Math.min(85, latitude)) * Math.PI) / 180;
    return {
      x: ((longitude + 180) / 360) * size,
      y: ((1 - Math.asinh(Math.tan(radians)) / Math.PI) / 2) * size,
    };
  }

  function place(node, x, y) {
    node.style.transform = `translate(${Math.round(x)}px, ${Math.round(y)}px)`;
  }

  function draw() {
    const width = container.clientWidth;
    const height = container.clientHeight;
    if (!fix || !width || !height) return;
    const left = center.x - width / 2;
    const top = center.y - height / 2;
    const count = 2 ** zoom;
    const wanted = new Set();
    for (let row = Math.floor(top / TILE); row <= Math.floor((top + height) / TILE); row++) {
      if (row < 0 || row >= count) continue;
      for (let column = Math.floor(left / TILE); column <= Math.floor((left + width) / TILE); column++) {
        const wrapped = ((column % count) + count) % count;
        const key = `${zoom}/${column}/${row}`;
        wanted.add(key);
        let tile = tiles.get(key);
        if (!tile) {
          tile = document.createElement("img");
          tile.alt = "";
          tile.draggable = false;
          tile.src = `https://tile.openstreetmap.org/${zoom}/${wrapped}/${row}.png`;
          tiles.set(key, tile);
          layer.append(tile);
        }
        place(tile, column * TILE - left, row * TILE - top);
      }
    }
    for (const [key, tile] of tiles) {
      if (wanted.has(key)) continue;
      tile.remove();
      tiles.delete(key);
    }
    const point = project(fix.latitude, fix.longitude);
    const metresPerPixel = (156543.034 * Math.cos((fix.latitude * Math.PI) / 180)) / count;
    const radius = Math.min(fix.accuracy / metresPerPixel, 4000);
    accuracy.style.width = `${radius * 2}px`;
    accuracy.style.height = `${radius * 2}px`;
    place(accuracy, point.x - left - radius, point.y - top - radius);
    place(marker, point.x - left, point.y - top);
  }

  function zoomBy(step) {
    const next = Math.max(WIDEST, Math.min(CLOSEST, zoom + step));
    if (!fix || next === zoom) return;
    const scale = 2 ** (next - zoom);
    center = { x: center.x * scale, y: center.y * scale };
    zoom = next;
    draw();
  }

  function show(next) {
    const moved =
      !fix || !next || fix.time !== next.time || fix.latitude !== next.latitude || fix.longitude !== next.longitude;
    fix = next;
    if (!fix) {
      layer.replaceChildren();
      tiles.clear();
      return;
    }
    if (moved) center = project(fix.latitude, fix.longitude);
    draw();
  }

  container.addEventListener("pointerdown", (event) => {
    if (!fix) return;
    drag = { x: event.clientX, y: event.clientY };
    container.setPointerCapture(event.pointerId);
  });
  container.addEventListener("pointermove", (event) => {
    if (!drag) return;
    center = { x: center.x - (event.clientX - drag.x), y: center.y - (event.clientY - drag.y) };
    drag = { x: event.clientX, y: event.clientY };
    draw();
  });
  for (const type of ["pointerup", "pointercancel"]) {
    container.addEventListener(type, () => {
      drag = null;
    });
  }
  container.addEventListener(
    "wheel",
    (event) => {
      event.preventDefault();
      zoomBy(event.deltaY < 0 ? 1 : -1);
    },
    { passive: false },
  );
  new ResizeObserver(draw).observe(container);

  function recenter() {
    if (!fix) return;
    center = project(fix.latitude, fix.longitude);
    draw();
  }

  return { show, zoomBy, recenter };
}
