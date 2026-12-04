"""Tests for i18n-draft.py against a fake LibreTranslate: python3 -m unittest scripts/test_i18n_draft.py"""
import http.server
import importlib.util
import json
import pathlib
import re
import tempfile
import threading
import unittest

spec = importlib.util.spec_from_file_location(
    "i18n_draft", pathlib.Path(__file__).with_name("i18n-draft.py")
)
draft = importlib.util.module_from_spec(spec)
spec.loader.exec_module(draft)


class Fake(http.server.BaseHTTPRequestHandler):
    """Upper-cases the text between tags, like a translation would change it;
    drops the tags of any message containing "lose"."""

    def log_message(self, *_):
        pass

    def reply(self, body):
        data = json.dumps(body).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        self.reply([{"code": "en", "targets": ["de", "es", "pb"]}])

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        assert body["format"] == "html" and body["source"] == "en"
        out = []
        for text in body["q"]:
            if "lose" in text.lower():
                out.append(draft.TAG.sub("", text).upper())
            else:
                parts = re.split(r"(<x i=\"\d+\"></x>)", text)
                out.append("".join(p if p.startswith("<x") else p.upper() for p in parts))
        self.reply({"translatedText": out})


class DraftTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.httpd = http.server.HTTPServer(("127.0.0.1", 0), Fake)
        threading.Thread(target=cls.httpd.serve_forever, daemon=True).start()
        cls.server = draft.Server(f"http://127.0.0.1:{cls.httpd.server_port}")

    @classmethod
    def tearDownClass(cls):
        cls.httpd.shutdown()

    def test_protect_and_restore_round_trip(self):
        text = "Saved { $name } to `Workspace` with LocalScript, Ctrl+Shift+S & Animator:LoadAnimation in Roblox Studio"
        masked, spans = draft.protect(text)
        for kept in ["{ $name }", "`Workspace`", "LocalScript", "Ctrl+Shift+S", "Animator:LoadAnimation", "Roblox Studio"]:
            self.assertIn(kept, spans)
            self.assertNotIn(kept, masked)
        self.assertIn("&amp;", masked)
        self.assertEqual(draft.restore(masked, spans), text)
        self.assertEqual(draft.protect("System ({ $language })")[1], ["({ $language })"])

    def test_restore_refuses_a_lost_or_doubled_tag(self):
        masked, spans = draft.protect("Open { $file } in { $app }")
        self.assertIsNone(draft.restore(masked.replace('<x i="1"></x>', ""), spans))
        self.assertIsNone(draft.restore(masked + '<x i="0"></x>', spans))
        self.assertEqual(draft.restore(' <x i = "1" ></x>  then <x i="0"></x>', spans), "{ $app } then { $file }")

    def test_draft_writes_catalogs_the_build_accepts(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            (root / "en").mkdir()
            (root / "en" / "core.ftl").write_text(
                "# The language's own name\nlanguage-name = English\n\n"
                "core-open = Open { $file }\ncore-lose = Lose { $n } things\n"
                "core-class = LocalScript\ncore-empty =\n",
                encoding="utf-8",
            )
            kept = draft.draft(self.server, "de", "de", "Deutsch", root=root)
            text = (root / "de" / "core.ftl").read_text(encoding="utf-8")
            self.assertEqual(kept, ["core-lose"])
            lines = text.splitlines()
            self.assertEqual(lines[0], draft.DRAFT_NOTE)
            self.assertIn("language-name = Deutsch (machine translated)", lines)
            self.assertIn("core-open = OPEN { $file }", lines)
            self.assertIn("core-lose = Lose { $n } things", lines)
            self.assertIn("core-class = LocalScript", lines)
            self.assertIn("core-empty = ", lines)
            keys = [l.split("=")[0].strip() for l in lines if l and not l.startswith("#")]
            self.assertEqual(keys, ["language-name", "core-open", "core-lose", "core-class", "core-empty"])
            with self.assertRaises(SystemExit):
                draft.draft(self.server, "de", "de", "Deutsch", root=root)

    def test_targets_lists_what_english_translates_into(self):
        self.assertEqual(self.server.targets(), {"de", "es", "pb"})


if __name__ == "__main__":
    unittest.main()
