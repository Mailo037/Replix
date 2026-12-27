// Draws the Replix icon and writes every size. Run: node scripts/icons.mjs
// The mark: a play symbol with two bars behind it, the moment that has just passed.
// Silver on black with a fine light edge for depth.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const tile = { face: ["#1a1a1b", "#000000"], edge: ["#5a5a5d", "#1c1c1d"] };
const mark = { face: ["#e6e6e8", "#939398"], edge: ["#ffffff", "#e8e8ea"] };

const fade = (id, [from, to], x1, y1, x2, y2) =>
  `<linearGradient id="${id}" gradientUnits="userSpaceOnUse" x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}"><stop offset="0" stop-color="${from}"/><stop offset="1" stop-color="${to}"/></linearGradient>`;

// The mark, made smaller on every side by `inset`. The play symbol is a triangle with a thick
// round stroke, which rounds its corners. src/components/Mark.svelte draws the same shape.
const symbol = ({ bars, play, round }, paint, inset, opacity = 1) =>
  `<g opacity="${opacity}">${bars
    .map(([x, y, w, h]) => `<rect x="${x + inset}" y="${y + inset}" width="${w - 2 * inset}" height="${h - 2 * inset}" rx="${w / 2 - inset}" fill="${paint}"/>`)
    .join("")}<path d="${play}" fill="${paint}" stroke="${paint}" stroke-width="${2 * (round - inset)}" stroke-linejoin="round"/></g>`;

const large = {
  bars: [[176, 398, 80, 228], [302, 318, 80, 388]],
  play: "M500 318V706L776 512Z",
  round: 72,
  edge: 12,
  zoom: 1,
};
// Small sizes get thicker bars with more air between them and fill more of the tile.
const small = {
  bars: [[160, 398, 92, 228], [304, 308, 92, 408]],
  play: "M524 318V706L790 512Z",
  round: 72,
  edge: 8,
  zoom: 1.1,
};
// At 16 px every edge sits on a whole pixel (64 units), so the bars stay two clear lines.
const tiny = {
  bars: [[128, 384, 64, 256], [256, 320, 64, 384]],
  play: "M448 320V704L816 512Z",
  round: 64,
  edge: 4,
  zoom: 1,
};

// Thin see-through layers let the light edge melt into the flat face.
const steps = 5;
const drawing = (shape) => `<defs>
    ${fade("tileFace", tile.face, 330, 0, 694, 1024)}
    ${fade("tileEdge", tile.edge, 330, 0, 694, 1024)}
    ${fade("markFace", mark.face, 390, 170, 634, 850)}
    ${fade("markEdge", mark.edge, 390, 170, 634, 850)}
    <filter id="shadow" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="20"/></filter>
  </defs>
  <rect width="1024" height="1024" rx="230" fill="url(#tileEdge)"/>
  <rect x="7" y="7" width="1010" height="1010" rx="223" fill="url(#tileFace)"/>
  <g transform="translate(512 512) scale(${shape.zoom}) translate(-512 -512)">
    <g filter="url(#shadow)" transform="translate(0 18)">${symbol(shape, "#000", 0, 0.5)}</g>
    ${symbol(shape, "url(#markEdge)", 0)}
    ${Array.from({ length: steps }, (_, i) => symbol(shape, "url(#markFace)", (shape.edge * (i + 1)) / steps, i + 1 < steps ? 0.4 : 1)).join("\n    ")}
  </g>`;
const svg = (content) => `<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
  ${content}
</svg>
`;

const out = "src-tauri/icons";
const temp = mkdtempSync(join(tmpdir(), "replix-icons-"));

function convert(content, ...options) {
  const source = join(temp, "source.svg");
  writeFileSync(source, svg(content));
  execFileSync(process.execPath, ["node_modules/@tauri-apps/cli/tauri.js", "icon", source, "-o", temp, ...options], { stdio: "pipe" });
}

/** The drawing in several sizes at once, as a map from size to PNG. */
function pictures(shape, sizes) {
  convert(drawing(shape), ...sizes.flatMap((s) => ["-p", String(s)]));
  return sizes.map((s) => [s, readFileSync(join(temp, `${s}x${s}.png`))]);
}

try {
  writeFileSync(join(out, "source.svg"), svg(drawing(large)));
  const png = new Map([
    ...pictures(tiny, [16]),
    ...pictures(small, [24, 30, 32]),
    ...pictures(large, [44, 48, 50, 64, 71, 89, 107, 128, 142, 150, 256, 284, 310, 512]),
  ]);

  // Every PNG that is there already gets the new drawing in its own size.
  for (const file of readdirSync(out).filter((f) => f.endsWith(".png"))) {
    const size = readFileSync(join(out, file)).readUInt32BE(16);
    if (!png.has(size)) throw new Error(`${file} is ${size} px wide; add that size above`);
    writeFileSync(join(out, file), png.get(size));
  }

  // macOS expects free space around the tile.
  convert(`<g transform="translate(100 100) scale(.8047)">${drawing(large)}</g>`);
  copyFileSync(join(temp, "icon.icns"), join(out, "icon.icns"));

  // 32 comes first because Tauri uses the first entry as the window and tray icon.
  const sizes = [32, 16, 24, 48, 64, 128, 256];
  const header = Buffer.alloc(6 + 16 * sizes.length);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(sizes.length, 4);
  let offset = header.length;
  sizes.forEach((size, i) => {
    const at = 6 + 16 * i;
    header[at] = header[at + 1] = size % 256;
    header.writeUInt16LE(1, at + 4);
    header.writeUInt16LE(32, at + 6);
    header.writeUInt32LE(png.get(size).length, at + 8);
    header.writeUInt32LE(offset, at + 12);
    offset += png.get(size).length;
  });
  writeFileSync(join(out, "icon.ico"), Buffer.concat([header, ...sizes.map((s) => png.get(s))]));
} finally {
  rmSync(temp, { recursive: true, force: true });
}
