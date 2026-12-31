"use client";

import { useEffect, useRef, useState } from "react";
import { Box, Sparkles } from "lucide-react";

/** Original shaders. These procedural shapes are decorative, never provider output. */
export function GpuPlaceholder({ kind }: { kind: "image" | "3d" }) {
  const host = useRef<HTMLDivElement>(null);
  const [unavailable, setUnavailable] = useState(false);
  useEffect(() => {
    const container = host.current;
    if (!container) {
      return;
    }
    let disposed = false;
    let frame = 0;
    const cleanups: Array<() => void> = [];
    const boot = async () => {
      try {
        const THREE = await import("three");
        if (disposed) {
          return;
        }
        const renderer = new THREE.WebGLRenderer({
          alpha: true,
          antialias: false,
          powerPreference: "high-performance",
        });
        const canvas = renderer.domElement;
        const onContextLost = (ev: Event) => {
          ev.preventDefault();
          cancelAnimationFrame(frame);
          frame = 0;
        };
        const onContextRestored = () => {
          if (!disposed) {
            renderer.render(scene, camera);
          }
        };
        canvas.addEventListener("webglcontextlost", onContextLost);
        canvas.addEventListener("webglcontextrestored", onContextRestored);
        cleanups.push(() => {
          canvas.removeEventListener("webglcontextlost", onContextLost);
          canvas.removeEventListener("webglcontextrestored", onContextRestored);
          renderer.dispose();
          renderer.forceContextLoss();
          canvas.remove();
        });
        renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 1.5));
        container.append(renderer.domElement);
        const scene = new THREE.Scene();
        const camera = new THREE.PerspectiveCamera(45, 1, 0.1, 20);
        camera.position.z = 3.8;
        const time = { value: 0 };
        const geometry = kind === "3d" ? new THREE.BufferGeometry() : new THREE.PlaneGeometry(5, 3);
        cleanups.push(() => geometry.dispose());
        if (kind === "3d") {
          const positions = new Float32Array(720 * 3);
          for (let index = 0; index < 720; index += 1) {
            const y = 1 - (2 * index) / 719;
            const radius = Math.sqrt(1 - y * y);
            const angle = index * 2.399963229728653;
            positions[index * 3] = Math.cos(angle) * radius;
            positions[index * 3 + 1] = y;
            positions[index * 3 + 2] = Math.sin(angle) * radius;
          }
          geometry.setAttribute("position", new THREE.BufferAttribute(positions, 3));
        }
        const material = new THREE.ShaderMaterial({
          transparent: true,
          uniforms: { time },
          vertexShader:
            kind === "3d"
              ? `
            uniform float time;
            varying float depth;
            void main() {
              float a = time * 0.22;
              mat3 rotation = mat3(cos(a),0.,sin(a), 0.,1.,0., -sin(a),0.,cos(a));
              vec3 p = rotation * position;
              p *= 1. + .035 * sin(time + position.y * 6.);
              vec4 mv = modelViewMatrix * vec4(p,1.);
              depth = .4 + .6 * (p.z + 1.) * .5;
              gl_PointSize = 3.2 * (3. / -mv.z);
              gl_Position = projectionMatrix * mv;
            }`
              : `varying vec2 coords; void main(){ coords=uv; gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.); }`,
          fragmentShader:
            kind === "3d"
              ? `
            varying float depth;
            void main(){ float r=length(gl_PointCoord-.5); if(r>.5) discard; gl_FragColor=vec4(.25,.65,1.,depth*(1.-smoothstep(.25,.5,r))); }`
              : `
            uniform float time;
            varying vec2 coords;
            float hash(vec2 p){return fract(sin(dot(p,vec2(127.1,311.7)))*43758.5453);}
            void main(){
              vec2 cell=floor(coords*vec2(24.,16.));
              float grain=hash(cell);
              float wave=.5+.5*sin(time*.7+cell.x*.17+cell.y*.24);
              float edge=step(.07,fract(coords.x*24.))*step(.07,fract(coords.y*16.));
              float glow=exp(-pow(coords.x-.5-.22*sin(time*.25),2.)*12.);
              vec3 color=mix(vec3(.08,.12,.25),vec3(.26,.62,.86),(.12+wave*.32+grain*.15)*glow);
              gl_FragColor=vec4(color,edge*.85);
            }`,
        });
        cleanups.push(() => material.dispose());
        scene.add(
          kind === "3d" ? new THREE.Points(geometry, material) : new THREE.Mesh(geometry, material),
        );
        let visible = true;
        let previous = 0;
        const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
        const paint = (now: number) => {
          frame = 0;
          if (disposed || !visible || document.hidden) {
            return;
          }
          if (now - previous >= 33 || motion.matches) {
            time.value = motion.matches ? 0 : now / 1000;
            renderer.render(scene, camera);
            previous = now;
          }
          if (!motion.matches) {
            frame = requestAnimationFrame(paint);
          }
        };
        const sync = () => {
          cancelAnimationFrame(frame);
          frame = 0;
          if (!disposed && visible && !document.hidden) {
            frame = requestAnimationFrame(paint);
          }
        };
        document.addEventListener("visibilitychange", sync);
        motion.addEventListener("change", sync);
        cleanups.push(() => {
          document.removeEventListener("visibilitychange", sync);
          motion.removeEventListener("change", sync);
        });
        const resize = new ResizeObserver(() => {
          const width = container.clientWidth || 320;
          const height = container.clientHeight || 230;
          renderer.setSize(width, height);
          camera.aspect = width / height;
          camera.updateProjectionMatrix();
          previous = 0;
          sync();
        });
        resize.observe(container);
        cleanups.push(() => resize.disconnect());
        if (typeof IntersectionObserver !== "undefined") {
          const observer = new IntersectionObserver(([entry]) => {
            visible = entry?.isIntersecting ?? true;
            sync();
          });
          observer.observe(container);
          cleanups.push(() => observer.disconnect());
        }
        sync();
      } catch {
        if (!disposed) {
          setUnavailable(true);
        }
        for (const cleanup of cleanups.reverse()) {
          cleanup();
        }
        cleanups.length = 0;
      }
    };
    void boot();
    return () => {
      disposed = true;
      cancelAnimationFrame(frame);
      for (const cleanup of cleanups.reverse()) {
        cleanup();
      }
    };
  }, [kind]);
  return (
    <div className="relative h-[230px] w-full" aria-hidden="true">
      <div ref={host} className="absolute inset-0" />
      {unavailable && (
        <div className="absolute inset-0 flex items-center justify-center text-[var(--accent)]">
          {kind === "3d" ? <Box size={48} /> : <Sparkles size={40} />}
        </div>
      )}
    </div>
  );
}
