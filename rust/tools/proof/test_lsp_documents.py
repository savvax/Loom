import random
import runpy
import shutil
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

from lsp_documents import Comparison, compare, documents, server_command


class ServerCommandTests(unittest.TestCase):
    def test_executable_path_with_spaces_stays_one_argument(self):
        with tempfile.TemporaryDirectory() as folder:
            program = Path(folder) / "Tools Folder" / ("loom tools" + Path(sys.executable).suffix)
            program.parent.mkdir()
            shutil.copy2(sys.executable, program)
            options = ["--profile", "Shop Demo"]
            self.assertEqual(server_command(str(program), options), [str(program), "lsp", *options])

    def test_launcher_arguments_stay_before_lsp(self):
        self.assertEqual(server_command("swift run loomc", ["--json"]), ["swift", "run", "loomc", "lsp", "--json"])


class CompletionTests(unittest.TestCase):
    def compare_items(self, left, right, right_reply=None):
        def client(items, reply=None):
            def ask(method, params):
                if method == "textDocument/completion":
                    return {"result": {"items": items}}
                if method == "completionItem/resolve":
                    self.assertIn(params, items)
                    docs = params.get("textEdit", {}).get("newText", "help")
                    return {"result": reply if reply is not None else dict(params, documentation=docs)}
                return {"result": None}

            server = Mock()
            server.ask.side_effect = ask
            server.diagnostics.return_value = {}
            return server

        servers = [client(left), client(right, right_reply)]
        result = Comparison(0)
        with patch("lsp_documents.variants", return_value=[("whole", "")]):
            compare(servers, Path(__file__), 1, random.Random(1), result)
        return result

    def test_each_server_resolves_its_own_item(self):
        result = self.compare_items([{"label": "Text", "data": 3}], [{"label": "Text", "data": {"id": 222}}])
        self.assertEqual(result.total["resolve"], 1)
        self.assertEqual(result.equal, result.total)

    def test_reordered_items_with_the_same_label_match_by_content(self):
        a = {"label": "add", "textEdit": {"newText": "add(x)"}}
        b = {"label": "add", "textEdit": {"newText": "add(x, y)"}}
        left = [dict(a, sortText="0", data=1), dict(b, sortText="1", data=2)]
        right = [dict(b, sortText="0", data=3), dict(a, sortText="1", data=4)]
        result = self.compare_items(left, right)
        self.assertEqual(result.equal["completion"], 0)
        self.assertEqual(result.equal["resolve"], 2)

    def test_unequal_lists_only_resolve_shared_items_once(self):
        a = {"label": "a", "data": 1}
        b = {"label": "b", "data": 2}
        for left, right, count in [([a, b], [], 0), ([a], [b, a], 1), ([a, dict(a, data=3)], [a], 1)]:
            with self.subTest(left=left, right=right):
                result = self.compare_items(left, right)
                self.assertEqual(result.equal["completion"], 0)
                self.assertEqual(result.total["resolve"], count)
                self.assertEqual(result.equal["resolve"], count)

    def test_missing_and_null_handles_differ_from_valid_handles(self):
        for item in [{"label": "a"}, {"label": "a", "data": None}]:
            with self.subTest(item=item):
                result = self.compare_items([{"label": "a", "data": 1}], [item])
                self.assertEqual(result.equal["completion"], 0)

    def test_resolve_detects_documentation_changes_and_broken_handles(self):
        left, right = {"label": "a", "data": 1}, {"label": "a", "data": 2}
        reply = {"label": "a", "documentation": "help"}
        for changed in [dict(right, documentation="changed"), dict(reply, data=1), dict(reply, data=None), reply]:
            with self.subTest(changed=changed):
                result = self.compare_items([left], [right], changed)
                self.assertEqual(result.equal["completion"], 1)
                self.assertEqual(result.total["resolve"], 1)
                self.assertEqual(result.equal["resolve"], 0)

    def test_rank_changes_are_reported_on_the_list(self):
        result = self.compare_items([{"label": "a", "sortText": "0"}], [{"label": "a", "sortText": "1"}])
        self.assertEqual(result.equal["completion"], 0)
        self.assertEqual(result.equal["resolve"], 1)


class DocumentTests(unittest.TestCase):
    def check_rejected(self, *inputs):
        args = ["proof", "one", "two", *map(str, inputs)]
        with patch.object(sys, "argv", args), patch("subprocess.Popen", side_effect=AssertionError("started server")):
            with self.assertRaises(SystemExit) as error:
                runpy.run_module("lsp_documents", run_name="__main__")
        self.assertIn(str(inputs[-1]), str(error.exception))

    def test_invalid_inputs_stop_before_either_server_starts(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            valid = root / "screen.loom"
            valid.touch()
            empty = root / "empty"
            empty.mkdir()
            other = root / "other"
            other.mkdir()
            (other / "notes.txt").touch()
            for bad in (root / "missing", empty, other):
                with self.subTest(path=bad):
                    self.check_rejected(bad)
                    self.check_rejected(valid, bad)

    def test_explicit_files_and_recursive_directories_in_order(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            nested = root / "a.loom"
            nested.mkdir()
            files = [root / "explicit.txt", nested / "screen.loom", root / "z.loom"]
            for path in files:
                path.touch()
            self.assertEqual(list(documents([files[0], root])), files)


if __name__ == "__main__":
    unittest.main()
