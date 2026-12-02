"""Dump the authored figure fixture as JSON and render the Python pages and decks for parity checks."""
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from distill.renderer import render_lecture, render_page  # noqa: E402
from tests_app.figure_fixture import figure_fixture, figure_lecture, figure_plans  # noqa: E402


def dump(path, model):
    path.write_text(json.dumps(model.model_dump(mode="json"), ensure_ascii=False), encoding="utf-8")


def main():
    output = Path(sys.argv[1])
    output.mkdir(parents=True, exist_ok=True)
    source, knowledge, presentation = figure_fixture()
    lecture = figure_lecture()
    roast, extraction = figure_plans()
    dump(output / "source.json", source)
    dump(output / "knowledge.json", knowledge)
    dump(output / "presentation.json", presentation)
    dump(output / "lecture.json", lecture)
    dump(output / "roast.json", roast)
    dump(output / "extraction.json", extraction)
    for name, plan in (("roast", roast), ("extraction", extraction)):
        render_page(source, knowledge, presentation, output / f"page-{name}.html", plan)
        render_lecture(source, knowledge, lecture, output / f"lecture-{name}.html", plan)
    print(output.resolve())


if __name__ == "__main__":
    main()
