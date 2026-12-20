// Project the same GLB vertices as skin.wgsl. In the oblique view the far
// (anatomical left) lock is on the right, outside the torso silhouette.
const assert = require('node:assert/strict');

module.exports = function contactProbe(glb) {
  const size = glb.readUInt32LE(12);
  const doc = JSON.parse(glb.toString('utf8', 20, 20 + size));
  const names = doc.skins[0].joints.map(i => doc.nodes[i].name);
  function attribute(index) {
    const a = doc.accessors[index], v = doc.bufferViews[a.bufferView];
    const T = {5121: Uint8Array, 5123: Uint16Array, 5125: Uint32Array, 5126: Float32Array}[a.componentType];
    const width = {SCALAR: 1, VEC3: 3, VEC4: 4}[a.type];
    assert(!v.byteStride || v.byteStride === width * T.BYTES_PER_ELEMENT);
    return new T(glb.buffer, glb.byteOffset + size + 28 + (v.byteOffset || 0) + (a.byteOffset || 0), a.count * width);
  }
  const parts = doc.meshes.filter(m => ['Body', 'Hair'].includes(m.name)).flatMap(m =>
    m.primitives.map(p => ({body: m.name === 'Body', indices: attribute(p.indices),
      pos: attribute(p.attributes.POSITION), joints: attribute(p.attributes.JOINTS_0), weights: attribute(p.attributes.WEIGHTS_0)})));

  return function measure(palette, pixels) {
    const first = 300, last = 470;
    const rows = Array.from({length: last - first}, () => ({body: 0, lock: 420, split: 420}));
    for (const {body, indices, pos, joints, weights} of parts) {
      const points = Array.from({length: pos.length / 3}, (_, i) => {
        let x = 0, y = 0, strongest = i * 4;
        for (let k = i*4; k < i*4+4; k++) {
          if (weights[k] > weights[strongest]) strongest = k;
          if (!weights[k]) continue;
          const j = joints[k] * 16;
          for (let a = 0; a < 4; a++) {
            const value = weights[k] * (a === 3 ? 1 : pos[3*i+a]);
            x += value * palette[j+4*a]; y += value * palette[j+4*a+1];
          }
        }
        const name = names[joints[strongest]];
        const part = body ? 'body' : /^HairL_0/.test(name) ? 'lock' : /^HairL_b_/.test(name) ? 'split' : null;
        return {x: 210+x*640, y: 360-y*360, part};
      });
      for (let i = 0; i < indices.length; i += 3) {
        const a = points[indices[i]], b = points[indices[i+1]], c = points[indices[i+2]];
        if (!(a.part || b.part || c.part)) continue;
        for (const [p,q] of [[a,b],[b,c],[c,a]]) {
          const start = Math.max(first, Math.ceil(Math.min(p.y,q.y)-0.5));
          const end = Math.min(last, Math.max(p.y,q.y)-0.5);
          for (let y = start; y < end; y++) {
            const t = (y+0.5-p.y)/(q.y-p.y), x = p.x + t*(q.x-p.x);
            const row = rows[y-first], part = t < 0.5 ? p.part : q.part;
            if (body) row.body = Math.max(row.body, x);
            else if (part) row[part] = Math.min(row[part], x);
          }
        }
      }
    }
    // Count only actual canvas background up to the first lock. A gap between
    // the two locks or an unrelated light-coloured garment is not a failure.
    const bg = pixels.readUInt32LE(0);
    let run = 0, longest = 0, peak = 0, middle = 0, tip = 0, split = 0;
    for (const [i, row] of rows.entries()) {
      if (row.split < 420) split++;
      // On the raised shoulder the split ends above the chest. Check its
      // presence there too, but only test contact below the collar line.
      const y = i + first;
      if (y < 360) continue;
      if (row.lock < 420) { if (y < 415) middle++; else tip++; }
      const edge = Math.min(row.lock,row.split);
      assert(row.body && edge < 420, `Missing projected surface at row ${y}`);
      let gap = 0;
      for (let x = Math.ceil(row.body-0.5); x+0.5 < edge; x++) {
        if (pixels.readUInt32LE(4*(i*420+x)) === bg) gap++;
      }
      if (process.env.HAIR_DEBUG && i%5===0) console.log(i+first,Math.round(row.body),Math.round(row.lock),Math.round(row.split),gap);
      peak = Math.max(peak,gap);
      run = gap > 3 ? run+1 : 0;
      longest = Math.max(longest,run);
    }
    return {longest, peak, middle, tip, split};
  };
};
