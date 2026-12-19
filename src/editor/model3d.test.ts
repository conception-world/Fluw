import { BoxGeometry, Mesh, MeshBasicMaterial, Object3D } from 'three'
import { describe, expect, it } from 'vitest'
import { extOf, fitDistance, metersPerUnit, statsOf, studs } from './model3d'

describe('model3d', () => {
  it('fits the sphere on the narrower axis', () => {
    expect(fitDistance(1, 90, 1)).toBeCloseTo((1 / Math.sin(Math.PI / 4)) * 1.15)
    expect(fitDistance(1, 45, 0.5)).toBeGreaterThan(fitDistance(1, 45, 2))
    expect(fitDistance(1, 45, 2)).toBeCloseTo((1 / Math.sin((45 * Math.PI) / 360)) * 1.15)
  })
  it('converts meters to studs with one decimal', () => {
    expect(studs(1)).toBe(3.6)
    expect(studs(2)).toBe(7.1)
    expect(studs(0)).toBe(0)
  })
  it('counts faces and height of a box', () => {
    const mesh = new Mesh(new BoxGeometry(1, 2, 1), new MeshBasicMaterial())
    expect(statsOf(mesh)).toEqual({ faces: 12, height: 2 })
    expect(statsOf(mesh, 0.5).height).toBe(1)
  })
  it('counts non-indexed geometry', () => {
    const mesh = new Mesh(new BoxGeometry(1, 1, 1).toNonIndexed(), new MeshBasicMaterial())
    expect(statsOf(mesh).faces).toBe(12)
  })
  it('scales fbx by unit factor', () => {
    const root = new Object3D()
    root.userData.unitScaleFactor = 1
    expect(metersPerUnit('fbx', root)).toBe(0.01)
    expect(metersPerUnit('glb', root)).toBe(1)
  })
  it('reads extensions', () => {
    expect(extOf('a/b/Pet.GLB')).toBe('glb')
    expect(extOf('noext')).toBe('')
  })
})
