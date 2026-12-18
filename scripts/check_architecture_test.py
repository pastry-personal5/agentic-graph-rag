"""Check that the layer table rejects each kind of boundary violation."""
import unittest

import check_architecture as architecture


def package(name, *dependencies):
    return {"name": name, "dependencies": [{"name": edge, "kind": kind} for edge, kind in dependencies]}


class LayerTest(unittest.TestCase):
    def test_current_layers_pass(self):
        self.assertEqual(architecture.problems([package(name) for name in architecture.LAYERS]), [])

    def test_rejects_upward_qt_and_unknown_edges(self):
        packages = [package(name) for name in architecture.LAYERS
                    if name not in ("agr-workflows", "agr-library", "agr-domain")]
        packages += [package("agr-workflows", ("agr-media", "dev")),
                     package("agr-library", ("cxx-qt", "build")),
                     package("agr-domain", ("rusqlite", None)),
                     package("agr-extra")]
        self.assertEqual(architecture.problems(packages), [
            "agr-extra has no layer in scripts/check_architecture.py",
            "agr-workflows depends on agr-media (dev)",
            "agr-library links Qt through cxx-qt (build)",
            "agr-domain depends on rusqlite (normal)",
        ])


if __name__ == "__main__":
    unittest.main()
