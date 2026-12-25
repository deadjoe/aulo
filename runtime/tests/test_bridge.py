"""Protocol and adapter contract tests; no models or GPU required."""
import importlib.util
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import time
import types
import unittest
from unittest.mock import Mock, patch

BRIDGE = Path(__file__).resolve().parents[1] / "bridge.py"
spec = importlib.util.spec_from_file_location("bridge", BRIDGE)
bridge = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bridge)

WORK_ID = "0123456789abcdef0123456789abcdef"


def generate_request(directory, **fields):
    return {"operation": "generate", "workId": WORK_ID,
            "style": "folk", "lyrics": "a line", "modelRoot": str(directory),
            "outputRoot": str(Path(directory) / "works")} | fields


class BridgeTests(unittest.TestCase):
    def test_first_line_is_probe_or_serve(self):
        self.assertEqual(bridge.validate_request({"protocolVersion": 4, "operation": "probe"}),
                         "probe")
        self.assertEqual(bridge.validate_request({"protocolVersion": 4, "operation": "serve"}),
                         "serve")
        for request in [[], {}, {"protocolVersion": 3, "operation": "probe"},
                        {"protocolVersion": 4, "operation": "shell"},
                        {"protocolVersion": 4, "operation": "probe", "command": "anything"}]:
            with self.assertRaises(ValueError):
                bridge.validate_request(request)

    def test_paths_text_and_controls_are_bounded(self):
        request = generate_request(BRIDGE.parent)
        self.assertEqual(bridge.validate_command(request), "generate")
        self.assertEqual(bridge.validate_command({"operation": "cancel", "workId": WORK_ID}),
                         "cancel")
        self.assertEqual(bridge.validate_command({"operation": "shutdown"}), "shutdown")
        for update in [{"style": None}, {"lyrics": "x" * 16001}, {"style": "x" * 1001}, {"lyrics": None}, {"outputRoot": "../escape"},
                       {"style": "", "lyrics": ""}, {"backend": "custom"}, {"abc": "X:1"},
                       {"workId": "../x"}, {"weirdness": 101}, {"styleInfluence": True},
                       {"vocal": "robot"}, {"instrumental": "yes"}, {"lyrics": ""},
                       {"operation": "shell"}, {"seed": -1}, {"seed": 2**31}, {"seed": True},
                       {"seed": 1.5}]:
            with self.assertRaises(ValueError):
                bridge.validate_command(request | update)

    def test_long_style_survives_the_command_reader(self):
        style = "warm piano, " * 80
        request = generate_request(BRIDGE.parent, style=style)
        stream = io.BytesIO((json.dumps(request) + "\n").encode())
        commands = bridge.Commands(stream)
        commands.start().thread.join(2)
        operation, received = commands.queue.get_nowait()
        self.assertEqual(operation, "generate")
        self.assertEqual(received["style"], style)
        self.assertEqual(bridge.song_texts(received)[0], style.strip())

    def test_simple_controls_map_to_groove_defaults_and_recipes(self):
        self.assertIsNone(bridge.cfg_scale(0))
        self.assertEqual(bridge.cfg_scale(50), 2.25)
        self.assertEqual(bridge.cfg_scale(100), 3.0)
        self.assertEqual(bridge.semantic_temperature(50), 1.0)
        self.assertEqual(bridge.semantic_temperature(0), 0.85)
        self.assertEqual(bridge.semantic_temperature(100), 1.25)

    def test_song_texts_add_vocal_hints_and_leave_instrumentals_to_groove(self):
        style, lyrics = bridge.song_texts({"style": "pop", "lyrics": "hello", "vocal": "male"})
        self.assertEqual(style, "pop, male vocal")
        self.assertEqual(lyrics, "[Verse]\nhello")
        style, _ = bridge.song_texts({"style": "Pop, Female Vocal", "lyrics": "x", "vocal": "female"})
        self.assertEqual(style, "Pop, Female Vocal")
        _, lyrics = bridge.song_texts({"style": "pop", "lyrics": "[Chorus]\nhey"})
        self.assertEqual(lyrics, "[Chorus]\nhey")
        with self.assertRaisesRegex(ValueError, "lyrics"):
            bridge.song_texts({"style": "pop", "lyrics": "  "})
        # An instrumental keeps the style as written and sends no words: GROOVE's
        # INSTRUMENTAL rewrites the style and picks the section tags (Engine.generate).
        style, lyrics = bridge.song_texts({"style": " lofi, Female Vocal ", "instrumental": True,
                                           "vocal": "male", "lyrics": "[Verse]\nla la"})
        self.assertEqual((style, lyrics), ("lofi, Female Vocal", ""))
        for request in ({"style": " ", "instrumental": True}, {"style": "", "lyrics": "x"}):
            with self.assertRaisesRegex(ValueError, "Describe the sound"):
                bridge.song_texts(request)

    def test_the_chosen_voice_replaces_the_other_gender_in_the_style(self):
        style, _ = bridge.song_texts(
            {"style": "rock, deep male vocals, man choir, male energy", "lyrics": "x", "vocal": "female"})
        self.assertEqual(style, "rock, male energy, female vocal")
        style, _ = bridge.song_texts(
            {"style": "pop, Female Vocal", "lyrics": "x", "vocal": "male"})
        self.assertEqual(style, "pop, male vocal")
        style, _ = bridge.song_texts({"style": "pop, female vocal", "lyrics": "x", "vocal": "auto"})
        self.assertEqual(style, "pop, female vocal")
        style, _ = bridge.song_texts({"style": "pop\nfemale singer", "lyrics": "x", "vocal": "female"})
        self.assertEqual(style, "pop\nfemale singer, female vocal")

    def test_backend_selection_delegates_to_groove(self):
        adapter, gguf = Mock(), Mock()
        gguf.auto_backend.return_value = ("gguf", "small card")
        self.assertEqual(bridge.select_backend("cuda", adapter, gguf), "gguf")
        gguf.auto_backend.return_value = ("torch", "")
        adapter.cuda_flash_attention_usable.return_value = False
        self.assertEqual(bridge.select_backend("cuda", adapter, gguf), "torch-eager")
        self.assertEqual(bridge.select_backend("mps", adapter, gguf), "torch")
        self.assertIsNone(bridge.select_backend("cpu", adapter, gguf))

    def test_the_planned_engine_is_used_and_never_swapped(self):
        adapter, gguf = Mock(), Mock()
        gguf.auto_backend.return_value = ("torch", "")
        gguf.available.return_value = True
        self.assertEqual(bridge.select_backend("mps", adapter, gguf, "gguf"), "gguf")
        self.assertEqual(bridge.select_backend("cpu", adapter, gguf, "gguf"), "gguf")
        # Missing yue2.cpp binaries are reported, not replaced by another engine.
        gguf.available.return_value = False
        self.assertIsNone(bridge.select_backend("mps", adapter, gguf, "gguf"))
        gguf.auto_backend.return_value = ("gguf", "small card")
        self.assertEqual(bridge.select_backend("mps", adapter, gguf, "torch"), "torch")
        self.assertIsNone(bridge.select_backend("cpu", adapter, gguf, "torch"))
        gguf.auto_backend.assert_not_called()

    def test_error_protocol_is_clean_and_exit_is_nonzero(self):
        result = subprocess.run([sys.executable, "-I", str(BRIDGE)], input=b"{}\n",
                                capture_output=True, timeout=10)
        self.assertEqual(result.returncode, 1)
        event = json.loads(result.stdout)
        self.assertEqual(event["event"], "failed")
        self.assertNotIn("Traceback", result.stdout.decode())

    def test_oversized_request_is_rejected(self):
        result = subprocess.run([sys.executable, "-I", str(BRIDGE)],
                                input=b"x" * (bridge.MAX_REQUEST_BYTES + 1) + b"\n",
                                capture_output=True, timeout=10)
        self.assertEqual(result.returncode, 1)
        self.assertEqual(json.loads(result.stdout)["event"], "failed")

    def test_an_oversized_command_is_one_failure_for_its_song(self):
        huge = generate_request(BRIDGE.parent, lyrics="x" * (bridge.MAX_REQUEST_BYTES + 10))
        # Aulo writes compact JSON with its keys in order, so the work id comes last.
        huge = dict(sorted(huge.items()))
        nameless = "y" * (2 * bridge.MAX_REQUEST_BYTES + 5)
        lines = [json.dumps(huge, separators=(",", ":")), nameless,
                 json.dumps({"operation": "cancel", "workId": WORK_ID})]
        commands = bridge.Commands(io.BytesIO(("\n".join(lines) + "\n").encode()))
        commands.begin(WORK_ID)
        commands.start().thread.join(2)
        self.assertEqual(commands.queue.get_nowait(), ("invalid", WORK_ID))
        self.assertEqual(commands.queue.get_nowait(), ("invalid", None))
        # The rest of each long line is skipped, not read as more commands.
        self.assertTrue(commands.cancel.is_set())
        self.assertEqual(commands.queue.get_nowait(), ("shutdown", None))

    def test_events_are_versioned(self):
        stream = io.StringIO()
        bridge.emit(stream, "progress", stage="preparing")
        self.assertEqual(json.loads(stream.getvalue())["protocolVersion"], 4)

    def test_commands_cancel_only_the_current_song_and_end_with_shutdown(self):
        other = "f" * 32
        lines = [json.dumps({"operation": "cancel", "workId": other}),
                 "not json",
                 json.dumps({"operation": "cancel", "workId": WORK_ID})]
        commands = bridge.Commands(io.BytesIO(("\n".join(lines) + "\n").encode()))
        commands.begin(WORK_ID)
        commands.start().thread.join(2)
        self.assertTrue(commands.cancel.is_set())
        self.assertEqual(commands.queue.get_nowait(), ("invalid", None))
        self.assertEqual(commands.queue.get_nowait(), ("shutdown", None))

    def test_a_cancel_that_overtakes_its_song_still_stops_it(self):
        later = "e" * 32
        lines = [json.dumps(generate_request(BRIDGE.parent)),
                 json.dumps({"operation": "cancel", "workId": WORK_ID})]
        # Aulo keeps its end open: a closed pipe would stop every song (tested below).
        read, write = os.pipe()
        stream = os.fdopen(read, "rb")
        # Cleanups run last-first: closing the writer ends the reader, then the stream.
        self.addCleanup(stream.close)
        self.addCleanup(os.close, write)
        os.write(write, ("\n".join(lines) + "\n").encode())
        commands = bridge.Commands(stream).start()
        self.assertEqual(commands.queue.get(timeout=2)[0], "generate")
        deadline = time.monotonic() + 2
        while not commands.pending_cancels and time.monotonic() < deadline:
            time.sleep(0.01)
        self.assertFalse(commands.cancel.is_set())
        commands.begin(WORK_ID)
        self.assertTrue(commands.cancel.is_set())
        commands.end()
        commands.begin(later)
        self.assertFalse(commands.cancel.is_set())
        self.assertEqual(commands.pending_cancels, set())

    def test_aulo_going_away_stops_the_song_being_made(self):
        # Aulo crashed or was force-quit mid-song: its end of the pipe closes.
        commands = bridge.Commands(io.BytesIO())
        commands.begin(WORK_ID)
        self.assertFalse(commands.cancel.is_set())
        commands.start().thread.join(2)
        self.assertTrue(commands.cancel.is_set())
        self.assertEqual(commands.queue.get_nowait(), ("shutdown", None))

    def test_a_song_that_starts_after_aulo_went_away_stops_at_once(self):
        stream = io.BytesIO((json.dumps(generate_request(BRIDGE.parent)) + "\n").encode())
        commands = bridge.Commands(stream)
        commands.start().thread.join(2)
        self.assertEqual(commands.queue.get_nowait()[0], "generate")
        commands.begin(WORK_ID)
        self.assertTrue(commands.cancel.is_set())

    def fake_engine(self):
        adapter = Mock()
        adapter.load_pipeline.return_value = ("pipeline", "bfloat16")
        adapter.plan.return_value = types.SimpleNamespace(abc="X:1", truncated=False)
        adapter.generate.return_value.save_artifacts.side_effect = (
            lambda target: (target / "audio.flac").write_bytes(b"test fixture")
        )
        gguf = Mock()
        gguf.semantic_budget.return_value = (100, 9000)
        soundfile = Mock()
        soundfile.info.return_value = types.SimpleNamespace(frames=48000, samplerate=48000,
                                                            duration=1.0)
        instrumental = Mock()
        modules = {"yue2_groove": types.SimpleNamespace(adapter=adapter, gguf_engine=gguf,
                                                        instrumental=instrumental),
                   "soundfile": soundfile}
        return adapter, gguf, soundfile, modules

    def test_generation_delegates_and_only_completes_with_audio(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "YuE2-3B").mkdir()
            (root / "YuE2-Vae").mkdir()
            adapter, _, soundfile, modules = self.fake_engine()
            request = generate_request(directory, styleInfluence=50, weirdness=100, seed=1234)
            runtime = {"device": "mps", "backend": "torch"}
            with patch.dict(sys.modules, modules):
                engine = bridge.Engine(runtime)
                record = engine.generate(request, Mock(), lambda: False)
                work = root / "works" / WORK_ID
                self.assertEqual(record["duration"], 1.0)
                self.assertFalse((work / "pending.json").exists())
                load = adapter.load_pipeline.call_args.kwargs
                self.assertTrue(load["local_files_only"])
                self.assertEqual((load["backend"], load["ode_steps"]), ("torch", 32))
                self.assertEqual(adapter.song_request.call_args.kwargs["cfg_scale"], 2.25)
                self.assertEqual(adapter.song_request.call_args.kwargs["seed"], 1234)
                self.assertEqual(adapter.sampling.call_args_list[1].kwargs["temperature"], 1.25)
                self.assertEqual(adapter.song_request.call_args.kwargs["lyrics"], "[Verse]\na line")
                modules["yue2_groove"].instrumental.prepare.assert_not_called()
                self.assertEqual(adapter.song_request.call_args.kwargs["abc"], "X:1")
                # The loaded model is reused for the next song.
                soundfile.info.side_effect = RuntimeError("invalid audio")
                with self.assertRaises(RuntimeError):
                    engine.generate(request, Mock(), lambda: False)
                adapter.load_pipeline.assert_called_once()
                engine.close(adapter)
                adapter.close_pipeline.assert_called_once_with("pipeline")
                pending = json.loads((work / "pending.json").read_text())
                self.assertEqual(pending["state"], "failed")

    def sung_run(self, plans, cancelled=lambda: False, seed=7):
        """Make a sung song whose score attempts are ``plans``; (adapter, gguf, work state)."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "YuE2-3B").mkdir()
            (root / "YuE2-Vae").mkdir()
            adapter, gguf, _, modules = self.fake_engine()
            adapter.load_pipeline.return_value = (types.SimpleNamespace(tokenizer="tokenizer"),
                                                  "bfloat16")
            adapter.song_request.side_effect = lambda **fields: types.SimpleNamespace(**fields)
            adapter.sampling.side_effect = lambda **fields: types.SimpleNamespace(**fields)
            adapter.plan.side_effect = [types.SimpleNamespace(abc=abc, truncated=cut)
                                        for abc, cut in plans]
            with patch.dict(sys.modules, modules):
                bridge.Engine({"device": "mps", "backend": "torch"}).generate(
                    generate_request(directory, seed=seed), Mock(), cancelled)
        return adapter, gguf

    def test_a_finished_score_is_sung_as_written(self):
        adapter, gguf = self.sung_run([("score", False)])
        adapter.plan.assert_called_once()
        self.assertEqual(adapter.plan.call_args.kwargs["abc_sampling"].max_tokens, 5000)
        sung = adapter.generate.call_args.args[1]
        self.assertEqual((sung.abc, sung.seed), ("score", 7))
        # The song's room is counted from the score it really has.
        self.assertIs(gguf.semantic_budget.call_args.args[0], sung)

    def test_an_unfinished_score_is_written_once_more(self):
        for plans, used in (([("cut", True), ("whole", False)], "whole"),
                            ([("", False), ("whole", False)], "whole"),
                            ([("cut", True), ("cut too", True)], "cut"),
                            ([("", True), ("cut too", True)], "cut too"),
                            ([("", True), (None, True)], None)):
            with self.subTest(plans=plans):
                adapter, _ = self.sung_run(plans)
                self.assertEqual([call.args[1].seed for call in adapter.plan.call_args_list],
                                 [7, 8])
                sung = adapter.generate.call_args.args[1]
                self.assertEqual((sung.abc, sung.seed), (used, 7))

    def test_the_rewrite_keeps_the_seed_in_range(self):
        adapter, _ = self.sung_run([("cut", True), ("whole", False)], seed=2**31 - 1)
        self.assertEqual(adapter.plan.call_args.args[1].seed, 0)

    def test_stopping_while_the_score_is_written_does_not_sing(self):
        answers = iter([False, True])
        with self.assertRaises(InterruptedError):
            self.sung_run([("cut", True)], cancelled=lambda: next(answers))

    def instrumental_run(self, directory, prepare=None):
        root = Path(directory)
        (root / "YuE2-3B").mkdir()
        (root / "YuE2-Vae").mkdir()
        adapter, gguf, _, modules = self.fake_engine()
        adapter.load_pipeline.return_value = (types.SimpleNamespace(tokenizer="tokenizer"),
                                              "bfloat16")
        adapter.song_request.return_value = "typed-request"
        adapter.sampling.side_effect = lambda **fields: types.SimpleNamespace(**fields)
        instrumental = modules["yue2_groove"].instrumental
        instrumental.prepare.side_effect = prepare or (
            lambda *args, **kwargs: types.SimpleNamespace(request="score-request"))
        return adapter, gguf, instrumental, modules

    def test_instrumentals_render_the_score_groove_prepares(self):
        events = []

        def prepare(pipe, request, **kwargs):
            kwargs["on_token"]("abc", None, bridge.HEARTBEAT_TOKENS)  # the score is written
            return types.SimpleNamespace(request="score-request")

        with tempfile.TemporaryDirectory() as directory:
            adapter, gguf, instrumental, modules = self.instrumental_run(directory, prepare)
            request = generate_request(directory, style="lofi, female vocal", lyrics="",
                                       instrumental=True, vocal="female", seed=7)
            cancelled = Mock(return_value=False)
            with patch.dict(sys.modules, modules):
                bridge.Engine({"device": "mps", "backend": "torch"}).generate(
                    request, lambda event, **fields: events.append(fields.get("stage")), cancelled)
            typed = adapter.song_request.call_args.kwargs
            self.assertEqual((typed["style"], typed["lyrics"], typed["cot"], typed["seed"]),
                             ("lofi, female vocal", "", "full", 7))
            pipe, plan = instrumental.prepare.call_args.args
            options = instrumental.prepare.call_args.kwargs
            self.assertEqual((pipe.tokenizer, plan), ("tokenizer", "typed-request"))
            self.assertEqual(options["retries"], bridge.INSTRUMENTAL_REPLANS)
            self.assertEqual(options["retries"], 1)
            self.assertIs(options["cancelled"], cancelled)
            self.assertEqual(options["abc_sampling"].max_tokens, bridge.ABC_SAMPLING["max_tokens"])
            prepared, work = instrumental.save.call_args.args
            self.assertEqual(prepared.request, "score-request")
            self.assertEqual(work, Path(directory) / "works" / WORK_ID)
            # The song budget and the render both use the score GROOVE prepared.
            self.assertEqual(gguf.semantic_budget.call_args.args[0], "score-request")
            self.assertEqual(adapter.generate.call_args.args[1], "score-request")
            self.assertIs(adapter.generate.call_args.kwargs["cancelled"], cancelled)
            self.assertEqual(events[:3], ["preparing", "writing", "writing"])
            self.assertFalse((work / "pending.json").exists())

    def test_an_instrumental_stopped_while_its_score_is_written_is_cancelled(self):
        for error, state in ((InterruptedError("Cancelled"), "cancelled"),
                             (ValueError("score"), "failed")):
            with self.subTest(state=state), tempfile.TemporaryDirectory() as directory:
                adapter, _, instrumental, modules = self.instrumental_run(directory)
                instrumental.prepare.side_effect = error
                request = generate_request(directory, lyrics="", instrumental=True)
                with patch.dict(sys.modules, modules), self.assertRaises(type(error)):
                    bridge.Engine({"device": "mps", "backend": "torch"}).generate(
                        request, Mock(), lambda: False)
                adapter.generate.assert_not_called()
                instrumental.save.assert_not_called()
                pending = Path(directory) / "works" / WORK_ID / "pending.json"
                self.assertEqual(json.loads(pending.read_text())["state"], state)

    def test_gguf_engine_is_opened_through_groove(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "YuE2-3B").mkdir()
            (root / "YuE2-Vae").mkdir()
            adapter, gguf, _, modules = self.fake_engine()
            gguf.GgufPipeline.open.return_value = "gguf-pipeline"
            with patch.dict(sys.modules, modules):
                engine = bridge.Engine({"device": "cuda", "backend": "gguf"})
                engine.generate(generate_request(directory), Mock(), lambda: False)
                engine.close(adapter)
            adapter.load_pipeline.assert_not_called()
            self.assertEqual(gguf.GgufPipeline.open.call_args.kwargs["ode_steps"], 32)
            adapter.close_pipeline.assert_called_once_with("gguf-pipeline")

    def test_cancellation_is_recorded(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "YuE2-3B").mkdir()
            (root / "YuE2-Vae").mkdir()
            adapter, _, _, modules = self.fake_engine()
            adapter.generate.side_effect = InterruptedError("Cancelled")
            with patch.dict(sys.modules, modules), self.assertRaises(InterruptedError):
                bridge.Engine({"device": "mps", "backend": "torch"}).generate(
                    generate_request(directory), Mock(), lambda: True)
            pending = json.loads((root / "works" / WORK_ID / "pending.json").read_text())
            self.assertEqual(pending["state"], "cancelled")

    def lyrics_request(self, directory):
        return {"operation": "lyrics", "workId": WORK_ID, "modelRoot": str(directory),
                "outputRoot": str(Path(directory) / "works")}

    def test_lyrics_commands_are_bounded(self):
        request = self.lyrics_request(BRIDGE.parent)
        self.assertEqual(bridge.validate_command(request), "lyrics")
        for update in [{"outputRoot": "../escape"}, {"modelRoot": None}, {"workId": "../x"},
                       {"style": "pop"}, {"lyrics": "extra"}]:
            with self.assertRaises(ValueError):
                bridge.validate_command(request | update)

    def test_lyrics_are_timed_by_groove_with_the_loaded_model(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "YuE2-3B").mkdir()
            (root / "YuE2-Vae").mkdir()
            work = root / "works" / WORK_ID
            work.mkdir(parents=True)
            for name in ("prefix.npy", "semantic.npy"):
                (work / name).write_bytes(b"test fixture")
            adapter, _, _, modules = self.fake_engine()
            timing = Mock(FILE="lyrics-timing.json")
            timing.compute.return_value = [{"text": "a line"}] * 3
            modules["yue2_groove"].lyric_timing = timing
            report = Mock()
            with patch.dict(sys.modules, modules):
                engine = bridge.Engine({"device": "mps", "backend": "torch"})
                result = engine.lyrics(self.lyrics_request(directory), report, lambda: False)
                # The model stays loaded for songs and later lyrics.
                engine.lyrics(self.lyrics_request(directory), report, lambda: False)
            self.assertEqual(result, {"lyrics": "lyrics-timing.json", "lines": 3})
            self.assertEqual(timing.compute.call_args.args, ("pipeline", work))
            adapter.load_pipeline.assert_called_once()
            self.assertIn(("progress",), [c.args for c in report.call_args_list])
            self.assertIn({"stage": "lyrics"}, [c.kwargs for c in report.call_args_list])
            self.assertFalse((work / "pending.json").exists())

    def test_lyrics_are_timed_with_the_gguf_engine_too(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "YuE2-3B").mkdir()
            (root / "YuE2-Vae").mkdir()
            work = root / "works" / WORK_ID
            work.mkdir(parents=True)
            for name in ("prefix.npy", "semantic.npy"):
                (work / name).write_bytes(b"test fixture")
            adapter, gguf, _, modules = self.fake_engine()
            gguf.GgufPipeline.open.return_value = "gguf pipeline"
            timing = Mock(FILE="lyrics-timing.json")
            timing.compute.return_value = [{"text": "a line"}] * 2
            modules["yue2_groove"].lyric_timing = timing
            with patch.dict(sys.modules, modules):
                engine = bridge.Engine({"device": "mps", "backend": "gguf"})
                result = engine.lyrics(self.lyrics_request(directory), Mock(), lambda: False)
            self.assertEqual(result, {"lyrics": "lyrics-timing.json", "lines": 2})
            self.assertEqual(timing.compute.call_args.args, ("gguf pipeline", work))
            adapter.load_pipeline.assert_not_called()

    def test_lyrics_need_a_finished_song_with_either_engine(self):
        with tempfile.TemporaryDirectory() as directory:
            adapter, _, _, modules = self.fake_engine()
            modules["yue2_groove"].lyric_timing = Mock()
            with patch.dict(sys.modules, modules):
                for runtime in ({"device": "mps", "backend": "torch"},
                                {"device": "mps", "backend": "gguf"}):
                    with self.assertRaises(FileNotFoundError):
                        bridge.Engine(runtime).lyrics(
                            self.lyrics_request(directory), Mock(), lambda: False)
            adapter.load_pipeline.assert_not_called()

    def test_cpu_fallback_is_not_silent(self):
        _, _, _, modules = self.fake_engine()
        with patch.dict(sys.modules, modules):
            with self.assertRaisesRegex(RuntimeError, "accelerator"):
                bridge.Engine({"device": "cpu", "backend": None}).generate({}, Mock(), lambda: False)


class ProbeTests(unittest.TestCase):
    def probe(self, torch, smi_gib):
        adapter = Mock()
        gguf = Mock(available=Mock(return_value=True),
                    nvidia_total_vram_gib=Mock(return_value=smi_gib))
        package = types.ModuleType("yue2_groove")
        package.adapter, package.gguf_engine = adapter, gguf
        modules = {"yue2_groove": package, "yue2_groove.adapter": adapter,
                   "yue2_groove.gguf_engine": gguf, "torch": torch}
        versions = {"yue2-groove": bridge.GROOVE_VERSION, "yue2-infer": bridge.YUE_VERSION}
        with patch.dict(sys.modules, modules), \
                patch.dict(os.environ, {"AULO_ENGINE": "gguf"}), \
                patch("importlib.metadata.version", side_effect=versions.__getitem__):
            return bridge.inspect_runtime()

    def test_the_windows_engine_starts_without_pytorch(self):
        # None in sys.modules is what an engine built without PyTorch looks like to import.
        runtime = self.probe(None, 8.0)
        self.assertEqual((runtime["backend"], runtime["device"], runtime["torchVersion"]),
                         ("gguf", "cuda", None))
        self.assertIsNone(runtime["reason"])
        self.assertEqual(self.probe(None, None)["device"], "cpu")

    def test_with_pytorch_the_probe_still_reports_its_version(self):
        torch = types.SimpleNamespace(
            __version__="2.14.1", cuda=Mock(is_available=Mock(return_value=False)),
            backends=types.SimpleNamespace(mps=Mock(is_available=Mock(return_value=True))))
        runtime = self.probe(torch, None)
        self.assertEqual((runtime["device"], runtime["torchVersion"]), ("mps", "2.14.1"))


class ServeTests(unittest.TestCase):
    def test_serve_reports_each_song_and_keeps_going_after_a_failure(self):
        events = []
        engine = Mock()
        engine.generate.side_effect = [RuntimeError("boom"), {"audio": "audio.flac"}]
        commands = bridge.Commands(io.BytesIO())
        for _ in range(2):
            commands.queue.put(("generate", {"workId": WORK_ID}))
        commands.queue.put(("invalid", None))
        commands.queue.put(("shutdown", None))
        with patch.object(bridge, "Engine", return_value=engine):
            bridge.serve({"backend": "torch"}, commands,
                         lambda event, **fields: events.append((event, fields.get("workId"))))
        self.assertEqual([e for e, _ in events], ["ready", "failed", "completed", "failed"])
        self.assertEqual(events[2][1], WORK_ID)
        engine.close.assert_called_once()

    def test_serve_runs_lyrics_commands_on_the_same_engine(self):
        events = []
        engine = Mock()
        engine.lyrics.return_value = {"lyrics": "lyrics-timing.json", "lines": 2}
        commands = bridge.Commands(io.BytesIO())
        commands.queue.put(("lyrics", {"workId": WORK_ID}))
        commands.queue.put(("shutdown", None))
        with patch.object(bridge, "Engine", return_value=engine):
            bridge.serve({"backend": "torch"}, commands,
                         lambda event, **fields: events.append((event, fields)))
        engine.generate.assert_not_called()
        self.assertEqual(events[1], ("completed", {"workId": WORK_ID, "lyrics": {
            "lyrics": "lyrics-timing.json", "lines": 2}}))


class FailureReasonTests(unittest.TestCase):
    def test_failures_are_told_apart_by_what_people_can_do(self):
        reason = bridge.failure_reason
        too_long = RuntimeError("the prompt (9000 tokens) leaves no room for a song in a "
                                "12288-token context: shorten the lyrics")
        self.assertEqual(reason(too_long), "lyrics_too_long")
        self.assertEqual(reason(RuntimeError("CUDA out of memory. Tried to allocate 2 GiB")),
                         "out_of_memory")
        self.assertEqual(reason(RuntimeError(
            "yue-synth failed (exit 1):\nggml_backend_cuda_buffer_type_alloc_buffer: "
            "allocating 3000 MiB on device 0: cudaMalloc failed: out of memory")),
            "out_of_memory")
        self.assertEqual(reason(RuntimeError(
            "yue-lm failed (exit 1): CUDA error: CUDA driver version is insufficient for "
            "CUDA runtime version")), "graphics_driver")
        self.assertEqual(reason(RuntimeError(
            "yue2.cpp cannot open a path with non-ASCII characters on Windows: C:\\Users\\张三")),
            "folder_name")
        self.assertEqual(reason(ValueError("The music model folder is incomplete.")),
                         "models_damaged")
        self.assertEqual(reason(RuntimeError("boom")), "unknown")

    def test_what_yue2_cpp_says_about_damaged_files_and_memory(self):
        # What dda3571-g1 printed for a cut-off, an overwritten, an empty and a missing
        # file; GROOVE passes on the first FATAL line, or else the last lines.
        for said in [
            "'/models/gguf/YuE2-3B-Q8_0.gguf' is truncated or corrupt",
            "gguf_init_from_reader: invalid magic characters: ',?F?', expected 'GGUF'\n"
            "[BPE] Failed to open /models/gguf/YuE2-3B-Q8_0.gguf",
            "gguf_init_from_reader: failed to read magic\n"
            "[BPE] Failed to open /my models/gguf/YuE2-3B-Q8_0.gguf",
            "gguf_init_from_file: failed to open GGUF file '/models/gguf/YuE2-3B-Q8_0.gguf'",
            "cannot load /models/gguf/YuE2-Vae-F32.gguf",
        ]:
            error = RuntimeError(f"yue-synth failed (exit 1): {said}")
            self.assertEqual(bridge.failure_reason(error), "models_damaged", said)
        # Its source's words for a full memory.
        for said in ["failed to allocate KV cache", "graph alloc failed for T_lat=4096",
                     "OOM allocating graph context (1024 bytes) for T=512",
                     "command buffer 0 failed with status 5\nerror: Insufficient Memory "
                     "(00000008:kIOGPUCommandBufferCallbackErrorOutOfMemory)"]:
            error = RuntimeError(f"yue-synth failed (exit 1): {said}")
            self.assertEqual(bridge.failure_reason(error), "out_of_memory", said)

    def test_a_failed_allocation_before_a_model_cannot_load_is_memory(self):
        # GROOVE 1.0.23 names the first FATAL and keeps the run's last lines beside it.
        error = RuntimeError("yue-synth failed (exit 1): cannot load /models/gguf/YuE2-3B-Q8_0.gguf")
        self.assertEqual(bridge.failure_reason(error), "models_damaged")
        error.child_tail = ["ggml_backend_cuda_buffer_type_alloc_buffer: allocating 3000 MiB "
                            "on device 0: cudaMalloc failed: out of memory",
                            "cannot load /models/gguf/YuE2-3B-Q8_0.gguf"]
        self.assertEqual(bridge.failure_reason(error), "out_of_memory")
        try:
            raise RuntimeError("generation failed") from error
        except RuntimeError as outer:
            self.assertEqual(bridge.failure_reason(outer), "out_of_memory")

    def test_a_cause_counts_and_a_missing_model_file_is_damage(self):
        try:
            try:
                raise MemoryError("not enough memory")
            except MemoryError as inner:
                raise RuntimeError("generation failed") from inner
        except RuntimeError as outer:
            self.assertEqual(bridge.failure_reason(outer), "out_of_memory")
        missing = FileNotFoundError(2, "No such file", "/models/YuE2-3B/model.safetensors")
        self.assertEqual(bridge.failure_reason(missing, "/models"), "models_damaged")
        elsewhere = FileNotFoundError(2, "No such file", "/tmp/out.flac")
        self.assertEqual(bridge.failure_reason(elsewhere, "/models"), "unknown")

    def test_serve_sends_the_reason_with_the_failure(self):
        events = []
        engine = Mock()
        engine.generate.side_effect = [RuntimeError("CUDA out of memory")]
        commands = bridge.Commands(io.BytesIO())
        commands.queue.put(("generate", {"workId": WORK_ID, "modelRoot": "/models"}))
        commands.queue.put(("shutdown", None))
        with patch.object(bridge, "Engine", return_value=engine), \
                patch.object(bridge.traceback, "print_exc"):
            bridge.serve({"backend": "torch"}, commands,
                         lambda event, **fields: events.append((event, fields)))
        self.assertEqual(events[1][0], "failed")
        self.assertEqual(events[1][1]["reason"], "out_of_memory")


if __name__ == "__main__":
    unittest.main()
