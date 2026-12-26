/**
 * 3D Workbench Model — AntLua
 * A machined dark-slate & brushed-brass grammar-rewriting pedestal: a glowing
 * 3D ANTLR4 Concrete Syntax Tree rising beneath a Lua lunar-orb root with an
 * orbiting satellite moonlet, a tilting brass grammar-rule gimbal, a highlighted
 * amber rewrite-capture leaf, and a pulsing fuel-meter arc along the base rim.
 */
export default function createModel(THREE, opts = {}) {
  const accent = opts.accent ?? 0x38bdf8;
  const group = new THREE.Group();
  group.name = 'AntLuaModel';

  const slateMat = new THREE.MeshStandardMaterial({
    color: 0x0f172a,
    metalness: 0.62,
    roughness: 0.34,
  });
  const trimMat = new THREE.MeshStandardMaterial({
    color: 0x1e293b,
    metalness: 0.55,
    roughness: 0.38,
  });
  const brassMat = new THREE.MeshStandardMaterial({
    color: 0xdca84e,
    metalness: 0.85,
    roughness: 0.22,
  });
  const branchMat = new THREE.MeshStandardMaterial({
    color: 0x818cf8,
    emissive: 0x4f46e5,
    emissiveIntensity: 0.25,
    metalness: 0.5,
    roughness: 0.28,
  });
  const rootMat = new THREE.MeshStandardMaterial({
    color: accent,
    emissive: accent,
    emissiveIntensity: 0.55,
    metalness: 0.28,
    roughness: 0.18,
  });
  const moonletMat = new THREE.MeshStandardMaterial({
    color: 0xe0f2fe,
    emissive: accent,
    emissiveIntensity: 0.85,
    metalness: 0.2,
    roughness: 0.16,
  });
  const midMat = new THREE.MeshStandardMaterial({
    color: 0x818cf8,
    emissive: 0x6366f1,
    emissiveIntensity: 0.48,
    metalness: 0.35,
    roughness: 0.24,
  });
  const leafMat = new THREE.MeshStandardMaterial({
    color: 0x34d399,
    emissive: 0x10b981,
    emissiveIntensity: 0.5,
    metalness: 0.25,
    roughness: 0.22,
  });
  const rewriteMat = new THREE.MeshStandardMaterial({
    color: 0xfbbf24,
    emissive: 0xf59e0b,
    emissiveIntensity: 0.72,
    metalness: 0.3,
    roughness: 0.2,
  });

  // Two-tier machined octagonal pedestal resting cleanly on y = 0
  const lowerBase = new THREE.Mesh(new THREE.CylinderGeometry(0.56, 0.62, 0.08, 8), slateMat);
  lowerBase.position.y = 0.04;
  group.add(lowerBase);

  const upperBase = new THREE.Mesh(new THREE.CylinderGeometry(0.46, 0.5, 0.055, 8), trimMat);
  upperBase.position.y = 0.105;
  group.add(upperBase);

  // Brass rim ring around pedestal
  const baseRing = new THREE.Mesh(new THREE.TorusGeometry(0.51, 0.018, 10, 36), brassMat);
  baseRing.rotation.x = Math.PI / 2;
  baseRing.position.y = 0.086;
  group.add(baseRing);

  // Fuel-metered Lua VM pips arrayed along the front rim
  const fuelPips = [];
  const pipCount = 7;
  for (let i = 0; i < pipCount; i++) {
    const frac = i / (pipCount - 1);
    const angle = (frac - 0.5) * Math.PI * 0.78 + Math.PI / 2;
    const pipMat = new THREE.MeshStandardMaterial({
      color: i < 5 ? 0x34d399 : 0xfbbf24,
      emissive: i < 5 ? 0x10b981 : 0xf59e0b,
      emissiveIntensity: 0.7,
      metalness: 0.25,
      roughness: 0.22,
    });
    const pip = new THREE.Mesh(new THREE.BoxGeometry(0.055, 0.022, 0.028), pipMat);
    pip.position.set(Math.cos(angle) * 0.43, 0.145, Math.sin(angle) * 0.43);
    pip.rotation.y = -angle + Math.PI / 2;
    group.add(pip);
    fuelPips.push({ mesh: pip, mat: pipMat, index: i });
  }

  // Parse tree assembly
  const treeGroup = new THREE.Group();
  group.add(treeGroup);

  const rootPos = new THREE.Vector3(0, 0.9, 0);
  const midPositions = [
    new THREE.Vector3(-0.27, 0.56, 0.07),
    new THREE.Vector3(0.27, 0.56, -0.07),
  ];
  const leafPositions = [
    new THREE.Vector3(-0.42, 0.27, 0.16),
    new THREE.Vector3(-0.14, 0.27, 0.04),
    new THREE.Vector3(0.14, 0.27, -0.04),
    new THREE.Vector3(0.42, 0.27, -0.16),
  ];

  const addBranch = (start, end, radius = 0.017) => {
    const dir = new THREE.Vector3().subVectors(end, start);
    const len = dir.length();
    const cyl = new THREE.Mesh(new THREE.CylinderGeometry(radius, radius, len, 10), branchMat);
    cyl.position.copy(start).addScaledVector(dir, 0.5);
    cyl.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), dir.normalize());
    treeGroup.add(cyl);
  };

  // Root Lua orb + dark crescent inset + orbiting moonlet
  const rootCluster = new THREE.Group();
  rootCluster.position.copy(rootPos);
  treeGroup.add(rootCluster);

  const rootOrb = new THREE.Mesh(new THREE.SphereGeometry(0.145, 24, 24), rootMat);
  rootCluster.add(rootOrb);

  // Iconic Lua crater / crescent inset on the front-upper-right of the orb
  const crater = new THREE.Mesh(new THREE.SphereGeometry(0.048, 16, 16), slateMat);
  crater.position.set(0.068, 0.052, 0.108);
  rootCluster.add(crater);

  // Brass grammar-rule gimbal orbiting the root orb
  const gimbalRing = new THREE.Mesh(new THREE.TorusGeometry(0.23, 0.013, 10, 40), brassMat);
  gimbalRing.rotation.x = Math.PI * 0.38;
  rootCluster.add(gimbalRing);

  const moonlet = new THREE.Mesh(new THREE.SphereGeometry(0.036, 14, 14), moonletMat);
  moonlet.position.set(0.23, 0, 0);
  rootCluster.add(moonlet);

  // Mid-level CST rule nodes (octahedrons)
  const midMeshes = midPositions.map((pos) => {
    const node = new THREE.Mesh(new THREE.OctahedronGeometry(0.095, 0), midMat);
    node.position.copy(pos);
    treeGroup.add(node);
    addBranch(rootPos, pos, 0.018);
    return node;
  });

  // Leaf token nodes (3 emerald + 1 amber rewrite-capture node matching logo.svg)
  const leafMeshes = leafPositions.map((pos, idx) => {
    const isRewrite = idx === 2;
    const geo = isRewrite
      ? new THREE.OctahedronGeometry(0.072, 0)
      : new THREE.SphereGeometry(0.064, 16, 16);
    const node = new THREE.Mesh(geo, isRewrite ? rewriteMat : leafMat);
    node.position.copy(pos);
    treeGroup.add(node);
    addBranch(midPositions[idx < 2 ? 0 : 1], pos, 0.014);

    // Thin vertical anchor pin down to the pedestal
    const pin = new THREE.Mesh(new THREE.CylinderGeometry(0.008, 0.01, 0.14, 8), brassMat);
    pin.position.set(pos.x, 0.19, pos.z);
    treeGroup.add(pin);

    return { mesh: node, baseY: pos.y, isRewrite };
  });

  return {
    group,
    animate(t, _dt, state = {}) {
      const speed = state.hovered || state.selected ? 1.85 : 0.75;

      // Gentle breathing float on the root Lua orb & orbiting satellite
      rootCluster.position.y = rootPos.y + Math.sin(t * 1.9 * speed) * 0.022;
      gimbalRing.rotation.z = t * 0.85 * speed;
      gimbalRing.rotation.x = Math.PI * 0.38 + Math.sin(t * 0.7 * speed) * 0.2;

      const moonAngle = t * 1.55 * speed;
      moonlet.position.set(
        Math.cos(moonAngle) * 0.23,
        Math.sin(moonAngle * 1.3) * 0.08,
        Math.sin(moonAngle) * 0.23
      );

      // Rotate CST non-terminal octahedrons
      for (let i = 0; i < midMeshes.length; i++) {
        midMeshes[i].rotation.y = t * (0.9 + i * 0.25) * speed;
      }

      // Pulse leaf nodes (amber rewrite capture highlights more strongly)
      for (let i = 0; i < leafMeshes.length; i++) {
        const lf = leafMeshes[i];
        lf.mesh.position.y = lf.baseY + Math.sin(t * 2.2 * speed + i * 1.1) * 0.014;
        if (lf.isRewrite) {
          lf.mesh.rotation.y = -t * 1.4 * speed;
          rewriteMat.emissiveIntensity = 0.55 + 0.35 * Math.sin(t * 3.2 * speed);
        }
      }

      // Fuel-meter wave along the pedestal rim
      for (const pip of fuelPips) {
        const wave = 0.45 + 0.45 * Math.sin(t * 2.8 * speed - pip.index * 0.55);
        pip.mat.emissiveIntensity = wave;
      }
    },
  };
}
