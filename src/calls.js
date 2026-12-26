// Runs before every page and frame: tells the browser every 15 seconds while a call is connected,
// or the camera, microphone or screen is in use, so it does not suspend the tab.
(() => {
  const post = window.chrome?.webview?.postMessage.bind(window.chrome.webview);
  if (!post) return;
  const live = new Set();
  let timer;
  const check = () => {
    let busy = false;
    for (const x of live) {
      if (x.connectionState === 'closed' || x.readyState === 'ended') live.delete(x);
      else busy ||= x.connectionState === 'connected' || x.readyState === 'live';
    }
    if (busy) post('call');
    if (!live.size) timer = clearInterval(timer);
  };
  const watch = (x) => {
    live.add(x);
    timer ??= setInterval(check, 15000);
  };
  const rtc = window.RTCPeerConnection?.prototype;
  if (rtc) {
    const original = rtc.setLocalDescription;
    rtc.setLocalDescription = function (...args) {
      watch(this);
      return original.apply(this, args);
    };
  }
  const media = window.MediaDevices?.prototype;
  for (const name of ['getUserMedia', 'getDisplayMedia']) {
    const original = media?.[name];
    if (!original) continue;
    media[name] = async function (...args) {
      const stream = await original.apply(this, args);
      stream.getTracks().forEach(watch);
      return stream;
    };
  }
})();
