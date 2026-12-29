"use client";

import { useEffect, useRef, useState } from "react";
import { Box, Grid } from "lucide-react";

interface GlbViewerProps {
  src: string;
  height?: number;
}

interface Disposable {
  dispose: () => void;
}

interface WireframeMaterial {
  wireframe: boolean;
}

interface MeshLike {
  isMesh: true;
  geometry: Disposable;
  material: unknown;
}

function isDisposable(v: unknown): v is Disposable {
  return typeof v === "object" && v !== null && "dispose" in v && typeof v.dispose === "function";
}

function isWireframeMaterial(v: unknown): v is WireframeMaterial {
  return (
    typeof v === "object" && v !== null && "wireframe" in v && typeof v.wireframe === "boolean"
  );
}

function isMeshLike(v: unknown): v is MeshLike {
  return (
    typeof v === "object" &&
    v !== null &&
    "isMesh" in v &&
    v.isMesh === true &&
    "geometry" in v &&
    isDisposable(v.geometry) &&
    "material" in v
  );
}

function collectWireframeMaterials(mat: unknown, out: Array<WireframeMaterial>): void {
  if (Array.isArray(mat)) {
    for (const item of mat) {
      if (isWireframeMaterial(item)) {
        out.push(item);
      }
    }
  } else if (isWireframeMaterial(mat)) {
    out.push(mat);
  }
}

function disposeMaterial(mat: unknown): void {
  if (Array.isArray(mat)) {
    for (const item of mat) {
      if (isDisposable(item)) {
        item.dispose();
      }
    }
  } else if (isDisposable(mat)) {
    mat.dispose();
  }
}

export function GlbViewer({ src, height = 340 }: GlbViewerProps) {
  const hostRef = useRef<HTMLDivElement>(null);
  const [wireframe, setWireframe] = useState(false);
  const [fallbackMsg, setFallbackMsg] = useState<string | null>(null);
  const meshMatsRef = useRef<Array<WireframeMaterial>>([]);

  useEffect(() => {
    for (const mat of meshMatsRef.current) {
      mat.wireframe = wireframe;
    }
  }, [wireframe]);

  useEffect(() => {
    const container = hostRef.current;
    if (!container) {
      return;
    }
    let disposed = false;
    let rafId = 0;
    let cleanup = () => {};

    const boot = async () => {
      try {
        const THREE = await import("three");
        const { OrbitControls } = await import("three/examples/jsm/controls/OrbitControls.js");
        const { GLTFLoader } = await import("three/examples/jsm/loaders/GLTFLoader.js");
        if (disposed || !container) {
          return;
        }

        const width = container.clientWidth || 480;
        const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
        renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
        renderer.setSize(width, height);
        container.innerHTML = "";
        container.append(renderer.domElement);

        const scene = new THREE.Scene();
        const camera = new THREE.PerspectiveCamera(45, width / height, 0.05, 200);
        camera.position.set(2.4, 1.8, 3.2);

        scene.add(new THREE.HemisphereLight(0xff_ff_ff, 0x33_41_55, 1.15));
        const dir = new THREE.DirectionalLight(0xff_ff_ff, 1.4);
        dir.position.set(4, 6, 4);
        scene.add(dir);

        const controls = new OrbitControls(camera, renderer.domElement);
        controls.enableDamping = true;

        const loader = new GLTFLoader();
        loader.setResourcePath("");
        loader.load(
          src,
          (gltf) => {
            if (disposed) {
              return;
            }
            const root = gltf.scene;
            const box = new THREE.Box3().setFromObject(root);
            const size = box.getSize(new THREE.Vector3());
            const center = box.getCenter(new THREE.Vector3());
            const maxDim = Math.max(size.x, size.y, size.z, 0.001);
            root.position.sub(center);
            root.scale.setScalar(2 / maxDim);
            const mats: Array<WireframeMaterial> = [];
            root.traverse((obj: unknown) => {
              if (isMeshLike(obj)) {
                collectWireframeMaterials(obj.material, mats);
              }
            });
            meshMatsRef.current = mats;
            scene.add(root);
          },
          undefined,
          () => {
            if (!disposed) {
              setFallbackMsg(
                "Could not preview this GLB in WebGL. Use Download to inspect it locally.",
              );
            }
          },
        );

        const onResize = () => {
          const w = container.clientWidth || 480;
          camera.aspect = w / height;
          camera.updateProjectionMatrix();
          renderer.setSize(w, height);
        };
        window.addEventListener("resize", onResize);

        const animate = () => {
          if (disposed) {
            return;
          }
          if (!document.hidden) {
            controls.update();
            renderer.render(scene, camera);
          }
          rafId = window.requestAnimationFrame(animate);
        };
        rafId = window.requestAnimationFrame(animate);

        cleanup = () => {
          window.removeEventListener("resize", onResize);
          controls.dispose();
          scene.traverse((obj: unknown) => {
            if (isMeshLike(obj)) {
              obj.geometry.dispose();
              disposeMaterial(obj.material);
            }
          });
          renderer.dispose();
        };
      } catch {
        if (!disposed) {
          setFallbackMsg("WebGL is unavailable in this browser. Download the GLB file to open it.");
        }
      }
    };

    void boot();
    return () => {
      disposed = true;
      window.cancelAnimationFrame(rafId);
      meshMatsRef.current = [];
      cleanup();
    };
  }, [height, src]);

  if (fallbackMsg) {
    return (
      <div className="flex h-56 flex-col items-center justify-center gap-2 rounded-xl border border-[var(--border)] bg-[var(--bg-input)] p-4 text-center text-xs text-[var(--fg-muted)]">
        <Box size={28} className="text-[var(--accent)]" />
        <p>{fallbackMsg}</p>
      </div>
    );
  }

  return (
    <div className="relative overflow-hidden rounded-xl border border-[var(--border)] bg-[#0c1018]">
      <div ref={hostRef} style={{ height }} className="w-full" />
      <div className="absolute right-2.5 top-2.5 flex gap-1.5">
        <button
          type="button"
          onClick={() => setWireframe((w) => !w)}
          className={`btn !px-2.5 !py-1 !text-xs ${wireframe ? "btn-primary" : ""}`}
        >
          <Grid size={12} />
          Wireframe
        </button>
      </div>
      <div className="pointer-events-none absolute bottom-2 left-3 text-[11px] text-white/60">
        Drag to orbit · Scroll to zoom · Local Three.js renderer
      </div>
    </div>
  );
}
