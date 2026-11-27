/* releaseReady: true when a public DMG is published. Download buttons then go to dmgUrl and release
 * links to releaseUrl. When false, download buttons go to the install section and release links to the repo's releases page. */
window.BOLO_CONFIG = {
  releaseReady: false,

  version: "0.1.4",

  repoUrl: "https://github.com/entropyconquers/gpt-voice",
  releaseUrl: "https://github.com/entropyconquers/gpt-voice/releases/latest",
  dmgUrl: "",

  video: {
    src: "assets/bolo-promo.mp4",
    poster: "assets/promo-poster.jpg",
  },
};
