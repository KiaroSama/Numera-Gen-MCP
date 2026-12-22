"""Deterministic offline unit tests for the optional ComfyUI node adapter."""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

NODE_DIR = Path(__file__).resolve().parent
if str(NODE_DIR) not in sys.path:
    sys.path.insert(0, str(NODE_DIR))

import numera_gen_node as node  # noqa: E402


class ComfyNodeTests(unittest.TestCase):
    def test_validate_executable_rejects_wrong_name_and_relative_path(self) -> None:
        with self.assertRaises(ValueError):
            node.validate_executable("Numera-Gen.exe")
        with tempfile.TemporaryDirectory() as tmp:
            wrong = Path(tmp) / "other.exe"
            wrong.write_bytes(b"")
            with self.assertRaises(ValueError):
                node.validate_executable(str(wrong))
            good = Path(tmp) / "Numera-Gen.exe"
            good.write_bytes(b"")
            self.assertEqual(node.validate_executable(str(good)), good.resolve())

    def test_recursive_comfy_routing_is_blocked(self) -> None:
        with self.assertRaises(ValueError):
            node.validate_no_recursive_comfy("comfyui", "my-model")
        with self.assertRaises(ValueError):
            node.validate_no_recursive_comfy("comfyui-local", "anything")
        with self.assertRaises(ValueError):
            node.validate_no_recursive_comfy("fal", "workflow")
        node.validate_no_recursive_comfy("fal", "fal-ai/flux/dev")

    def test_batch_conversion_preserves_every_frame_separately(self) -> None:
        batch = [
            [[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]],
            [[[0.0, 0.0, 1.0], [1.0, 1.0, 1.0]]],
        ]
        masks = [
            [[0.0, 1.0]],
            [[0.5, 0.25]],
        ]
        with tempfile.TemporaryDirectory() as tmp:
            d = Path(tmp)
            img_paths = node._image_batch_to_png_files(batch, d)
            mask_paths = node._mask_batch_to_png_files(masks, d)
            self.assertEqual(len(img_paths), 2)
            self.assertEqual(len(mask_paths), 2)
            for p in img_paths + mask_paths:
                data = Path(p).read_bytes()
                self.assertTrue(data.startswith(b"\x89PNG\r\n\x1a\n"))

    def test_verify_owned_output_blocks_escape(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "install" / "outputs"
            root.mkdir(parents=True)
            inside = root / "ok.png"
            inside.write_bytes(b"png")
            outside = Path(tmp) / "outside.png"
            outside.write_bytes(b"bad")
            self.assertEqual(
                node.verify_owned_output(str(inside), root), inside.resolve()
            )
            with self.assertRaises(ValueError):
                node.verify_owned_output(str(outside), root)

    def test_invoke_numera_uses_array_args_and_no_shell(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            exe = Path(tmp) / "Numera-Gen.exe"
            exe.write_bytes(b"")
            fake_completed = mock.Mock(
                returncode=0,
                stdout=json.dumps({"ok": True, "mode": "text-to-image"}).encode(
                    "utf-8"
                ),
                stderr=b"",
            )
            with mock.patch(
                "numera_gen_node.subprocess.run", return_value=fake_completed
            ) as run:
                res = node.invoke_numera(
                    executable=exe,
                    tool="plan_generation",
                    payload={"prompt": "test", "request_id": "abc"},
                    timeout_seconds=30,
                )
            self.assertTrue(res["ok"])
            args, kwargs = run.call_args
            self.assertEqual(args[0], [str(exe), "call", "plan_generation"])
            self.assertIs(kwargs["shell"], False)
            self.assertEqual(kwargs["timeout"], 30)

    def test_invoke_numera_rejects_disallowed_tool_and_bad_timeout(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            exe = Path(tmp) / "Numera-Gen.exe"
            exe.write_bytes(b"")
            with self.assertRaises(ValueError):
                node.invoke_numera(exe, "configure_connection", {}, timeout_seconds=10)
            with self.assertRaises(ValueError):
                node.invoke_numera(exe, "plan_generation", {}, timeout_seconds=0)


if __name__ == "__main__":
    unittest.main()
