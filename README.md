<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="public/logo.png">
    <img src="public/logo.svg" width="240" alt="scribe">
  </picture>
</h1>

They say you remember more from reading a book than from listening to a podcast or watching a video. By that logic, the best way to remember a book is to type the whole thing yourself.

Run `scribe` in your terminal and start typing. It opens *Meditations* by Marcus Aurelius. Press `Ctrl+B` to pick another book.

Press `Esc` when you’ve had enough. Next time, you’ll pick up at the exact character where you stopped.

<details>
<summary>Shortcuts and commands</summary>

| Shortcut | Action |
| --- | --- |
| `Esc` / `Ctrl+Q` / `Ctrl+C` | Save your exact spot and quit |
| `Ctrl+B` *(or `Ctrl+O` / `Ctrl+K`)* | Open the book picker (type to search Entertrained's library) |
| `Ctrl+G` | Open the chapter picker for the current book |
| `Ctrl+T` | Toggle the subtle `Book · Chapter` line above the text |
| `Ctrl+W` / `Alt+Backspace` | Delete previous word |
| `Ctrl+U` | Restart current paragraph |
| `Enter` | Advance to the next paragraph at `↵` |

In the book picker, type a title or author. Move with `↑` and `↓` or `Ctrl+P` and `Ctrl+N`. Press `Enter` to open a book, `Ctrl+R` to refresh the catalog, or `Esc` to go back. Each book keeps its own bookmark.

```bash
scribe                      # open straight into your current book & exact spot
scribe --book <book-id>     # open a specific Entertrained book
scribe --prefetch [id]      # cache a book offline (defaults to Meditations)
scribe --list               # list available Entertrained books
```

</details>

## Credits

[typioca](https://github.com/bloznelis/typioca) inspired the typing interface. [Entertrained](https://entertrained.app) provides the book catalog and chapter text.
