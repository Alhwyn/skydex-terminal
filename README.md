# Skydex Terminal

A keyboard-driven Rust dashboard for [Skydex](https://skydex.org/). Read new astronomy findings, follow-ups, corrections and news without leaving your terminal.

## Start

Use a current stable Rust toolchain and a Unicode terminal on macOS or Linux.

```sh
cargo install --path . --locked
skydex
skydex --red
skydex --normal
skydex --offline
```

For development use `cargo run --release -- --red`. Allow at least 64 × 20 cells. A window around 120 × 40 or larger shows more rows and the author list. Use a font with Braille coverage. The red palette only changes this application. Terminal window chrome, notifications and your shell remain outside its control. The app uses explicit colors for selection and night mode even with NO_COLOR set.

## Controls

| Key | Action |
|---|---|
| ↑ ↓ or j k, PgUp PgDn, Home End | Navigate or scroll |
| Tab | Focus reports, topics or authors |
| Enter | Open a report or apply a selection |
| ← → | Switch feed filter or reader tab |
| / | Search current results by object, ID, text or contributor |
| f | Cycle all reports, findings, follow-ups, corrections, press, saved and unread |
| s | Sort by time, follow-up count or title |
| w / b | Toggle bookmark / show saved |
| n | Show unread reports |
| a | Select an author credit, then Enter filters the wire |
| c / g / m | Filter to charted findings / expand graph / view sky map |
| x / t | Expand activity / change time window |
| r / d | Request refresh / switch between red and standard |
| ? / Esc / q | Help / back or reset filters / back or quit |

Click a report to select it and click again to read it. Scroll with the mouse wheel. The four reader tabs contain overview, evidence, related updates and sources. Arrow keys switch tabs. Research claims retain their source status and may be preliminary.

## Data and privacy

The first frame uses SQLite or a bundled snapshot. A worker checks the public [index](https://skydex.org/) and [news page](https://skydex.org/news) every 60 seconds using conditional HTTP requests. Newly indexed IDs become unread. Reading clears the marker. Existing selections stay anchored, so use Home for the newest result. Changes to the upstream page format can interrupt updates. Failed requests keep the last usable snapshot and retry with backoff.

Full details are fetched on demand from each finding's JSON URL and cached locally. On a first offline run only bundled summaries and measurements are available. Search, saved items and theme preferences are local. Requests for details reveal the requested public finding to Skydex. Set SKYDEX_HOME to override the default per-user application data directory.

The top traces measure findings per hour using a two-hour triangular smoothing window. All times are UTC. Press items are dated to the day. Measurements plot central values without error bars, with logarithmic axes where specified by the source. Records without bundled or index chart series use a map of published coordinates, with the selected position marked when available. Author totals group identical contributor credit strings, including team credits.

## Attribution

Independent project. The bundled catalog is a reformatted December 2026 snapshot of [Skydex contributor data](https://github.com/macrogrants/skydex), licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Individual credits and original URLs are available in the reader. The snapshot includes 783 findings, 303 follow-ups and corrections, and 42 plots. Additional press and research items arrive on synchronization.

## Checks

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --release --locked
```
