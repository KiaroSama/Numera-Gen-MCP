"use client";

import { useEffect, useRef, useState } from "react";
import { Box, Grid } from "lucide-react";
import { MAX_GLB_BYTES, readLocalMedia, validateGlb } from "@/lib/media-bounds";
import type { BufferGeometry, Material, Mesh, Object3D, SkinnedMesh, Texture } from "three";

function preventContextLoss(ev: Event): void {
  ev.preventDefault();
}

function isMesh(object: Object3D): object is Mesh<BufferGeometry, Material | Array<Material>> {
  return "isMesh" in object && object.isMesh === true;
}
function isSkinnedMesh(object: Object3D): object is SkinnedMesh {
  return "isSkinnedMesh" in object && object.isSkinnedMesh === true;
}
function isTexture(value: unknown): value is Texture {
  return (
    typeof value === "object" && value !== null && "isTexture" in value && value.isTexture === true
  );
}
function isClosableImage(value: unknown): value is { close: () => void } {
  return (
    typeof value === "object" &&
    value !== null &&
    "close" in value &&
    typeof value.close === "function"
  );
}

interface GlbViewerProps {
  src: string;
  height?: number;
}

export function GlbViewer({ src, height = 340 }: GlbViewerProps) {
  const hostRef = useRef<HTMLDivElement>(null);
  const wireframeRef = useRef(false);
  const renderRef = useRef<(() => void) | null>(null);
  const updateWireframe = useRef<((next: boolean) => void) | null>(null);
  const [wireframe, setWireframe] = useState(false);
  const [loadedSource, setLoadedSource] = useState<string | null>(null);
  const [failure, setFailure] = useState<{ src: string; message: string } | null>(null);

  useEffect(() => {
    const container = hostRef.current;
    if (!container) {
      return;
    }
    let disposed = false;
    const controller = new AbortController();
    const cleanups: Array<() => void> = [];
    const boot = async () => {
      try {
        const [THREE, { OrbitControls }, { GLTFLoader }, bytes] = await Promise.all([
          import("three"),
          import("three/examples/jsm/controls/OrbitControls.js"),
          import("three/examples/jsm/loaders/GLTFLoader.js"),
          readLocalMedia(src, MAX_GLB_BYTES, controller.signal),
        ]);
        if (disposed) {
          return;
        }
        validateGlb(bytes);
        const renderer = new THREE.WebGLRenderer({
          antialias: true,
          alpha: true,
          powerPreference: "high-performance",
        });
        const canvas = renderer.domElement;
        const onContextRestored = () => {
          renderRef.current?.();
        };
        canvas.addEventListener("webglcontextlost", preventContextLoss);
        canvas.addEventListener("webglcontextrestored", onContextRestored);
        cleanups.push(() => {
          canvas.removeEventListener("webglcontextlost", preventContextLoss);
          canvas.removeEventListener("webglcontextrestored", onContextRestored);
          renderer.dispose();
          renderer.forceContextLoss();
          canvas.remove();
        });
        renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
        renderer.setSize(container.clientWidth || 480, height);
        container.replaceChildren(renderer.domElement);
        const scene = new THREE.Scene();
        const released = new Set<unknown>();
        const release = (root: Object3D) =>
          root.traverse((object) => {
            if (!isMesh(object)) {
              return;
            }
            if (!released.has(object.geometry)) {
              object.geometry.dispose();
              released.add(object.geometry);
            }
            const materials = Array.isArray(object.material) ? object.material : [object.material];
            for (const material of materials) {
              for (const value of Object.values(material)) {
                if (isTexture(value) && !released.has(value)) {
                  const image: unknown = value.source.data;
                  if (isClosableImage(image)) {
                    image.close();
                  }
                  value.dispose();
                  released.add(value);
                }
              }
              if (!released.has(material)) {
                material.dispose();
                released.add(material);
              }
            }
            if (isSkinnedMesh(object)) {
              object.skeleton.dispose();
            }
          });
        cleanups.push(() => release(scene));
        const camera = new THREE.PerspectiveCamera(
          45,
          (container.clientWidth || 480) / height,
          0.05,
          200,
        );
        camera.position.set(2.4, 1.8, 3.2);
        scene.add(new THREE.HemisphereLight(0xff_ff_ff, 0x33_41_55, 1.15));
        const light = new THREE.DirectionalLight(0xff_ff_ff, 1.4);
        light.position.set(4, 6, 4);
        scene.add(light);
        const controls = new OrbitControls(camera, renderer.domElement);
        // Render only on interaction or layout changes; no idle animation loop.
        controls.enableDamping = false;
        cleanups.push(() => controls.dispose());
        let visible = true;
        const render = () => {
          if (!disposed && visible && !document.hidden) {
            renderer.render(scene, camera);
          }
        };
        renderRef.current = render;
        controls.addEventListener("change", render);
        document.addEventListener("visibilitychange", render);
        cleanups.push(() => document.removeEventListener("visibilitychange", render));
        if (typeof IntersectionObserver !== "undefined") {
          const observer = new IntersectionObserver(([entry]) => {
            visible = entry?.isIntersecting ?? true;
            render();
          });
          observer.observe(container);
          cleanups.push(() => observer.disconnect());
        }
        const resize = new ResizeObserver(() => {
          if (disposed) {
            return;
          }
          const width = container.clientWidth || 480;
          camera.aspect = width / height;
          camera.updateProjectionMatrix();
          renderer.setSize(width, height);
          render();
        });
        resize.observe(container);
        cleanups.push(() => resize.disconnect());
        const manager = new THREE.LoadingManager();
        manager.setURLModifier((url) => {
          if (!url.startsWith("blob:")) {
            throw new Error("External model resources are disabled.");
          }
          return url;
        });
        const loader = new GLTFLoader(manager);
        const gltf = await loader.parseAsync(bytes, "");
        if (disposed) {
          release(gltf.scene);
          return;
        }
        const materialsToUpdate: Array<Material & { wireframe?: boolean }> = [];
        updateWireframe.current = (next) => {
          for (const material of materialsToUpdate) {
            if ("wireframe" in material) {
              material.wireframe = next;
            }
          }
          render();
        };
        const model = gltf.scene;
        const box = new THREE.Box3().setFromObject(model);
        const size = box.getSize(new THREE.Vector3());
        const center = box.getCenter(new THREE.Vector3());
        if (![size.x, size.y, size.z, center.x, center.y, center.z].every(Number.isFinite)) {
          release(model);
          throw new Error("Invalid model bounds.");
        }
        const group = new THREE.Group();
        const scale = 2 / Math.max(size.x, size.y, size.z, 0.001);
        group.add(model);
        group.scale.setScalar(scale);
        group.position.copy(center).multiplyScalar(-scale);
        model.traverse((object) => {
          if (!isMesh(object)) {
            return;
          }
          const materials = Array.isArray(object.material) ? object.material : [object.material];
          for (const material of materials) {
            if ("wireframe" in material) {
              material.wireframe = wireframeRef.current;
            }
            materialsToUpdate.push(material);
          }
        });
        scene.add(group);
        setLoadedSource(src);
        render();
      } catch (error) {
        if (!disposed) {
          setFailure({
            src,
            message:
              error instanceof Error
                ? error.message
                : "WebGL preview unavailable. Download this model to inspect it locally.",
          });
          for (const cleanup of cleanups.reverse()) {
            cleanup();
          }
          cleanups.length = 0;
        }
      }
    };
    void boot();
    return () => {
      disposed = true;
      controller.abort();
      renderRef.current = null;
      updateWireframe.current = null;
      for (const cleanup of cleanups.reverse()) {
        cleanup();
      }
    };
  }, [height, src]);

  const failed = failure?.src === src;
  return (
    <div className="relative overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--bg-input)]">
      <div
        ref={hostRef}
        style={{ height }}
        className="w-full"
        aria-label="Interactive 3D model"
        aria-busy={!failed && loadedSource !== src}
      />
      {failed ? (
        <div
          role="status"
          className="absolute inset-0 flex flex-col items-center justify-center gap-2 bg-[var(--bg-input)] p-4 text-center text-xs text-[var(--fg-muted)]"
        >
          <Box size={28} className="text-[var(--accent)]" />
          <p>{failure.message}</p>
        </div>
      ) : (
        <>
          <button
            type="button"
            aria-pressed={wireframe}
            onClick={() => {
              const next = !wireframeRef.current;
              wireframeRef.current = next;
              setWireframe(next);
              updateWireframe.current?.(next);
            }}
            className={`btn absolute right-2.5 top-2.5 !px-2.5 !py-1 !text-xs ${wireframe ? "btn-primary" : ""}`}
          >
            <Grid size={12} /> Wireframe
          </button>
          <div className="pointer-events-none absolute bottom-2 left-3 text-[11px] text-[var(--fg-muted)]">
            Drag to orbit · Scroll to zoom · Local viewer
          </div>
        </>
      )}
    </div>
  );
}
