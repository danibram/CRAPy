"""Compare the release CLI with the offline Java models on every retained file."""

import json
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

import numpy as np
from corpus import BASE, Engine
from export_objectives import OUTPUT, export
from human import download, maintainability
from objectives import DESIGNS, features


class ReplayEngine(Engine):
    def __init__(self, directory):
        super().__init__(experimental=True)
        self.directory = directory
        self.count = 0

    def scan(self, path, source):
        measured = super().scan(path, source)
        if measured.get("rows"):
            (self.directory / f"{self.count:06d}.java").write_text(
                source, encoding="utf-8"
            )
            self.count += 1
        return measured


def check():
    profile = export()
    if profile != json.loads(OUTPUT.read_text()):
        raise ValueError("Re-export the Java models")
    download()
    with TemporaryDirectory() as tmp:
        with ReplayEngine(Path(tmp)) as engine:
            data, _ = maintainability(engine)
        proc = subprocess.run(
            [BASE / "target/release/crapy", tmp, "--health-model", "v3", "--json"],
            capture_output=True,
            check=False,
        )
        if proc.returncode not in (0, 1):
            raise ValueError("The release CLI could not replay the Java cohort")
        report = json.loads(proc.stdout)
    files = {f["path"]: f for f in report["files"]}
    if report["errors"] or len(files) != len(data) or not files:
        raise ValueError("The release CLI selected different Java files")
    units = [[row[3:] for row in rows] for _, rows, _ in data]
    x = features(units, "file")["combined"]
    for model in profile["models"]:
        coefficients = [model["slopes"][key] for key in DESIGNS["combined"]]
        expected = np.clip(model["intercept"] + x @ coefficients, 0, 1)
        actual = []
        for index in range(len(data)):
            file = files[f"{index:06d}.java"]
            values = {e["model"]: e["value"] for e in file["objective_estimates"]}
            actual.append(values[model["id"]])
        np.testing.assert_allclose(actual, expected, rtol=0, atol=1e-10)
        print(model["id"], len(actual), "files verified")


if __name__ == "__main__":
    check()
