# tapioca

A cozy, distraction-free terminal book typer in the style of [typioca](https://github.com/bloznelis/typioca), pulling books from [Entertrained](https://entertrained.app).

No WPM counters, no timers, no visible menu—just centered prose using your terminal's own color theme. Close it anytime, reopen it later, and you're back on the exact character where you stopped.

## Usage

```bash
tapioca                     # open straight into your current book & exact spot
tapioca --book <book-id>    # open a specific Entertrained book
tapioca --prefetch [id]     # cache a book offline (defaults to Meditations)
tapioca --list              # list available Entertrained books
```

Starts with **Meditations** by Marcus Aurelius by default.

## Hidden Shortcuts

Nothing is shown on the typing screen. Use these whenever you want to pause, switch books, or jump chapters:

| Shortcut | Action |
| --- | --- |
| `Esc` / `Ctrl+Q` / `Ctrl+C` | Save your exact spot and quit |
| `Ctrl+B` *(or `Ctrl+O` / `Ctrl+K`)* | Open the book picker (type to search Entertrained's library) |
| `Ctrl+G` | Open the chapter picker for the current book |
| `Ctrl+T` | Toggle the subtle `Book · Chapter` line above the text |
| `Ctrl+W` / `Alt+Backspace` | Delete previous word |
| `Ctrl+U` | Restart current paragraph |
| `Enter` | Advance to the next paragraph at `↵` |

Inside the book picker: type to filter by title or author, `↑`/`↓` (or `Ctrl+P`/`Ctrl+N`) to move, `Enter` to switch books (each book keeps its own bookmark), `Ctrl+R` to refresh the Entertrained catalog online, `Esc` to return to typing.

## Data & Cache

Saved under `~/.local/share/tapioca/`:
- `state.json` — active book and per-book bookmarks (chapter, paragraph, character)
- `index.json` — cached Entertrained catalog
- `books/<book-id>/` — cached book metadata and chapters (works offline once fetched)
