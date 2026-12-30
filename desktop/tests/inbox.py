import shutil
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

UI = Path(__file__).resolve().parents[1] / "app" / "ui" / "index.html"

MOCK = """
const now = Date.now();
const state = {
  paired: true, set_up: true, link: "secured", can_clear: true,
  last_sync: now, sync: "synced", preferences: { muted: false, apps: {} },
  colors: [], icons: {}, dnd: {}, find: {}, version: "1", sharing: { items: [], available: false, receive: false },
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
        path=UI.parent / route.request.url.removeprefix("http://localhost/")
    ))
    page.add_init_script(MOCK)
    page.goto("http://localhost/index.html")


def check_phone_status(page):
    sidebar = page.locator("#sidebar")
    expanded = 256 if page.viewport_size["width"] >= 900 else 216
    assert sidebar.bounding_box()["width"] == expanded
    sections = ["nav-home", "nav-calls", "nav-find", "nav-screen", "nav-shared", "nav-photos"]
    utilities = ["privacy", "nav-settings", "collapse"]
    for name in sections + utilities:
        button = page.locator("#" + name)
        assert button.get_attribute("aria-label") and button.get_attribute("title")
    assert len({page.locator("#" + name).bounding_box()["y"] for name in sections}) == len(sections)
    assert len({page.locator("#" + name).bounding_box()["y"] for name in utilities}) == 1

    def assert_every_button_in_view():
        frame = sidebar.bounding_box()
        for name in sections + utilities:
            box = page.locator("#" + name).bounding_box()
            assert box["x"] >= frame["x"] and box["x"] + box["width"] <= frame["x"] + frame["width"], name
            assert box["y"] >= frame["y"] and box["y"] + box["height"] <= frame["y"] + frame["height"], name

    assert_every_button_in_view()
    assert page.locator(".me").bounding_box()["y"] < page.locator("#nav-home").bounding_box()["y"]
    readings = page.locator("#phone-readings")
    avatar = page.locator("#avatar")
    level = page.locator("#battery-level")
    expect(readings).to_be_hidden()
    expect(page.locator("#status")).to_have_text("Connected")
    expect(page.locator("#detail")).to_have_text("End-to-end encrypted")
    page.evaluate('''state.phone_status = {
        name: "Example <phone>", battery: 64, power: "charging", network: "wifi"
    }; send()''')
    expect(readings).to_be_visible()
    expect(page.locator("#status")).to_have_text("Example <phone>")
    expect(level).to_have_text("64%")
    expect(page.locator("#power-state")).to_have_text("Charging")
    expect(page.locator("#network-type")).to_have_text("Wi-Fi")
    expect(page.locator("#network-icon")).to_have_attribute("href", "#i-wifi")
    expect(page.locator("#battery.charging")).to_be_visible()
    page.click("#collapse")
    assert sidebar.bounding_box()["width"] == 61
    assert_every_button_in_view()
    expect(level).to_be_visible()
    expect(page.locator("#network")).to_be_hidden()
    page.evaluate('Object.assign(state.phone_status, {battery: 0, power: "on_battery", network: "mobile"}); send()')
    expect(level).to_have_text("0%")
    expect(page.locator("#battery.low")).to_be_visible()
    summary = "Example <phone> · Connected · End-to-end encrypted · 0% · On battery · Mobile"
    expect(avatar).to_have_attribute("title", summary)
    expect(avatar).to_have_attribute("aria-description", summary)
    page.click("#collapse")
    expect(page.locator("#network-icon")).to_have_attribute("href", "#i-mobile")
    expect(page.locator("#battery-fill")).to_have_attribute("width", "0")
    page.evaluate('''Object.assign(state.phone_status, {
        name: "A".repeat(128), battery: 100, power: "not_charging", network: "ethernet"
    }); send()''')
    expect(page.locator("#power-state")).to_have_text("Not charging")
    expect(page.locator("#battery-fill")).to_have_attribute("width", "13")
    expect(page.locator("#status")).to_have_attribute("title", "A" * 128)
    assert page.locator("#sidebar").evaluate("node => node.scrollWidth === node.clientWidth")
    assert page.locator("#battery").bounding_box()["y"] == page.locator("#network").bounding_box()["y"]
    page.evaluate('Object.assign(state.phone_status, {battery: null, power: "unknown", network: "unknown"}); send()')
    expect(level).to_have_text("—")
    expect(page.locator("#network-type")).to_have_text("Unknown")
    expect(page.locator("#battery.low")).to_have_count(0)
    avatar.click()
    expect(page.locator("#settings")).to_be_visible()
    avatar.click()
    page.evaluate('state.link = "waiting"; send()')
    expect(readings).to_be_hidden()
    expect(level).to_be_empty()
    expect(page.locator("#status")).to_have_text("Waiting for phone")
    expect(avatar).to_have_attribute("title", "Waiting for phone · Your phone isn't connected")
    page.evaluate('state.link = "secured"; state.paired = false; send()')
    expect(readings).to_be_hidden()
    page.evaluate('state.paired = true; state.phone_status = null; send()')
    expect(readings).to_be_hidden()
    expect(page.locator("#status")).to_have_text("Connected")


def check_privacy_and_alerts(page):
    privacy = page.locator("#privacy")
    expect(privacy).to_have_attribute("aria-pressed", "false")
    page.fill("#search", "Alex")
    page.click("#nav-calls")
    page.fill("#call-search", "555")
    privacy.click()
    assert page.evaluate("commands.at(-1)") == ["set_privacy", {"enabled": True}]
    page.evaluate("state.preferences.privacy = true; send()")
    expect(privacy).to_have_attribute("aria-pressed", "true")
    expect(page.locator("#privacy-on")).to_be_visible()
    for field in ["#search", "#call-search"]:
        expect(page.locator(field)).to_have_value("")
        expect(page.locator(field)).to_be_disabled()
    expect(page.locator("#calls")).not_to_contain_text("Alex")
    expect(page.locator("#calls")).not_to_contain_text("555")
    expect(page.locator("#calls")).to_contain_text("Caller hidden")
    page.click("#nav-home")
    expect(page.locator("#notifications")).not_to_contain_text("Robin")
    expect(page.locator("#notifications")).not_to_contain_text("station")
    expect(page.locator(".notification .text")).to_have_text(["Content hidden"] * 4)
    page.click("#group")
    expect(page.locator("#notifications")).not_to_contain_text("Travel")
    page.click("#group")
    page.click("#collapse")
    privacy.click()
    assert page.evaluate("commands.at(-1)") == ["set_privacy", {"enabled": False}]
    page.evaluate("state.preferences.privacy = false; send()")
    expect(page.locator("#search")).to_be_enabled()
    expect(page.locator("#calls")).to_contain_text("Alex")
    expect(page.locator("#notifications")).to_contain_text("station")
    page.click("#collapse")
    page.click("#nav-settings")
    expect(page.locator("#disconnect-delay")).to_have_value("0")
    for name in ["low", "charged", "full"]:
        expect(page.locator("#alert-" + name)).not_to_be_checked()
        page.check("#alert-" + name)
    page.select_option("#disconnect-delay", "5")
    alerts = {"low": True, "charged": True, "full": True, "disconnect_minutes": 5}
    assert page.evaluate("commands.at(-1)") == ["set_phone_alerts", {"alerts": alerts}]
    page.evaluate("alerts => { state.preferences.alerts = alerts; state.paused = true; send() }", alerts)
    expect(page.locator("#alerts-muted")).to_be_visible()
    expect(page.locator("#disconnect-delay")).to_have_value("5")
    assert page.locator("#phone-alerts").evaluate("el => el.scrollWidth === el.clientWidth")
    page.evaluate("state.paused = false; send()")
    expect(page.locator("#alerts-muted")).to_be_hidden()
    page.click("#nav-home")


def check_replies(page):
    def sent():
        return page.evaluate("commands.filter(([name]) => name === 'reply_to_notification')")

    def result(value):
        name, args = sent()[-1]
        page.evaluate(
            "payload => events['reply-result']({ payload })",
            {"key": args["key"], "time": args["time"], "result": value},
        )

    load_ui(page)
    reply = page.get_by_role("button", name="Reply", exact=True)
    expect(reply).to_have_count(0)
    page.click("#group")
    page.evaluate("state.notifications[0].can_reply = true; send()")
    row = page.locator(".notification").first
    row.hover()
    reply.click()
    field = page.get_by_label("Reply to Alex")
    send_button = page.get_by_role("button", name="Send", exact=True)
    expect(field).to_be_focused()
    expect(send_button).to_be_disabled()
    field.press_sequentially("On my way")
    page.evaluate("send()")
    expect(field).to_be_focused()
    field.press_sequentially("!")
    expect(field).to_have_value("On my way!")
    field.press("Enter")
    assert sent() == [["reply_to_notification",
                       {"key": "a", "time": page.evaluate("now"), "text": "On my way!"}]]
    expect(field).to_be_disabled()
    result("failed")
    expect(page.locator(".reply")).to_contain_text("couldn't send your reply")
    expect(field).to_have_value("On my way!")
    page.evaluate('state.notifications[0].title = "Sam"; state.notifications[0].time++; send()')
    send_button.click()
    expect(page.locator(".reply")).to_contain_text("This notification changed")
    assert len(sent()) == 1
    send_button.click()
    assert len(sent()) == 2
    result("sent")
    expect(page.locator(".reply-sent")).to_have_text("Reply handed to Messages on your phone.")
    row.hover()
    reply.click()
    field = page.get_by_label("Reply to Sam")
    field.fill("Second reply")
    field.press("Enter")
    page.evaluate("state.notifications.shift(); send()")
    result("gone")
    expect(page.locator("#problem-text")).to_contain_text("has changed or gone")
    expect(page.locator("#problem-text")).to_contain_text("Second reply")
    page.evaluate("state.notifications[0].can_reply = true; send()")
    page.locator(".notification").first.hover()
    reply.click()
    page.get_by_label("Reply to Team meeting").fill("Never sent")
    page.evaluate("state.notifications.shift(); send()")
    expect(page.locator("#problem-text")).to_contain_text("Never sent")
    page.evaluate("state.notifications[0].can_reply = true; send()")
    page.locator(".notification").first.hover()
    reply.click()
    field = page.get_by_label("Reply to Robin")
    field.fill("Lost link")
    field.press("Enter")
    page.evaluate('state.link = "offline"; state.notifications[0].can_reply = false; send()')
    expect(page.locator(".reply")).to_contain_text("Couldn't confirm")
    expect(send_button).to_be_disabled()
    field.press("Escape")
    expect(page.locator(".reply")).to_have_count(0)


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
    check_phone_status(page)
    check_privacy_and_alerts(page)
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
    page.click("#view-options")
    page.click("#compact")
    page.keyboard.press("Escape")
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
            page = browser.new_page(viewport={"width": width, "height": height}, color_scheme=theme)
            page.on("pageerror", lambda error: errors.append(error))
            check_replies(page)
            assert not errors, errors
            page.close()
        browser.close()
