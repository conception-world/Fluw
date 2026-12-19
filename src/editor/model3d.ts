import * as THREE from 'three'
import { OrbitControls } from 'three/addons/controls/OrbitControls.js'
import { FBXLoader } from 'three/addons/loaders/FBXLoader.js'
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js'
import { MTLLoader } from 'three/addons/loaders/MTLLoader.js'
import { OBJLoader } from 'three/addons/loaders/OBJLoader.js'

export type ShadeMode = 'texture' | 'plain' | 'wire'
export type ModelStats = { faces: number; height: number }
export type ReadBytes = (path: string) => Promise<ArrayBuffer>

export const STUDS_PER_METER = 3.57
export const studs = (meters: number) => Math.round(meters * STUDS_PER_METER * 10) / 10

export const extOf = (path: string) => {
  const name = path.split(/[\\/]/).pop() ?? path
  const dot = name.lastIndexOf('.')
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : ''
}

export const metersPerUnit = (ext: string, root: THREE.Object3D) => (ext === 'fbx' ? (Number(root.userData.unitScaleFactor) || 1) / 100 : 1)

export function statsOf(root: THREE.Object3D, meters = 1): ModelStats {
  let faces = 0
  root.updateMatrixWorld(true)
  root.traverse((node) => {
    const mesh = node as THREE.Mesh
    if (!mesh.isMesh) return
    const count = mesh.geometry.attributes.position?.count ?? 0
    faces += (mesh.geometry.index ? mesh.geometry.index.count : count) / 3
  })
  const box = new THREE.Box3().setFromObject(root)
  return { faces: Math.round(faces), height: box.isEmpty() ? 0 : box.getSize(new THREE.Vector3()).y * meters }
}

const dirOf = (path: string) => path.slice(0, Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\')) + 1)
const baseOf = (url: string) => decodeURIComponent(url.split(/[\\/]/).pop() ?? url).split(/[?#]/)[0]
const local = (url: string) => url.startsWith('data:') || url.startsWith('blob:')
const text = (bytes: ArrayBuffer) => new TextDecoder().decode(bytes)
const NEEDS = /^\s*(?:mtllib|map_\w+|bump|norm|disp)\s+(.+?)\s*$/gm

function disposeObject(object: THREE.Object3D) {
  object.traverse((node) => {
    const mesh = node as THREE.Mesh
    if (!mesh.isMesh) return
    mesh.geometry.dispose()
    for (const material of [mesh.material].flat()) {
      for (const value of Object.values(material)) if ((value as THREE.Texture | null)?.isTexture) (value as THREE.Texture).dispose()
      material.dispose()
    }
  })
}

async function parse(ext: string, bytes: ArrayBuffer, manager: THREE.LoadingManager, siblings: Map<string, ArrayBuffer>) {
  if (ext === 'glb' || ext === 'gltf') return (await new GLTFLoader(manager).parseAsync(bytes, '')).scene
  if (ext === 'fbx') return new FBXLoader(manager).parse(bytes, '')
  const loader = new OBJLoader(manager)
  const mtl = [...siblings].find(([name]) => name.toLowerCase().endsWith('.mtl'))
  if (mtl) {
    const materials = new MTLLoader(manager).parse(text(mtl[1]), '')
    materials.preload()
    loader.setMaterials(materials)
  }
  return loader.parse(text(bytes))
}

export async function loadModel(path: string, read: ReadBytes) {
  const ext = extOf(path)
  const bytes = await read(path)
  const wanted = new Set<string>()
  const siblings = new Map<string, ArrayBuffer>()
  const fetchAll = async () => {
    for (const name of wanted) {
      if (siblings.has(name)) continue
      try {
        siblings.set(name, await read(dirOf(path) + name))
      } catch {}
    }
  }
  if (ext === 'obj') {
    for (const m of text(bytes).matchAll(NEEDS)) wanted.add(baseOf(m[1]))
    await fetchAll()
    for (const [name, data] of [...siblings]) if (name.toLowerCase().endsWith('.mtl')) for (const m of text(data).matchAll(NEEDS)) wanted.add(baseOf(m[1]))
    await fetchAll()
  } else {
    const probe = new THREE.LoadingManager()
    probe.setURLModifier((url) => {
      if (local(url)) return url
      wanted.add(baseOf(url))
      return 'data:,'
    })
    let failure: unknown = null
    const first = await parse(ext, bytes, probe, siblings).catch((e) => {
      failure = e
      return null
    })
    if (!wanted.size) {
      if (first) return { object: first, urls: [] as string[] }
      throw failure
    }
    if (first) disposeObject(first)
    await fetchAll()
  }
  const urls = new Map([...siblings].map(([name, data]) => [name, URL.createObjectURL(new Blob([data]))]))
  const manager = new THREE.LoadingManager()
  manager.setURLModifier((url) => urls.get(baseOf(url)) ?? (/^(blob|data):/i.test(url) ? url : 'data:,'))
  const object = await parse(ext, bytes, manager, siblings)
  return { object, urls: [...urls.values()] }
}

const token = (el: Element, name: string, fallback: string) => getComputedStyle(el).getPropertyValue(name).trim() || fallback

export function fitDistance(radius: number, vfovDeg: number, aspect: number) {
  const vfov = (vfovDeg * Math.PI) / 180
  const hfov = 2 * Math.atan(Math.tan(vfov / 2) * aspect)
  return (radius / Math.sin(Math.min(vfov, hfov) / 2)) * 1.15
}

const VIEW_DIRECTION = new THREE.Vector3(0.6, 0.45, 0.8).normalize()

function aim(camera: THREE.PerspectiveCamera, object: THREE.Object3D) {
  const box = new THREE.Box3().setFromObject(object)
  const sphere = box.isEmpty() ? new THREE.Sphere(new THREE.Vector3(), 0.5) : box.getBoundingSphere(new THREE.Sphere())
  const radius = Math.max(sphere.radius, 0.001)
  camera.near = radius / 50
  camera.far = radius * 100
  camera.position.copy(sphere.center).addScaledVector(VIEW_DIRECTION, fitDistance(radius, camera.fov, camera.aspect))
  camera.lookAt(sphere.center)
  camera.updateProjectionMatrix()
  return sphere.center
}

export class Viewer {
  private renderer: THREE.WebGLRenderer
  private scene = new THREE.Scene()
  private camera = new THREE.PerspectiveCamera(45, 1, 0.01, 1000)
  private controls: OrbitControls
  private root: THREE.Object3D | null = null
  private grid: THREE.GridHelper | null = null
  private originals = new Map<THREE.Mesh, THREE.Material | THREE.Material[]>()
  private urls: string[] = []
  private observer: ResizeObserver
  private plain: THREE.MeshStandardMaterial
  private wire: THREE.MeshBasicMaterial
  private disposed = false
  private sized = false

  constructor(private canvas: HTMLCanvasElement) {
    this.renderer = new THREE.WebGLRenderer({ canvas, antialias: true })
    this.renderer.setPixelRatio(window.devicePixelRatio)
    this.scene.background = new THREE.Color(token(canvas, '--surface', '#1f1f1f'))
    this.plain = new THREE.MeshStandardMaterial({ color: new THREE.Color(token(canvas, '--t2', '#a6a6a6')), roughness: 0.8 })
    this.wire = new THREE.MeshBasicMaterial({ color: new THREE.Color(token(canvas, '--t2', '#a6a6a6')), wireframe: true })
    this.scene.add(new THREE.AmbientLight(0xffffff, 0.7))
    const sun = new THREE.DirectionalLight(0xffffff, 1.6)
    sun.position.set(3, 5, 4)
    this.scene.add(sun)
    this.controls = new OrbitControls(this.camera, canvas)
    this.controls.enableDamping = true
    canvas.addEventListener('dblclick', this.frame)
    this.observer = new ResizeObserver(() => this.resize())
    this.observer.observe(canvas)
    this.resize()
    this.renderer.setAnimationLoop(() => {
      if (!canvas.clientWidth || !canvas.clientHeight) return
      this.controls.update()
      this.renderer.render(this.scene, this.camera)
    })
  }

  async load(path: string, read: ReadBytes): Promise<ModelStats> {
    const { object, urls } = await loadModel(path, read)
    const stats = statsOf(object, metersPerUnit(extOf(path), object))
    if (this.disposed) {
      disposeObject(object)
      for (const url of urls) URL.revokeObjectURL(url)
      return stats
    }
    this.root = object
    this.urls = urls
    object.traverse((node) => {
      const mesh = node as THREE.Mesh
      if (mesh.isMesh) this.originals.set(mesh, mesh.material)
    })
    this.scene.add(object)
    const box = new THREE.Box3().setFromObject(object)
    const size = box.isEmpty() ? 1 : box.getSize(new THREE.Vector3()).length()
    this.grid = new THREE.GridHelper(Math.max(1, Math.ceil(size * 2)), 10, token(this.canvas, '--fill-hover', '#3c3c3c'), token(this.canvas, '--raised', '#2a2a2a'))
    this.grid.position.y = box.isEmpty() ? 0 : box.min.y
    this.scene.add(this.grid)
    this.frame()
    return stats
  }

  mode(mode: ShadeMode) {
    for (const [mesh, original] of this.originals) mesh.material = mode === 'texture' ? original : mode === 'plain' ? this.plain : this.wire
  }

  frame = () => {
    if (!this.root) return
    this.controls.target.copy(aim(this.camera, this.root))
    this.controls.update()
  }

  private resize() {
    const { clientWidth: width, clientHeight: height } = this.canvas
    if (!width || !height) return
    this.renderer.setSize(width, height, false)
    this.camera.aspect = width / height
    this.camera.updateProjectionMatrix()
    if (!this.sized) {
      this.sized = true
      this.frame()
    }
  }

  dispose() {
    this.disposed = true
    this.renderer.setAnimationLoop(null)
    this.observer.disconnect()
    this.controls.dispose()
    this.canvas.removeEventListener('dblclick', this.frame)
    if (this.root) disposeObject(this.root)
    this.grid?.geometry.dispose()
    ;(this.grid?.material as THREE.Material | undefined)?.dispose()
    this.plain.dispose()
    this.wire.dispose()
    this.renderer.dispose()
    this.renderer.forceContextLoss()
    for (const url of this.urls) URL.revokeObjectURL(url)
  }
}
