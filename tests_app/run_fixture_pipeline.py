"""Run the authored learning fixture through the Python pipeline for parity checks."""
import argparse
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from distill.pipeline import Pipeline  # noqa: E402
from tests_app.learning_fixture import fixture  # noqa: E402
from tests_app.test_learning import SemanticFixtureProvider  # noqa: E402


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("output")
    parser.add_argument("--lecture", action="store_true")
    parser.add_argument("--theme", default="forest")
    args = parser.parse_args()
    output = Path(args.output)
    output.mkdir(parents=True, exist_ok=True)
    source, _, _ = fixture()
    (output / "input-source.json").write_text(
        json.dumps(source.model_dump(mode="json"), ensure_ascii=False, indent=2),
        encoding="utf-8",
    )
    preferences = {"language": "en"}
    if args.lecture:
        preferences |= {"output_format": "lecture", "slide_theme": args.theme}
    result = Pipeline(SemanticFixtureProvider()).run(
        source, preferences, output, progress=lambda *args, **kwargs: None
    )
    print(json.dumps({key: str(value) for key, value in result.items()}, ensure_ascii=False))


if __name__ == "__main__":
    main()
