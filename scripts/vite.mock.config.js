// The Vite dev server scripts/mock-shots.sh runs: the app's own config with
// file watching and HMR off. A file written anywhere in the tree while shots
// were taken (a build writing dist/index.html, Rust sources saved next door)
// made Vite reload the page in the middle of a shot.
import base from "../vite.config.js";

export default {
  ...base,
  server: { ...base.server, watch: null, hmr: false }
};
