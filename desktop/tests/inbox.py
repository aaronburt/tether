import shutil
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

UI = Path(__file__).resolve().parents[1] / "app" / "ui" / "index.html"

MOCK = """
const now = Date.now();
const state = {
  paired: true, set_up: true, link: "secured", can_clear: true,
  last_sync: now, sync: "synced", preferences: { muted: false, apps: {} },
  colors: [], icons: {}, dnd: {}, find: {}, version: "1",
  notifications: [
    { key: "a", time: now, app: "Messages", title: "Alex", text: "See you at the station" },
    { key: "b", time: now - 60000, app: "Calendar", title: "Team meeting", text: "Starts in 10 minutes" },
    { key: "c", time: now - 90000, app: "Messages", title: "Robin", text: "The photos are ready" },
    { key: "d", time: now - 120000, app: "Mail", title: "Travel", text: "Your tickets are attached" }
  ],
  calls: [
    { key: "x", kind: "missed", time: now - 60000, name: "Alex", number: "555 0182" },
    { key: "y", kind: "incoming", time: now - 120000, name: "Robin", number: "555 0154" }
  ]
};
const events = {};
const commands = [];
function send() {
  events.state({ payload: structuredClone(state) });
}
Object.assign(window, { state, now, commands, send, events });
window.native = { pinned: false, full: false };
window.__TAURI__ = {
  window: { getCurrentWindow: () => ({
    setAlwaysOnTop: async (value) => { native.pinned = value; },
    setFullscreen: async (value) => { native.full = value; },
  }) },
  event: { listen: async (name, callback) => events[name] = callback },
  core: { invoke: async (name, args) => {
    commands.push([name, args]);
    if (name === "view") return structuredClone(state);
  }}
};
"""


def load_ui(page):
    page.route("http://localhost/**", lambda route: route.fulfill(
        path=UI.parent / route.request.url.split("/")[-1]
    ))
    page.add_init_script(MOCK)
    page.goto("http://localhost/index.html")


def check_inbox(page):
    def last():
        return page.evaluate("commands.at(-1)")

    def clear_keys():
        name, args = last()
        assert name == "clear_notifications"
        return [(item["key"], item["time"]) for item in args["items"]]

    load_ui(page)
    expect(page.locator(".notification")).to_have_count(4)
    assert last()[0] == "refresh_notifications"
    page.click("#refresh")
    assert page.evaluate("commands.filter(([name]) => name === 'refresh_notifications').length") == 2
    page.evaluate('state.sync = "syncing"; send()')
    expect(page.locator("#refresh")).to_be_disabled()
    page.evaluate('state.sync = "timed_out"; send()')
    expect(page.locator("#refresh")).to_be_enabled()
    expect(page.locator("#sync-status")).to_have_text("Sync timed out")
    page.evaluate('state.sync = "unavailable"; send()')
    expect(page.locator("#sync-status")).to_have_text("Check phone notification access")
    page.evaluate('state.sync = "synced"; send()')
    page.click("#clear-notifications")
    assert len(clear_keys()) == 4
    page.click(".expand")
    expect(page.locator(".entries")).to_be_hidden()
    page.click(".clear-group")
    now = page.evaluate("now")
    assert clear_keys() == [("a", now), ("c", now - 90000)]
    page.click(".expand")
    page.locator(".notification").first.hover()
    page.get_by_label("Dismiss on PC and phone").first.click()
    assert clear_keys() == [("a", now)]
    page.keyboard.press("Control+f")
    expect(page.locator("#search")).to_be_focused()
    page.fill("#search", "PHOTOS")
    page.click("#clear-notifications")
    assert clear_keys() == [("c", now - 90000)]
    page.select_option("#app-filter", "Mail")
    expect(page.locator("#no-results")).to_be_visible()
    expect(page.locator("#clear-notifications")).to_be_disabled()
    page.click("#reset-filter")
    page.select_option("#app-filter", "Calendar")
    page.click("#clear-notifications")
    assert clear_keys() == [("b", now - 60000)]
    page.locator(".notification").click(button="right")
    page.click("#rule-mute")
    assert last() == ["set_app_rule", {"name": "Calendar", "rule": "mute"}]
    page.get_by_label("Options for Calendar").click()
    page.click("#rule-hide")
    assert last() == ["set_app_rule", {"name": "Calendar", "rule": "hide"}]
    page.evaluate('state.preferences.apps.Calendar = "hide"; state.notifications.splice(1,1); send()')
    page.click("#nav-settings")
    page.get_by_label("Restore Calendar").click()
    assert last() == ["set_app_rule", {"name": "Calendar", "rule": None}]
    page.click("#nav-calls")
    page.keyboard.press("Control+f")
    expect(page.locator("#call-search")).to_be_focused()
    page.fill("#call-search", "5550182")
    expect(page.locator("#calls li")).to_have_count(1)
    page.select_option("#call-filter", "incoming")
    expect(page.locator("#no-calls")).to_be_visible()
    page.click("#reset-calls")
    page.select_option("#call-filter", "missed")
    expect(page.locator("#calls li")).to_have_count(1)
    page.evaluate('state.notifications[0].time++; send()')
    expect(page.locator("#unread")).to_be_visible()
    page.click("#nav-home")
    expect(page.locator("#unread")).to_be_hidden()
    page.select_option("#app-filter", "Mail")
    page.evaluate('state.notifications[0].time++; send()')
    expect(page.locator("#unread")).to_have_text("1")
    expect(page.locator("#unread")).to_be_visible()
    page.select_option("#app-filter", "")
    expect(page.locator("#unread")).to_be_hidden()
    page.click(".expand")
    page.evaluate('state.notifications[0].time++; send()')
    expect(page.locator("#unread")).to_be_visible()
    page.click(".expand")
    expect(page.locator("#unread")).to_be_hidden()
    page.evaluate('state.calls[0].time = Date.now(); send()')
    expect(page.locator("#missed")).to_have_text("1")
    expect(page.locator("#missed")).to_be_visible()
    page.click("#nav-calls")
    expect(page.locator("#missed")).to_be_hidden()
    page.click("#nav-home")
    page.click("#group")
    expect(page.locator(".app-group")).to_have_count(0)
    page.click("#compact")
    page.click("#collapse")
    page.reload()
    expect(page.locator("#collapse")).to_have_attribute("aria-expanded", "false")
    expect(page.locator("#compact")).to_have_attribute("aria-pressed", "true")
    expect(page.locator("#group")).to_have_attribute("aria-pressed", "false")
    page.evaluate('state.link = "offline"; state.can_clear = false; send()')
    expect(page.locator("#refresh")).to_be_disabled()
    expect(page.locator("#clear-notifications")).to_be_disabled()
    page.evaluate('Object.assign(state, { paired: false, set_up: false, notifications: [], calls: [] }); send()')
    expect(page.locator("#setup")).to_be_visible()


if __name__ == "__main__":
    with sync_playwright() as driver:
        browser = driver.chromium.launch(executable_path=shutil.which("chromium"))
        for width, height, theme in [(960, 540, "dark"), (760, 480, "light")]:
            page = browser.new_page(viewport={"width": width, "height": height}, color_scheme=theme)
            errors = []
            page.on("pageerror", lambda error: errors.append(error))
            check_inbox(page)
            assert not errors, errors
            page.close()
        browser.close()
