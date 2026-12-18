// Draws assets/icon-source.png (1024x1024): an accent-green rounded square
// with a cream egg. Run `npm --prefix ui run tauri icon ../assets/icon-source.png -- -o ../app/src-tauri/icons`.
import { writeFileSync } from "node:fs";
import { deflateSync } from "node:zlib";

const N = 1024;
const px = Buffer.alloc(N * N * 4);
const green = [5, 150, 105], cream = [250, 243, 224], shade = [233, 220, 190];
const r = 200;
for (let y = 0; y < N; y++) {
  for (let x = 0; x < N; x++) {
    const i = (y * N + x) * 4;
    const cx = Math.max(r, Math.min(N - r, x)), cy = Math.max(r, Math.min(N - r, y));
    const inside = (x - cx) ** 2 + (y - cy) ** 2 <= r * r;
    if (!inside) continue;
    let c = green;
    // Egg: ellipse, narrower at the top.
    const ex = (x - 512) / 250, ey = (y - 540) / 330;
    const k = ey < 0 ? 1 + 0.25 * -ey : 1;
    if ((ex * k) ** 2 + ey ** 2 <= 1) c = (ex + 0.35) ** 2 + (ey + 0.35) ** 2 < 0.9 ? cream : shade;
    px[i] = c[0]; px[i + 1] = c[1]; px[i + 2] = c[2]; px[i + 3] = 255;
  }
}
const raw = Buffer.alloc(N * (N * 4 + 1));
for (let y = 0; y < N; y++) px.copy(raw, y * (N * 4 + 1) + 1, y * N * 4, (y + 1) * N * 4);
const crcT = Array.from({ length: 256 }, (_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
const crc = (b) => { let c = 0xffffffff; for (const v of b) c = crcT[(c ^ v) & 255] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
const chunk = (t, d) => { const l = Buffer.alloc(4); l.writeUInt32BE(d.length); const td = Buffer.concat([Buffer.from(t), d]); const c = Buffer.alloc(4); c.writeUInt32BE(crc(td)); return Buffer.concat([l, td, c]); };
const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(N, 0); ihdr.writeUInt32BE(N, 4); ihdr[8] = 8; ihdr[9] = 6;
const png = Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", ihdr), chunk("IDAT", deflateSync(raw)), chunk("IEND", Buffer.alloc(0))]);
writeFileSync(new URL("../assets/icon-source.png", import.meta.url), png);
console.log("wrote assets/icon-source.png");
