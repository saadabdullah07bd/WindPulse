import { useEffect, useRef, useState } from "react";
import { Video } from "lucide-react";

export interface ParsedNv12Frame {
  width: number;
  height: number;
  seq: string;
  yPlane: Uint8Array;
  uvPlane: Uint8Array;
}

const WPNV_HEADER_BYTES = 20;

export function parseNv12BinaryFrame(buffer: ArrayBuffer): ParsedNv12Frame | null {
  if (buffer.byteLength < WPNV_HEADER_BYTES) return null;
  const bytes = new Uint8Array(buffer);
  // Magic: "WPNV"
  if (bytes[0] !== 0x57 || bytes[1] !== 0x50 || bytes[2] !== 0x4e || bytes[3] !== 0x56) {
    return null;
  }

  const dv = new DataView(buffer);
  const width = dv.getUint32(4, true);
  const height = dv.getUint32(8, true);
  if (width < 2 || height < 2 || (width & 1) !== 0 || (height & 1) !== 0) {
    return null;
  }

  const yLen = width * height;
  const uvLen = yLen / 2;
  if (buffer.byteLength < WPNV_HEADER_BYTES + yLen + uvLen) {
    return null;
  }

  let seq = "0";
  if (typeof dv.getBigUint64 === "function") {
    seq = dv.getBigUint64(12, true).toString();
  } else {
    const lo = dv.getUint32(12, true);
    const hi = dv.getUint32(16, true);
    seq = String(hi * 4294967296 + lo);
  }

  return {
    width,
    height,
    seq,
    yPlane: bytes.subarray(WPNV_HEADER_BYTES, WPNV_HEADER_BYTES + yLen),
    uvPlane: bytes.subarray(WPNV_HEADER_BYTES + yLen, WPNV_HEADER_BYTES + yLen + uvLen),
  };
}

interface Nv12PreviewCanvasProps {
  binaryUrl: string;
  active: boolean;
  onFallback?: () => void;
  className?: string;
}

interface GlRenderer {
  draw: (frame: ParsedNv12Frame) => void;
  dispose: () => void;
}

function createGlRenderer(canvas: HTMLCanvasElement): GlRenderer | null {
  const gl2 = canvas.getContext("webgl2", {
    alpha: false,
    antialias: false,
    depth: false,
    stencil: false,
    preserveDrawingBuffer: false,
  });
  const isWebGl2 = !!gl2;
  const gl = gl2 ?? canvas.getContext("webgl", { alpha: false, antialias: false });
  if (!gl) return null;

  const vsSource = isWebGl2
    ? `#version 300 es
      in vec2 a_pos;
      out vec2 v_uv;
      void main() {
        v_uv = vec2((a_pos.x + 1.0) * 0.5, (1.0 - a_pos.y) * 0.5);
        gl_Position = vec4(a_pos, 0.0, 1.0);
      }`
    : `
      attribute vec2 a_pos;
      varying vec2 v_uv;
      void main() {
        v_uv = vec2((a_pos.x + 1.0) * 0.5, (1.0 - a_pos.y) * 0.5);
        gl_Position = vec4(a_pos, 0.0, 1.0);
      }`;

  const fsSource = isWebGl2
    ? `#version 300 es
      precision mediump float;
      in vec2 v_uv;
      uniform sampler2D u_tex_y;
      uniform sampler2D u_tex_uv;
      out vec4 outColor;
      void main() {
        float y = (texture(u_tex_y, v_uv).r - 0.0627451) * 1.16438356;
        vec2 uv = texture(u_tex_uv, v_uv).rg - vec2(0.5, 0.5);
        float r = clamp(y + 1.59602678 * uv.y, 0.0, 1.0);
        float g = clamp(y - 0.39176229 * uv.x - 0.81296765 * uv.y, 0.0, 1.0);
        float b = clamp(y + 2.01723214 * uv.x, 0.0, 1.0);
        outColor = vec4(r, g, b, 1.0);
      }`
    : `
      precision mediump float;
      varying vec2 v_uv;
      uniform sampler2D u_tex_y;
      uniform sampler2D u_tex_uv;
      void main() {
        float y = (texture2D(u_tex_y, v_uv).r - 0.0627451) * 1.16438356;
        vec4 uvSample = texture2D(u_tex_uv, v_uv);
        float u = uvSample.r - 0.5;
        float v = uvSample.a - 0.5;
        float r = clamp(y + 1.59602678 * v, 0.0, 1.0);
        float g = clamp(y - 0.39176229 * u - 0.81296765 * v, 0.0, 1.0);
        float b = clamp(y + 2.01723214 * u, 0.0, 1.0);
        gl_FragColor = vec4(r, g, b, 1.0);
      }`;

  const compile = (type: number, src: string): WebGLShader | null => {
    const shader = gl.createShader(type);
    if (!shader) return null;
    gl.shaderSource(shader, src);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
      gl.deleteShader(shader);
      return null;
    }
    return shader;
  };

  const vs = compile(gl.VERTEX_SHADER, vsSource);
  const fs = compile(gl.FRAGMENT_SHADER, fsSource);
  if (!vs || !fs) {
    if (vs) gl.deleteShader(vs);
    if (fs) gl.deleteShader(fs);
    return null;
  }

  const program = gl.createProgram();
  if (!program) {
    gl.deleteShader(vs);
    gl.deleteShader(fs);
    return null;
  }
  gl.attachShader(program, vs);
  gl.attachShader(program, fs);
  gl.linkProgram(program);
  gl.deleteShader(vs);
  gl.deleteShader(fs);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    gl.deleteProgram(program);
    return null;
  }

  const vbo = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]), gl.STATIC_DRAW);

  const posLoc = gl.getAttribLocation(program, "a_pos");
  gl.enableVertexAttribArray(posLoc);
  gl.vertexAttribPointer(posLoc, 2, gl.FLOAT, false, 0, 0);

  const setupTex = (unit: number, uniformName: string) => {
    const tex = gl.createTexture();
    gl.activeTexture(unit);
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.useProgram(program);
    gl.uniform1i(gl.getUniformLocation(program, uniformName), unit - gl.TEXTURE0);
    return tex;
  };

  const texY = setupTex(gl.TEXTURE0, "u_tex_y");
  const texUV = setupTex(gl.TEXTURE1, "u_tex_uv");
  gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);

  let allocatedW = 0;
  let allocatedH = 0;

  return {
    draw(frame: ParsedNv12Frame) {
      const { width, height, yPlane, uvPlane } = frame;
      if (canvas.width !== width || canvas.height !== height) {
        canvas.width = width;
        canvas.height = height;
      }

      gl.viewport(0, 0, width, height);
      gl.useProgram(program);

      const yInternal = gl2 ? gl2.R8 : gl.LUMINANCE;
      const yFormat = gl2 ? gl2.RED : gl.LUMINANCE;
      const uvInternal = gl2 ? gl2.RG8 : gl.LUMINANCE_ALPHA;
      const uvFormat = gl2 ? gl2.RG : gl.LUMINANCE_ALPHA;

      const sizeChanged = width !== allocatedW || height !== allocatedH;

      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, texY);
      if (sizeChanged) {
        gl.texImage2D(gl.TEXTURE_2D, 0, yInternal, width, height, 0, yFormat, gl.UNSIGNED_BYTE, yPlane);
      } else {
        gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, width, height, yFormat, gl.UNSIGNED_BYTE, yPlane);
      }

      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, texUV);
      if (sizeChanged) {
        gl.texImage2D(gl.TEXTURE_2D, 0, uvInternal, width / 2, height / 2, 0, uvFormat, gl.UNSIGNED_BYTE, uvPlane);
        allocatedW = width;
        allocatedH = height;
      } else {
        gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, width / 2, height / 2, uvFormat, gl.UNSIGNED_BYTE, uvPlane);
      }

      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    },
    dispose() {
      gl.deleteTexture(texY);
      gl.deleteTexture(texUV);
      gl.deleteBuffer(vbo);
      gl.deleteProgram(program);
    },
  };
}

export default function Nv12PreviewCanvas({
  binaryUrl,
  active,
  onFallback,
  className = "w-full h-full object-contain bg-black",
}: Nv12PreviewCanvasProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [hasFrame, setHasFrame] = useState(false);

  useEffect(() => {
    if (!active) {
      setHasFrame(false);
      return;
    }
    const canvas = canvasRef.current;
    if (!canvas) return;

    const renderer = createGlRenderer(canvas);
    if (!renderer) {
      onFallback?.();
      return;
    }

    let cancelled = false;
    let lastSeq = "0";
    let errorStreak = 0;
    let hiddenTimer: ReturnType<typeof setTimeout> | undefined;
    let rafId: number | undefined;
    let inFlight = false;

    const scheduleNext = (delayIfHidden = false) => {
      if (cancelled) return;
      if (delayIfHidden) {
        hiddenTimer = setTimeout(() => {
          rafId = requestAnimationFrame(tick);
        }, 140);
      } else {
        rafId = requestAnimationFrame(tick);
      }
    };

    const tick = async () => {
      if (cancelled || inFlight) return;
      if (typeof document !== "undefined" && document.hidden) {
        scheduleNext(true);
        return;
      }

      inFlight = true;
      try {
        const sep = binaryUrl.includes("?") ? "&" : "?";
        const res = await fetch(`${binaryUrl}${sep}last_seq=${lastSeq}&_=${Date.now()}`, {
          cache: "no-store",
        });
        if (cancelled) return;

        if (res.status === 204) {
          errorStreak = 0;
        } else if (res.ok) {
          const buf = await res.arrayBuffer();
          if (cancelled) return;
          const frame = parseNv12BinaryFrame(buf);
          if (frame) {
            lastSeq = frame.seq;
            renderer.draw(frame);
            setHasFrame(true);
            errorStreak = 0;
          }
        } else {
          errorStreak += 1;
        }
      } catch {
        errorStreak += 1;
      } finally {
        inFlight = false;
      }

      if (!cancelled && errorStreak >= 12) {
        onFallback?.();
        return;
      }
      scheduleNext(false);
    };

    rafId = requestAnimationFrame(tick);

    return () => {
      cancelled = true;
      if (hiddenTimer) clearTimeout(hiddenTimer);
      if (rafId !== undefined) cancelAnimationFrame(rafId);
      renderer.dispose();
    };
  }, [active, binaryUrl, onFallback]);

  return (
    <div className="relative w-full h-full flex items-center justify-center bg-black">
      <canvas ref={canvasRef} className={className} aria-label="Virtual Webcam Live Preview" />
      {!hasFrame && (
        <div className="absolute inset-0 flex flex-col items-center justify-center gap-1.5 text-muted-foreground bg-secondary/40">
          <Video size={18} className="text-primary/80 animate-pulse" />
          <span className="text-[11px]">Starting camera preview...</span>
        </div>
      )}
    </div>
  );
}
