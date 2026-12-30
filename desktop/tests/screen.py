import shutil

from playwright.sync_api import expect, sync_playwright

from inbox import load_ui

VIEWER = """
window.change = (status, control = false) => {
    state.screen = { available: true, allowed: true, status, can_control: control };
    send();
};
window.frame = (width, height) => {
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext("2d");
    ctx.fillStyle = "#23435b";
    ctx.fillRect(0, 0, width, height);
    ctx.fillStyle = "#396783";
    ctx.fillRect(0, 0, width / 2, height / 2);
    ctx.fillRect(width / 2, height / 2, width / 2, height / 2);
    ctx.fillStyle = "#ff8a57";
    ctx.fillRect(width / 2 - 10, height / 2 - 10, 20, 20);
    const data = canvas.toDataURL("image/jpeg").split(",")[1];
    events["screen-frame"]({payload: {width, height, data, fps: 14}});
};
window.controls = () => commands.filter(([name]) => name === "screen_control").map(([, args]) => args.control);
change("idle");
"""


def setup(page):
    load_ui(page)
    page.evaluate(VIEWER)
    page.click("#nav-screen")


def check_viewer(page):
    setup(page)
    mouse = page.mouse
    img = page.locator("#screen-image")
    stage = page.locator("#screen-stage")
    mode = page.locator("#screen-mode")

    def controls():
        return page.evaluate("controls()")

    def center():
        box = stage.bounding_box()
        return box["x"] + box["width"] / 2, box["y"] + box["height"] / 2

    def drag(x, y, dx, dy):
        mouse.move(x, y)
        mouse.down()
        mouse.move(x + dx, y + dy, steps=4)
        mouse.up()

    def check_window(full=False, pinned=False):
        page.wait_for_function("flags => native.full === flags[0] && native.pinned === flags[1]",
                               arg=[full, pinned], timeout=2000)

    page.click("#screen-toggle")
    assert page.evaluate("commands.at(-1)[0]") == "screen_start"
    page.evaluate('change("waiting_approval"); frame(360, 720)')
    expect(img).to_be_hidden()
    expect(page.locator("#screen-toggle")).to_have_text("Stop")
    page.evaluate('change("live", true)')
    expect(page.locator("#screen-bar")).to_be_hidden()
    page.evaluate('change("live"); frame(360, 720)')
    expect(mode).to_have_text("View only")
    expect(img).to_be_visible()
    expect(page.locator("#screen-nav")).to_be_hidden()
    expect(page.locator("#screen-meta")).to_have_text("14 fps · 360×720")
    x, y = center()
    mouse.click(x, y)
    page.click("#screen-in")
    expect(page.locator("#screen-fit")).to_have_text("125%")
    drag(x, y, 0, -40)
    top = img.bounding_box()["y"]
    page.evaluate("frame(360, 720)")
    page.wait_for_timeout(130)
    assert img.bounding_box()["y"] == top
    assert not controls()

    page.evaluate('change("live", true)')
    expect(mode).to_have_text("Control on")
    page.click("#screen-pan")
    expect(mode).to_have_text("Pan only")
    drag(x, y, 0, 60)
    assert img.bounding_box()["y"] > top
    assert not controls()
    page.click("#screen-pan")
    box = img.bounding_box()
    mouse.click(x, y)
    tap = controls()[-1]
    assert tap["action"] == "tap"
    assert abs(tap["x"] - 0.5) < 0.005
    assert abs(tap["y"] - (y - box["y"]) / box["height"]) < 0.005
    page.wait_for_timeout(120)
    mouse.click(stage.bounding_box()["x"] + 10, y)
    assert len(controls()) == 1
    drag(x, y, 20, -70)
    swipe = controls()[-1]
    assert swipe["action"] == "swipe"
    assert abs(swipe["x2"] - swipe["x1"] - 20 / box["width"]) < 0.005
    assert abs(swipe["y2"] - swipe["y1"] + 70 / box["height"]) < 0.005

    page.keyboard.press("Control+0")
    expect(page.locator("#screen-out")).to_be_disabled()
    mouse.move(x, y)
    mouse.down()
    page.evaluate('frame(720, 360)')
    expect(page.locator("#screen-meta")).to_have_text("14 fps · 720×360")
    mouse.up()
    assert len(controls()) == 2
    assert abs(img.bounding_box()["width"] - stage.bounding_box()["width"]) < 1
    mouse.move(x + 45, y)
    page.keyboard.down("Control")
    mouse.wheel(0, -100)
    page.keyboard.up("Control")
    expect(page.locator("#screen-fit")).to_have_text("125%")
    page.wait_for_timeout(150)
    assert len(controls()) == 2
    mouse.wheel(0, 120)
    page.wait_for_function("controls().length === 3", timeout=2000)
    assert controls()[-1]["action"] == "swipe"
    page.evaluate('''() => {
        const rect = document.querySelector("#screen-stage").getBoundingClientRect();
        document.querySelector("#screen-image").dispatchEvent(new WheelEvent("wheel", {
            bubbles: true, clientX: rect.x + 100, clientY: rect.y + 120, deltaY: 100,
        }));
        change("live");
        change("live", true);
    }''')
    page.wait_for_timeout(130)
    assert len(controls()) == 3

    page.click("#screen-pin")
    check_window(pinned=True)
    page.keyboard.press("F11")
    check_window(full=True, pinned=True)
    expect(page.locator("#sidebar")).to_be_hidden()
    page.set_viewport_size({"width": 1280, "height": 720})
    page.wait_for_timeout(100)
    expect(page.locator("#screen-toggle")).to_be_visible()
    page.click("#screen-fit")
    mouse.click(*center())
    tap = controls()[-1]
    assert tap["action"] == "tap" and abs(tap["x"] - 0.5) < 0.005 and abs(tap["y"] - 0.5) < 0.005
    page.keyboard.press("Escape")
    check_window(pinned=True)
    page.click("#nav-home")
    check_window()
    page.click("#nav-screen")
    page.click("#screen-pin")
    page.click("#screen-fullscreen")
    check_window(full=True, pinned=True)
    page.evaluate('state.link = "offline"; send(); frame(360, 720)')
    check_window()
    expect(img).to_be_hidden()
    assert img.get_attribute("src") is None
    expect(page.locator("#screen-toggle")).to_be_disabled()
    expect(page.locator("#sidebar")).to_be_visible()

    page.evaluate('state.link = "secured"; change("live"); frame(360, 720)')
    expect(mode).to_have_text("View only")
    for _ in range(6):
        page.keyboard.press("Control+=")
    expect(page.locator("#screen-in")).to_be_disabled()
    expect(page.locator("#screen-fit")).to_have_text("400%")
    page.click("#screen-fullscreen")
    page.click("#screen-pin")
    check_window(full=True, pinned=True)
    page.click("#screen-toggle")
    assert page.evaluate("commands.at(-1)[0]") == "screen_stop"
    check_window()
    page.evaluate('change("idle")')
    expect(img).to_be_hidden()
    expect(page.locator("#screen-bar")).to_be_hidden()


if __name__ == "__main__":
    with sync_playwright() as driver:
        browser = driver.chromium.launch(executable_path=shutil.which("chromium"))
        for width, height, theme in [(960, 540, "dark"), (760, 480, "light")]:
            page = browser.new_page(viewport={"width": width, "height": height}, color_scheme=theme)
            errors = []
            page.on("pageerror", lambda error: errors.append(error))
            page.set_default_timeout(3000)
            check_viewer(page)
            assert not errors, errors
            page.close()
        browser.close()
