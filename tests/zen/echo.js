const port = browser.runtime.connectNative("org.example.nearby_echo");
port.onMessage.addListener((message) => {
  if (message === "test reply") port.postMessage("test complete");
});
port.postMessage("test message");
