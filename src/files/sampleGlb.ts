const FACES: [number[], number[][]][] = [
  [[1, 0, 0], [[1, -1, 1], [1, -1, -1], [1, 1, -1], [1, 1, 1]]],
  [[-1, 0, 0], [[-1, -1, -1], [-1, -1, 1], [-1, 1, 1], [-1, 1, -1]]],
  [[0, 1, 0], [[-1, 1, 1], [1, 1, 1], [1, 1, -1], [-1, 1, -1]]],
  [[0, -1, 0], [[-1, -1, -1], [1, -1, -1], [1, -1, 1], [-1, -1, 1]]],
  [[0, 0, 1], [[-1, -1, 1], [1, -1, 1], [1, 1, 1], [-1, 1, 1]]],
  [[0, 0, -1], [[1, -1, -1], [-1, -1, -1], [-1, 1, -1], [1, 1, -1]]],
]

const pad4 = (n: number) => (n + 3) & ~3

export function sampleGlb() {
  const positions: number[] = []
  const normals: number[] = []
  const indices: number[] = []
  FACES.forEach(([normal, corners], f) => {
    for (const c of corners) {
      positions.push(c[0] * 0.5, c[1] * 0.5, c[2] * 0.5)
      normals.push(...normal)
    }
    indices.push(f * 4, f * 4 + 1, f * 4 + 2, f * 4, f * 4 + 2, f * 4 + 3)
  })
  const pos = new Float32Array(positions)
  const nor = new Float32Array(normals)
  const idx = new Uint16Array(indices)
  const bin = new Uint8Array(pad4(pos.byteLength + nor.byteLength + idx.byteLength))
  bin.set(new Uint8Array(pos.buffer), 0)
  bin.set(new Uint8Array(nor.buffer), pos.byteLength)
  bin.set(new Uint8Array(idx.buffer), pos.byteLength + nor.byteLength)
  const json = {
    asset: { version: '2.0' },
    scene: 0,
    scenes: [{ nodes: [0, 1, 2, 3] }],
    nodes: [
      { mesh: 0, translation: [0, 0.5, 0], scale: [1.4, 0.8, 2] },
      { mesh: 1, translation: [0, 1.35, 0.9], scale: [0.9, 0.9, 0.9] },
      { mesh: 2, translation: [-0.45, 0.05, 0.6], scale: [0.35, 0.1, 0.45] },
      { mesh: 2, translation: [0.45, 0.05, 0.6], scale: [0.35, 0.1, 0.45] },
    ],
    meshes: [0, 1, 2].map((m) => ({ primitives: [{ attributes: { POSITION: 0, NORMAL: 1 }, indices: 2, material: m }] })),
    materials: [
      { pbrMetallicRoughness: { baseColorFactor: [0.85, 0.55, 0.25, 1], metallicFactor: 0, roughnessFactor: 0.7 } },
      { pbrMetallicRoughness: { baseColorFactor: [0.95, 0.8, 0.6, 1], metallicFactor: 0, roughnessFactor: 0.7 } },
      { pbrMetallicRoughness: { baseColorFactor: [0.2, 0.2, 0.22, 1], metallicFactor: 0, roughnessFactor: 0.7 } },
    ],
    accessors: [
      { bufferView: 0, componentType: 5126, count: 24, type: 'VEC3', min: [-0.5, -0.5, -0.5], max: [0.5, 0.5, 0.5] },
      { bufferView: 1, componentType: 5126, count: 24, type: 'VEC3' },
      { bufferView: 2, componentType: 5123, count: 36, type: 'SCALAR' },
    ],
    bufferViews: [
      { buffer: 0, byteOffset: 0, byteLength: pos.byteLength },
      { buffer: 0, byteOffset: pos.byteLength, byteLength: nor.byteLength },
      { buffer: 0, byteOffset: pos.byteLength + nor.byteLength, byteLength: idx.byteLength },
    ],
    buffers: [{ byteLength: bin.byteLength }],
  }
  const raw = new TextEncoder().encode(JSON.stringify(json))
  const text = new Uint8Array(pad4(raw.length)).fill(0x20)
  text.set(raw)
  const out = new Uint8Array(12 + 8 + text.length + 8 + bin.length)
  const view = new DataView(out.buffer)
  view.setUint32(0, 0x46546c67, true)
  view.setUint32(4, 2, true)
  view.setUint32(8, out.length, true)
  view.setUint32(12, text.length, true)
  view.setUint32(16, 0x4e4f534a, true)
  out.set(text, 20)
  view.setUint32(20 + text.length, bin.length, true)
  view.setUint32(24 + text.length, 0x004e4942, true)
  out.set(bin, 28 + text.length)
  let s = ''
  for (const b of out) s += String.fromCharCode(b)
  return btoa(s)
}
