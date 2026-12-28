"""Tests for check.py: python tools/icons/test_check.py"""

import json
import os
import unittest

import check

HERE = os.path.dirname(os.path.abspath(__file__))


class CheckTests(unittest.TestCase):
    def setUp(self):
        with open(os.path.join(HERE, "samples.json"), encoding="utf8") as f:
            self.all = json.load(f)

    def samples(self, kind):
        return [s.replace("{}", self.all["root"]).replace("[]", self.all["path"]) for s in self.all[kind]]

    def test_the_samples_the_app_takes_and_refuses(self):
        for svg in self.samples("good"):
            self.assertEqual(check.faults(svg, accented=True), [], svg)
        for svg in self.samples("bad"):
            self.assertNotEqual(check.faults(svg, accented=True), [], svg)

    def test_an_empty_base_needs_an_accent_and_the_edge_stays_free(self):
        empty = self.all["root"] + "></svg>"
        self.assertEqual(check.faults(empty), ["nothing drawn"])
        near = self.samples("good")[0].replace("M4 4", "M0.5 4")
        self.assertIn("closer", check.faults(near)[0])


if __name__ == "__main__":
    unittest.main()
