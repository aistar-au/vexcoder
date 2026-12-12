"""Positive and negative fixtures for the read-only Git contract drift gate."""
from pathlib import Path
import subprocess
import tempfile
import unittest

from check_git_contract_drift import check


class GitContractDriftTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.git("init", "--initial-branch=main")
        self.git("config", "user.name", "fixture")
        self.git("config", "user.email", "fixture@example.invalid")
        self.git("config", "commit.gpgsign", "false")
        self.write("adr/ADR-034.md", "accepted worktree contract\n")
        self.write("src/runtime/worktree_lease.rs", "pub struct Lease;\n")
        self.git("add", ".")
        self.git("commit", "-m", "fixture base")
        self.base = self.git("rev-parse", "HEAD").decode().strip()

    def git(self, *args):
        return subprocess.check_output(["git", "-C", str(self.root), *args], stderr=subprocess.DEVNULL)

    def write(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def test_source_lane_rejects_adr_edit_and_is_read_only(self):
        self.write("src/runtime/worktree_lease.rs", "pub struct VerifiedLease;\n")
        self.write("adr/ADR-034.md", "weakened worktree contract\n")
        before = self.git("status", "--porcelain=v1")
        errors = check(self.root, self.base)
        self.assertTrue(any("submit ADR changes separately" in error for error in errors))
        self.assertEqual(before, self.git("status", "--porcelain=v1"))
        self.assertEqual((self.root / "adr/ADR-034.md").read_text(), "weakened worktree contract\n")

    def test_separate_documentation_lane_is_allowed(self):
        self.write("adr/ADR-034.md", "separately reviewed amendment\n")
        self.assertEqual(check(self.root, self.base), [])

    def test_deleted_or_untracked_adr_is_detected(self):
        self.write("src/runtime/worktree_lease.rs", "pub struct VerifiedLease;\n")
        (self.root / "adr/ADR-034.md").unlink()
        self.assertTrue(check(self.root, self.base))
        self.git("checkout", "--", "adr/ADR-034.md")
        self.write("adr/ADR-099.md", "unreviewed authority\n")
        self.assertTrue(check(self.root, self.base))

    def test_prohibited_lifecycle_and_identity_regressions_are_detected(self):
        fixtures = (
            'std::fs::remove_dir_all(path)?;', 'args(["--force"]);',
            'args(["--detach"]);', 'String::from_utf8_lossy(bytes);',
            'path.to_string_lossy();', 'git2::Repository::discover(path);',
            'gix::discover(path);', 'Command::new("git");',
        )
        for source in fixtures:
            with self.subTest(source=source):
                self.write("src/runtime/worktree_lease.rs", source)
                self.assertTrue(check(self.root, self.base))

    def test_new_submodule_is_scanned_but_test_fixtures_are_not_production(self):
        self.write("src/runtime/worktree_lease/cleanup.rs", 'args(["--force"]);')
        self.assertTrue(check(self.root, self.base))
        (self.root / "src/runtime/worktree_lease/cleanup.rs").unlink()
        self.write("src/runtime/worktree_lease/tests.rs", 'args(["--force"]);')
        self.assertEqual(check(self.root, self.base), [])

    def test_single_git_boundary_and_signing(self):
        for source in ('Command::new("git");', 'gix_config::File;', 'args(["--no-gpg-sign"]);'):
            with self.subTest(source=source):
                self.write("src/tools/operator/git_ops.rs", source)
                self.assertTrue(check(self.root, self.base))
        self.write("src/tools/operator/git_ops.rs", "crate::git::run(path, args)?;")
        self.assertEqual(check(self.root, self.base), [])
        self.write("src/runtime/worktree_lease/git.rs", 'Command::new("git");')
        self.assertTrue(check(self.root, self.base))

    def test_valid_native_boundary_and_unicode_source_are_allowed(self):
        self.write("src/git.rs", 'Command::new("git"); // identité\n')
        self.write("src/runtime/worktree_lease.rs", 'pub struct VerifiedLease;\n')
        self.assertEqual(check(self.root, self.base), [])


if __name__ == "__main__":
    unittest.main()
