// kept: all
// A module of the newer kind: the Zeno runs the file itself.
import path from "node:path";

export function stem(file) {
  return path.basename(file, path.extname(file));
}

console.log(stem("/boards/meter.zeno"));
