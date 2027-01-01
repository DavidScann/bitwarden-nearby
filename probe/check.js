// A capability check only. No server-side authentication or vault operations.
const next = document.querySelector("#next");
const reset = document.querySelector("#reset");
const status = document.querySelector("#status");
const steps = document.querySelectorAll("li");
const presenceAndVerification = 0x01 | 0x04;
const random = () => crypto.getRandomValues(new Uint8Array(32));
let credentialId, salt, first, pending;
let step = 0;

function show(index, message) {
  step = index;
  steps.forEach((item, i) => {
    if (i === step) item.setAttribute("aria-current", "step");
    else item.removeAttribute("aria-current");
  });
  next.textContent = ["Create test passkey", "Request result", "Repeat check", "Finished"][step];
  next.disabled = step === 3;
  reset.disabled = step === 0;
  status.textContent = message;
}

function clear() {
  first?.fill(0);
  first = salt = credentialId = undefined;
}

async function register(signal) {
  const key = await navigator.credentials.create({
    signal,
    publicKey: {
      rp: { name: "Nearby test", id: "localhost" },
      user: { id: random(), name: "Nearby test", displayName: "Nearby test" },
      challenge: random(),
      pubKeyCredParams: [
        { type: "public-key", alg: -7 },
        { type: "public-key", alg: -257 },
      ],
      authenticatorSelection: {
        authenticatorAttachment: "cross-platform",
        residentKey: "required",
        userVerification: "required",
      },
      hints: ["hybrid"],
      extensions: { prf: {} },
      timeout: 90000,
    },
  });
  if (signal.aborted) return;
  if (key.authenticatorAttachment === "platform") {
    return show(3, "A local authenticator was selected. Clear the session and choose your phone.");
  }
  credentialId = key.rawId;
  salt = random();
  const enabled = key.getClientExtensionResults().prf?.enabled;
  show(
    1,
    enabled
      ? "PRF advertised. Request a result to check it."
      : "Registration did not confirm PRF. Try a request to check for an actual result.",
  );
}

async function check(signal) {
  const key = await navigator.credentials.get({
    signal,
    publicKey: {
      rpId: "localhost",
      challenge: random(),
      allowCredentials: [{ type: "public-key", id: credentialId }],
      hints: ["hybrid"],
      userVerification: "required",
      extensions: { prf: { eval: { first: salt } } },
      timeout: 90000,
    },
  });
  if (signal.aborted) return;
  const flags = new Uint8Array(key.response.authenticatorData)[32];
  if (
    key.authenticatorAttachment === "platform" ||
    (flags & presenceAndVerification) !== presenceAndVerification
  ) {
    return show(
      step,
      "Local authenticator or missing presence/verification flags. Retry on the phone.",
    );
  }
  const result = new Uint8Array(key.getClientExtensionResults().prf?.results?.first);
  if (result.length !== 32) {
    return show(step, "No 32-byte PRF result. Passkey authentication alone is insufficient.");
  }
  if (!first) {
    first = result;
    return show(2, "First result received. Choose the same phone and verify again.");
  }
  const match = first.every((value, i) => value === result[i]);
  result.fill(0);
  clear();
  show(
    3,
    match
      ? "PRF results matched. Phone use, fingerprint and Bitwarden unlock remain unverified."
      : "PRF results differed. This combination did not reproduce the key material.",
  );
}

next.onclick = async () => {
  const request = new AbortController();
  pending = request;
  next.disabled = true;
  reset.disabled = false;
  reset.textContent = "Cancel and clear";
  status.textContent = "Waiting for the browser. Choose the phone, then check its prompt.";
  try {
    if (step === 0) await register(request.signal);
    else await check(request.signal);
  } catch (error) {
    if (!request.signal.aborted) {
      show(
        step,
        error.name === "NotAllowedError"
          ? "Cancelled, timed out or unavailable. This attempt gave no result."
          : "The browser could not complete this step. Check localhost and provider support.",
      );
    }
  } finally {
    if (pending === request) {
      pending = undefined;
      reset.textContent = "Clear session";
    }
  }
};

reset.onclick = () => {
  pending?.abort();
  pending = undefined;
  clear();
  reset.textContent = "Clear session";
  show(0, "Session cleared. Remove any saved Nearby test passkey in the provider.");
};

if (
  window.top !== window ||
  location.hostname !== "localhost" ||
  !window.isSecureContext ||
  !window.PublicKeyCredential ||
  !navigator.credentials
) {
  status.textContent = "Open this page directly on localhost in a WebAuthn-capable browser.";
} else {
  const capabilities = await PublicKeyCredential.getClientCapabilities?.().catch(() => ({}));
  for (const [id, name] of [
    ["prf", "extension:prf"],
    ["hybrid", "hybridTransport"],
  ]) {
    const value = capabilities?.[name];
    document.getElementById(id).textContent =
      value == null ? "Unknown" : value ? "Supported" : "Unavailable";
  }
  show(
    0,
    "Browser capabilities alone cannot confirm phone support. Start only with a test provider.",
  );
}
