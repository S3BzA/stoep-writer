# Stoep Writer

A quiet place to write novels, screenplays, poetry and prose. You write; Stoep Writer sets the page.

A *stoep* is the veranda at the front of a South African house, where people sit and tell stories.

It is a native desktop application written in Rust, with South African English spelling and grammar built in. Nothing you write leaves your computer.

## What it does

- **Real pages for every kind of work.** Screenplays follow the industry layout: 12 point Courier, about a minute of screen time per page, with (MORE) and (CONT’D) added where a speech crosses a page. Books appear as a standard manuscript or as a paperback. Prose, for poetry and looser pieces, keeps every line and gap just as you type it, wherever on the page you put it.
- **Formats while you type.** Start a line with `INT.` and it becomes a scene heading. A name leads to dialogue, `CUT TO:` moves to the right, and a blank line in a book becomes a scene break. Quotes curl and `--` becomes a dash.
- **Many projects.** Each has its own card, notes, daily progress and word target.
- **Outline.** Jump between chapters or scenes, and drag them into a new order.
- **Characters, places and notes** beside the page. Character names complete themselves in scripts and are never marked as misspelt.
- **Comments** on any words, as a to-do list for yourself: search them, jump between them, link them to notes and tick them off. They are never exported.
- **A plan** for each story: a mind map of ideas joined by lines, where your characters, places and notes can stand too.
- **Focus mode** hides everything but the page and fades all but the current paragraph.
- **Guides**: Help on the first screen, a screenplay cheat sheet that stays open while you write, and a Formatting Guide for books and prose that shows what each format is for.
- **Zoom** in and out from the bottom corner.
- **Your name** greets you on the first screen and is the author of new projects, unless you give one another.
- **Exports** to PDF, Word and either Final Draft (scripts) or EPUB (books and prose).
- **Fourteen colour schemes**, half light and half dark: quiet ones such as Old paper and Warm black, and shades of green, blue, red and pink. Each has a faint pattern behind the pages to match, such as map contours for dark green, or choose a solid colour.
- **Any installed font**, with Courier Prime for scripts and EB Garamond for books and prose to start with.

## Running it

You need [Rust](https://rustup.rs) 1.95 or later. On Windows you also need the "Desktop development with C++" part of the Visual Studio Build Tools.

```
cargo run --release -p stoep-writer
```

To build the same package that people download, which runs on any 64-bit Windows 10 or 11 computer, use `tools/package.ps1`. It puts a zip file in `target/package`.

## Keys

| Key | Does |
| --- | --- |
| Tab, Enter | Move between screenplay elements |
| Tab, Shift+Tab | In prose, indent a line or take that away |
| Ctrl+1 to Ctrl+7 | Set what the paragraph is |
| Ctrl+B, Ctrl+I, Ctrl+U | Bold, italic, underline |
| Shift+Enter | New line within a paragraph |
| F2 | Plan the story as a mind map |
| Ctrl+M | Comment on the selected words |
| F4, Shift+F4 | Next comment, the one before |
| Ctrl+F, Ctrl+H | Find, replace |
| Ctrl+Z, Ctrl+Y | Undo, redo |
| Ctrl+E | Export |
| Ctrl+\ | Show or hide the sidebar |
| Ctrl+, | Preferences |
| Ctrl++, Ctrl+-, Ctrl+0 | Page size on screen |
| F1 | Help, the cheat sheet or the formatting slides |
| F11, Esc | Enter, leave focus mode |

Right-click an underlined word for suggestions, and right-click a project for more options.

## Where your work lives

Projects are ordinary folders in `Documents/Stoep Writer`, or wherever you choose in the preferences:

```
The Long Dry/
  manuscript.md         the text: Markdown for books and prose, Fountain for scripts
  project.toml          title page, page format, word target
  plan.toml             the mind map, once there is one
  comments.toml         your comments, once there are any
  progress.toml         words written per day
  notes/                one Markdown file for each note
```

Work is saved a moment after you stop typing. If another program changes a manuscript while it is open here, Stoep Writer keeps both versions. Deleted projects and notes go to the recycle bin.

Set the environment variable `STOEP_HOME` to keep preferences and projects together in one folder, for example on a memory stick.

## Working on it

| Part | Holds |
| --- | --- |
| `crates/core` | Text model, editing, page layout, proofreading, files and exports. Knows nothing about windows. |
| `crates/app` | The interface, drawn with [egui](https://github.com/emilk/egui). |
| `assets` | Bundled fonts and dictionary. |
| `tools` | Packaging, and the list of licences. |

```
cargo test
```

The tests in `crates/app/tests` click and type through the real application without opening a window. Set `STOEP_SHOTS` to a folder to get a picture of every screen.

South African words the dictionary lacks go in `assets/dictionaries/en_ZA_extra.txt`.

### Releasing a version

Versions are `major.minor.patch`: raise the last number for fixes and the middle one for new features.

1. Change `version` in `Cargo.toml`, and describe the changes under the same number in `CHANGELOG.md`.
2. Run `cargo check`, which updates `Cargo.lock`. If any dependencies changed, also run `python tools/third_party_licences.py`.
3. Commit, tag and push:
   ```
   git tag v0.2.0
   git push origin main v0.2.0
   ```
4. GitHub tests it, builds it and drafts a release. Read the draft on the releases page, then publish it.

The compiler and libraries are pinned in `.github/workflows/build.yml` and `Cargo.lock`, so building the same tag again gives the same program, until GitHub updates the Microsoft linker on its Windows machines.

## Credits

- [Courier Prime](https://quoteunquoteapps.com/courierprime/) and [EB Garamond](https://github.com/octaviopardo/EBGaramond12), both under the SIL Open Font License.
- The South African English dictionary from [LibreOffice](https://github.com/LibreOffice/dictionaries/tree/master/en), under the LGPL 2.1. See its README in `assets/dictionaries`.
- Grammar checking by [Harper](https://writewithharper.com), under the Apache License 2.0.

The full list, with every licence, is in [THIRD_PARTY_LICENCES.txt](THIRD_PARTY_LICENCES.txt).

## Licence

Stoep Writer is free to use, and everything you write with it is yours. It is not open source: please don't copy, change, share or sell the application or its code. To share it, link to this page. The full terms are in [LICENSE.md](LICENSE.md).

This is a personal project, and contributions are not accepted.
