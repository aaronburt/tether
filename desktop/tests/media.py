import shutil

from playwright.sync_api import expect, sync_playwright

from inbox import load_ui


def check_media(page):
    load_ui(page)
    player = page.locator("#media")
    expect(player).to_be_hidden()
    page.evaluate('''state.phone_status = {
        name: "Pixel", battery: 73, power: "charging", network: "wifi"
    };
    state.media = {
        session: 9, app: "Player", title: "Night train", artist: "Example artist",
        artwork: document.createElement("canvas").toDataURL().split(",")[1],
        playing: true, actions: ["previous","pause","next","volume_down","volume_up"]
    }; send()''')
    expect(player).to_be_visible()
    expect(page.locator("#track-title")).to_have_text("Night train")
    expect(page.locator("#track-artist")).to_have_text("Example artist · Player")
    expect(page.locator("#artwork")).to_be_visible()
    assert page.locator("#sidebar").evaluate("s => s.scrollHeight <= s.clientHeight && s.scrollWidth <= s.clientWidth")
    for action in ["previous", "pause", "next", "volume_down", "volume_up"]:
        player.locator(f'[data-action="{action}"]').click()
        assert page.evaluate("commands.at(-1)") == ["media_control", {"session": 9, "action": action}]
    page.evaluate('''Object.assign(state.media, {
        session: 10, title: "<title>".repeat(120), artwork: null, playing: false, actions: ["play"]
    }); send()''')
    expect(page.locator("#artwork")).to_be_hidden()
    expect(page.locator("#track-title")).to_have_text("<title>" * 120)
    expect(player.get_by_label("Next track")).to_be_disabled()
    expect(player.get_by_label("Volume down")).to_be_disabled()
    page.click("#collapse")
    expect(page.locator(".track")).to_be_hidden()
    player.get_by_label("Play", exact=True).click()
    assert page.evaluate("commands.at(-1)") == ["media_control", {"session": 10, "action": "play"}]
    page.click("#collapse")
    page.evaluate("state.preferences.privacy = true; send()")
    expect(player).to_be_hidden()
    expect(player).to_have_attribute("title", "")
    expect(page.locator("#track-title")).to_be_empty()
    page.evaluate("state.preferences.privacy = false; send()")
    expect(player).to_be_visible()
    page.evaluate('state.link = "offline"; send()')
    expect(player).to_be_hidden()
    page.evaluate('state.link = "secured"; state.media = null; send()')
    expect(player).to_be_hidden()


if __name__ == "__main__":
    with sync_playwright() as driver:
        browser = driver.chromium.launch(executable_path=shutil.which("chromium"))
        for width, height, theme in [(960, 540, "dark"), (760, 480, "light")]:
            page = browser.new_page(viewport={"width": width, "height": height}, color_scheme=theme)
            errors = []
            page.on("pageerror", lambda error: errors.append(error))
            check_media(page)
            assert not errors, errors
            page.close()
        browser.close()
