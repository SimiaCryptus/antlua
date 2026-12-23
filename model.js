export default function createModel(THREE) {
  const group = new THREE.Group();

  const baseMat = new THREE.MeshStandardMaterial({
    color: 0x1e293b,
    roughness: 0.45,
    metalness: 0.35,
  });
  const branchMat = new THREE.MeshStandardMaterial({
    color: 0x818cf8,
    roughness: 0.3,
    metalness: 0.4,
  });
  const rootMat = new THREE.MeshStandardMaterial({
    color: 0x38bdf8,
    emissive: 0x0284c7,
    emissiveIntensity: 0.35,
    roughness: 0.2,
    metalness: 0.3,
  });
  const leafMat = new THREE.MeshStandardMaterial({
    color: 0x34d399,
    emissive: 0x059669,
    emissiveIntensity: 0.25,
    roughness: 0.3,
    metalness: 0.2,
  });

  // Pedestal resting cleanly on y = 0
  const base = new THREE.Mesh(new THREE.CylinderGeometry(0.95, 1.05, 0.16, 32), baseMat);
  base.position.y = 0.08;
  group.add(base);

  // Root Lua orb
  const root = new THREE.Mesh(new THREE.SphereGeometry(0.24, 24, 24), rootMat);
  root.position.set(0, 1.45, 0);
  group.add(root);

  // Mid-level CST nodes
  const mids = [
    [-0.48, 0.9, 0.12],
    [0.48, 0.9, -0.12],
  ];
  const leaves = [
    [-0.72, 0.38, 0.25],
    [-0.24, 0.38, 0.05],
    [0.24, 0.38, -0.05],
    [0.72, 0.38, -0.25],
  ];

  const addEdge = (a, b) => {
    const start = new THREE.Vector3(...a);
    const end = new THREE.Vector3(...b);
    const dir = new THREE.Vector3().subVectors(end, start);
    const len = dir.length();
    const cyl = new THREE.Mesh(new THREE.CylinderGeometry(0.035, 0.035, len, 12), branchMat);
    cyl.position.copy(start).addScaledVector(dir, 0.5);
    cyl.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), dir.normalize());
    group.add(cyl);
  };

  for (const m of mids) {
    const mesh = new THREE.Mesh(new THREE.SphereGeometry(0.16, 20, 20), branchMat);
    mesh.position.set(...m);
    group.add(mesh);
    addEdge([0, 1.45, 0], m);
  }

  leaves.forEach((lf, idx) => {
    const mesh = new THREE.Mesh(new THREE.SphereGeometry(0.12, 16, 16), leafMat);
    mesh.position.set(...lf);
    group.add(mesh);
    addEdge(mids[idx < 2 ? 0 : 1], lf);
  });

  return group;
}
