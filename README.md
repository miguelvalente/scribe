<h1 align="center"><img src="public/logo.png" width="240" alt="scribe"></h1>

Type your way through a book in the terminal. Press `Esc` to save and quit. Run `scribe` again to pick up at the same character.

The line you're typing stays in the middle of the screen as the book scrolls past. There's no clock or speed score. Uppercase and lowercase both count. Mistakes show in red until you move past the word or press `Enter` at the end of the paragraph.

## Install

With Rust and Cargo installed, run this from the repository root.

```sh
cargo install --path .
```

## Usage

```bash
scribe                      # open straight into your current book & exact spot
scribe --book <book-id>     # open a specific Entertrained book
scribe --prefetch [id]      # cache a book offline (defaults to Meditations)
scribe --list               # list available Entertrained books
```

Your first book is **Meditations** by Marcus Aurelius. Press `Ctrl+B` to choose another.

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

On Linux, scribe saves your library in `~/.local/share/scribe/` by default.
- `state.json` — active book and per-book bookmarks (chapter, paragraph, character)
- `index.json` — cached Entertrained catalog
- `books/<book-id>/` — cached book metadata and chapters (works offline once fetched)

## Credits

[typioca](https://github.com/bloznelis/typioca) inspired the typing interface. [Entertrained](https://entertrained.app) provides the book catalog and chapter text.
