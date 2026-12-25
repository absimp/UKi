// The add-on pack folder as the pages take an opened pack: {pack, files} (character editor), items apart (asset editor).
const fs = require("fs"), path = require("path"), DIR = path.join(__dirname, "../../uki/addons/UKiAddons");
module.exports = function () {
  const files = {}, walk = (d) => { for (const f of fs.readdirSync(d)) { const p = path.join(d, f); if (fs.statSync(p).isDirectory()) walk(p); else if (/\.(svg|json)$/.test(f)) files[path.relative(DIR, p).split(path.sep).join("/")] = fs.readFileSync(p, "utf8"); } };
  walk(DIR); const pack = JSON.parse(files["pack.json"]); delete files["pack.json"];
  return { pack, files };
};
