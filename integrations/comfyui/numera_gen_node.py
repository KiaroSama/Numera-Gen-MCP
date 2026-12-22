"""Optional ComfyUI node that invokes the local Numera-Gen binary safely.

This adapter translates ComfyUI IMAGE [B,H,W,C] and MASK [B,H,W] tensors to
and from owned local PNG files and calls ``Numera-Gen call TOOL`` over stdin
without a shell, implicit billing, remote downloads, or recursive ComfyUI
routing.
"""

from __future__ import annotations

import json
import shutil
import struct
import subprocess
import tempfile
import uuid
import zlib
from pathlib import Path
from typing import Any

MAX_TIMEOUT_SECONDS = 300
MIN_TIMEOUT_SECONDS = 1
MAX_STDIO_BYTES = 8 * 1024 * 1024
ALLOWED_TOOLS = frozenset(
    {
        "router_catalog",
        "plan_generation",
        "check_route",
        "generate_image",
        "edit_image",
        "generate_media",
        "get_job",
        "get_output_info",
        "get_media_output_info",
        "list_outputs",
    }
)


def _png_chunk(chunk_type: bytes, data: bytes) -> bytes:
    crc = zlib.crc32(chunk_type + data) & 0xFFFFFFFF
    return struct.pack(">I", len(data)) + chunk_type + data + struct.pack(">I", crc)


def _encode_png_rgba(width: int, height: int, pixels: bytes) -> bytes:
    """Encode 8-bit RGBA or L bytes into a standard PNG without extra dependencies."""
    if width <= 0 or height <= 0:
        raise ValueError("Image dimensions must be positive.")
    expected = width * height * 4
    if len(pixels) != expected:
        raise ValueError(f"Expected {expected} RGBA bytes, received {len(pixels)}.")
    raw = bytearray()
    stride = width * 4
    for y in range(height):
        raw.append(0)  # filter type None
        raw.extend(pixels[y * stride : (y + 1) * stride])
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + _png_chunk(b"IHDR", ihdr)
        + _png_chunk(b"IDAT", zlib.compress(bytes(raw), level=6))
        + _png_chunk(b"IEND", b"")
    )


def _encode_png_gray(width: int, height: int, pixels: bytes) -> bytes:
    """Encode 8-bit single-channel grayscale PNG bytes."""
    if width <= 0 or height <= 0:
        raise ValueError("Mask dimensions must be positive.")
    expected = width * height
    if len(pixels) != expected:
        raise ValueError(f"Expected {expected} mask bytes, received {len(pixels)}.")
    raw = bytearray()
    for y in range(height):
        raw.append(0)
        raw.extend(pixels[y * width : (y + 1) * width])
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 0, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + _png_chunk(b"IHDR", ihdr)
        + _png_chunk(b"IDAT", zlib.compress(bytes(raw), level=6))
        + _png_chunk(b"IEND", b"")
    )


def _unit_to_u8(value: float) -> int:
    if value <= 0.0:
        return 0
    if value >= 1.0:
        return 255
    return int(round(value * 255.0))


def _image_batch_to_png_files(image_batch: Any, target_dir: Path) -> list[str]:
    """Write each [H,W,C] item in a [B,H,W,C] tensor/nested list as its own PNG."""
    items = (
        image_batch.tolist() if hasattr(image_batch, "tolist") else list(image_batch)
    )
    if not items:
        raise ValueError("Image batch must not be empty.")
    paths: list[str] = []
    for index, frame in enumerate(items):
        height = len(frame)
        width = len(frame[0]) if height else 0
        if width <= 0 or height <= 0:
            raise ValueError(f"Image frame {index} has invalid dimensions.")
        buf = bytearray(width * height * 4)
        pos = 0
        for row in frame:
            for px in row:
                channels = list(px)
                r = _unit_to_u8(float(channels[0]))
                g = _unit_to_u8(float(channels[1])) if len(channels) > 1 else r
                b = _unit_to_u8(float(channels[2])) if len(channels) > 2 else r
                a = _unit_to_u8(float(channels[3])) if len(channels) > 3 else 255
                buf[pos : pos + 4] = bytes((r, g, b, a))
                pos += 4
        out_path = target_dir / f"ref_{index:03d}.png"
        out_path.write_bytes(_encode_png_rgba(width, height, bytes(buf)))
        paths.append(str(out_path))
    return paths


def _mask_batch_to_png_files(mask_batch: Any, target_dir: Path) -> list[str]:
    """Write each [H,W] item in a [B,H,W] mask tensor/list as its own grayscale PNG."""
    items = mask_batch.tolist() if hasattr(mask_batch, "tolist") else list(mask_batch)
    if not items:
        raise ValueError("Mask batch must not be empty.")
    paths: list[str] = []
    for index, plane in enumerate(items):
        height = len(plane)
        width = len(plane[0]) if height else 0
        if width <= 0 or height <= 0:
            raise ValueError(f"Mask frame {index} has invalid dimensions.")
        buf = bytearray(width * height)
        pos = 0
        for row in plane:
            for val in row:
                buf[pos] = _unit_to_u8(float(val))
                pos += 1
        out_path = target_dir / f"mask_{index:03d}.png"
        out_path.write_bytes(_encode_png_gray(width, height, bytes(buf)))
        paths.append(str(out_path))
    return paths


def validate_executable(executable_path: str) -> Path:
    """Resolve and validate the local Numera-Gen executable path."""
    raw = executable_path.strip()
    if not raw or "\x00" in raw:
        raise ValueError("Specify a valid path to the installed Numera-Gen executable.")
    candidate = Path(raw)
    if not candidate.is_absolute():
        raise ValueError("Numera-Gen executable path must be absolute.")
    resolved = candidate.resolve(strict=True)
    if not resolved.is_file():
        raise ValueError("Numera-Gen executable path does not point to a file.")
    expected_stem = "numera-gen"
    if resolved.stem.lower() != expected_stem:
        raise ValueError("Executable must be the installed Numera-Gen binary.")
    return resolved


def validate_no_recursive_comfy(
    connection: str,
    model: str,
    comfy_origin: str | None = None,
) -> None:
    """Reject requests that loop back into the same local ComfyUI queue."""
    conn_lower = connection.strip().lower()
    model_lower = model.strip().lower()
    if (
        conn_lower == "comfyui"
        or conn_lower.startswith("comfyui-")
        or model_lower == "workflow"
    ):
        if comfy_origin and (
            "127.0.0.1" in comfy_origin or "localhost" in comfy_origin
        ):
            raise ValueError(
                "Recursive routing from ComfyUI back into the local ComfyUI queue is blocked."
            )
        raise ValueError(
            "Do not route a Numera Gen ComfyUI node back into a ComfyUI connection."
        )


def invoke_numera(
    executable: Path,
    tool: str,
    payload: dict[str, Any],
    timeout_seconds: int = 120,
    config_path: str = "",
) -> dict[str, Any]:
    """Run ``Numera-Gen call TOOL`` without shell interpolation."""
    if tool not in ALLOWED_TOOLS:
        raise ValueError(f"Unsupported Numera-Gen tool: {tool}")
    if not (MIN_TIMEOUT_SECONDS <= timeout_seconds <= MAX_TIMEOUT_SECONDS):
        raise ValueError(
            f"Timeout must be between {MIN_TIMEOUT_SECONDS} and {MAX_TIMEOUT_SECONDS} seconds."
        )
    body = json.dumps(payload, ensure_ascii=False).encode("utf-8")
    if len(body) > MAX_STDIO_BYTES:
        raise ValueError("Request JSON exceeds the 8 MiB stdio bound.")

    cmd = [str(executable), "call", tool]
    cfg = config_path.strip()
    if cfg:
        cfg_path = Path(cfg)
        if not cfg_path.is_absolute():
            raise ValueError("Config path must be absolute.")
        cmd.extend(["--config", str(cfg_path.resolve(strict=True))])

    completed = subprocess.run(  # noqa: S603 - explicit array args, shell=False
        cmd,
        input=body,
        capture_output=True,
        shell=False,
        timeout=timeout_seconds,
        check=False,
    )
    if completed.returncode != 0:
        stderr_preview = completed.stderr.decode("utf-8", errors="replace").strip()
        raise RuntimeError(
            f"Numera-Gen exited with status {completed.returncode}: {stderr_preview[:512]}"
        )
    stdout_bytes = completed.stdout
    if len(stdout_bytes) > MAX_STDIO_BYTES:
        raise RuntimeError("Numera-Gen response exceeded the 8 MiB stdio bound.")
    parsed = json.loads(stdout_bytes.decode("utf-8"))
    if not isinstance(parsed, dict):
        raise RuntimeError("Numera-Gen returned a non-object JSON payload.")
    return parsed


def verify_owned_output(path_str: str, allowed_root: Path) -> Path:
    """Ensure an output artifact path stays within the expected root directory."""
    candidate = Path(path_str).resolve(strict=True)
    root = allowed_root.resolve(strict=True)
    if not candidate.is_file():
        raise ValueError("Output artifact path is not a regular file.")
    try:
        candidate.relative_to(root)
    except ValueError as exc:
        raise ValueError("Output artifact path escapes the allowed root.") from exc
    return candidate


def _load_image_output(path: Path) -> tuple[Any, Any]:
    """Load a verified image into ComfyUI [1,H,W,3] IMAGE and [1,H,W] MASK tensors."""
    import numpy as np  # type: ignore[import-not-found]
    import torch  # type: ignore[import-not-found]
    from PIL import Image  # type: ignore[import-not-found]

    with Image.open(path) as img:
        rgba = img.convert("RGBA")
        arr = np.asarray(rgba, dtype=np.float32) / 255.0
    rgb = arr[:, :, :3]
    # ComfyUI's LoadImage derives masks from inverted alpha.
    mask = 1.0 - arr[:, :, 3]
    return torch.from_numpy(rgb).unsqueeze(0), torch.from_numpy(mask).unsqueeze(0)


class NumeraGenNode:
    """ComfyUI node wrapping the Numera-Gen 2.0 router CLI."""

    @classmethod
    def INPUT_TYPES(cls) -> dict[str, Any]:
        return {
            "required": {
                "executable_path": ("STRING", {"default": ""}),
                "tool": (
                    ["plan_generation", "generate_image", "edit_image", "check_route"],
                    {"default": "plan_generation"},
                ),
                "connection": ("STRING", {"default": ""}),
                "model": ("STRING", {"default": ""}),
                "prompt": ("STRING", {"default": "", "multiline": True}),
                "request_id": ("STRING", {"default": ""}),
                "timeout_seconds": (
                    "INT",
                    {
                        "default": 120,
                        "min": MIN_TIMEOUT_SECONDS,
                        "max": MAX_TIMEOUT_SECONDS,
                    },
                ),
            },
            "optional": {
                "config_path": ("STRING", {"default": ""}),
                "image": ("IMAGE",),
                "mask": ("MASK",),
                "parameters_json": ("STRING", {"default": "{}", "multiline": True}),
            },
        }

    RETURN_TYPES = ("IMAGE", "MASK", "STRING")
    RETURN_NAMES = ("image", "mask", "metadata_json")
    FUNCTION = "generate"
    CATEGORY = "Numera Gen"

    def generate(
        self,
        executable_path: str,
        tool: str,
        connection: str,
        model: str,
        prompt: str,
        request_id: str,
        timeout_seconds: int = 120,
        config_path: str = "",
        image: Any = None,
        mask: Any = None,
        parameters_json: str = "{}",
    ) -> tuple[Any, Any, str]:
        exe = validate_executable(executable_path)
        validate_no_recursive_comfy(connection, model)
        extra = json.loads(parameters_json) if parameters_json.strip() else {}
        if not isinstance(extra, dict):
            raise ValueError("parameters_json must be a JSON object.")

        stable_id = request_id.strip() or str(uuid.uuid4())
        payload: dict[str, Any] = {
            **extra,
            "request_id": stable_id,
            "prompt": prompt,
        }
        if connection.strip():
            payload["connection"] = connection.strip()
        if model.strip():
            payload["model"] = model.strip()

        install_root = (
            exe.parent.parent if exe.parent.name.lower() == "bin" else exe.parent
        )
        temp_dir = Path(tempfile.mkdtemp(prefix="numera_comfy_"))
        try:
            if image is not None:
                ref_paths = _image_batch_to_png_files(image, temp_dir)
                payload["reference_images"] = [{"path": p} for p in ref_paths]
            if mask is not None:
                mask_paths = _mask_batch_to_png_files(mask, temp_dir)
                payload["mask_paths"] = mask_paths
            response = invoke_numera(
                executable=exe,
                tool=tool,
                payload=payload,
                timeout_seconds=timeout_seconds,
                config_path=config_path,
            )
        finally:
            shutil.rmtree(temp_dir, ignore_errors=True)

        outputs = response.get("outputs")
        if isinstance(outputs, list) and outputs:
            first = outputs[0]
            if isinstance(first, dict) and isinstance(first.get("path"), str):
                verified = verify_owned_output(first["path"], install_root / "outputs")
                img_tensor, mask_tensor = _load_image_output(verified)
                return (
                    img_tensor,
                    mask_tensor,
                    json.dumps(response, ensure_ascii=False),
                )

        empty_img = image if image is not None else None
        empty_mask = mask if mask is not None else None
        return (empty_img, empty_mask, json.dumps(response, ensure_ascii=False))


NODE_CLASS_MAPPINGS = {
    "NumeraGenNode": NumeraGenNode,
}

NODE_DISPLAY_NAME_MAPPINGS = {
    "NumeraGenNode": "Numera Gen 2.0",
}
