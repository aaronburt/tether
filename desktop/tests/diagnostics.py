import shutil

from playwright.sync_api import expect, sync_playwright

from inbox import load_ui


def check_diagnostics(page):
    load_ui(page)
    page.click("#nav-settings")
    latency = page.locator("#relay-latency")
    uptime = page.locator("#phone-uptime")
    access = page.locator("#notification-access")
    check = page.locator("#check-access")
    page.evaluate('Object.assign(state, { relay_latency_ms: 24, uptime_ms: 3723000 }); send()')
    expect(latency).to_have_text("24 ms")
    expect(uptime).to_have_text("1:02:03")
    expect(uptime).not_to_have_text("1:02:03")
    expect(access).to_contain_text("confirmed")
    last = page.locator("#last-sync").inner_text()
    assert last and last != "None yet"
    page.evaluate('events["relay-latency"]({payload: 0})')
    expect(latency).to_have_text("<1 ms")
    page.evaluate('state.sync = "unavailable"; send()')
    expect(access).to_contain_text("check notification access")
    expect(page.locator("#last-sync")).to_have_text(last)
    expect(page.locator("#phone-access")).to_contain_text("location")
    before = page.evaluate("commands.length")
    check.click()
    assert page.evaluate("commands.slice(-1)[0][0]") == "refresh_notifications"
    assert page.evaluate("commands.length") == before + 1
    page.evaluate('state.sync = "syncing"; send()')
    expect(check).to_be_disabled()
    page.evaluate('state.sync = "timed_out"; send()')
    expect(access).to_contain_text("didn't respond")
    expect(check).to_be_enabled()
    page.evaluate('state.sync = "unsupported"; state.last_sync = null; send()')
    expect(check).to_be_disabled()
    expect(page.locator("#last-sync")).to_have_text("None yet")
    page.evaluate('state.link = "waiting"; send()')
    expect(latency).to_have_text("24 ms")
    expect(uptime).to_have_text("—")
    expect(access).to_contain_text("Connect your phone")
    expect(page.locator("#phone-access")).to_be_empty()
    page.evaluate('state.link = "offline"; state.relay_latency_ms = null; send(); events["relay-latency"]({payload: 42})')
    expect(latency).to_have_text("—")


if __name__ == "__main__":
    with sync_playwright() as driver:
        browser = driver.chromium.launch(executable_path=shutil.which("chromium"))
        for width, height, theme in [(960, 540, "dark"), (760, 480, "light")]:
            page = browser.new_page(viewport={"width": width, "height": height}, color_scheme=theme)
            errors = []
            page.on("pageerror", lambda error: errors.append(error))
            check_diagnostics(page)
            assert not errors, errors
            page.close()
        browser.close()
