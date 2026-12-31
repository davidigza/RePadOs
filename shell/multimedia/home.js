"use strict";
const player = document.querySelector("dialog");
const video = document.querySelector("video");
const play = document.querySelector("#play");
const statusLine = document.querySelector("#status");
play.addEventListener("click", async () => {
  statusLine.textContent = "";
  player.showModal();
  try {
    await video.play();
  } catch {
    if (player.open) {
      player.close();
      statusLine.textContent = "No se pudo abrir el vídeo. Puedes volver a intentarlo.";
    }
  }
});
document.querySelector("#home").addEventListener("click", () => player.close());
video.addEventListener("ended", () => player.close());
player.addEventListener("close", () => {
  video.pause();
  video.load();
  play.focus();
});
