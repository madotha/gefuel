#!/usr/bin/env python3
"""Takes the pictures of the README again (docs/screenshots), with invented data. Only Python's standard library.

    GEFUEL_PASSWORD=<first admin password> scripts/readme-pictures.py <browser> <address>

<browser>  the program file of a Chromium or Chrome on this machine. The pictures use this machine's fonts, so
           take them on a Mac: there the app looks as on an iPhone.
<address>  a NEW, EMPTY install that may be thrown away afterwards, e.g. http://localhost:8150. The script takes
           over its admin account and fills it. It refuses an install that is in use.

Look at every picture before you commit it.
"""

import base64
import datetime
import json
import os
import pathlib
import random
import subprocess
import sys
import tempfile
import time

OUT = pathlib.Path(__file__).resolve().parent.parent / "docs" / "screenshots"
PHONE = (390, 844)
DESKTOP = (1440, 900)


class Browser:
    """One page of a headless browser, spoken to over the pipe of the DevTools protocol."""

    def __init__(self, program: str, profile: str):
        to_browser, self.out = os.pipe()
        self.inp, from_browser = os.pipe()

        def pipes() -> None:
            # The browser reads from 3 and writes to 4. Both may be taken by the pipes themselves.
            read, write = os.dup(to_browser), os.dup(from_browser)
            os.dup2(read, 3)
            os.dup2(write, 4)

        self.process = subprocess.Popen(
            [program, "--headless", "--remote-debugging-pipe", "--no-first-run", "--hide-scrollbars",
             "--lang=en-GB", f"--user-data-dir={profile}", "about:blank"],
            preexec_fn=pipes, close_fds=False, stderr=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
        os.close(to_browser)
        os.close(from_browser)
        self.rest, self.count, self.session = b"", 0, None
        page = self.send("Target.createTarget", url="about:blank")["targetId"]
        self.session = self.send("Target.attachToTarget", targetId=page, flatten=True)["sessionId"]
        self.send("Page.enable")
        self.send("Emulation.setLocaleOverride", locale="en-GB")
        agent = self.run("navigator.userAgent")
        self.send("Emulation.setUserAgentOverride", userAgent=agent, acceptLanguage="en-GB")

    def send(self, method: str, **params):
        self.count += 1
        message = {"id": self.count, "method": method, "params": params}
        if self.session:
            message["sessionId"] = self.session
        data = json.dumps(message).encode() + b"\0"
        while data:
            data = data[os.write(self.out, data):]
        while True:
            while b"\0" not in self.rest:
                chunk = os.read(self.inp, 1 << 20)
                if not chunk:
                    sys.exit("The browser is gone.")
                self.rest += chunk
            line, self.rest = self.rest.split(b"\0", 1)
            answer = json.loads(line)
            if answer.get("id") == self.count:
                if "error" in answer:
                    sys.exit(f"{method}: {answer['error']}")
                return answer["result"]

    def run(self, script: str):
        answer = self.send("Runtime.evaluate", expression=script, awaitPromise=True, returnByValue=True)
        if "exceptionDetails" in answer:
            details = answer["exceptionDetails"]
            sys.exit(f"In the page: {details.get('exception', {}).get('description', details['text'])}")
        return answer["result"].get("value")

    def wait(self, condition: str) -> None:
        for _ in range(100):
            if self.run(f"Boolean({condition})"):
                return
            time.sleep(0.1)
        sys.exit(f"Never true: {condition}\n{self.run('location.href + document.body.innerText.slice(0, 600)')}")

    def go(self, address: str) -> None:
        self.send("Page.navigate", url=address)
        time.sleep(0.3)
        self.wait("document.readyState === 'complete' && document.querySelector('h1')")

    def look(self, size: tuple[int, int], theme: str) -> None:
        self.send("Emulation.setDeviceMetricsOverride", width=size[0], height=size[1],
                  deviceScaleFactor=2, mobile=size == PHONE)
        self.send("Emulation.setEmulatedMedia", features=[
            {"name": "prefers-color-scheme", "value": theme},
            {"name": "prefers-reduced-motion", "value": "reduce"}])

    def picture(self, name: str) -> None:
        self.run("document.fonts.ready.then(() => new Promise((done) => setTimeout(done, 500)))")
        data = self.send("Page.captureScreenshot", format="jpeg", quality=86)["data"]
        (OUT / f"{name}.jpg").write_bytes(base64.b64decode(data))

    def call(self, method: str, path: str, body=None):
        return self.run(f"""(async () => {{
            const answer = await fetch({json.dumps('/api/v1' + path)}, {{
                method: {json.dumps(method)},
                headers: {{ 'content-type': 'application/json' }},
                body: {'undefined' if body is None else 'JSON.stringify(' + json.dumps(body) + ')'}
            }});
            const text = await answer.text();
            if (!answer.ok) throw new Error({json.dumps(method + ' ' + path)} + ' ' + answer.status + ' ' + text);
            return text ? JSON.parse(text) : null;
        }})()""")


def sample_data(browser: Browser) -> None:
    """Everything here is invented: vehicles, stations, amounts."""
    first = os.environ.get("GEFUEL_PASSWORD") or sys.exit("GEFUEL_PASSWORD is not set.")
    browser.call("POST", "/auth/login", {"username": "admin", "password": first})
    browser.call("POST", "/me/password", {
        "current_password": first, "new_password": base64.b32encode(os.urandom(20)).decode(), "new_username": "alex"})
    if browser.call("GET", "/vehicles"):
        sys.exit("This install is in use: it has vehicles. Take a new, empty one.")
    browser.call("POST", "/admin/setup/complete")
    browser.call("PATCH", "/me", {"display_name": "Alex", "install_hint_closed": True})
    # No links to services of others in the pictures.
    browser.call("PUT", "/admin/instance", {
        "instance_name": "Gefuel", "default_language": "en", "default_currency": "EUR",
        "share_by_link": True, "share_from_list": True, "fuel_price_links": False})
    car = browser.call("POST", "/vehicles", {
        "name": "Estate car", "fuel_type": "petrol", "currency": "EUR", "tank_capacity_l": "50"})["id"]
    browser.call("POST", "/vehicles", {
        "name": "Scooter", "fuel_type": "petrol", "currency": "EUR", "vehicle_kind": "moped"})
    browser.call("PATCH", "/me", {"default_vehicle_id": car})

    chance = random.Random(4)
    stations = ["Lakeside Fuel", "Hilltop Petrol", "Old Mill Garage", "Harbour Station"]
    now = datetime.datetime.now(datetime.timezone.utc).replace(second=0, microsecond=0)
    odometer, price, count = 38200.0, 1.72, 56
    for at in range(count):
        days = (count - 1 - at) * 14 + 3 + (chance.randint(-4, 4) if at < count - 1 else 0)
        when = (now - datetime.timedelta(days=days)).replace(hour=7 + at * 5 % 11, minute=at * 7 % 60)
        driven = chance.uniform(480, 690)
        odometer += driven
        price = min(1.89, max(1.58, price + chance.uniform(-0.035, 0.035)))
        winter = 0.35 if when.month in (12, 1, 2) else 0
        volume = driven * (5.9 + winter + chance.uniform(-0.25, 0.3)) / 100
        browser.call("POST", f"/vehicles/{car}/fuel-stops", {
            "occurred_at": when.isoformat(), "odometer_km": str(round(odometer)), "volume_l": f"{volume:.2f}",
            "price_entry": "unit", "pump_price_per_l": f"{price:.3f}",
            "station_name": stations[chance.choice([0, 0, 0, 1, 1, 2, 3])]})
    browser.last_km = round(odometer)


def fill(label: str, value: str) -> str:
    return f"""(() => {{
        const label = [...document.querySelectorAll('label')].find((one) =>
            one.control?.type === 'text' && one.textContent.trim().startsWith({json.dumps(label)}));
        const input = label?.control;
        if (!input) throw new Error('No field ' + {json.dumps(label)});
        input.focus();
        input.value = {json.dumps(value)};
        input.dispatchEvent(new Event('input', {{ bubbles: true }}));
        input.dispatchEvent(new Event('change', {{ bubbles: true }}));
        input.blur();
    }})()"""


def main() -> None:
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    program, address = sys.argv[1], sys.argv[2].rstrip("/")
    OUT.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as profile:
        browser = Browser(program, profile)
        try:
            browser.look(PHONE, "light")
            browser.go(address + "/login")
            sample_data(browser)
            for theme in ("light", "dark"):
                browser.look(PHONE, theme)
                browser.go(address + "/")
                browser.wait("document.querySelector('.hero .value')")
                browser.picture(f"overview-{theme}")
                browser.go(address + "/add")
                # The form slides up over the overview.
                browser.wait("document.querySelector('dialog[open] input[type=text]')")
                for label, value in (("Litres", "38.4"), ("Price paid", "66.40"),
                                     ("Odometer", str(browser.last_km + 648))):
                    browser.run(fill(label, value))
                browser.run("scrollTo(0, 0)")
                browser.picture(f"fuel-stop-{theme}")
                # What was typed is kept as a draft, and the next picture would say so.
                browser.go(address + "/")
                browser.run("for (const key of Object.keys(localStorage)) if (key.includes('draft')) localStorage.removeItem(key)")
                browser.go(address + "/history")
                browser.wait("document.querySelectorAll('main li').length > 5")
                browser.picture(f"history-{theme}")
                browser.go(address + "/costs")
                browser.wait("document.querySelector('main').innerText.includes('L/100')")
                browser.picture(f"statistics-{theme}")
                browser.look(DESKTOP, theme)
                browser.go(address + "/history")
                browser.wait("document.querySelectorAll('main tbody tr').length > 5")
                browser.picture(f"desktop-{theme}")
        finally:
            browser.process.terminate()
            browser.process.wait()
    print(f"Written to {OUT}. Look at every picture before you commit it.")


if __name__ == "__main__":
    main()
