"""Run with Python Playwright and system Chromium. No server, phone or saved profile."""
from pathlib import Path
import shutil
import unittest

from playwright.sync_api import expect, sync_playwright

PROBE = Path(__file__).resolve().parents[1] / "probe"


class ProbeTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        playwright = sync_playwright().start()
        cls.addClassCleanup(playwright.stop)
        cls.browser = playwright.chromium.launch(
            executable_path=shutil.which("chromium"), chromium_sandbox=True
        )
        cls.addClassCleanup(cls.browser.close)

    def setUp(self):
        page = self.browser.new_page()
        self.addCleanup(page.close)
        page.set_default_timeout(5000)
        self.next = page.locator("#next")
        self.status = page.get_by_role("status")
        self.reset = page.locator("#reset")
        self.cdp = page.context.new_cdp_session(page)
        self.cdp.send("WebAuthn.enable")
        # Route all requests in memory, including the localhost document.
        page.route("**/*", lambda route: route.abort())
        for file in ("index.html", "check.js", "style.css"):
            page.route(
                "http://localhost/" + file,
                lambda route, *, f=file: route.fulfill(path=PROBE / f),
            )
        page.goto("http://localhost/index.html", wait_until="networkidle")

    def authenticator(self, prf=True, automatic=True):
        return self.cdp.send("WebAuthn.addVirtualAuthenticator", {"options": {
            "protocol": "ctap2", "ctap2Version": "ctap2_1", "transport": "hybrid",
            "hasResidentKey": True, "hasUserVerification": True, "isUserVerified": True,
            "hasPrf": prf, "automaticPresenceSimulation": automatic,
        }})["authenticatorId"]

    def test_repeat(self):
        self.authenticator()
        self.next.click()
        expect(self.next).to_have_text("Request result")
        self.next.click()
        expect(self.next).to_have_text("Repeat check")
        self.next.click()
        expect(self.status).to_contain_text("PRF results matched")
        expect(self.next).to_be_disabled()
        self.reset.click()
        expect(self.next).to_have_text("Create test passkey")

    def test_missing_prf(self):
        self.authenticator(prf=False)
        self.next.click()
        expect(self.next).to_have_text("Request result")
        self.next.click()
        expect(self.status).to_contain_text("No 32-byte PRF result")
        expect(self.next).to_have_text("Request result")

    def test_abort(self):
        self.authenticator(automatic=False)
        self.next.click()
        expect(self.next).to_be_disabled()
        self.reset.click()
        expect(self.status).to_contain_text("Session cleared")
        expect(self.next).to_be_enabled()
        expect(self.next).to_have_text("Create test passkey")

    def test_cancel_during_repeat_discards_first_result(self):
        device = self.authenticator()
        self.next.click()
        expect(self.next).to_have_text("Request result")
        self.next.click()
        expect(self.next).to_have_text("Repeat check")
        self.cdp.send("WebAuthn.setAutomaticPresenceSimulation", {
            "authenticatorId": device, "enabled": False,
        })
        self.next.click()
        expect(self.next).to_be_disabled()
        self.reset.click()
        expect(self.status).to_contain_text("Session cleared")
        expect(self.next).to_have_text("Create test passkey")


if __name__ == "__main__":
    unittest.main()
