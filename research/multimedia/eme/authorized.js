// Public Shaka Angel One HLS demonstration. Video only, no license instrumentation.
"use strict";
(async () => {
  const v = document.querySelector("video");
  let encrypted = false, finished = false;
  v.addEventListener("encrypted", () => {encrypted = true;});
  const done = (status, code=0) => {
    if (finished) return;
    finished = true;
    const frames = v.getVideoPlaybackQuality().totalVideoFrames;
    const seconds = Math.floor(v.currentTime);
    v.pause();
    fetch("/result", {method:"POST",body:JSON.stringify({status,code,encrypted,frames,seconds})});
  };
  setTimeout(()=>done("timeout"),90000);
  try {
    shaka.polyfill.installAll();
    const p = new shaka.Player();
    p.addEventListener("error", e=>done("player",e.detail.code));
    await p.attach(v);
    if (!p.configure({
      manifest:{disableAudio:true,disableText:true,disableThumbnails:true},
      restrictions:{maxHeight:720},
      drm:{servers:{"com.widevine.alpha":"https://proxy.uat.widevine.com/proxy"}}
    })) return done("config");
    await p.load("https://storage.googleapis.com/shaka-demo-assets/angel-one-widevine-hls/hls.m3u8");
    await v.play();
    v.addEventListener("timeupdate",()=>{
      if(v.currentTime>=6) {
        const q=v.getVideoPlaybackQuality();
        done(encrypted && v.mediaKeys && p.keySystem()==="com.widevine.alpha" &&
          q.totalVideoFrames-q.droppedVideoFrames>30 ? "played" : "unverified");
      }
    });
  } catch(e) {done("error",Number.isInteger(e.code)?e.code:0);}
})();
