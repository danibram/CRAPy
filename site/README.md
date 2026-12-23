# CRAPy landing page

The source of [crapy.konae.app](https://crapy.konae.app), as static files with no build step. Preview it with `python3 -m http.server -d site`.

To update the site, copy this folder into the `app/` directory of the Konae project and run `konae publish`. Konae serves the files in `public/` from the root, so the share image is at `/og.png`.

The chart and the figures come from the [feedback study](../research/feedback.md). `tests/acceptance/cr066.py` compares them with the [study record](../research/feedback.json).
