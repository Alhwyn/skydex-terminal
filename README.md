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
skydex --no-intro
```

The 1.2-second Milky Way intro plays once while the feed loads. Press any key to skip it. The skip key is consumed, and Ctrl+C exits. Use `--no-intro` to start directly on the dashboard. The animated stars are decorative and independent of the catalog map.

For development use `cargo run --release -- --red`. Allow at least 64 × 20 cells. A window around 120 × 40 or larger shows more rows and the author list. Use a font with Braille coverage. The red palette only changes this application. Terminal window chrome, notifications and your shell remain outside its control. The app uses explicit colors for selection and night mode even with NO_COLOR set.

## Optional inline images on macOS

For real images in the top-left report panel, use [iTerm2](https://iterm2.com/documentation-images.html). Apple Terminal can stay your default. If you use Homebrew, install and open iTerm2 with these commands.

```sh
brew install --cask iterm2
open -a iTerm
```

Run `skydex` **inside iTerm2** outside tmux. Open a report with Enter. Press `i` for a full-screen figure, `+` to zoom, `h j k l` to pan, and `0` to reset. Skydex sends the decoded raster at source resolution as PNG and fits it to the pane. Zoom crops from the source. The detail available depends on the original survey or figure.

If automatic detection fails inside iTerm2, run `SKYDEX_GRAPHICS=iterm2 skydex`. Apple Terminal and tmux omit the image pane. The graph uses the available width and no figure is downloaded.

For a dedicated window, create a [Skydex profile](https://iterm2.com/documentation-dynamic-profiles.html) in iTerm2 with 160 columns, 48 rows and the absolute path from `command -v skydex` as its custom command. Select it from the Profiles menu to launch a fresh session after an update.

## Controls

| Key | Action |
|---|---|
| ↑ ↓ or j k, PgUp PgDn, Home End | Navigate or scroll |
| Tab | Focus reports, topics or authors |
| Enter | Open a report or apply a selection |
| o | Open the selected Skydex page in your default browser, including the exact follow-up or correction. Press items open the Skydex news page. |
| ← → | Switch feed filter or browse report figures |
| / | Search current results by object, ID, text or contributor |
| f | Cycle all reports, findings, follow-ups, corrections, press, saved and unread |
| s | Sort by time, follow-up count or title |
| w / b | Toggle bookmark / show saved |
| n | Show unread reports |
| a | Select an author credit, then Enter filters the wire |
| c / g / m | Filter to charted findings / expand graph / view sky map |
| x / t | Open publication counts / change time window |
| i / g in a report | Expand the image / graph |
| [ ] | Previous / next figure |
| + − / 0 | Zoom / reset expanded image or measurements |
| h j k l | Pan a zoomed view |
| 6 | Toggle JSON |
| r / d | Request refresh / switch between red and standard |
| ? / Esc / q | Help / back or reset filters / back or quit |

## Reading the sky map

The dashboard plots catalog positions in equatorial coordinates. North is up and right ascension increases to the left. Colors match the topic index. The map follows the topic filter and marks the selected finding or a follow-up’s parent with `+`. Findings without valid coordinates have no marker. Several objects can share a terminal cell. These are published positions, not current ephemerides or local visibility predictions.

When a plot is unavailable, the nearest findings panel ranks other catalog entries by great-circle angular separation in degrees. This does not establish physical proximity. Click a neighbor to select it. Selecting a neighbor outside your filter resets the filter.

## Reading a report

Click a report to select it and click again or press Enter to read it. The summary, evidence, updates and source links scroll together. Evidence tables wrap within columns and switch to labeled rows when space is tight. Wide terminals show up to three columns. The header shows the follow-up count for the whole finding, with corrections counted separately. Opening a follow-up from the feed shows the original finding with the chosen update highlighted. Press Enter again to read the update. Esc returns to the feed with your filters intact. Corrections open directly. On other reports, Enter lists related items. If only the total update count is available, press `o` to check Skydex while the details sync. Research claims retain their source status and may be preliminary.

Graphs connect samples only for published line series. Small aligned datasets include a value table when space permits. Graphs show published samples, with vertical uncertainty bars where supplied, and honor logarithmic scales and inverted Y axes. Figures from the original finding are labeled when a follow-up has none. On graphics-capable terminals the selected figure appears at top left beside the graph. Press `i` for full screen and `+` to zoom. Set `SKYDEX_GRAPHICS` to `iterm2`, `kitty` or `sixel` for a compatible terminal, or `off` to disable images. Skydex never converts images to text. For precise readings use the source data.

## Data and privacy

The first frame uses SQLite or a bundled snapshot. A worker checks the public [index](https://skydex.org/) and [news page](https://skydex.org/news) every 60 seconds using conditional HTTP requests. Newly indexed IDs become unread. Reading clears the marker. Existing selections stay anchored, so use Home for the newest result. Changes to the upstream page format can interrupt updates. Failed requests keep the last usable snapshot and retry with backoff.

Opening a report requests the Skydex JSON and page. The current figure loads on demand from Skydex or the public Skydex repository on raw.githubusercontent.com. These services can see the requested resource. Figure downloads are capped at 12 MiB each with a 256 MiB local cache. On a first offline run only bundled summaries and measurements are available. Search, saved items and theme preferences are local. Requests for details reveal the requested public finding to Skydex. Set SKYDEX_HOME to override the default per-user application data directory.

The top traces measure findings per hour using a two-hour triangular smoothing window. All times are UTC. Press items are dated to the day. Measurements plot central values without error bars, with logarithmic axes where specified by the source. Records without bundled or index chart series use a map of published coordinates, with the selected position marked when available. Author totals group identical contributor credit strings, including team credits.

## Attribution

Independent project. The bundled catalog is a reformatted December 2026 snapshot of [Skydex contributor data](https://github.com/macrogrants/skydex), licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Individual credits and original URLs are available in the reader. The snapshot includes 783 findings, 303 follow-ups and corrections, and 42 plots. Additional press and research items arrive on synchronization.

## Checks

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --release --locked
```
