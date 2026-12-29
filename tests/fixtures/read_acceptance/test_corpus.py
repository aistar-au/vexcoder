"""Read an existing object with the options supported by Git 2.43."""
import subprocess
import unittest
from unittest.mock import patch

import corpus


class LocalObjects(unittest.TestCase):
    def test_blob_uses_offline_git_243_arguments(self):
        run = subprocess.check_output

        def git(args, **options):
            if "--no-lazy-fetch" in args:
                self.fail("Git 2.43 rejects --no-lazy-fetch")
            self.assertEqual(args[:2], ["git", "show"])
            self.assertEqual(options["env"]["GIT_ALLOW_PROTOCOL"], "")
            self.assertEqual(options["env"]["GIT_NO_LAZY_FETCH"], "1")
            return run(args, **options)

        with patch.object(subprocess, "check_output", side_effect=git):
            text = corpus.blob.__wrapped__(corpus.PROJECT, "Cargo.toml")
        self.assertIn(b"[package]", text)
