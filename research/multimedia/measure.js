"use strict";
const video = document.querySelector("video");
const seconds = Number(document.body.dataset.seconds);
async function report(data) {
  const response = await fetch("/result", {
    method: "POST", headers: {"Content-Type": "application/json"},
    body: JSON.stringify(data)
  });
  if (!response.ok) throw new Error("report rejected");
}

async function probe() {
  const avc = 'video/mp4; codecs="avc1.64001f"';
  const aac = 'audio/mp4; codecs="mp4a.40.2"';
  await report({event:"ready", avc:video.canPlayType(avc), aac:video.canPlayType(aac),
    mse:typeof MediaSource !== "undefined" && MediaSource.isTypeSupported(avc)});
  // Ask the browser for access only. No MediaKeys, session, license or protected media.
  async function access() {
    if (!navigator.requestMediaKeySystemAccess) return "unavailable";
    try {
      await navigator.requestMediaKeySystemAccess("com.widevine.alpha", [{
        initDataTypes:["cenc"], videoCapabilities:[{contentType:avc}],
        audioCapabilities:[{contentType:aac}], persistentState:"not-allowed",
        distinctiveIdentifier:"not-allowed", sessionTypes:["temporary"]
      }]);
      return "access";
    } catch (e) {
      return ["SecurityError","NotSupportedError"].includes(e.name) ? e.name : "error";
    }
  }
  const status = await Promise.race([access(), new Promise(r=>setTimeout(()=>r("timeout"),30000))]);
  await report({event:"eme", status});
}

async function play(height, audio, analyser) {
  let waits = 0, peak = 0;
  video.onwaiting = () => waits++;
  const started = performance.now();
  video.src = "/" + height + ".mp4";
  await video.play();
  const values = new Float32Array(analyser.fftSize);
  await new Promise((resolve, reject) => {
    const timer = setInterval(() => {
      if (video.error || performance.now() - started > (seconds*2+90)*1000) {
        clearInterval(timer);
        reject(new Error("Playback failed"));
        return;
      }
      analyser.getFloatTimeDomainData(values);
      for (const x of values) peak = Math.max(peak, Math.abs(x));
      if (video.ended || video.currentTime >= seconds) {
        clearInterval(timer);
        resolve();
      }
    },50);
  });
  video.pause();
  const q = video.getVideoPlaybackQuality();
  await report({event:"clip", height, actual:video.videoHeight, total:q.totalVideoFrames,
    dropped:q.droppedVideoFrames, decoded:video.webkitDecodedFrameCount ?? -1,
    audioBytes:video.webkitAudioDecodedByteCount ?? -1, audioRunning:audio.state==="running",
    peak, waits, elapsedMs:Math.round(performance.now()-started), mediaTime:video.currentTime});
}

(async () => {
  await probe();
  const audio = new AudioContext();
  await audio.resume();
  const analyser = audio.createAnalyser();
  audio.createMediaElementSource(video).connect(analyser).connect(audio.destination);
  for (const height of [480,720]) await play(height,audio,analyser);
  await audio.close();
  await report({event:"done"});
})().catch(() => report({event:"failed", errorCode:video.error?.code || 0}));
