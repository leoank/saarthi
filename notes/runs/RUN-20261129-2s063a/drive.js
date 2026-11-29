// Run by Playwright (the browser_run_code form: a function of the page) against each origin
// run.sh serves: a virtual platform authenticator with resident keys and user verification,
// as a Mac's or phone's passkey provider is, then register and sign in through the page.
async (page) => {
  const results = {};
  for (const origin of ["http://localhost:7781", "https://localhost:7782"]) {
    const r = (results[origin] = {});
    try {
      await page.goto(origin + "/", { timeout: 5000 });
    } catch (e) {
      r.open = String(e).split("\n")[0];
      continue;
    }
    r.secureContext = await page.evaluate(() => window.isSecureContext);
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("WebAuthn.enable");
    const { authenticatorId } = await cdp.send("WebAuthn.addVirtualAuthenticator", {
      options: { protocol: "ctap2", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true },
    });
    r.register = await page.evaluate(() => window.spike.register());
    r.credentials = (await cdp.send("WebAuthn.getCredentials", { authenticatorId })).credentials.map((c) => ({ resident: c.isResidentCredential, rpId: c.rpId }));
    r.signIn = await page.evaluate(() => window.spike.login());
    await cdp.send("WebAuthn.removeVirtualAuthenticator", { authenticatorId });
  }
  return results;
}
